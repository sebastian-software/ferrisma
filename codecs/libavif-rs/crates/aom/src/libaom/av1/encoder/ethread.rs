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

// Ported from upstream/aom/av1/encoder/ethread.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::{aom_internal_error, aom_internal_error_copy};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::alloccommon::av1_alloc_cdef_buffers;
use crate::av1::common::av1_loopfilter::av1_loop_filter_frame_init;
use crate::av1::common::blockd::av1_reset_loop_filter_delta;
use crate::av1::common::cfl::cfl_init;
use crate::av1::common::restoration::av1_lr_count_units;
use crate::av1::common::thread_common::{
    av1_get_intrabc_extra_top_right_sb_delay, av1_loop_filter_alloc, av1_loop_filter_dealloc,
    av1_loop_restoration_alloc, av1_loop_restoration_dealloc, av1_set_vert_loop_filter_done,
    av1_thread_loop_filter_rows,
};
use crate::av1::common::tile_common::{
    av1_get_sb_cols_in_tile, av1_get_sb_rows_in_tile, av1_tile_init,
};
use crate::av1::encoder::allintra_vis::{
    av1_alloc_mb_wiener_var_pred_buf, av1_calc_mb_wiener_var_row,
    av1_dealloc_mb_wiener_var_pred_buf,
};
use crate::av1::encoder::bitstream::{
    av1_accumulate_pack_bs_thread_data, av1_pack_tile_info, av1_reset_pack_bs_thread_data,
    av1_write_last_tile_info, av1_write_obu_tg_tile_headers,
};
use crate::av1::encoder::context_tree::{
    av1_alloc_pc_tree_node, av1_alloc_pmc, av1_free_pc_tree_recursive,
    av1_setup_shared_coeff_buffer, av1_setup_sms_tree,
};
use crate::av1::encoder::encodeframe::{
    av1_accumulate_rtc_counters, av1_alloc_tile_data, av1_encode_sb_row, av1_encode_tile,
    av1_init_rtc_counters, av1_init_tile_data,
};
use crate::av1::encoder::encodeframe_utils::{av1_alloc_src_diff_buf, av1_dealloc_src_diff_buf};
use crate::av1::encoder::encoder::{
    av1_decrement_ref_counts_fpmt, av1_get_compressed_data, av1_init_parallel_frame_context,
    av1_release_scaled_references_fpmt,
};
use crate::av1::encoder::firstpass::{
    av1_first_pass_row, av1_get_unit_cols_in_tile, av1_get_unit_rows_in_tile,
};
use crate::av1::encoder::global_motion_facade::av1_compute_gm_for_valid_ref_frames;
use crate::av1::encoder::hash::av1_crc32c_calculator_init;
use crate::av1::encoder::mcomp::av1_init_obmc_buffer;
use crate::av1::encoder::pickcdef::av1_cdef_mse_calc_block;
use crate::av1::encoder::picklpf::av1_pick_filter_level;
use crate::av1::encoder::rdopt::av1_inter_mode_data_init;
use crate::av1::encoder::temporal_filter::av1_tf_do_filtering_row;
use crate::av1::encoder::tpl_model::{av1_init_tpl_txfm_stats, av1_mc_flow_dispenser_row};
use crate::av1::encoder::types::*;
use crate::platform::libm::qsort;
use crate::platform::{pthread_cond_t, pthread_condattr_t, pthread_mutex_t, pthread_mutexattr_t};
use crate::types::*;
use libc::{memmove, memset};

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
static block_size_high: [u8; 22] = [
    4, 8, 4, 8, 16, 8, 16, 32, 16, 32, 64, 32, 64, 128, 64, 128, 16, 4, 32, 8, 64, 16,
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
static tx_size_wide: [i32; 19] = [
    4, 8, 16, 32, 64, 4, 8, 8, 16, 16, 32, 32, 64, 4, 16, 8, 32, 16, 64,
];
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
                (*xd).error_info,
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
#[inline(always)]
unsafe extern "C-unwind" fn skip_loop_filter_plane(
    planes_to_lf: *const i32,
    plane: i32,
    lpf_opt_level: i32,
) -> bool {
    if lpf_opt_level == 2 {
        if plane == AOM_PLANE_Y {
            return *planes_to_lf.offset(plane as isize) == 0;
        }
        if plane == AOM_PLANE_U {
            return *planes_to_lf.offset(1) == 0 && *planes_to_lf.offset(2) == 0;
        }
        if cfg!(debug_assertions) as i32 != 0 && !(plane == 2) {
            crate::platform::ferrisma_assert_fail(
                b"plane == AOM_PLANE_V\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.h\0" as *const u8
                    as *const core::ffi::c_char,
                224 as u32,
                (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                    *b"skip_loop_filter_plane\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if plane == AOM_PLANE_V {
            return 1 != 0;
        }
    }
    return *planes_to_lf.offset(plane as isize) == 0;
}
#[inline]
unsafe extern "C-unwind" fn enqueue_lf_jobs(
    lf_sync: *mut AV1LfSync,
    start: i32,
    stop: i32,
    planes_to_lf: *const i32,
    lpf_opt_level: i32,
    num_mis_in_lpf_unit_height: i32,
) {
    let mut mi_row: i32 = 0;
    let mut plane: i32 = 0;
    let mut dir: i32 = 0;
    let mut lf_job_queue: *mut AV1LfMTInfo = (*lf_sync).job_queue;
    (*lf_sync).jobs_enqueued = 0;
    (*lf_sync).jobs_dequeued = 0;
    dir = 0;
    while dir < 2 {
        mi_row = start;
        while mi_row < stop {
            plane = 0;
            while plane < MAX_MB_PLANE {
                if !skip_loop_filter_plane(planes_to_lf, plane, lpf_opt_level) {
                    if !(*planes_to_lf.offset(plane as isize) == 0) {
                        (*lf_job_queue).mi_row = mi_row;
                        (*lf_job_queue).plane = plane;
                        (*lf_job_queue).dir = dir;
                        (*lf_job_queue).lpf_opt_level = lpf_opt_level;
                        lf_job_queue = lf_job_queue.offset(1);
                        (*lf_sync).jobs_enqueued += 1;
                    }
                }
                plane += 1;
            }
            mi_row += num_mis_in_lpf_unit_height;
        }
        dir += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn loop_filter_frame_mt_init(
    cm: *mut AV1_COMMON,
    start_mi_row: i32,
    end_mi_row: i32,
    planes_to_lf: *const i32,
    num_workers: i32,
    lf_sync: *mut AV1LfSync,
    lpf_opt_level: i32,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let sb_rows: i32 = (*cm).mi_params.mi_rows + (1 << num_mis_in_lpf_unit_height_log2) - 1
        >> num_mis_in_lpf_unit_height_log2;
    if (*lf_sync).sync_range == 0
        || sb_rows != (*lf_sync).rows
        || num_workers > (*lf_sync).num_workers
    {
        av1_loop_filter_dealloc(lf_sync);
        av1_loop_filter_alloc(lf_sync, cm, sb_rows, (*cm).width, num_workers);
    }
    (*lf_sync).lf_mt_exit = 0 != 0;
    let mut i: i32 = 0;
    while i < MAX_MB_PLANE {
        memset(
            (*lf_sync).cur_sb_col[i as usize] as *mut core::ffi::c_void,
            -1,
            (::core::mem::size_of::<i32>() as usize).wrapping_mul(sb_rows as usize),
        );
        i += 1;
    }
    enqueue_lf_jobs(
        lf_sync,
        start_mi_row,
        end_mi_row,
        planes_to_lf,
        lpf_opt_level,
        1 << num_mis_in_lpf_unit_height_log2,
    );
}
#[inline]
unsafe extern "C-unwind" fn get_lf_job_info(lf_sync: *mut AV1LfSync) -> *mut AV1LfMTInfo {
    let mut cur_job_info: *mut AV1LfMTInfo = 0 as *mut AV1LfMTInfo;
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*lf_sync).job_mutex));
    if !(*lf_sync).lf_mt_exit && (*lf_sync).jobs_dequeued < (*lf_sync).jobs_enqueued {
        cur_job_info = ((*lf_sync).job_queue).offset((*lf_sync).jobs_dequeued as isize);
        (*lf_sync).jobs_dequeued += 1;
    }
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*lf_sync).job_mutex));
    return cur_job_info;
}
#[inline]
unsafe extern "C-unwind" fn loop_filter_data_reset(
    lf_data: *mut LFWorkerData,
    frame_buffer: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1Common,
    xd: *mut MACROBLOCKD,
) {
    let pd: *mut macroblockd_plane = ((*xd).plane).as_mut_ptr();
    (*lf_data).frame_buffer = frame_buffer;
    (*lf_data).cm = cm;
    (*lf_data).xd = xd;
    let mut i: i32 = 0;
    while i < MAX_MB_PLANE {
        (*lf_data).planes[i as usize].dst = (*pd.offset(i as isize)).dst;
        (*lf_data).planes[i as usize].subsampling_x = (*pd.offset(i as isize)).subsampling_x;
        (*lf_data).planes[i as usize].subsampling_y = (*pd.offset(i as isize)).subsampling_y;
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn set_planes_to_loop_filter(
    lf: *const loopfilter,
    planes_to_lf: *mut i32,
    plane_start: i32,
    plane_end: i32,
) {
    *planes_to_lf.offset(0) = (((*lf).filter_level[0] != 0 || (*lf).filter_level[1] != 0)
        && plane_start <= 0
        && 0 < plane_end) as i32;
    *planes_to_lf.offset(1) =
        ((*lf).filter_level_u != 0 && plane_start <= 1 && 1 < plane_end) as i32;
    *planes_to_lf.offset(2) =
        ((*lf).filter_level_v != 0 && plane_start <= 2 && 2 < plane_end) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_intrabc(cm: *const AV1_COMMON) -> i32 {
    return (frame_is_intra_only(cm) != 0
        && (*cm).features.allow_screen_content_tools as i32 != 0
        && (*cm).features.allow_intrabc as i32 != 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_superres_scaled(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).width != (*cm).superres_upscaled_width) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_set_mv_row_limits(
    mi_params: *const CommonModeInfoParams,
    mv_limits: *mut FullMvLimits,
    mi_row: i32,
    mi_height: i32,
    border: i32,
) {
    let min1: i32 = -(mi_row * MI_SIZE + border - 2 * AOM_INTERP_EXTEND);
    let min2: i32 = -((mi_row + mi_height) * MI_SIZE + 2 * AOM_INTERP_EXTEND);
    (*mv_limits).row_min = if min1 > min2 { min1 } else { min2 };
    let max1: i32 =
        ((*mi_params).mi_rows - mi_row - mi_height) * MI_SIZE + border - 2 * AOM_INTERP_EXTEND;
    let max2: i32 = ((*mi_params).mi_rows - mi_row) * MI_SIZE + 2 * AOM_INTERP_EXTEND;
    (*mv_limits).row_max = if max1 < max2 { max1 } else { max2 };
}
#[inline]
unsafe extern "C-unwind" fn sb_all_skip(
    mi_params: *const CommonModeInfoParams,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let maxr: i32 = if (*mi_params).mi_rows - mi_row < 64 >> 2 {
        (*mi_params).mi_rows - mi_row
    } else {
        64 >> 2
    };
    let maxc: i32 = if (*mi_params).mi_cols - mi_col < 64 >> 2 {
        (*mi_params).mi_cols - mi_col
    } else {
        64 >> 2
    };
    let stride: i32 = (*mi_params).mi_stride;
    let mut mbmi: *mut *mut MB_MODE_INFO = ((*mi_params).mi_grid_base)
        .offset((mi_row * stride) as isize)
        .offset(mi_col as isize);
    let mut r: i32 = 0;
    while r < maxr {
        let mut c: i32 = 0;
        while c < maxc {
            if (**mbmi.offset(c as isize)).skip_txfm == 0 {
                return 0;
            }
            c += 1;
        }
        r += 1;
        mbmi = mbmi.offset(stride as isize);
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn cdef_sb_skip(
    mi_params: *const CommonModeInfoParams,
    fbr: i32,
    fbc: i32,
) -> i32 {
    let mbmi: *const MB_MODE_INFO = *((*mi_params).mi_grid_base)
        .offset((MI_SIZE_64X64 * fbr * (*mi_params).mi_stride + MI_SIZE_64X64 * fbc) as isize);
    if sb_all_skip(mi_params, fbr * MI_SIZE_64X64, fbc * MI_SIZE_64X64) != 0 {
        return 1;
    }
    if fbc & 1 != 0
        && ((*mbmi).bsize as i32 == BLOCK_128X128 as i32
            || (*mbmi).bsize as i32 == BLOCK_128X64 as i32)
        || fbr & 1 != 0
            && ((*mbmi).bsize as i32 == BLOCK_128X128 as i32
                || (*mbmi).bsize as i32 == BLOCK_64X128 as i32)
    {
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn tf_alloc_and_reset_data(
    tf_data: *mut TemporalFilterData,
    num_pels: i32,
    is_high_bitdepth: i32,
) -> bool {
    (*tf_data).tmp_mbmi = aom_calloc(1 as usize, ::core::mem::size_of::<MB_MODE_INFO>() as usize)
        as *mut MB_MODE_INFO;
    (*tf_data).accum = aom_memalign(
        16 as usize,
        (num_pels as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
    ) as *mut u32;
    (*tf_data).count = aom_memalign(
        16 as usize,
        (num_pels as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
    ) as *mut u16;
    if is_high_bitdepth != 0 {
        (*tf_data).pred = (aom_memalign(
            32 as usize,
            ((num_pels * 2) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        ) as usize
            >> 1) as *mut u8;
    } else {
        (*tf_data).pred = aom_memalign(
            32 as usize,
            (num_pels as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
        ) as *mut u8;
    }
    if !(!((*tf_data).tmp_mbmi).is_null()
        && !((*tf_data).accum).is_null()
        && !((*tf_data).count).is_null()
        && !((*tf_data).pred).is_null())
    {
        return 0 != 0;
    }
    memset(
        &raw mut (*tf_data).diff as *mut FRAME_DIFF as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<FRAME_DIFF>() as usize,
    );
    return 1 != 0;
}
#[inline]
unsafe extern "C-unwind" fn tf_setup_macroblockd(
    mbd: *mut MACROBLOCKD,
    tf_data: *mut TemporalFilterData,
    scale: *const scale_factors,
) {
    (*mbd).block_ref_scale_factors[0] = scale;
    (*mbd).block_ref_scale_factors[1] = scale;
    (*mbd).mi = &raw mut (*tf_data).tmp_mbmi;
    (**((*mbd).mi).offset(0)).motion_mode = SIMPLE_TRANSLATION as i32 as MOTION_MODE;
}
#[inline]
unsafe extern "C-unwind" fn tf_dealloc_data(
    tf_data: *mut TemporalFilterData,
    is_high_bitdepth: i32,
) {
    if is_high_bitdepth != 0 {
        (*tf_data).pred = (((*tf_data).pred as usize) << 1) as *mut u16 as *mut u8;
    }
    aom_free((*tf_data).tmp_mbmi as *mut core::ffi::c_void);
    (*tf_data).tmp_mbmi = 0 as *mut MB_MODE_INFO;
    aom_free((*tf_data).accum as *mut core::ffi::c_void);
    (*tf_data).accum = 0 as *mut u32;
    aom_free((*tf_data).count as *mut core::ffi::c_void);
    (*tf_data).count = 0 as *mut u16;
    aom_free((*tf_data).pred as *mut core::ffi::c_void);
    (*tf_data).pred = 0 as *mut u8;
}
#[inline]
unsafe extern "C-unwind" fn tf_save_state(
    mbd: *mut MACROBLOCKD,
    input_mbmi: *mut *mut *mut MB_MODE_INFO,
    input_buffer: *mut *mut u8,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    while i < num_planes {
        let fresh0 = &raw mut *input_buffer.offset(i as isize);
        *fresh0 = (*mbd).plane[i as usize].pre[0].buf;
        i += 1;
    }
    *input_mbmi = (*mbd).mi;
}
#[inline]
unsafe extern "C-unwind" fn tf_restore_state(
    mbd: *mut MACROBLOCKD,
    input_mbmi: *mut *mut MB_MODE_INFO,
    input_buffer: *mut *mut u8,
    num_planes: i32,
) {
    let mut i: i32 = 0;
    while i < num_planes {
        (*mbd).plane[i as usize].pre[0].buf = *input_buffer.offset(i as isize);
        i += 1;
    }
    (*mbd).mi = input_mbmi;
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
unsafe extern "C-unwind" fn tpl_dealloc_temp_buffers(tpl_tmp_buffers: *mut TplBuffers) {
    aom_free((*tpl_tmp_buffers).predictor8 as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).predictor8 = 0 as *mut u8;
    aom_free((*tpl_tmp_buffers).src_diff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).src_diff = 0 as *mut i16;
    aom_free((*tpl_tmp_buffers).coeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).coeff = 0 as *mut tran_low_t;
    aom_free((*tpl_tmp_buffers).qcoeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).qcoeff = 0 as *mut tran_low_t;
    aom_free((*tpl_tmp_buffers).dqcoeff as *mut core::ffi::c_void);
    (*tpl_tmp_buffers).dqcoeff = 0 as *mut tran_low_t;
}
#[inline]
unsafe extern "C-unwind" fn tpl_alloc_temp_buffers(
    tpl_tmp_buffers: *mut TplBuffers,
    tpl_bsize_1d: u8,
) -> bool {
    let tpl_block_pels: i32 = tpl_bsize_1d as i32 * tpl_bsize_1d as i32;
    (*tpl_tmp_buffers).predictor8 = aom_memalign(
        32 as usize,
        ((tpl_block_pels * 2) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    (*tpl_tmp_buffers).src_diff = aom_memalign(
        32 as usize,
        (tpl_block_pels as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
    ) as *mut i16;
    (*tpl_tmp_buffers).coeff = aom_memalign(
        32 as usize,
        (tpl_block_pels as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    ) as *mut tran_low_t;
    (*tpl_tmp_buffers).qcoeff = aom_memalign(
        32 as usize,
        (tpl_block_pels as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    ) as *mut tran_low_t;
    (*tpl_tmp_buffers).dqcoeff = aom_memalign(
        32 as usize,
        (tpl_block_pels as usize).wrapping_mul(::core::mem::size_of::<tran_low_t>() as usize),
    ) as *mut tran_low_t;
    if !(!((*tpl_tmp_buffers).predictor8).is_null()
        && !((*tpl_tmp_buffers).src_diff).is_null()
        && !((*tpl_tmp_buffers).coeff).is_null()
        && !((*tpl_tmp_buffers).qcoeff).is_null()
        && !((*tpl_tmp_buffers).dqcoeff).is_null())
    {
        tpl_dealloc_temp_buffers(tpl_tmp_buffers);
        return 0 != 0;
    }
    return 1 != 0;
}
#[inline]
extern "C-unwind" fn get_num_blocks(frame_length: i32, mb_length: i32) -> i32 {
    return (frame_length + mb_length - 1) / mb_length;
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
unsafe extern "C-unwind" fn av1_need_dv_costs(cpi: *const AV1_COMP) -> bool {
    return ((*cpi).sf.rt_sf.use_nonrd_pick_mode == 0 || (*cpi).sf.rt_sf.rt_use_intrabc != 0)
        && av1_allow_intrabc(&(*cpi).common) != 0
        && is_stat_generation_stage(cpi) == 0;
}
#[inline]
unsafe extern "C-unwind" fn is_loopfilter_used(cm: *const AV1_COMMON) -> i32 {
    return (!(*cm).features.coded_lossless && (*cm).tiles.large_scale == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_cdef_used(cm: *const AV1_COMMON) -> i32 {
    return ((*(*cm).seq_params).enable_cdef as i32 != 0
        && !(*cm).features.coded_lossless
        && (*cm).tiles.large_scale == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn is_restoration_used(cm: *const AV1_COMMON) -> i32 {
    return ((*(*cm).seq_params).enable_restoration as i32 != 0
        && !(*cm).features.all_lossless
        && (*cm).tiles.large_scale == 0) as i32;
}
#[inline]
unsafe extern "C-unwind" fn derive_skip_apply_postproc_filters(
    cpi: *const AV1_COMP,
    use_loopfilter: i32,
    use_cdef: i32,
    use_superres: i32,
    use_restoration: i32,
) -> u32 {
    if (*(*cpi).ppi).rtc_ref.non_reference_frame != 0 {
        return (SKIP_APPLY_LOOPFILTER as i32 | SKIP_APPLY_CDEF as i32) as u32;
    }
    if !(*cpi).oxcf.algo_cfg.skip_postproc_filtering || (*(*cpi).ppi).b_calculate_psnr != 0 {
        return 0 as u32;
    }
    if cfg!(debug_assertions) as i32 != 0 && !((*cpi).oxcf.mode as i32 == ALLINTRA as i32) {
        crate::platform::ferrisma_assert_fail(
            b"cpi->oxcf.mode == ALLINTRA\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder.h\0" as *const u8 as *const core::ffi::c_char,
            4490 as u32,
            (::core::mem::transmute::<[u8; 35], [core::ffi::c_char; 35]>(
                *b"derive_skip_apply_postproc_filters\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if use_restoration != 0 {
        return SKIP_APPLY_RESTORATION as i32 as u32;
    }
    if use_superres != 0 {
        return SKIP_APPLY_SUPERRES as i32 as u32;
    }
    if use_cdef != 0 {
        return (if (*cpi).sf.lpf_sf.cdef_pick_method as u32 == CDEF_PICK_FROM_Q as i32 as u32
            && use_loopfilter != 0
        {
            SKIP_APPLY_LOOPFILTER as i32 | SKIP_APPLY_CDEF as i32
        } else {
            SKIP_APPLY_CDEF as i32
        }) as u32;
    }
    if use_loopfilter != 0 {
        return SKIP_APPLY_LOOPFILTER as i32 as u32;
    }
    return 0 as u32;
}
#[inline]
unsafe extern "C-unwind" fn set_postproc_filter_default_params(cm: *mut AV1_COMMON) {
    let lf: *mut loopfilter = &raw mut (*cm).lf;
    let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    let rst_info: *mut RestorationInfo = ((*cm).rst_info).as_mut_ptr();
    (*lf).filter_level[0] = 0;
    (*lf).filter_level[1] = 0;
    (*lf).backup_filter_level[0] = 0;
    (*lf).backup_filter_level[1] = 0;
    (*cdef_info).cdef_bits = 0;
    (*cdef_info).cdef_strengths[0] = 0;
    (*cdef_info).nb_cdef_strengths = 1;
    (*cdef_info).cdef_uv_strengths[0] = 0;
    (*rst_info.offset(0)).frame_restoration_type = RESTORE_NONE;
    (*rst_info.offset(1)).frame_restoration_type = RESTORE_NONE;
    (*rst_info.offset(2)).frame_restoration_type = RESTORE_NONE;
}
#[inline]
unsafe extern "C-unwind" fn is_inter_tx_size_search_level_one(
    tx_sf: *const TX_SPEED_FEATURES,
) -> i32 {
    return ((*tx_sf).inter_tx_size_search_init_depth_rect >= 1
        && (*tx_sf).inter_tx_size_search_init_depth_sqr >= 1) as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_lpf_opt_level(sf: *const SPEED_FEATURES) -> i32 {
    let mut lpf_opt_level: i32 = 0;
    if is_inter_tx_size_search_level_one(&(*sf).tx_sf) != 0 {
        lpf_opt_level = if (*sf).lpf_sf.lpf_pick as i32 == LPF_PICK_FROM_Q as i32 {
            2
        } else {
            1
        };
    }
    return lpf_opt_level;
}
static winner_mode_count_allowed: [i32; 3] = [1, 2, 3];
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
unsafe extern "C-unwind" fn gm_alloc_data(cpi: *mut AV1_COMP, gm_data: *mut GlobalMotionData) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let gm_info: *mut GlobalMotionInfo = &raw mut (*cpi).gm_info;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/global_motion_facade.h\0" as *const u8
                as *const core::ffi::c_char,
            28 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"gm_alloc_data\0"))
                .as_ptr(),
        );
    } else {
    };
    (*gm_data).segment_map = aom_malloc(
        (::core::mem::size_of::<u8>() as usize)
            .wrapping_mul((*gm_info).segment_map_w as usize)
            .wrapping_mul((*gm_info).segment_map_h as usize),
    ) as *mut u8;
    if ((*gm_data).segment_map).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate gm_data->segment_map at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/global_motion_facade.h\0" as *const u8
                    as *const core::ffi::c_char,
                28,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate gm_data->segment_map\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    memset(
        ((*gm_data).motion_models).as_mut_ptr() as *mut core::ffi::c_void,
        0,
        (1 as usize).wrapping_mul(::core::mem::size_of::<MotionModel>() as usize),
    );
    let mut m: i32 = 0;
    while m < RANSAC_NUM_MOTIONS {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/global_motion_facade.h\0" as *const u8
                    as *const core::ffi::c_char,
                34 as u32,
                (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"gm_alloc_data\0"))
                    .as_ptr(),
            );
        } else {
        };
        (*gm_data).motion_models[m as usize].inliers = aom_malloc(
            (::core::mem::size_of::<i32>() as usize)
                .wrapping_mul(2 as usize)
                .wrapping_mul(4096 as usize),
        ) as *mut i32;
        if ((*gm_data).motion_models[m as usize].inliers).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate gm_data->motion_models[m].inliers at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/global_motion_facade.h\0" as *const u8
                        as *const core::ffi::c_char,
                    34,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate gm_data->motion_models[m].inliers\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        m += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn gm_dealloc_data(gm_data: *mut GlobalMotionData) {
    aom_free((*gm_data).segment_map as *mut core::ffi::c_void);
    (*gm_data).segment_map = 0 as *mut u8;
    let mut m: i32 = 0;
    while m < RANSAC_NUM_MOTIONS {
        aom_free((*gm_data).motion_models[m as usize].inliers as *mut core::ffi::c_void);
        (*gm_data).motion_models[m as usize].inliers = 0 as *mut i32;
        m += 1;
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
unsafe extern "C-unwind" fn alloc_obmc_buffers(
    obmc_buffer: *mut OBMCBuffer,
    error: *mut aom_internal_error_info,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            138 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).wsrc = aom_memalign(
        16 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    ) as *mut i32;
    if ((*obmc_buffer).wsrc).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->wsrc at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                138,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->wsrc\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            141 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).mask = aom_memalign(
        16 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
    ) as *mut i32;
    if ((*obmc_buffer).mask).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->mask at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                141,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->mask\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            145 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).above_pred = aom_memalign(
        16 as usize,
        ((3 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*obmc_buffer).above_pred).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->above_pred at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                145,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->above_pred\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            149 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"alloc_obmc_buffers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*obmc_buffer).left_pred = aom_memalign(
        16 as usize,
        ((3 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*obmc_buffer).left_pred).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->left_pred at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                149,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate obmc_buffer->left_pred\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn alloc_compound_type_rd_buffers(
    error: *mut aom_internal_error_info,
    bufs: *mut CompoundTypeRdBuffers,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            168 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).pred0 = aom_memalign(
        16 as usize,
        ((2 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*bufs).pred0).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred0 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                168,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred0\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            171 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).pred1 = aom_memalign(
        16 as usize,
        ((2 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*bufs).pred1).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred1 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                171,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->pred1\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            174 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).residual1 = aom_memalign(
        32 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
    ) as *mut i16;
    if ((*bufs).residual1).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->residual1 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                174,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->residual1\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            177 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).diff10 = aom_memalign(
        32 as usize,
        (((1 << 7) * (1 << 7)) as usize).wrapping_mul(::core::mem::size_of::<i16>() as usize),
    ) as *mut i16;
    if ((*bufs).diff10).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->diff10 at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                177,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->diff10\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8 as *const core::ffi::c_char,
            180 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"alloc_compound_type_rd_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*bufs).tmp_best_mask_buf = aom_malloc(
        ((2 * ((1 << 7) * (1 << 7))) as usize).wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*bufs).tmp_best_mask_buf).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->tmp_best_mask_buf at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/encoder_alloc.h\0" as *const u8
                    as *const core::ffi::c_char,
                180,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate bufs->tmp_best_mask_buf\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn accumulate_rd_opt(td: *mut ThreadData, td_t: *mut ThreadData) {
    (*td).rd_counts.compound_ref_used_flag |= (*td_t).rd_counts.compound_ref_used_flag;
    (*td).rd_counts.skip_mode_used_flag |= (*td_t).rd_counts.skip_mode_used_flag;
    let mut i: i32 = 0;
    while i < TX_SIZES_ALL as i32 {
        let mut j: i32 = 0;
        while j < TX_TYPES as i32 {
            (*td).rd_counts.tx_type_used[i as usize][j as usize] +=
                (*td_t).rd_counts.tx_type_used[i as usize][j as usize];
            j += 1;
        }
        i += 1;
    }
    let mut i_0: i32 = 0;
    while i_0 < BLOCK_SIZES_ALL as i32 {
        let mut j_0: i32 = 0;
        while j_0 < 2 {
            (*td).rd_counts.obmc_used[i_0 as usize][j_0 as usize] +=
                (*td_t).rd_counts.obmc_used[i_0 as usize][j_0 as usize];
            j_0 += 1;
        }
        i_0 += 1;
    }
    let mut i_1: i32 = 0;
    while i_1 < 2 {
        (*td).rd_counts.warped_used[i_1 as usize] += (*td_t).rd_counts.warped_used[i_1 as usize];
        i_1 += 1;
    }
    (*td).rd_counts.seg_tmp_pred_cost[0] =
        ((*td).rd_counts.seg_tmp_pred_cost[0]).wrapping_add((*td_t).rd_counts.seg_tmp_pred_cost[0]);
    (*td).rd_counts.seg_tmp_pred_cost[1] =
        ((*td).rd_counts.seg_tmp_pred_cost[1]).wrapping_add((*td_t).rd_counts.seg_tmp_pred_cost[1]);
    (*td).rd_counts.newmv_or_intra_blocks += (*td_t).rd_counts.newmv_or_intra_blocks;
}
#[inline]
unsafe extern "C-unwind" fn update_delta_lf_for_row_mt(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let xd: *mut MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let mib_size: i32 = (*(*cm).seq_params).mib_size;
    let frame_lf_count: i32 = if av1_num_planes(cm) > 1 {
        FRAME_LF_COUNT
    } else {
        FRAME_LF_COUNT - 2
    };
    let mut row: i32 = 0;
    while row < (*cm).tiles.rows {
        let mut col: i32 = 0;
        while col < (*cm).tiles.cols {
            let tile_data: *mut TileDataEnc = &raw mut *((*cpi).tile_data)
                .offset((row * (*cm).tiles.cols + col) as isize)
                as *mut TileDataEnc;
            let tile_info: *const TileInfo = &raw mut (*tile_data).tile_info;
            let mut mi_row: i32 = (*tile_info).mi_row_start;
            while mi_row < (*tile_info).mi_row_end {
                if mi_row == (*tile_info).mi_row_start {
                    av1_reset_loop_filter_delta(xd, av1_num_planes(cm));
                }
                let mut mi_col: i32 = (*tile_info).mi_col_start;
                while mi_col < (*tile_info).mi_col_end {
                    let idx_str: i32 = (*cm).mi_params.mi_stride * mi_row + mi_col;
                    let mi: *mut *mut MB_MODE_INFO =
                        ((*cm).mi_params.mi_grid_base).offset(idx_str as isize);
                    let mbmi: *mut MB_MODE_INFO = *mi.offset(0);
                    if (*mbmi).skip_txfm as i32 == 1
                        && (*mbmi).bsize as i32 == (*(*cm).seq_params).sb_size as i32
                    {
                        let mut lf_id: i32 = 0;
                        while lf_id < frame_lf_count {
                            (*mbmi).delta_lf[lf_id as usize] = (*xd).delta_lf[lf_id as usize];
                            lf_id += 1;
                        }
                        (*mbmi).delta_lf_from_base = (*xd).delta_lf_from_base;
                    } else if (*cm).delta_q_info.delta_lf_multi != 0 {
                        let mut lf_id_0: i32 = 0;
                        while lf_id_0 < frame_lf_count {
                            (*xd).delta_lf[lf_id_0 as usize] = (*mbmi).delta_lf[lf_id_0 as usize];
                            lf_id_0 += 1;
                        }
                    } else {
                        (*xd).delta_lf_from_base = (*mbmi).delta_lf_from_base;
                    }
                    mi_col += mib_size;
                }
                mi_row += mib_size;
            }
            col += 1;
        }
        row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_row_mt_sync_read_dummy"
)]
pub extern "C-unwind" fn av1_row_mt_sync_read_dummy(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    r: i32,
    c: i32,
) {
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_row_mt_sync_write_dummy"
)]
pub extern "C-unwind" fn av1_row_mt_sync_write_dummy(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    r: i32,
    c: i32,
    cols: i32,
) {
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_row_mt_sync_read")]
pub unsafe extern "C-unwind" fn av1_row_mt_sync_read(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    r: i32,
    c: i32,
) {
    let nsync: i32 = (*row_mt_sync).sync_range;
    if r != 0 {
        let mutex: *mut pthread_mutex_t =
            &raw mut *((*row_mt_sync).mutex_).offset((r - 1) as isize) as *mut pthread_mutex_t;
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(mutex));
        while c > *((*row_mt_sync).num_finished_cols).offset((r - 1) as isize)
            - nsync
            - (*row_mt_sync).intrabc_extra_top_right_sb_delay
        {
            crate::platform::sync_op(crate::platform::SyncOp::CondWait(
                &raw mut *((*row_mt_sync).cond_).offset((r - 1) as isize),
                mutex,
            ));
        }
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(mutex));
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_row_mt_sync_write")]
pub unsafe extern "C-unwind" fn av1_row_mt_sync_write(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    r: i32,
    c: i32,
    cols: i32,
) {
    let nsync: i32 = (*row_mt_sync).sync_range;
    let mut cur: i32 = 0;
    let mut sig: i32 = 1;
    if c < cols - 1 {
        cur = c;
        if c % nsync != 0 {
            sig = 0;
        }
    } else {
        cur = cols + nsync + (*row_mt_sync).intrabc_extra_top_right_sb_delay;
    }
    if sig != 0 {
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
            &raw mut *((*row_mt_sync).mutex_).offset(r as isize),
        ));
        *((*row_mt_sync).num_finished_cols).offset(r as isize) =
            if *((*row_mt_sync).num_finished_cols).offset(r as isize) > cur {
                *((*row_mt_sync).num_finished_cols).offset(r as isize)
            } else {
                cur
            };
        crate::platform::sync_op(crate::platform::SyncOp::CondSignal(
            &raw mut *((*row_mt_sync).cond_).offset(r as isize),
        ));
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
            &raw mut *((*row_mt_sync).mutex_).offset(r as isize),
        ));
    }
}
unsafe extern "C-unwind" fn row_mt_sync_mem_alloc(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    cm: *mut AV1_COMMON,
    rows: i32,
) {
    let mut i: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            184 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"row_mt_sync_mem_alloc\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*row_mt_sync).mutex_ = aom_malloc(
        (::core::mem::size_of::<pthread_mutex_t>() as usize).wrapping_mul(rows as usize),
    ) as *mut pthread_mutex_t;
    if ((*row_mt_sync).mutex_).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate row_mt_sync->mutex_ at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                184,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate row_mt_sync->mutex_\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    if !((*row_mt_sync).mutex_).is_null() {
        i = 0;
        while i < rows {
            crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                &raw mut *((*row_mt_sync).mutex_).offset(i as isize),
                0 as *const pthread_mutexattr_t,
            ));
            i += 1;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            192 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"row_mt_sync_mem_alloc\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*row_mt_sync).cond_ =
        aom_malloc((::core::mem::size_of::<pthread_cond_t>() as usize).wrapping_mul(rows as usize))
            as *mut pthread_cond_t;
    if ((*row_mt_sync).cond_).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate row_mt_sync->cond_ at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                192,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate row_mt_sync->cond_\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if !((*row_mt_sync).cond_).is_null() {
        i = 0;
        while i < rows {
            crate::platform::sync_op(crate::platform::SyncOp::CondInit(
                &raw mut *((*row_mt_sync).cond_).offset(i as isize),
                0 as *const pthread_condattr_t,
            ));
            i += 1;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            201 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"row_mt_sync_mem_alloc\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*row_mt_sync).num_finished_cols =
        aom_malloc((::core::mem::size_of::<i32>() as usize).wrapping_mul(rows as usize))
            as *mut i32;
    if ((*row_mt_sync).num_finished_cols).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate row_mt_sync->num_finished_cols at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                201,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate row_mt_sync->num_finished_cols\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    (*row_mt_sync).rows = rows;
    (*row_mt_sync).sync_range = 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_row_mt_sync_mem_dealloc"
)]
pub unsafe extern "C-unwind" fn av1_row_mt_sync_mem_dealloc(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
) {
    if !row_mt_sync.is_null() {
        let mut i: i32 = 0;
        if !((*row_mt_sync).mutex_).is_null() {
            i = 0;
            while i < (*row_mt_sync).rows {
                crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                    &raw mut *((*row_mt_sync).mutex_).offset(i as isize),
                ));
                i += 1;
            }
            aom_free((*row_mt_sync).mutex_ as *mut core::ffi::c_void);
        }
        if !((*row_mt_sync).cond_).is_null() {
            i = 0;
            while i < (*row_mt_sync).rows {
                crate::platform::sync_op(crate::platform::SyncOp::CondDestroy(
                    &raw mut *((*row_mt_sync).cond_).offset(i as isize),
                ));
                i += 1;
            }
            aom_free((*row_mt_sync).cond_ as *mut core::ffi::c_void);
        }
        aom_free((*row_mt_sync).num_finished_cols as *mut core::ffi::c_void);
        memset(
            row_mt_sync as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<AV1EncRowMultiThreadSync>() as usize,
        );
    }
}
#[inline]
unsafe extern "C-unwind" fn get_sb_rows_in_frame(cm: *mut AV1_COMMON) -> i32 {
    return (*cm).mi_params.mi_rows + (1 << (*(*cm).seq_params).mib_size_log2) - 1
        >> (*(*cm).seq_params).mib_size_log2;
}
unsafe extern "C-unwind" fn row_mt_mem_alloc(
    cpi: *mut AV1_COMP,
    max_rows: i32,
    max_cols: i32,
    alloc_row_ctx: i32,
) {
    let cm: *mut AV1Common = &raw mut (*cpi).common;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*cpi).mt_info.enc_row_mt;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let mut tile_col: i32 = 0;
    let mut tile_row: i32 = 0;
    av1_row_mt_mem_dealloc(cpi);
    if cfg!(debug_assertions) as i32 != 0 && !((*cpi).allocated_tiles == tile_cols * tile_rows) {
        crate::platform::ferrisma_assert_fail(
            b"cpi->allocated_tiles == tile_cols * tile_rows\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            252 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"row_mt_mem_alloc\0"))
                .as_ptr(),
        );
    } else {
    };
    tile_row = 0;
    while tile_row < tile_rows {
        tile_col = 0;
        while tile_col < tile_cols {
            let tile_index: i32 = tile_row * tile_cols + tile_col;
            let this_tile: *mut TileDataEnc =
                &raw mut *((*cpi).tile_data).offset(tile_index as isize) as *mut TileDataEnc;
            row_mt_sync_mem_alloc(
                &raw mut (*this_tile).row_mt_sync,
                cm as *mut AV1_COMMON,
                max_rows,
            );
            if alloc_row_ctx != 0 {
                if cfg!(debug_assertions) as i32 != 0 && !(max_cols > 0) {
                    crate::platform::ferrisma_assert_fail(
                        b"max_cols > 0\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                            as *const core::ffi::c_char,
                        261 as u32,
                        (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                            *b"row_mt_mem_alloc\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let num_row_ctx: i32 = if 1 > max_cols - 1 { 1 } else { max_cols - 1 };
                if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                            as *const core::ffi::c_char,
                        265 as u32,
                        (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                            *b"row_mt_mem_alloc\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*this_tile).row_ctx = aom_memalign(
                    16 as usize,
                    (num_row_ctx as usize)
                        .wrapping_mul(::core::mem::size_of::<FRAME_CONTEXT>() as usize),
                ) as *mut FRAME_CONTEXT;
                if ((*this_tile).row_ctx).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate this_tile->row_ctx at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            265,
                        );
                    } else {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate this_tile->row_ctx\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
            }
            tile_col += 1;
        }
        tile_row += 1;
    }
    (*enc_row_mt).allocated_tile_cols = tile_cols;
    (*enc_row_mt).allocated_tile_rows = tile_rows;
    let sb_rows: i32 = get_sb_rows_in_frame(cm as *mut AV1_COMMON) as i32;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            274 as u32,
            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(*b"row_mt_mem_alloc\0"))
                .as_ptr(),
        );
    } else {
    };
    (*enc_row_mt).num_tile_cols_done =
        aom_malloc((::core::mem::size_of::<i32>() as usize).wrapping_mul(sb_rows as usize))
            as *mut i32;
    if ((*enc_row_mt).num_tile_cols_done).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate enc_row_mt->num_tile_cols_done at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                274,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate enc_row_mt->num_tile_cols_done\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    (*enc_row_mt).allocated_rows = max_rows;
    (*enc_row_mt).allocated_cols = max_cols - 1;
    (*enc_row_mt).allocated_sb_rows = sb_rows;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_row_mt_mem_dealloc"
)]
pub unsafe extern "C-unwind" fn av1_row_mt_mem_dealloc(cpi: *mut AV1_COMP) {
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*cpi).mt_info.enc_row_mt;
    let tile_cols: i32 = (*enc_row_mt).allocated_tile_cols;
    let tile_rows: i32 = (*enc_row_mt).allocated_tile_rows;
    let mut tile_col: i32 = 0;
    let mut tile_row: i32 = 0;
    tile_row = 0;
    while tile_row < tile_rows {
        tile_col = 0;
        while tile_col < tile_cols {
            let tile_index: i32 = tile_row * tile_cols + tile_col;
            let this_tile: *mut TileDataEnc =
                &raw mut *((*cpi).tile_data).offset(tile_index as isize) as *mut TileDataEnc;
            av1_row_mt_sync_mem_dealloc(&raw mut (*this_tile).row_mt_sync);
            if (*cpi).oxcf.algo_cfg.cdf_update_mode != 0 {
                aom_free((*this_tile).row_ctx as *mut core::ffi::c_void);
                (*this_tile).row_ctx = 0 as *mut FRAME_CONTEXT;
            }
            tile_col += 1;
        }
        tile_row += 1;
    }
    (*enc_row_mt).allocated_tile_cols = 0;
    (*enc_row_mt).allocated_tile_rows = 0;
    aom_free((*enc_row_mt).num_tile_cols_done as *mut core::ffi::c_void);
    (*enc_row_mt).num_tile_cols_done = 0 as *mut i32;
    (*enc_row_mt).allocated_rows = 0;
    (*enc_row_mt).allocated_cols = 0;
    (*enc_row_mt).allocated_sb_rows = 0;
}
#[inline]
unsafe extern "C-unwind" fn assign_tile_to_thread(
    thread_id_to_tile_id: *mut i32,
    num_tiles: i32,
    num_workers: i32,
) {
    let mut tile_id: i32 = 0;
    let mut i: i32 = 0;
    i = 0;
    while i < num_workers {
        let fresh3 = tile_id;
        tile_id = tile_id + 1;
        *thread_id_to_tile_id.offset(i as isize) = fresh3;
        if tile_id == num_tiles {
            tile_id = 0;
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn get_next_job(
    tile_data: *mut TileDataEnc,
    current_mi_row: *mut i32,
    mib_size: i32,
) -> i32 {
    let row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*tile_data).row_mt_sync;
    let mi_row_end: i32 = (*tile_data).tile_info.mi_row_end;
    if (*row_mt_sync).next_mi_row < mi_row_end {
        *current_mi_row = (*row_mt_sync).next_mi_row;
        (*row_mt_sync).num_threads_working += 1;
        (*row_mt_sync).next_mi_row += mib_size;
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn switch_tile_and_get_next_job(
    cm: *mut AV1_COMMON,
    tile_data: *mut TileDataEnc,
    cur_tile_id: *mut i32,
    current_mi_row: *mut i32,
    end_of_frame: *mut i32,
    is_firstpass: i32,
    fp_block_size: BLOCK_SIZE,
) {
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let mut tile_id: i32 = -1;
    let mut max_mis_to_encode: i32 = 0;
    let mut min_num_threads_working: i32 = i32::MAX;
    let mut tile_row: i32 = 0;
    while tile_row < tile_rows {
        let mut tile_col: i32 = 0;
        while tile_col < tile_cols {
            let tile_index: i32 = tile_row * tile_cols + tile_col;
            let this_tile: *mut TileDataEnc =
                &raw mut *tile_data.offset(tile_index as isize) as *mut TileDataEnc;
            let row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*this_tile).row_mt_sync;
            let num_b_rows_in_tile: i32 = if is_firstpass != 0 {
                av1_get_unit_rows_in_tile(&raw mut (*this_tile).tile_info, fp_block_size)
            } else {
                av1_get_sb_rows_in_tile(cm, &raw mut (*this_tile).tile_info)
            };
            let num_b_cols_in_tile: i32 = if is_firstpass != 0 {
                av1_get_unit_cols_in_tile(&raw mut (*this_tile).tile_info, fp_block_size)
            } else {
                av1_get_sb_cols_in_tile(cm, &raw mut (*this_tile).tile_info)
            };
            let theoretical_limit_on_threads: i32 =
                if (num_b_cols_in_tile + 1 >> 1) < num_b_rows_in_tile {
                    num_b_cols_in_tile + 1 >> 1
                } else {
                    num_b_rows_in_tile
                };
            let num_threads_working: i32 = (*row_mt_sync).num_threads_working;
            if num_threads_working < theoretical_limit_on_threads {
                let num_mis_to_encode: i32 =
                    (*this_tile).tile_info.mi_row_end - (*row_mt_sync).next_mi_row;
                if num_mis_to_encode > 0 {
                    if num_threads_working < min_num_threads_working {
                        min_num_threads_working = num_threads_working;
                        max_mis_to_encode = 0;
                    }
                    if num_threads_working == min_num_threads_working
                        && num_mis_to_encode > max_mis_to_encode
                    {
                        tile_id = tile_index;
                        max_mis_to_encode = num_mis_to_encode;
                    }
                }
            }
            tile_col += 1;
        }
        tile_row += 1;
    }
    if tile_id == -1 {
        *end_of_frame = 1;
    } else {
        *cur_tile_id = tile_id;
        let unit_height: i32 = mi_size_high[fp_block_size as usize] as i32;
        get_next_job(
            &raw mut *tile_data.offset(tile_id as isize),
            current_mi_row,
            if is_firstpass != 0 {
                unit_height
            } else {
                (*(*cm).seq_params).mib_size
            },
        );
    };
}
unsafe extern "C-unwind" fn set_firstpass_encode_done(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*cpi).mt_info.enc_row_mt;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let fp_block_size: BLOCK_SIZE = (*cpi).fp_block_size;
    let unit_height: i32 = mi_size_high[fp_block_size as usize] as i32;
    let mut tile_row: i32 = 0;
    while tile_row < tile_rows {
        let mut tile_col: i32 = 0;
        while tile_col < tile_cols {
            let tile_data: *mut TileDataEnc = &raw mut *((*cpi).tile_data)
                .offset((tile_row * tile_cols + tile_col) as isize)
                as *mut TileDataEnc;
            let tile: *mut TileInfo = &raw mut (*tile_data).tile_info;
            let row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*tile_data).row_mt_sync;
            let unit_cols_in_tile: i32 = av1_get_unit_cols_in_tile(tile, fp_block_size) as i32;
            let mut mi_row: i32 = (*tile).mi_row_start;
            let mut unit_row_in_tile: i32 = 0;
            while mi_row < (*tile).mi_row_end {
                ((*enc_row_mt).sync_write_ptr).expect("non-null function pointer")(
                    row_mt_sync,
                    unit_row_in_tile,
                    unit_cols_in_tile - 1,
                    unit_cols_in_tile,
                );
                mi_row += unit_height;
                unit_row_in_tile += 1;
            }
            tile_col += 1;
        }
        tile_row += 1;
    }
}
unsafe extern "C-unwind" fn fp_enc_row_mt_worker_hook(
    arg1: *mut core::ffi::c_void,
    unused: *mut core::ffi::c_void,
) -> i32 {
    let thread_data: *mut EncWorkerData = arg1 as *mut EncWorkerData;
    let cpi: *mut AV1_COMP = (*thread_data).cpi as *mut AV1_COMP;
    let thread_id: i32 = (*thread_data).thread_id;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*cpi).mt_info.enc_row_mt;
    let enc_row_mt_mutex_: *mut pthread_mutex_t = (*enc_row_mt).mutex_;
    let error_info: *mut aom_internal_error_info = &raw mut (*thread_data).error_info;
    let xd: *mut MACROBLOCKD = &raw mut (*(*thread_data).td).mb.e_mbd;
    (*xd).error_info = error_info;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
            let mut cur_tile_id: i32 = (*enc_row_mt).thread_id_to_tile_id[thread_id as usize];
            if cfg!(debug_assertions) as i32 != 0 && !(cur_tile_id != -1) {
                crate::platform::ferrisma_assert_fail(
                    b"cur_tile_id != -1\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    471 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"fp_enc_row_mt_worker_hook\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let fp_block_size: BLOCK_SIZE = (*cpi).fp_block_size;
            let unit_height: i32 = mi_size_high[fp_block_size as usize] as i32;
            let mut end_of_frame: i32 = 0;
            loop {
                let mut current_mi_row: i32 = -1;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(enc_row_mt_mutex_));
                let firstpass_mt_exit: bool = (*enc_row_mt).firstpass_mt_exit;
                if !firstpass_mt_exit
                    && get_next_job(
                        &raw mut *((*cpi).tile_data).offset(cur_tile_id as isize),
                        &raw mut current_mi_row,
                        unit_height,
                    ) == 0
                {
                    switch_tile_and_get_next_job(
                        cm,
                        (*cpi).tile_data,
                        &raw mut cur_tile_id,
                        &raw mut current_mi_row,
                        &raw mut end_of_frame,
                        1,
                        fp_block_size,
                    );
                }
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(enc_row_mt_mutex_));
                if firstpass_mt_exit as i32 != 0 || end_of_frame != 0 {
                    break;
                }
                let this_tile: *mut TileDataEnc =
                    &raw mut *((*cpi).tile_data).offset(cur_tile_id as isize) as *mut TileDataEnc;
                let row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*this_tile).row_mt_sync;
                let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
                if cfg!(debug_assertions) as i32 != 0
                    && !(current_mi_row != -1 && current_mi_row < (*this_tile).tile_info.mi_row_end)
                {
                    crate::platform::ferrisma_assert_fail(
                b"current_mi_row != -1 && current_mi_row < this_tile->tile_info.mi_row_end\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                    as *const core::ffi::c_char,
                502 as u32,
                (::core::mem::transmute::<
                    [u8; 26],
                    [core::ffi::c_char; 26],
                >(*b"fp_enc_row_mt_worker_hook\0"))
                    .as_ptr(),
            );
                } else {
                };
                let unit_height_log2: i32 = mi_size_high_log2[fp_block_size as usize] as i32;
                av1_first_pass_row(
                    cpi as *mut AV1_COMP,
                    td as *mut ThreadData,
                    this_tile as *mut TileDataEnc,
                    current_mi_row >> unit_height_log2,
                    fp_block_size,
                );
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(enc_row_mt_mutex_));
                (*row_mt_sync).num_threads_working -= 1;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(enc_row_mt_mutex_));
            }
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(enc_row_mt_mutex_));
                (*enc_row_mt).firstpass_mt_exit = 1 != 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(enc_row_mt_mutex_));
                set_firstpass_encode_done(cpi);
                return 0;
            }
        }
    }
}
unsafe extern "C-unwind" fn launch_loop_filter_rows(
    cm: *mut AV1_COMMON,
    thread_data: *mut EncWorkerData,
    enc_row_mt: *mut AV1EncRowMultiThreadInfo,
    mib_size_log2: i32,
) {
    let lf_sync: *mut AV1LfSync = (*thread_data).lf_sync;
    let sb_rows: i32 = get_sb_rows_in_frame(cm) as i32;
    let mut cur_job_info: *mut AV1LfMTInfo = 0 as *mut AV1LfMTInfo;
    let mut row_mt_exit: bool = 0 != 0;
    let enc_row_mt_mutex_: *mut pthread_mutex_t = (*enc_row_mt).mutex_;
    loop {
        cur_job_info = get_lf_job_info(lf_sync);
        if cur_job_info.is_null() {
            break;
        }
        let lf_data: *mut LFWorkerData = (*thread_data).lf_data;
        let lpf_opt_level: i32 = (*cur_job_info).lpf_opt_level;
        let cur_sb_row: i32 = (*cur_job_info).mi_row >> mib_size_log2;
        let next_sb_row: i32 = if (sb_rows - 1) < cur_sb_row + 1 {
            sb_rows - 1
        } else {
            cur_sb_row + 1
        };
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(enc_row_mt_mutex_));
        while !(*enc_row_mt).row_mt_exit
            && (*((*enc_row_mt).num_tile_cols_done).offset(cur_sb_row as isize) < (*cm).tiles.cols
                || *((*enc_row_mt).num_tile_cols_done).offset(next_sb_row as isize)
                    < (*cm).tiles.cols)
        {
            crate::platform::sync_op(crate::platform::SyncOp::CondWait(
                (*enc_row_mt).cond_,
                enc_row_mt_mutex_,
            ));
        }
        row_mt_exit = (*enc_row_mt).row_mt_exit;
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(enc_row_mt_mutex_));
        if row_mt_exit {
            return;
        }
        av1_thread_loop_filter_rows(
            (*lf_data).frame_buffer,
            (*lf_data).cm as *mut AV1_COMMON,
            ((*lf_data).planes).as_mut_ptr(),
            (*lf_data).xd,
            (*cur_job_info).mi_row,
            (*cur_job_info).plane,
            (*cur_job_info).dir,
            lpf_opt_level,
            lf_sync,
            &raw mut (*thread_data).error_info,
            ((*lf_data).params_buf).as_mut_ptr(),
            ((*lf_data).tx_buf).as_mut_ptr(),
            mib_size_log2,
        );
    }
}
unsafe extern "C-unwind" fn set_encoding_done(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*cpi).mt_info.enc_row_mt;
    let mib_size: i32 = (*(*cm).seq_params).mib_size;
    let mut tile_row: i32 = 0;
    while tile_row < tile_rows {
        let mut tile_col: i32 = 0;
        while tile_col < tile_cols {
            let this_tile: *mut TileDataEnc = &raw mut *((*cpi).tile_data)
                .offset((tile_row * tile_cols + tile_col) as isize)
                as *mut TileDataEnc;
            let tile_info: *const TileInfo = &raw mut (*this_tile).tile_info;
            let row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*this_tile).row_mt_sync;
            let sb_cols_in_tile: i32 = av1_get_sb_cols_in_tile(cm, tile_info) as i32;
            let mut mi_row: i32 = (*tile_info).mi_row_start;
            let mut sb_row_in_tile: i32 = 0;
            while mi_row < (*tile_info).mi_row_end {
                ((*enc_row_mt).sync_write_ptr).expect("non-null function pointer")(
                    row_mt_sync,
                    sb_row_in_tile,
                    sb_cols_in_tile - 1,
                    sb_cols_in_tile,
                );
                mi_row += mib_size;
                sb_row_in_tile += 1;
            }
            tile_col += 1;
        }
        tile_row += 1;
    }
}
unsafe extern "C-unwind" fn lpf_mt_with_enc_enabled(
    pipeline_lpf_mt_with_enc: i32,
    filter_level: *const i32,
) -> bool {
    return pipeline_lpf_mt_with_enc != 0
        && (*filter_level.offset(0) != 0 || *filter_level.offset(1) != 0);
}
unsafe extern "C-unwind" fn enc_row_mt_worker_hook(
    arg1: *mut core::ffi::c_void,
    unused: *mut core::ffi::c_void,
) -> i32 {
    let thread_data: *mut EncWorkerData = arg1 as *mut EncWorkerData;
    let cpi: *mut AV1_COMP = (*thread_data).cpi as *mut AV1_COMP;
    let thread_id: i32 = (*thread_data).thread_id;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*cpi).mt_info.enc_row_mt;
    let enc_row_mt_mutex_: *mut pthread_mutex_t = (*enc_row_mt).mutex_;
    let error_info: *mut aom_internal_error_info = &raw mut (*thread_data).error_info;
    let lf_sync: *mut AV1LfSync = (*thread_data).lf_sync;
    let xd: *mut MACROBLOCKD = &raw mut (*(*thread_data).td).mb.e_mbd;
    (*xd).error_info = error_info;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let do_pipelined_lpf_mt_with_enc: bool = lpf_mt_with_enc_enabled(
        (*cpi).mt_info.pipeline_lpf_mt_with_enc,
        ((*cm).lf.filter_level).as_mut_ptr() as *const i32,
    ) as bool;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            let mib_size_log2: i32 = (*(*cm).seq_params).mib_size_log2;
            let mut cur_tile_id: i32 = (*enc_row_mt).thread_id_to_tile_id[thread_id as usize];
            if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0 {
                (*(*thread_data).td).pc_root = av1_alloc_pc_tree_node((*(*cm).seq_params).sb_size);
                if ((*(*thread_data).td).pc_root).is_null() {
                    aom_internal_error(
                        (*xd).error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
            } else {
                (*(*thread_data).td).pc_root = 0 as *mut PC_TREE;
            }
            if cfg!(debug_assertions) as i32 != 0 && !(cur_tile_id != -1) {
                crate::platform::ferrisma_assert_fail(
                    b"cur_tile_id != -1\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    653 as u32,
                    (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                        *b"enc_row_mt_worker_hook\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let fp_block_size: BLOCK_SIZE = (*cpi).fp_block_size;
            let mut end_of_frame: i32 = 0;
            let mut row_mt_exit: bool = 0 != 0;
            (*(*thread_data).td).mb.e_mbd.tile_ctx = (*cm).fc;
            loop {
                let mut current_mi_row: i32 = -1;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(enc_row_mt_mutex_));
                row_mt_exit = (*enc_row_mt).row_mt_exit;
                if !row_mt_exit
                    && get_next_job(
                        &raw mut *((*cpi).tile_data).offset(cur_tile_id as isize),
                        &raw mut current_mi_row,
                        (*(*cm).seq_params).mib_size,
                    ) == 0
                {
                    switch_tile_and_get_next_job(
                        cm,
                        (*cpi).tile_data,
                        &raw mut cur_tile_id,
                        &raw mut current_mi_row,
                        &raw mut end_of_frame,
                        0,
                        fp_block_size,
                    );
                }
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(enc_row_mt_mutex_));
                if row_mt_exit {
                    (*error_info).setjmp = 0;
                    return 1;
                }
                if end_of_frame != 0 {
                    break;
                }
                let this_tile: *mut TileDataEnc =
                    &raw mut *((*cpi).tile_data).offset(cur_tile_id as isize) as *mut TileDataEnc;
                let row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*this_tile).row_mt_sync;
                let tile_info: *const TileInfo = &raw mut (*this_tile).tile_info;
                let tile_row: i32 = (*tile_info).tile_row;
                let tile_col: i32 = (*tile_info).tile_col;
                let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
                let sb_row: i32 = current_mi_row >> mib_size_log2;
                if cfg!(debug_assertions) as i32 != 0
                    && !(current_mi_row != -1 && current_mi_row <= (*tile_info).mi_row_end)
                {
                    crate::platform::ferrisma_assert_fail(
                        b"current_mi_row != -1 && current_mi_row <= tile_info->mi_row_end\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                            as *const core::ffi::c_char,
                        703 as u32,
                        (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                            *b"enc_row_mt_worker_hook\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*td).mb.e_mbd.tile_ctx = (*td).tctx;
                (*td).mb.tile_pb_ctx = &raw mut (*this_tile).tctx;
                (*td).abs_sum_level = 0 as u64;
                if (*this_tile).allow_update_cdf != 0 {
                    (*td).mb.row_ctx = (*this_tile).row_ctx;
                    if current_mi_row == (*tile_info).mi_row_start {
                        *(*td).mb.e_mbd.tile_ctx = (*this_tile).tctx;
                    }
                } else {
                    *(*td).mb.e_mbd.tile_ctx = (*this_tile).tctx;
                }
                av1_init_above_context(
                    &raw mut (*cm).above_contexts,
                    av1_num_planes(cm),
                    tile_row,
                    &raw mut (*td).mb.e_mbd,
                );
                cfl_init(&raw mut (*td).mb.e_mbd.cfl, (*cm).seq_params);
                if !((*td).mb.txfm_search_info.mb_rd_record).is_null() {
                    av1_crc32c_calculator_init(
                        &raw mut (*(*td).mb.txfm_search_info.mb_rd_record).crc_calculator,
                    );
                }
                av1_encode_sb_row(
                    cpi as *mut AV1_COMP,
                    td as *mut ThreadData,
                    tile_row,
                    tile_col,
                    current_mi_row,
                );
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(enc_row_mt_mutex_));
                (*this_tile).abs_sum_level =
                    ((*this_tile).abs_sum_level).wrapping_add((*td).abs_sum_level);
                (*row_mt_sync).num_threads_working -= 1;
                let fresh2 = &raw mut *((*enc_row_mt).num_tile_cols_done).offset(sb_row as isize);
                *fresh2 += 1;
                crate::platform::sync_op(crate::platform::SyncOp::CondBroadcast(
                    (*enc_row_mt).cond_,
                ));
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(enc_row_mt_mutex_));
            }
            if do_pipelined_lpf_mt_with_enc {
                launch_loop_filter_rows(cm, thread_data, enc_row_mt, mib_size_log2);
            }
            av1_free_pc_tree_recursive(
                (*(*thread_data).td).pc_root,
                av1_num_planes(cm),
                0,
                0,
                (*cpi).sf.part_sf.partition_search_type,
            );
            (*(*thread_data).td).pc_root = 0 as *mut PC_TREE;
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(enc_row_mt_mutex_));
                (*enc_row_mt).row_mt_exit = 1 != 0;
                crate::platform::sync_op(crate::platform::SyncOp::CondBroadcast(
                    (*enc_row_mt).cond_,
                ));
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(enc_row_mt_mutex_));
                set_encoding_done(cpi);
                if do_pipelined_lpf_mt_with_enc {
                    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
                        (*lf_sync).job_mutex,
                    ));
                    (*lf_sync).lf_mt_exit = 1 != 0;
                    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                        (*lf_sync).job_mutex,
                    ));
                    av1_set_vert_loop_filter_done(
                        &raw mut (*cpi).common,
                        lf_sync,
                        (*(*cpi).common.seq_params).mib_size_log2,
                    );
                }
                return 0;
            }
        }
    }
}
unsafe extern "C-unwind" fn enc_worker_hook(
    arg1: *mut core::ffi::c_void,
    unused: *mut core::ffi::c_void,
) -> i32 {
    let thread_data: *mut EncWorkerData = arg1 as *mut EncWorkerData;
    let cpi: *mut AV1_COMP = (*thread_data).cpi as *mut AV1_COMP;
    let xd: *mut MACROBLOCKD = &raw mut (*(*thread_data).td).mb.e_mbd;
    let error_info: *mut aom_internal_error_info = &raw mut (*thread_data).error_info;
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let mut t: i32 = 0;
    (*xd).error_info = error_info;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            if (*cpi).sf.rt_sf.use_nonrd_pick_mode != 0 {
                (*(*thread_data).td).pc_root = av1_alloc_pc_tree_node((*(*cm).seq_params).sb_size);
                if ((*(*thread_data).td).pc_root).is_null() {
                    aom_internal_error(
                        (*xd).error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate PC_TREE\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
            } else {
                (*(*thread_data).td).pc_root = 0 as *mut PC_TREE;
            }
            t = (*thread_data).start;
            while t < tile_rows * tile_cols {
                let tile_row: i32 = t / tile_cols;
                let tile_col: i32 = t % tile_cols;
                let this_tile: *mut TileDataEnc = &raw mut *((*cpi).tile_data)
                    .offset((tile_row * (*cm).tiles.cols + tile_col) as isize)
                    as *mut TileDataEnc;
                (*(*thread_data).td).mb.e_mbd.tile_ctx = &raw mut (*this_tile).tctx;
                (*(*thread_data).td).mb.tile_pb_ctx = &raw mut (*this_tile).tctx;
                av1_encode_tile(cpi as *mut AV1_COMP, (*thread_data).td, tile_row, tile_col);
                t += (*cpi).mt_info.num_workers;
            }
            av1_free_pc_tree_recursive(
                (*(*thread_data).td).pc_root,
                av1_num_planes(cm),
                0,
                0,
                (*cpi).sf.part_sf.partition_search_type,
            );
            (*(*thread_data).td).pc_root = 0 as *mut PC_TREE;
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                return 0;
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_frame_mt")]
pub unsafe extern "C-unwind" fn av1_init_frame_mt(ppi: *mut AV1_PRIMARY, cpi: *mut AV1_COMP) {
    (*cpi).mt_info.workers = (*ppi).p_mt_info.workers;
    (*cpi).mt_info.num_workers = (*ppi).p_mt_info.num_workers;
    (*cpi).mt_info.tile_thr_data = (*ppi).p_mt_info.tile_thr_data;
    let mut i: i32 = 0;
    i = MOD_FP as i32;
    while i < NUM_MT_MODULES as i32 {
        (*cpi).mt_info.num_mod_workers[i as usize] =
            if (*cpi).mt_info.num_workers < (*ppi).p_mt_info.num_mod_workers[i as usize] {
                (*cpi).mt_info.num_workers
            } else {
                (*ppi).p_mt_info.num_mod_workers[i as usize]
            };
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_cdef_worker")]
pub unsafe extern "C-unwind" fn av1_init_cdef_worker(cpi: *mut AV1_COMP) {
    if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
        return;
    }
    let p_mt_info: *mut PrimaryMultiThreadInfo = &raw mut (*(*cpi).ppi).p_mt_info;
    let num_cdef_workers: i32 = av1_get_num_mod_workers_for_alloc(p_mt_info, MOD_CDEF);
    av1_alloc_cdef_buffers(
        &raw mut (*cpi).common,
        &raw mut (*p_mt_info).cdef_worker,
        &raw mut (*cpi).mt_info.cdef_sync,
        num_cdef_workers,
        1,
    );
    (*cpi).mt_info.cdef_worker = (*p_mt_info).cdef_worker;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_lr_mt_buffers"
)]
pub unsafe extern "C-unwind" fn av1_init_lr_mt_buffers(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let lr_sync: *mut AV1LrSync = &raw mut (*cpi).mt_info.lr_row_sync;
    if (*lr_sync).sync_range != 0 {
        if (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
            return;
        }
        let num_lr_workers: i32 = (*lr_sync).num_workers;
        let fresh5 =
            &raw mut (*((*lr_sync).lrworkerdata).offset((num_lr_workers - 1) as isize)).rst_tmpbuf;
        *fresh5 = (*cm).rst_tmpbuf;
        let fresh6 =
            &raw mut (*((*lr_sync).lrworkerdata).offset((num_lr_workers - 1) as isize)).rlbs;
        *fresh6 = (*cm).rlbs as *mut core::ffi::c_void;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_mt_sync")]
pub unsafe extern "C-unwind" fn av1_init_mt_sync(cpi: *mut AV1_COMP, is_first_pass: i32) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    loop {
        match crate::jump::scope((((*(*cm).error).jmp).as_mut_ptr()).cast(), || {
            (*(*cm).error).setjmp = 1;
            if is_first_pass != 0 || (*cpi).oxcf.row_mt as i32 == 1 {
                let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*mt_info).enc_row_mt;
                if ((*enc_row_mt).mutex_).is_null() {
                    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            859 as u32,
                            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                *b"av1_init_mt_sync\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*enc_row_mt).mutex_ =
                        aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as usize)
                            as *mut pthread_mutex_t;
                    if ((*enc_row_mt).mutex_).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate enc_row_mt->mutex_ at %s:%d\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                859,
                            );
                        } else {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate enc_row_mt->mutex_\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                    if !((*enc_row_mt).mutex_).is_null() {
                        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                            (*enc_row_mt).mutex_,
                            0 as *const pthread_mutexattr_t,
                        ));
                    }
                }
                if ((*enc_row_mt).cond_).is_null() {
                    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            864 as u32,
                            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                *b"av1_init_mt_sync\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*enc_row_mt).cond_ =
                        aom_malloc(::core::mem::size_of::<pthread_cond_t>() as usize)
                            as *mut pthread_cond_t;
                    if ((*enc_row_mt).cond_).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate enc_row_mt->cond_ at %s:%d\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                864,
                            );
                        } else {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate enc_row_mt->cond_\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                    if !((*enc_row_mt).cond_).is_null() {
                        crate::platform::sync_op(crate::platform::SyncOp::CondInit(
                            (*enc_row_mt).cond_,
                            0 as *const pthread_condattr_t,
                        ));
                    }
                }
            }
            if is_first_pass == 0 {
                let gm_sync: *mut AV1GlobalMotionSync = &raw mut (*mt_info).gm_sync;
                if ((*gm_sync).mutex_).is_null() {
                    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            874 as u32,
                            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                *b"av1_init_mt_sync\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*gm_sync).mutex_ =
                        aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as usize)
                            as *mut pthread_mutex_t;
                    if ((*gm_sync).mutex_).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate gm_sync->mutex_ at %s:%d\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                874,
                            );
                        } else {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate gm_sync->mutex_\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                    if !((*gm_sync).mutex_).is_null() {
                        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                            (*gm_sync).mutex_,
                            0 as *const pthread_mutexattr_t,
                        ));
                    }
                }
                let tf_sync: *mut AV1TemporalFilterSync = &raw mut (*mt_info).tf_sync;
                if ((*tf_sync).mutex_).is_null() {
                    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            882 as u32,
                            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                *b"av1_init_mt_sync\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*tf_sync).mutex_ =
                        aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as usize)
                            as *mut pthread_mutex_t;
                    if ((*tf_sync).mutex_).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate tf_sync->mutex_ at %s:%d\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                882,
                            );
                        } else {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate tf_sync->mutex_\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                    if !((*tf_sync).mutex_).is_null() {
                        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                            (*tf_sync).mutex_,
                            0 as *const pthread_mutexattr_t,
                        ));
                    }
                }
                let cdef_sync: *mut AV1CdefSync = &raw mut (*mt_info).cdef_sync;
                if ((*cdef_sync).mutex_).is_null() {
                    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            890 as u32,
                            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                *b"av1_init_mt_sync\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*cdef_sync).mutex_ =
                        aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as usize)
                            as *mut pthread_mutex_t;
                    if ((*cdef_sync).mutex_).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate cdef_sync->mutex_ at %s:%d\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                890,
                            );
                        } else {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate cdef_sync->mutex_\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                    if !((*cdef_sync).mutex_).is_null() {
                        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                            (*cdef_sync).mutex_,
                            0 as *const pthread_mutexattr_t,
                        ));
                    }
                }
                let lf_sync: *mut AV1LfSync = &raw mut (*mt_info).lf_row_sync;
                let sb_rows: i32 = ((*cm).height >> 2) + (1 << 7 - 2) - 1 >> 7 - 2;
                let p_mt_info: *mut PrimaryMultiThreadInfo = &raw mut (*(*cpi).ppi).p_mt_info;
                let num_lf_workers: i32 = av1_get_num_mod_workers_for_alloc(p_mt_info, MOD_LPF);
                if (*lf_sync).sync_range == 0
                    || sb_rows != (*lf_sync).rows
                    || num_lf_workers > (*lf_sync).num_workers
                {
                    av1_loop_filter_dealloc(lf_sync);
                    av1_loop_filter_alloc(lf_sync, cm, sb_rows, (*cm).width, num_lf_workers);
                }
                let tpl_row_mt: *mut AV1TplRowMultiThreadInfo = &raw mut (*mt_info).tpl_row_mt;
                if ((*tpl_row_mt).mutex_).is_null() {
                    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            912 as u32,
                            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                *b"av1_init_mt_sync\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*tpl_row_mt).mutex_ =
                        aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as usize)
                            as *mut pthread_mutex_t;
                    if ((*tpl_row_mt).mutex_).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate tpl_row_mt->mutex_ at %s:%d\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                912,
                            );
                        } else {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate tpl_row_mt->mutex_\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                    if !((*tpl_row_mt).mutex_).is_null() {
                        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                            (*tpl_row_mt).mutex_,
                            0 as *const pthread_mutexattr_t,
                        ));
                    }
                }
                if is_restoration_used(cm) != 0 {
                    let lr_sync: *mut AV1LrSync = &raw mut (*mt_info).lr_row_sync;
                    let rst_unit_size: i32 = (*cpi).sf.lpf_sf.min_lr_unit_size;
                    let num_rows_lr: i32 = av1_lr_count_units(rst_unit_size, (*cm).height);
                    let num_lr_workers: i32 = av1_get_num_mod_workers_for_alloc(p_mt_info, MOD_LR);
                    let num_planes: i32 = av1_num_planes(cm) as i32;
                    if (*lr_sync).sync_range == 0
                        || num_rows_lr > (*lr_sync).rows
                        || num_lr_workers > (*lr_sync).num_workers
                        || num_planes > (*lr_sync).num_planes
                    {
                        av1_loop_restoration_dealloc(lr_sync);
                        av1_loop_restoration_alloc(
                            lr_sync,
                            cm,
                            num_lr_workers,
                            num_rows_lr,
                            num_planes,
                            (*cm).width,
                        );
                    }
                }
                let pack_bs_sync: *mut AV1EncPackBSSync = &raw mut (*mt_info).pack_bs_sync;
                if ((*pack_bs_sync).mutex_).is_null() {
                    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            938 as u32,
                            (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                *b"av1_init_mt_sync\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*pack_bs_sync).mutex_ =
                        aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as usize)
                            as *mut pthread_mutex_t;
                    if ((*pack_bs_sync).mutex_).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate pack_bs_sync->mutex_ at %s:%d\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                938,
                            );
                        } else {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate pack_bs_sync->mutex_\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                    if !((*pack_bs_sync).mutex_).is_null() {
                        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                            (*pack_bs_sync).mutex_,
                            0 as *const pthread_mutexattr_t,
                        ));
                    }
                }
            }
            (*(*cm).error).setjmp = 0;
        }) {
            Some(value) => return value,
            None => {
                (*(*cm).error).setjmp = 0;
                aom_internal_error_copy(&raw mut (*(*cpi).ppi).error, (*cm).error);
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_num_mod_workers_for_alloc"
)]
pub unsafe extern "C-unwind" fn av1_get_num_mod_workers_for_alloc(
    p_mt_info: *const PrimaryMultiThreadInfo,
    mod_name: MULTI_THREADED_MODULES,
) -> i32 {
    let mut num_mod_workers: i32 = (*p_mt_info).num_mod_workers[mod_name as usize];
    if (*p_mt_info).num_mod_workers[MOD_FRAME_ENC as i32 as usize] > 1 {
        num_mod_workers = (*p_mt_info).num_workers;
    }
    return num_mod_workers;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_init_tile_thread_data"
)]
pub unsafe extern "C-unwind" fn av1_init_tile_thread_data(
    ppi: *mut AV1_PRIMARY,
    is_first_pass: i32,
) {
    let p_mt_info: *mut PrimaryMultiThreadInfo = &raw mut (*ppi).p_mt_info;
    if cfg!(debug_assertions) as i32 != 0 && ((*p_mt_info).workers).is_null() {
        crate::platform::ferrisma_assert_fail(
            b"p_mt_info->workers != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            964 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_init_tile_thread_data\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && ((*p_mt_info).tile_thr_data).is_null() {
        crate::platform::ferrisma_assert_fail(
            b"p_mt_info->tile_thr_data != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            965 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_init_tile_thread_data\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let is_highbitdepth: i32 = (*ppi).seq_params.use_highbitdepth as i32;
    let num_workers: i32 = (*p_mt_info).num_workers;
    let num_enc_workers: i32 = av1_get_num_mod_workers_for_alloc(p_mt_info, MOD_ENC);
    if cfg!(debug_assertions) as i32 != 0 && !(num_enc_workers <= num_workers) {
        crate::platform::ferrisma_assert_fail(
            b"num_enc_workers <= num_workers\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            970 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"av1_init_tile_thread_data\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let thread_data: *mut EncWorkerData =
            &raw mut *((*p_mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        if i > 0 {
            let mut td: *mut ThreadData = 0 as *mut ThreadData;
            if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    977 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"av1_init_tile_thread_data\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            td = aom_memalign(32 as usize, ::core::mem::size_of::<ThreadData>() as usize)
                as *mut ThreadData;
            if td.is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                            as *const core::ffi::c_char,
                        977,
                    );
                } else {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
            }
            memset(
                td as *mut core::ffi::c_void,
                0,
                ::core::mem::size_of::<ThreadData>() as usize,
            );
            (*thread_data).td = td as *mut ThreadData;
            (*thread_data).original_td = (*thread_data).td;
            av1_setup_shared_coeff_buffer(
                &raw mut (*ppi).seq_params,
                &raw mut (*td).shared_coeff_buf,
                &raw mut (*ppi).error,
            );
            if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    986 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"av1_init_tile_thread_data\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*td).tmp_conv_dst = aom_memalign(
                32 as usize,
                (((1 << 7) * (1 << 7)) as usize)
                    .wrapping_mul(::core::mem::size_of::<CONV_BUF_TYPE>() as usize),
            ) as *mut CONV_BUF_TYPE;
            if ((*td).tmp_conv_dst).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->tmp_conv_dst at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                            as *const core::ffi::c_char,
                        986,
                    );
                } else {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->tmp_conv_dst\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            if i < (*p_mt_info).num_mod_workers[MOD_FP as i32 as usize] {
                (*td).firstpass_ctx =
                    av1_alloc_pmc((*ppi).cpi, BLOCK_16X16, &raw mut (*td).shared_coeff_buf);
                if ((*td).firstpass_ctx).is_null() {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate PICK_MODE_CONTEXT\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1000 as u32,
                    (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                        *b"av1_init_tile_thread_data\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*td).upsample_pred = aom_memalign(
                16 as usize,
                (((1 + is_highbitdepth) * ((1 << 7) + 16 + 16) * (1 << 7)) as usize)
                    .wrapping_mul(::core::mem::size_of::<u8>() as usize),
            ) as *mut u8;
            if ((*td).upsample_pred).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->upsample_pred at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1000,
                    );
                } else {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate td->upsample_pred\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            if is_first_pass == 0 && i < num_enc_workers {
                if av1_setup_sms_tree((*ppi).cpi, td as *mut ThreadData) != 0 {
                    aom_internal_error(
                        &raw mut (*ppi).error as *mut aom_internal_error_info,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate SMS tree\0" as *const u8 as *const core::ffi::c_char,
                    );
                }
                let mut x: i32 = 0;
                while x < 2 {
                    if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1013 as u32,
                            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                                *b"av1_init_tile_thread_data\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*td).hash_value_buffer[x as usize] = aom_malloc(
                        (4096 as usize).wrapping_mul(::core::mem::size_of::<u32>() as usize),
                    ) as *mut u32;
                    if ((*td).hash_value_buffer[x as usize]).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate td->hash_value_buffer[x] at %s:%d\0"
                                    as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1013,
                            );
                        } else {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate td->hash_value_buffer[x]\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                    x += 1;
                }
                if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1018 as u32,
                        (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                            *b"av1_init_tile_thread_data\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*td).counts =
                    aom_calloc(1 as usize, ::core::mem::size_of::<FRAME_COUNTS>() as usize)
                        as *mut FRAME_COUNTS;
                if ((*td).counts).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate td->counts at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1018,
                        );
                    } else {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate td->counts\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1022 as u32,
                        (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                            *b"av1_init_tile_thread_data\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*td).palette_buffer = aom_memalign(
                    16 as usize,
                    ::core::mem::size_of::<PALETTE_BUFFER>() as usize,
                ) as *mut PALETTE_BUFFER;
                if ((*td).palette_buffer).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate td->palette_buffer at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1022,
                        );
                    } else {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate td->palette_buffer\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                if (*(*ppi).cpi).oxcf.kf_cfg.key_freq_max != 0 {
                    alloc_obmc_buffers(&raw mut (*td).obmc_buffer, &raw mut (*ppi).error);
                    alloc_compound_type_rd_buffers(
                        &raw mut (*ppi).error,
                        &raw mut (*td).comp_rd_buffer,
                    );
                    let mut j: i32 = 0;
                    while j < 2 {
                        if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                            crate::platform::ferrisma_assert_fail(
                                b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1038 as u32,
                                (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                                    *b"av1_init_tile_thread_data\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        (*td).tmp_pred_bufs[j as usize] = aom_memalign(
                            32 as usize,
                            ((2 * 3 * ((1 << 7) * (1 << 7))) as usize)
                                .wrapping_mul(::core::mem::size_of::<u8>() as usize),
                        ) as *mut u8;
                        if ((*td).tmp_pred_bufs[j as usize]).is_null() {
                            if cfg!(debug_assertions) {
                                aom_internal_error(
                                    &raw mut (*ppi).error as *mut aom_internal_error_info,
                                    AOM_CODEC_MEM_ERROR,
                                    b"Failed to allocate td->tmp_pred_bufs[j] at %s:%d\0"
                                        as *const u8
                                        as *const core::ffi::c_char,
                                    b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                        as *const core::ffi::c_char,
                                    1038,
                                );
                            } else {
                                aom_internal_error(
                                    &raw mut (*ppi).error as *mut aom_internal_error_info,
                                    AOM_CODEC_MEM_ERROR,
                                    b"Failed to allocate td->tmp_pred_bufs[j]\0" as *const u8
                                        as *const core::ffi::c_char,
                                );
                            }
                        }
                        j += 1;
                    }
                }
                let plane_types: i32 =
                    PLANE_TYPES as i32 as i32 >> (*ppi).seq_params.monochrome as i32;
                if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1045 as u32,
                        (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                            *b"av1_init_tile_thread_data\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*td).pixel_gradient_info = aom_malloc(
                    (::core::mem::size_of::<PixelLevelGradientInfo>() as usize)
                        .wrapping_mul(plane_types as usize)
                        .wrapping_mul(((1 << 7) * (1 << 7)) as usize),
                ) as *mut PixelLevelGradientInfo;
                if ((*td).pixel_gradient_info).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate td->pixel_gradient_info at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1045,
                        );
                    } else {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate td->pixel_gradient_info\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                if is_src_var_for_4x4_sub_blocks_caching_enabled((*ppi).cpi) {
                    let sb_size: BLOCK_SIZE = (*(*(*ppi).cpi).common.seq_params).sb_size;
                    let mi_count_in_sb: i32 = mi_size_wide[sb_size as usize] as i32
                        * mi_size_high[sb_size as usize] as i32;
                    if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1055 as u32,
                            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                                *b"av1_init_tile_thread_data\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*td).src_var_info_of_4x4_sub_blocks = aom_malloc(
                        (::core::mem::size_of::<Block4x4VarInfo>() as usize)
                            .wrapping_mul(mi_count_in_sb as usize),
                    )
                        as *mut Block4x4VarInfo;
                    if ((*td).src_var_info_of_4x4_sub_blocks).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate td->src_var_info_of_4x4_sub_blocks at %s:%d\0"
                                    as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1055,
                            );
                        } else {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate td->src_var_info_of_4x4_sub_blocks\0"
                                    as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                }
                if (*(*ppi).cpi).sf.part_sf.partition_search_type as i32
                    == VAR_BASED_PARTITION as i32
                {
                    let num_64x64_blocks: i32 =
                        if (*ppi).seq_params.sb_size as i32 == BLOCK_64X64 as i32 {
                            1
                        } else {
                            4
                        };
                    if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1063 as u32,
                            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                                *b"av1_init_tile_thread_data\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*td).vt64x64 = aom_malloc(
                        (::core::mem::size_of::<VP64x64>() as usize)
                            .wrapping_mul(num_64x64_blocks as usize),
                    ) as *mut VP64x64;
                    if ((*td).vt64x64).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate td->vt64x64 at %s:%d\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1063,
                            );
                        } else {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate td->vt64x64\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                }
            }
        }
        if is_first_pass == 0 && (*(*ppi).cpi).oxcf.row_mt as i32 == 1 && i < num_enc_workers {
            if i == 0 {
                let mut j_0: i32 = 0;
                while j_0 < (*ppi).num_fp_contexts {
                    if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1073 as u32,
                            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                                *b"av1_init_tile_thread_data\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*(*ppi).parallel_cpi[j_0 as usize]).td.tctx = aom_memalign(
                        16 as usize,
                        ::core::mem::size_of::<FRAME_CONTEXT>() as usize,
                    )
                        as *mut FRAME_CONTEXT;
                    if ((*(*ppi).parallel_cpi[j_0 as usize]).td.tctx).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate ppi->parallel_cpi[j]->td.tctx at %s:%d\0"
                                    as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1073,
                            );
                        } else {
                            aom_internal_error(
                                &raw mut (*ppi).error as *mut aom_internal_error_info,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate ppi->parallel_cpi[j]->td.tctx\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                    j_0 += 1;
                }
            } else {
                if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1078 as u32,
                        (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                            *b"av1_init_tile_thread_data\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*(*thread_data).td).tctx = aom_memalign(
                    16 as usize,
                    ::core::mem::size_of::<FRAME_CONTEXT>() as usize,
                ) as *mut FRAME_CONTEXT;
                if ((*(*thread_data).td).tctx).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate thread_data->td->tctx at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1078,
                        );
                    } else {
                        aom_internal_error(
                            &raw mut (*ppi).error as *mut aom_internal_error_info,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate thread_data->td->tctx\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
            }
        }
        i -= 1;
    }
    (*p_mt_info).prev_num_enc_workers = num_enc_workers;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_create_workers")]
pub unsafe extern "C-unwind" fn av1_create_workers(ppi: *mut AV1_PRIMARY, num_workers: i32) {
    let p_mt_info: *mut PrimaryMultiThreadInfo = &raw mut (*ppi).p_mt_info;
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    if cfg!(debug_assertions) as i32 != 0 && !((*p_mt_info).num_workers == 0) {
        crate::platform::ferrisma_assert_fail(
            b"p_mt_info->num_workers == 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1091 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_create_workers\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1094 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_create_workers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*p_mt_info).workers = aom_malloc(
        (num_workers as usize).wrapping_mul(::core::mem::size_of::<AVxWorker>() as usize),
    ) as *mut AVxWorker;
    if ((*p_mt_info).workers).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                &raw mut (*ppi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate p_mt_info->workers at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                1094,
            );
        } else {
            aom_internal_error(
                &raw mut (*ppi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate p_mt_info->workers\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*ppi).error.setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"(&ppi->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1098 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_create_workers\0"))
                .as_ptr(),
        );
    } else {
    };
    (*p_mt_info).tile_thr_data = aom_calloc(
        num_workers as usize,
        ::core::mem::size_of::<EncWorkerData>() as usize,
    ) as *mut EncWorkerData;
    if ((*p_mt_info).tile_thr_data).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                &raw mut (*ppi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate p_mt_info->tile_thr_data at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                1098,
            );
        } else {
            aom_internal_error(
                &raw mut (*ppi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate p_mt_info->tile_thr_data\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    let mut i: i32 = 0;
    while i < num_workers {
        let worker: *mut AVxWorker =
            &raw mut *((*p_mt_info).workers).offset(i as isize) as *mut AVxWorker;
        let thread_data: *mut EncWorkerData =
            &raw mut *((*p_mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        ((*winterface).init).expect("non-null function pointer")(worker);
        (*worker).thread_name = b"aom enc worker\0" as *const u8 as *const core::ffi::c_char;
        (*thread_data).thread_id = i;
        (*thread_data).start = i;
        if i > 0 {
            if ((*winterface).reset).expect("non-null function pointer")(worker) == 0 {
                aom_internal_error(
                    &raw mut (*ppi).error as *mut aom_internal_error_info,
                    AOM_CODEC_ERROR,
                    b"Tile encoder thread creation failed\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        ((*winterface).sync).expect("non-null function pointer")(worker);
        (*p_mt_info).num_workers += 1;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_terminate_workers")]
pub unsafe extern "C-unwind" fn av1_terminate_workers(ppi: *mut AV1_PRIMARY) {
    let p_mt_info: *mut PrimaryMultiThreadInfo = &raw mut (*ppi).p_mt_info;
    let mut t: i32 = 0;
    while t < (*p_mt_info).num_workers {
        let worker: *mut AVxWorker =
            &raw mut *((*p_mt_info).workers).offset(t as isize) as *mut AVxWorker;
        ((*aom_get_worker_interface()).end).expect("non-null function pointer")(worker);
        t += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn is_fpmt_config(
    ppi: *const AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
) -> i32 {
    if (*oxcf).rc_cfg.mode as u32 == AOM_CBR as i32 as u32
        || (*oxcf).rc_cfg.mode as u32 == AOM_CQ as i32 as u32
    {
        return 0;
    }
    if (*ppi).use_svc != 0 {
        return 0;
    }
    if (*oxcf).tile_cfg.enable_large_scale_tile {
        return 0;
    }
    if (*oxcf).dec_model_cfg.timing_info_present {
        return 0;
    }
    if (*oxcf).mode as i32 != GOOD as i32 {
        return 0;
    }
    if (*oxcf).tool_cfg.error_resilient_mode {
        return 0;
    }
    if (*oxcf).resize_cfg.resize_mode != 0 {
        return 0;
    }
    if (*oxcf).pass as u32 != AOM_RC_SECOND_PASS as i32 as u32 {
        return 0;
    }
    if (*oxcf).max_threads < 2 {
        return 0;
    }
    if !(*oxcf).fp_mt {
        return 0;
    }
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_check_fpmt_config")]
pub unsafe extern "C-unwind" fn av1_check_fpmt_config(
    ppi: *mut AV1_PRIMARY,
    oxcf: *const AV1EncoderConfig,
) -> i32 {
    if is_fpmt_config(ppi, oxcf) != 0 {
        return 1;
    }
    if (*ppi).num_fp_contexts > 1 {
        let mut i: i32 = 1;
        while i < (*ppi).num_fp_contexts {
            if !((*(*ppi).parallel_cpi[i as usize]).common.cur_frame).is_null() {
                (*(*(*ppi).parallel_cpi[i as usize]).common.cur_frame).ref_count -= 1;
                (*(*ppi).parallel_cpi[i as usize]).common.cur_frame = 0 as *mut RefCntBuffer;
            }
            i += 1;
        }
        let cur_gf_index: i32 = (*(*ppi).cpi).gf_frame_index as i32;
        let reset_size: i32 = if 0 > (*ppi).gf_group.size - cur_gf_index {
            0
        } else {
            (*ppi).gf_group.size - cur_gf_index
        };
        memset(
            &raw mut *((*ppi).gf_group.frame_parallel_level)
                .as_mut_ptr()
                .offset(cur_gf_index as isize) as *mut i32 as *mut core::ffi::c_void,
            0,
            (reset_size as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        memset(
            &raw mut *((*ppi).gf_group.is_frame_non_ref)
                .as_mut_ptr()
                .offset(cur_gf_index as isize) as *mut bool as *mut core::ffi::c_void,
            0,
            (reset_size as usize).wrapping_mul(::core::mem::size_of::<bool>() as usize),
        );
        memset(
            &raw mut *((*ppi).gf_group.src_offset)
                .as_mut_ptr()
                .offset(cur_gf_index as isize) as *mut i32 as *mut core::ffi::c_void,
            0,
            (reset_size as usize).wrapping_mul(::core::mem::size_of::<i32>() as usize),
        );
        memset(
            &raw mut *(*((*ppi).gf_group.skip_frame_refresh)
                .as_mut_ptr()
                .offset(cur_gf_index as isize))
            .as_mut_ptr()
            .offset(0) as *mut i32 as *mut core::ffi::c_void,
            INVALID_IDX,
            (::core::mem::size_of::<i32>() as usize)
                .wrapping_mul(reset_size as usize)
                .wrapping_mul(REF_FRAMES as i32 as usize),
        );
        memset(
            &raw mut *((*ppi).gf_group.skip_frame_as_ref)
                .as_mut_ptr()
                .offset(cur_gf_index as isize) as *mut i32 as *mut core::ffi::c_void,
            INVALID_IDX,
            (::core::mem::size_of::<i32>() as usize).wrapping_mul(reset_size as usize),
        );
        (*ppi).num_fp_contexts = 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn compute_max_num_enc_workers(
    mi_params: *mut CommonModeInfoParams,
    mib_size_log2: i32,
) -> i32 {
    let num_sb_rows: i32 = (*mi_params).mi_rows + (1 << mib_size_log2) - 1 >> mib_size_log2;
    let num_sb_cols: i32 = (*mi_params).mi_cols + (1 << mib_size_log2) - 1 >> mib_size_log2;
    return if (num_sb_cols + 1 >> 1) < num_sb_rows {
        num_sb_cols + 1 >> 1
    } else {
        num_sb_rows
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_num_fp_contexts"
)]
pub unsafe extern "C-unwind" fn av1_compute_num_fp_contexts(
    ppi: *mut AV1_PRIMARY,
    oxcf: *mut AV1EncoderConfig,
) -> i32 {
    (*ppi).p_mt_info.num_mod_workers[MOD_FRAME_ENC as i32 as usize] = 0;
    if av1_check_fpmt_config(ppi, oxcf) == 0 {
        return 1;
    }
    let max_num_enc_workers: i32 = compute_max_num_enc_workers(
        &raw mut (*(*ppi).cpi).common.mi_params,
        (*(*(*ppi).cpi).common.seq_params).mib_size_log2,
    );
    let rounding_factor: [i32; 2] = [2, 4];
    let scaling_factor: [i32; 2] = [4, 8];
    let is_480p_or_lesser: i32 = ((if (*oxcf).frm_dim_cfg.width < (*oxcf).frm_dim_cfg.height {
        (*oxcf).frm_dim_cfg.width
    } else {
        (*oxcf).frm_dim_cfg.height
    }) <= 480) as i32;
    let mut is_sb_64: i32 = 0;
    if !((*ppi).cpi).is_null() {
        is_sb_64 = ((*(*(*ppi).cpi).common.seq_params).sb_size as i32 == BLOCK_64X64 as i32) as i32;
    }
    let index: i32 = if is_480p_or_lesser == 0 && is_sb_64 != 0 {
        1
    } else {
        0
    };
    let workers_per_frame: i32 = if 1
        > (max_num_enc_workers + rounding_factor[index as usize]) / scaling_factor[index as usize]
    {
        1
    } else {
        (max_num_enc_workers + rounding_factor[index as usize]) / scaling_factor[index as usize]
    };
    let max_threads: i32 = (*oxcf).max_threads;
    let mut num_fp_contexts: i32 = max_threads / workers_per_frame;
    if (*oxcf).tile_cfg.tile_columns > 0 || (*oxcf).tile_cfg.tile_rows > 0 {
        if num_fp_contexts < MAX_PARALLEL_FRAMES {
            num_fp_contexts = 1;
        }
    }
    num_fp_contexts = clamp(num_fp_contexts, 1, MAX_PARALLEL_FRAMES);
    num_fp_contexts = if (*ppi).num_fp_contexts == 1 {
        num_fp_contexts
    } else if num_fp_contexts < (*ppi).num_fp_contexts {
        num_fp_contexts
    } else {
        (*ppi).num_fp_contexts
    };
    if num_fp_contexts > 1 {
        (*ppi).p_mt_info.num_mod_workers[MOD_FRAME_ENC as i32 as usize] =
            if max_num_enc_workers * num_fp_contexts < (*oxcf).max_threads {
                max_num_enc_workers * num_fp_contexts
            } else {
                (*oxcf).max_threads
            };
    }
    return num_fp_contexts;
}
#[inline]
extern "C-unwind" fn compute_num_workers_per_frame(
    num_workers: i32,
    parallel_frame_count: i32,
) -> i32 {
    let workers_per_frame: i32 = num_workers / parallel_frame_count;
    return workers_per_frame;
}
#[inline]
unsafe extern "C-unwind" fn prepare_fpmt_workers(
    ppi: *mut AV1_PRIMARY,
    first_cpi_data: *mut AV1_COMP_DATA,
    hook: AVxWorkerHook,
    parallel_frame_count: i32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(parallel_frame_count <= (*ppi).num_fp_contexts && parallel_frame_count > 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"parallel_frame_count <= ppi->num_fp_contexts && parallel_frame_count > 1\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1288 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"prepare_fpmt_workers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let p_mt_info: *mut PrimaryMultiThreadInfo = &raw mut (*ppi).p_mt_info;
    let num_workers: i32 = (*p_mt_info).num_workers;
    let mut frame_idx: i32 = 0;
    let mut i: i32 = 0;
    while i < num_workers {
        (*p_mt_info).p_workers[frame_idx as usize] =
            &raw mut *((*p_mt_info).workers).offset(i as isize) as *mut AVxWorker;
        let frame_worker: *mut AVxWorker = (*p_mt_info).p_workers[frame_idx as usize];
        let cur_cpi: *mut AV1_COMP = (*ppi).parallel_cpi[frame_idx as usize];
        let mt_info: *mut MultiThreadInfo = &raw mut (*cur_cpi).mt_info;
        let error: *mut aom_internal_error_info = (*cur_cpi).common.error;
        loop {
            match crate::jump::scope((((*error).jmp).as_mut_ptr()).cast(), || {
                (*error).setjmp = 1;
                let cm: *mut AV1_COMMON = &raw mut (*cur_cpi).common;
                (*mt_info).workers =
                    &raw mut *((*p_mt_info).workers).offset(i as isize) as *mut AVxWorker;
                (*mt_info).tile_thr_data =
                    &raw mut *((*p_mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
                (*mt_info).num_workers = compute_num_workers_per_frame(
                    num_workers - i,
                    parallel_frame_count - frame_idx,
                );
                let mut j: i32 = MOD_FP as i32;
                while j < NUM_MT_MODULES as i32 {
                    (*mt_info).num_mod_workers[j as usize] =
                        if (*mt_info).num_workers < (*p_mt_info).num_mod_workers[j as usize] {
                            (*mt_info).num_workers
                        } else {
                            (*p_mt_info).num_mod_workers[j as usize]
                        };
                    j += 1;
                }
                if !((*p_mt_info).cdef_worker).is_null() {
                    (*mt_info).cdef_worker = &raw mut *((*p_mt_info).cdef_worker).offset(i as isize)
                        as *mut AV1CdefWorkerData;
                    (*mt_info).restore_state_buf.cdef_srcbuf = (*(*mt_info).cdef_worker).srcbuf;
                    let num_planes: i32 = av1_num_planes(cm) as i32;
                    let mut plane: i32 = 0;
                    while plane < num_planes {
                        (*mt_info).restore_state_buf.cdef_colbuf[plane as usize] =
                            (*(*mt_info).cdef_worker).colbuf[plane as usize];
                        plane += 1;
                    }
                }
                if is_restoration_used(cm) != 0 {
                    let idx: i32 = i + (*mt_info).num_workers - 1;
                    if cfg!(debug_assertions) as i32 != 0
                        && !(idx < (*mt_info).lr_row_sync.num_workers)
                    {
                        crate::platform::ferrisma_assert_fail(
                            b"idx < mt_info->lr_row_sync.num_workers\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1341 as u32,
                            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                                *b"prepare_fpmt_workers\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*mt_info).restore_state_buf.rst_tmpbuf =
                        (*((*mt_info).lr_row_sync.lrworkerdata).offset(idx as isize)).rst_tmpbuf;
                    (*mt_info).restore_state_buf.rlbs =
                        (*((*mt_info).lr_row_sync.lrworkerdata).offset(idx as isize)).rlbs
                            as *mut RestorationLineBuffers;
                    let fresh10 = &raw mut (*((*mt_info).lr_row_sync.lrworkerdata)
                        .offset(idx as isize))
                    .rst_tmpbuf;
                    *fresh10 = (*cm).rst_tmpbuf;
                    let fresh11 =
                        &raw mut (*((*mt_info).lr_row_sync.lrworkerdata).offset(idx as isize)).rlbs;
                    *fresh11 = (*cm).rlbs as *mut core::ffi::c_void;
                }
                ::core::ptr::write_volatile(
                    &raw mut i as *mut i32,
                    ::core::ptr::read_volatile::<i32>(&i as *const i32) + (*mt_info).num_workers,
                );
                av1_alloc_cdef_buffers(
                    cm as *mut AV1Common,
                    &raw mut (*p_mt_info).cdef_worker,
                    &raw mut (*mt_info).cdef_sync,
                    (*p_mt_info).num_workers,
                    0,
                );
                (*frame_worker).hook = hook;
                (*frame_worker).data1 = cur_cpi as *mut core::ffi::c_void;
                (*frame_worker).data2 = (if frame_idx == 0 {
                    first_cpi_data as *mut AV1_COMP_DATA
                } else {
                    &raw mut *((*ppi).parallel_frames_data)
                        .as_mut_ptr()
                        .offset((frame_idx - 1) as isize) as *mut AV1_COMP_DATA
                }) as *mut core::ffi::c_void;
                ::core::ptr::write_volatile(
                    &raw mut frame_idx as *mut i32,
                    ::core::ptr::read_volatile::<i32>(&frame_idx as *const i32) + 1,
                );
                (*error).setjmp = 0;
            }) {
                Some(()) => break,
                None => {
                    (*error).setjmp = 0;
                    restore_workers_after_fpmt(ppi, parallel_frame_count, i);
                    aom_internal_error_copy(&raw mut (*ppi).error, error);
                }
            }
        }
    }
    (*p_mt_info).p_num_workers = parallel_frame_count;
}
#[inline]
unsafe extern "C-unwind" fn launch_fpmt_workers(ppi: *mut AV1_PRIMARY) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let num_workers: i32 = (*ppi).p_mt_info.p_num_workers;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker = (*ppi).p_mt_info.p_workers[i as usize];
        if i == 0 {
            ((*winterface).execute).expect("non-null function pointer")(worker);
        } else {
            ((*winterface).launch).expect("non-null function pointer")(worker);
        }
        i -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn restore_workers_after_fpmt(
    ppi: *mut AV1_PRIMARY,
    parallel_frame_count: i32,
    num_fpmt_workers_prepared: i32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !(parallel_frame_count <= (*ppi).num_fp_contexts && parallel_frame_count > 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"parallel_frame_count <= ppi->num_fp_contexts && parallel_frame_count > 1\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1391 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"restore_workers_after_fpmt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let p_mt_info: *mut PrimaryMultiThreadInfo = &raw mut (*ppi).p_mt_info;
    let mut frame_idx: i32 = 0;
    let mut i: i32 = 0;
    while i < num_fpmt_workers_prepared {
        let cur_cpi: *mut AV1_COMP = (*ppi).parallel_cpi[frame_idx as usize];
        let mt_info: *mut MultiThreadInfo = &raw mut (*cur_cpi).mt_info;
        let cm: *const AV1_COMMON = &raw mut (*cur_cpi).common;
        let num_planes: i32 = av1_num_planes(cm) as i32;
        if !((*p_mt_info).cdef_worker).is_null() {
            (*(*mt_info).cdef_worker).srcbuf = (*mt_info).restore_state_buf.cdef_srcbuf;
            let mut plane: i32 = 0;
            while plane < num_planes {
                (*(*mt_info).cdef_worker).colbuf[plane as usize] =
                    (*mt_info).restore_state_buf.cdef_colbuf[plane as usize];
                plane += 1;
            }
        }
        if is_restoration_used(cm) != 0 {
            let idx: i32 = i + (*mt_info).num_workers - 1;
            if cfg!(debug_assertions) as i32 != 0 && !(idx < (*mt_info).lr_row_sync.num_workers) {
                crate::platform::ferrisma_assert_fail(
                    b"idx < mt_info->lr_row_sync.num_workers\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    1415 as u32,
                    (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                        *b"restore_workers_after_fpmt\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let fresh8 =
                &raw mut (*((*mt_info).lr_row_sync.lrworkerdata).offset(idx as isize)).rst_tmpbuf;
            *fresh8 = (*mt_info).restore_state_buf.rst_tmpbuf;
            let fresh9 =
                &raw mut (*((*mt_info).lr_row_sync.lrworkerdata).offset(idx as isize)).rlbs;
            *fresh9 = (*mt_info).restore_state_buf.rlbs as *mut core::ffi::c_void;
        }
        frame_idx += 1;
        i += (*mt_info).num_workers;
    }
}
#[inline]
unsafe extern "C-unwind" fn sync_fpmt_workers(ppi: *mut AV1_PRIMARY, frames_in_parallel_set: i32) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let num_workers: i32 = (*ppi).p_mt_info.p_num_workers;
    let mut had_error: i32 = 0;
    let mut error: *const aom_internal_error_info = 0 as *const aom_internal_error_info;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker = (*ppi).p_mt_info.p_workers[i as usize];
        if ((*winterface).sync).expect("non-null function pointer")(worker) == 0 {
            had_error = 1;
            error = (*(*ppi).parallel_cpi[i as usize]).common.error;
        }
        i -= 1;
    }
    restore_workers_after_fpmt(ppi, frames_in_parallel_set, (*ppi).p_mt_info.num_workers);
    if had_error != 0 {
        aom_internal_error_copy(&raw mut (*ppi).error, error);
    }
}
unsafe extern "C-unwind" fn get_compressed_data_hook(
    arg1: *mut core::ffi::c_void,
    arg2: *mut core::ffi::c_void,
) -> i32 {
    let cpi: *mut AV1_COMP = arg1 as *mut AV1_COMP;
    let cpi_data: *mut AV1_COMP_DATA = arg2 as *mut AV1_COMP_DATA;
    let status: i32 = av1_get_compressed_data(cpi, cpi_data);
    return (status == 0) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compress_parallel_frames"
)]
pub unsafe extern "C-unwind" fn av1_compress_parallel_frames(
    ppi: *mut AV1_PRIMARY,
    first_cpi_data: *mut AV1_COMP_DATA,
) {
    let mut ref_buffers_used_map: i32 = 0;
    let frames_in_parallel_set: i32 =
        av1_init_parallel_frame_context(first_cpi_data, ppi, &raw mut ref_buffers_used_map);
    prepare_fpmt_workers(
        ppi,
        first_cpi_data,
        Some(get_compressed_data_hook),
        frames_in_parallel_set,
    );
    launch_fpmt_workers(ppi);
    sync_fpmt_workers(ppi, frames_in_parallel_set);
    let mut i: i32 = 0;
    while i < frames_in_parallel_set {
        av1_release_scaled_references_fpmt((*ppi).parallel_cpi[i as usize]);
        i += 1;
    }
    av1_decrement_ref_counts_fpmt((*(*ppi).cpi).common.buffer_pool, ref_buffers_used_map);
}
#[inline]
unsafe extern "C-unwind" fn launch_workers(mt_info: *mut MultiThreadInfo, num_workers: i32) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*mt_info).workers).offset(i as isize) as *mut AVxWorker;
        (*worker).had_error = 0;
        if i == 0 {
            ((*winterface).execute).expect("non-null function pointer")(worker);
        } else {
            ((*winterface).launch).expect("non-null function pointer")(worker);
        }
        i -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn sync_enc_workers(
    mt_info: *mut MultiThreadInfo,
    cm: *mut AV1_COMMON,
    num_workers: i32,
) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let worker_main: *const AVxWorker = &raw mut *((*mt_info).workers).offset(0) as *mut AVxWorker;
    let mut had_error: i32 = (*worker_main).had_error;
    let mut error_info: aom_internal_error_info = aom_internal_error_info {
        error_code: AOM_CODEC_OK,
        has_detail: 0,
        detail: [0; 200],
        setjmp: 0,
        jmp: core::mem::zeroed(),
    };
    if had_error != 0 {
        error_info = (*((*worker_main).data1 as *mut EncWorkerData)).error_info;
    }
    let mut i: i32 = num_workers - 1;
    while i > 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*mt_info).workers).offset(i as isize) as *mut AVxWorker;
        if ((*winterface).sync).expect("non-null function pointer")(worker) == 0 {
            had_error = 1;
            error_info = (*((*worker).data1 as *mut EncWorkerData)).error_info;
        }
        i -= 1;
    }
    if had_error != 0 {
        aom_internal_error_copy((*cm).error, &raw mut error_info);
    }
    let xd: *mut MACROBLOCKD = &raw mut (*(*((*worker_main).data1 as *mut EncWorkerData)).td)
        .mb
        .e_mbd;
    (*xd).error_info = (*cm).error;
}
#[inline]
unsafe extern "C-unwind" fn accumulate_counters_enc_workers(cpi: *mut AV1_COMP, num_workers: i32) {
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*cpi).mt_info.workers).offset(i as isize) as *mut AVxWorker;
        let thread_data: *mut EncWorkerData = (*worker).data1 as *mut EncWorkerData;
        (*cpi).intrabc_used |= (*(*thread_data).td).intrabc_used;
        (*cpi).deltaq_used |= (*(*thread_data).td).deltaq_used;
        if frame_is_intra_only(&raw mut (*cpi).common) == 0 {
            av1_accumulate_rtc_counters(cpi as *mut AV1_COMP, &raw mut (*(*thread_data).td).mb);
        }
        (*cpi).palette_pixel_num += (*(*thread_data).td).mb.palette_pixels;
        if (*thread_data).td != &raw mut (*cpi).td as *mut ThreadData {
            if (*cpi).sf.inter_sf.mv_cost_upd_level as u32 != INTERNAL_COST_UPD_OFF as i32 as u32 {
                aom_free((*(*thread_data).td).mv_costs_alloc as *mut core::ffi::c_void);
                (*(*thread_data).td).mv_costs_alloc = 0 as *mut MvCosts;
            }
            if (*cpi).sf.intra_sf.dv_cost_upd_level as u32 != INTERNAL_COST_UPD_OFF as i32 as u32 {
                aom_free((*(*thread_data).td).dv_costs_alloc as *mut core::ffi::c_void);
                (*(*thread_data).td).dv_costs_alloc = 0 as *mut IntraBCMVCosts;
            }
        }
        av1_dealloc_mb_data(
            &raw mut (*(*thread_data).td).mb,
            av1_num_planes(&raw mut (*cpi).common),
        );
        if i > 0 {
            av1_accumulate_frame_counts(&raw mut (*cpi).counts, (*(*thread_data).td).counts);
            accumulate_rd_opt(&raw mut (*cpi).td, (*thread_data).td as *mut ThreadData);
            (*cpi).td.mb.txfm_search_info.txb_split_count =
                ((*cpi).td.mb.txfm_search_info.txb_split_count)
                    .wrapping_add((*(*thread_data).td).mb.txfm_search_info.txb_split_count);
        }
        i -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn prepare_enc_workers(
    cpi: *mut AV1_COMP,
    hook: AVxWorkerHook,
    num_workers: i32,
) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        let td: *mut ThreadData = if i == 0 {
            &raw mut (*cpi).td
        } else {
            (*thread_data).original_td as *mut ThreadData
        };
        if !td.is_null() {
            av1_dealloc_mb_data(&raw mut (*td).mb, av1_num_planes(cm));
        }
        i -= 1;
    }
    let mut i_0: i32 = num_workers - 1;
    while i_0 >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*mt_info).workers).offset(i_0 as isize) as *mut AVxWorker;
        let thread_data_0: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(i_0 as isize) as *mut EncWorkerData;
        (*worker).hook = hook;
        (*worker).data1 = thread_data_0 as *mut core::ffi::c_void;
        (*worker).data2 = core::ptr::null_mut::<core::ffi::c_void>();
        (*thread_data_0).thread_id = i_0;
        (*thread_data_0).start = i_0;
        (*thread_data_0).cpi = cpi as *mut AV1_COMP;
        if i_0 == 0 {
            (*thread_data_0).td = &raw mut (*cpi).td as *mut ThreadData;
        } else {
            (*thread_data_0).td = (*thread_data_0).original_td;
        }
        (*(*thread_data_0).td).intrabc_used = 0;
        (*(*thread_data_0).td).deltaq_used = 0;
        (*(*thread_data_0).td).abs_sum_level = 0 as u64;
        (*(*thread_data_0).td).rd_counts.seg_tmp_pred_cost[0] = 0 as u64;
        (*(*thread_data_0).td).rd_counts.seg_tmp_pred_cost[1] = 0 as u64;
        if (*thread_data_0).td != &raw mut (*cpi).td as *mut ThreadData {
            (*(*thread_data_0).td).mb = (*cpi).td.mb;
            (*(*thread_data_0).td).rd_counts = (*cpi).td.rd_counts;
            (*(*thread_data_0).td).mb.obmc_buffer = (*(*thread_data_0).td).obmc_buffer;
            let mut x: i32 = 0;
            while x < 2 {
                (*(*thread_data_0).td)
                    .mb
                    .intrabc_hash_info
                    .hash_value_buffer[x as usize] =
                    (*(*thread_data_0).td).hash_value_buffer[x as usize];
                x += 1;
            }
            if (*cpi).sf.inter_sf.mv_cost_upd_level as u32 != INTERNAL_COST_UPD_OFF as i32 as u32 {
                if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                    crate::platform::ferrisma_assert_fail(
                        b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                            as *const core::ffi::c_char,
                        1623 as u32,
                        (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                            *b"prepare_enc_workers\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*(*thread_data_0).td).mv_costs_alloc =
                    aom_malloc(::core::mem::size_of::<MvCosts>() as usize) as *mut MvCosts;
                if ((*(*thread_data_0).td).mv_costs_alloc).is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate thread_data->td->mv_costs_alloc at %s:%d\0"
                                as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1623,
                        );
                    } else {
                        aom_internal_error(
                            (*cm).error,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate thread_data->td->mv_costs_alloc\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
                (*(*thread_data_0).td).mb.mv_costs = (*(*thread_data_0).td).mv_costs_alloc;
                *(*(*thread_data_0).td).mb.mv_costs = *(*cpi).td.mb.mv_costs;
            }
            if (*cpi).sf.intra_sf.dv_cost_upd_level as u32 != INTERNAL_COST_UPD_OFF as i32 as u32 {
                (*(*thread_data_0).td).mb.dv_costs = 0 as *mut IntraBCMVCosts;
                if av1_need_dv_costs(cpi) {
                    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                        crate::platform::ferrisma_assert_fail(
                            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                as *const core::ffi::c_char,
                            1635 as u32,
                            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                                *b"prepare_enc_workers\0",
                            ))
                            .as_ptr(),
                        );
                    } else {
                    };
                    (*(*thread_data_0).td).dv_costs_alloc =
                        aom_malloc(::core::mem::size_of::<IntraBCMVCosts>() as usize)
                            as *mut IntraBCMVCosts;
                    if ((*(*thread_data_0).td).dv_costs_alloc).is_null() {
                        if cfg!(debug_assertions) {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate thread_data->td->dv_costs_alloc at %s:%d\0"
                                    as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                1635,
                            );
                        } else {
                            aom_internal_error(
                                (*cm).error,
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate thread_data->td->dv_costs_alloc\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                    }
                    (*(*thread_data_0).td).mb.dv_costs = (*(*thread_data_0).td).dv_costs_alloc;
                    *(*(*thread_data_0).td).mb.dv_costs = *(*cpi).td.mb.dv_costs;
                }
            }
        }
        av1_alloc_mb_data(cpi, &raw mut (*(*thread_data_0).td).mb);
        av1_init_rtc_counters(&raw mut (*(*thread_data_0).td).mb);
        (*(*thread_data_0).td).mb.palette_pixels = 0;
        if (*(*thread_data_0).td).counts != &raw mut (*cpi).counts as *mut FRAME_COUNTS {
            *(*(*thread_data_0).td).counts = (*cpi).counts;
        }
        if i_0 > 0 {
            (*(*thread_data_0).td).mb.palette_buffer = (*(*thread_data_0).td).palette_buffer;
            (*(*thread_data_0).td).mb.comp_rd_buffer = (*(*thread_data_0).td).comp_rd_buffer;
            (*(*thread_data_0).td).mb.tmp_conv_dst = (*(*thread_data_0).td).tmp_conv_dst;
            (*(*thread_data_0).td).mb.upsample_pred = (*(*thread_data_0).td).upsample_pred;
            let mut j: i32 = 0;
            while j < 2 {
                (*(*thread_data_0).td).mb.tmp_pred_bufs[j as usize] =
                    (*(*thread_data_0).td).tmp_pred_bufs[j as usize];
                j += 1;
            }
            (*(*thread_data_0).td).mb.pixel_gradient_info =
                (*(*thread_data_0).td).pixel_gradient_info;
            (*(*thread_data_0).td).mb.src_var_info_of_4x4_sub_blocks =
                (*(*thread_data_0).td).src_var_info_of_4x4_sub_blocks;
            (*(*thread_data_0).td).mb.e_mbd.tmp_conv_dst = (*(*thread_data_0).td).mb.tmp_conv_dst;
            (*(*thread_data_0).td).mb.e_mbd.tmp_upsample_pred =
                (*(*thread_data_0).td).mb.upsample_pred;
            let mut j_0: i32 = 0;
            while j_0 < 2 {
                (*(*thread_data_0).td).mb.e_mbd.tmp_obmc_bufs[j_0 as usize] =
                    (*(*thread_data_0).td).mb.tmp_pred_bufs[j_0 as usize];
                j_0 += 1;
            }
        }
        i_0 -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn fp_prepare_enc_workers(
    cpi: *mut AV1_COMP,
    hook: AVxWorkerHook,
    num_workers: i32,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*mt_info).workers).offset(i as isize) as *mut AVxWorker;
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        (*worker).hook = hook;
        (*worker).data1 = thread_data as *mut core::ffi::c_void;
        (*worker).data2 = core::ptr::null_mut::<core::ffi::c_void>();
        (*thread_data).thread_id = i;
        (*thread_data).start = i;
        (*thread_data).cpi = cpi as *mut AV1_COMP;
        if i == 0 {
            (*thread_data).td = &raw mut (*cpi).td as *mut ThreadData;
        } else {
            (*thread_data).td = (*thread_data).original_td;
            (*(*thread_data).td).mb = (*cpi).td.mb;
        }
        av1_alloc_src_diff_buf(cm, &raw mut (*(*thread_data).td).mb);
        i -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn compute_num_enc_row_mt_workers(
    cm: *const AV1_COMMON,
    max_threads: i32,
) -> i32 {
    let mut tile_info: TileInfo = TileInfo {
        mi_row_start: 0,
        mi_row_end: 0,
        mi_col_start: 0,
        mi_col_end: 0,
        tile_row: 0,
        tile_col: 0,
    };
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let mut total_num_threads_row_mt: i32 = 0;
    let mut row: i32 = 0;
    while row < tile_rows {
        let mut col: i32 = 0;
        while col < tile_cols {
            av1_tile_init(&raw mut tile_info, cm as *const AV1Common, row, col);
            let num_sb_rows_in_tile: i32 =
                av1_get_sb_rows_in_tile(cm as *const AV1Common, &raw mut tile_info) as i32;
            let num_sb_cols_in_tile: i32 =
                av1_get_sb_cols_in_tile(cm as *const AV1Common, &raw mut tile_info) as i32;
            total_num_threads_row_mt += if (num_sb_cols_in_tile + 1 >> 1) < num_sb_rows_in_tile {
                num_sb_cols_in_tile + 1 >> 1
            } else {
                num_sb_rows_in_tile
            };
            col += 1;
        }
        row += 1;
    }
    return if max_threads < total_num_threads_row_mt {
        max_threads
    } else {
        total_num_threads_row_mt
    };
}
#[inline]
unsafe extern "C-unwind" fn compute_num_enc_tile_mt_workers(
    cm: *const AV1_COMMON,
    max_threads: i32,
) -> i32 {
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    return if max_threads < tile_cols * tile_rows {
        max_threads
    } else {
        tile_cols * tile_rows
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_max_num_workers"
)]
pub unsafe extern "C-unwind" fn av1_get_max_num_workers(cpi: *const AV1_COMP) -> i32 {
    let mut max_num_workers: i32 = 0;
    let mut i: i32 = MOD_FP as i32;
    while i < NUM_MT_MODULES as i32 {
        max_num_workers = if (*(*cpi).ppi).p_mt_info.num_mod_workers[i as usize] > max_num_workers {
            (*(*cpi).ppi).p_mt_info.num_mod_workers[i as usize]
        } else {
            max_num_workers
        };
        i += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(max_num_workers >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"max_num_workers >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1741 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_get_max_num_workers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return if max_num_workers < (*cpi).oxcf.max_threads {
        max_num_workers
    } else {
        (*cpi).oxcf.max_threads
    };
}
unsafe extern "C-unwind" fn compute_num_enc_workers(cpi: *const AV1_COMP, max_workers: i32) -> i32 {
    if max_workers <= 1 {
        return 1;
    }
    if (*cpi).oxcf.row_mt {
        return compute_num_enc_row_mt_workers(&(*cpi).common, max_workers);
    } else {
        return compute_num_enc_tile_mt_workers(&(*cpi).common, max_workers);
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_encode_tiles_mt")]
pub unsafe extern "C-unwind" fn av1_encode_tiles_mt(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let mut num_workers: i32 = (*mt_info).num_mod_workers[MOD_ENC as i32 as usize];
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).tile_data).is_null() || (*cpi).allocated_tiles == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->tile_data == NULL, cpi->allocated_tiles == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1761 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_encode_tiles_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*cpi).allocated_tiles != tile_cols * tile_rows {
        av1_alloc_tile_data(cpi as *mut AV1_COMP);
    }
    av1_init_tile_data(cpi as *mut AV1_COMP);
    num_workers = if num_workers < (*mt_info).num_workers {
        num_workers
    } else {
        (*mt_info).num_workers
    };
    prepare_enc_workers(cpi, Some(enc_worker_hook), num_workers);
    launch_workers(&raw mut (*cpi).mt_info, num_workers);
    sync_enc_workers(&raw mut (*cpi).mt_info, cm, num_workers);
    accumulate_counters_enc_workers(cpi, num_workers);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_accumulate_frame_counts"
)]
pub unsafe extern "C-unwind" fn av1_accumulate_frame_counts(
    acc_counts: *mut FRAME_COUNTS,
    counts: *const FRAME_COUNTS,
) {
    let acc: *mut u32 = acc_counts as *mut u32;
    let cnt: *const u32 = counts as *const u32;
    let n_counts: u32 = (::core::mem::size_of::<FRAME_COUNTS>() as usize)
        .wrapping_div(::core::mem::size_of::<u32>() as usize) as u32;
    let mut i: u32 = 0 as u32;
    while i < n_counts {
        let fresh1 = &raw mut *acc.offset(i as isize);
        *fresh1 = (*fresh1).wrapping_add(*cnt.offset(i as isize));
        i = i.wrapping_add(1);
    }
}
#[inline]
unsafe extern "C-unwind" fn compute_max_sb_rows_cols(
    cm: *const AV1_COMMON,
    max_sb_rows_in_tile: *mut i32,
    max_sb_cols_in_tile: *mut i32,
) {
    let tile_rows: i32 = (*cm).tiles.rows;
    let mib_size_log2: i32 = (*(*cm).seq_params).mib_size_log2;
    let num_mi_rows: i32 = (*cm).mi_params.mi_rows;
    let row_start_sb: *const i32 = ((*cm).tiles.row_start_sb).as_ptr();
    let mut row: i32 = 0;
    while row < tile_rows {
        let mi_row_start: i32 = *row_start_sb.offset(row as isize) << mib_size_log2;
        let mi_row_end: i32 =
            if *row_start_sb.offset((row + 1) as isize) << mib_size_log2 < num_mi_rows {
                *row_start_sb.offset((row + 1) as isize) << mib_size_log2
            } else {
                num_mi_rows
            };
        let num_sb_rows_in_tile: i32 =
            mi_row_end - mi_row_start + (1 << mib_size_log2) - 1 >> mib_size_log2;
        *max_sb_rows_in_tile = if *max_sb_rows_in_tile > num_sb_rows_in_tile {
            *max_sb_rows_in_tile
        } else {
            num_sb_rows_in_tile
        };
        row += 1;
    }
    let tile_cols: i32 = (*cm).tiles.cols;
    let num_mi_cols: i32 = (*cm).mi_params.mi_cols;
    let col_start_sb: *const i32 = ((*cm).tiles.col_start_sb).as_ptr();
    let mut col: i32 = 0;
    while col < tile_cols {
        let mi_col_start: i32 = *col_start_sb.offset(col as isize) << mib_size_log2;
        let mi_col_end: i32 =
            if *col_start_sb.offset((col + 1) as isize) << mib_size_log2 < num_mi_cols {
                *col_start_sb.offset((col + 1) as isize) << mib_size_log2
            } else {
                num_mi_cols
            };
        let num_sb_cols_in_tile: i32 =
            mi_col_end - mi_col_start + (1 << mib_size_log2) - 1 >> mib_size_log2;
        *max_sb_cols_in_tile = if *max_sb_cols_in_tile > num_sb_cols_in_tile {
            *max_sb_cols_in_tile
        } else {
            num_sb_cols_in_tile
        };
        col += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fp_compute_num_enc_workers"
)]
pub unsafe extern "C-unwind" fn av1_fp_compute_num_enc_workers(cpi: *mut AV1_COMP) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let mut total_num_threads_row_mt: i32 = 0;
    let mut tile_info: TileInfo = TileInfo {
        mi_row_start: 0,
        mi_row_end: 0,
        mi_col_start: 0,
        mi_col_end: 0,
        tile_row: 0,
        tile_col: 0,
    };
    if (*cpi).oxcf.max_threads <= 1 {
        return 1;
    }
    let mut row: i32 = 0;
    while row < tile_rows {
        let mut col: i32 = 0;
        while col < tile_cols {
            av1_tile_init(&raw mut tile_info, cm, row, col);
            let num_mb_rows_in_tile: i32 =
                av1_get_unit_rows_in_tile(&raw mut tile_info, (*cpi).fp_block_size) as i32;
            let num_mb_cols_in_tile: i32 =
                av1_get_unit_cols_in_tile(&raw mut tile_info, (*cpi).fp_block_size) as i32;
            total_num_threads_row_mt += if (num_mb_cols_in_tile + 1 >> 1) < num_mb_rows_in_tile {
                num_mb_cols_in_tile + 1 >> 1
            } else {
                num_mb_rows_in_tile
            };
            col += 1;
        }
        row += 1;
    }
    return if (*cpi).oxcf.max_threads < total_num_threads_row_mt {
        (*cpi).oxcf.max_threads
    } else {
        total_num_threads_row_mt
    };
}
#[inline]
unsafe extern "C-unwind" fn fp_compute_max_mb_rows(
    cm: *const AV1_COMMON,
    fp_block_size: BLOCK_SIZE,
) -> i32 {
    let tile_rows: i32 = (*cm).tiles.rows;
    let unit_height_log2: i32 = mi_size_high_log2[fp_block_size as usize] as i32;
    let mib_size_log2: i32 = (*(*cm).seq_params).mib_size_log2;
    let num_mi_rows: i32 = (*cm).mi_params.mi_rows;
    let row_start_sb: *const i32 = ((*cm).tiles.row_start_sb).as_ptr();
    let mut max_mb_rows: i32 = 0;
    let mut row: i32 = 0;
    while row < tile_rows {
        let mi_row_start: i32 = *row_start_sb.offset(row as isize) << mib_size_log2;
        let mi_row_end: i32 =
            if *row_start_sb.offset((row + 1) as isize) << mib_size_log2 < num_mi_rows {
                *row_start_sb.offset((row + 1) as isize) << mib_size_log2
            } else {
                num_mi_rows
            };
        let num_mb_rows_in_tile: i32 =
            mi_row_end - mi_row_start + (1 << unit_height_log2) - 1 >> unit_height_log2;
        max_mb_rows = if max_mb_rows > num_mb_rows_in_tile {
            max_mb_rows
        } else {
            num_mb_rows_in_tile
        };
        row += 1;
    }
    return max_mb_rows;
}
unsafe extern "C-unwind" fn lpf_pipeline_mt_init(cpi: *mut AV1_COMP, num_workers: i32) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let use_loopfilter: i32 = is_loopfilter_used(cm) as i32;
    let use_superres: i32 = av1_superres_scaled(cm) as i32;
    let use_cdef: i32 = is_cdef_used(cm) as i32;
    let use_restoration: i32 = is_restoration_used(cm) as i32;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let xd: *mut MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let skip_apply_postproc_filters: u32 = derive_skip_apply_postproc_filters(
        cpi,
        use_loopfilter,
        use_cdef,
        use_superres,
        use_restoration,
    ) as u32;
    (*mt_info).pipeline_lpf_mt_with_enc = ((*cpi).oxcf.mode as i32 == REALTIME as i32
        && (*cpi).oxcf.speed >= 5
        && (*cpi).sf.lpf_sf.lpf_pick as i32 == LPF_PICK_FROM_Q as i32
        && (*cpi).oxcf.algo_cfg.loopfilter_control as u32 != LOOPFILTER_SELECTIVELY as i32 as u32
        && (*(*cpi).ppi).rtc_ref.non_reference_frame == 0
        && !(*cm).features.allow_intrabc
        && skip_apply_postproc_filters & SKIP_APPLY_LOOPFILTER as i32 as u32 == 0 as u32)
        as i32;
    if (*mt_info).pipeline_lpf_mt_with_enc == 0 {
        return;
    }
    set_postproc_filter_default_params(cm);
    if use_loopfilter == 0 {
        return;
    }
    let method: LPF_PICK_METHOD = (*cpi).sf.lpf_sf.lpf_pick;
    if cfg!(debug_assertions) as i32 != 0 && !(method as i32 == LPF_PICK_FROM_Q as i32) {
        crate::platform::ferrisma_assert_fail(
            b"method == LPF_PICK_FROM_Q\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1895 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"lpf_pipeline_mt_init\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*cpi).oxcf.algo_cfg.loopfilter_control as u32 != LOOPFILTER_SELECTIVELY as i32 as u32)
    {
        crate::platform::ferrisma_assert_fail(
            b"cpi->oxcf.algo_cfg.loopfilter_control != LOOPFILTER_SELECTIVELY\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1896 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"lpf_pipeline_mt_init\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    av1_pick_filter_level((*cpi).source, cpi as *mut AV1_COMP, method);
    let lf: *mut loopfilter = &raw mut (*cm).lf;
    let plane_start: i32 = 0;
    let plane_end: i32 = av1_num_planes(cm) as i32;
    let mut planes_to_lf: [i32; 3] = [0; 3];
    if lpf_mt_with_enc_enabled(
        (*cpi).mt_info.pipeline_lpf_mt_with_enc,
        ((*lf).filter_level).as_mut_ptr() as *const i32,
    ) {
        set_planes_to_loop_filter(lf, planes_to_lf.as_mut_ptr(), plane_start, plane_end);
        let lpf_opt_level: i32 = get_lpf_opt_level(&raw mut (*cpi).sf);
        if cfg!(debug_assertions) as i32 != 0 && !(lpf_opt_level == 2) {
            crate::platform::ferrisma_assert_fail(
                b"lpf_opt_level == 2\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                1908 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"lpf_pipeline_mt_init\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let start_mi_row: i32 = 0;
        let end_mi_row: i32 = start_mi_row + (*cm).mi_params.mi_rows;
        av1_loop_filter_frame_init(cm as *mut AV1Common, plane_start, plane_end);
        if cfg!(debug_assertions) as i32 != 0
            && !((*mt_info).num_mod_workers[MOD_ENC as i32 as usize]
                == (*mt_info).num_mod_workers[MOD_LPF as i32 as usize])
        {
            crate::platform::ferrisma_assert_fail(
                b"mt_info->num_mod_workers[MOD_ENC] == mt_info->num_mod_workers[MOD_LPF]\0"
                    as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                1916 as u32,
                (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                    *b"lpf_pipeline_mt_init\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        loop_filter_frame_mt_init(
            cm,
            start_mi_row,
            end_mi_row,
            planes_to_lf.as_mut_ptr() as *const i32,
            (*mt_info).num_mod_workers[MOD_LPF as i32 as usize],
            &raw mut (*mt_info).lf_row_sync,
            lpf_opt_level,
            (*(*cm).seq_params).mib_size_log2,
        );
        let mut i: i32 = num_workers - 1;
        while i >= 0 {
            let thread_data: *mut EncWorkerData =
                &raw mut *((*mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
            (*thread_data).lf_sync = &raw mut (*mt_info).lf_row_sync;
            (*thread_data).lf_data = &raw mut *((*(*thread_data).lf_sync).lfdata).offset(i as isize)
                as *mut LFWorkerData;
            loop_filter_data_reset(
                (*thread_data).lf_data,
                &raw mut (*(*cm).cur_frame).buf,
                cm as *mut AV1Common,
                xd,
            );
            i -= 1;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_encode_tiles_row_mt"
)]
pub unsafe extern "C-unwind" fn av1_encode_tiles_row_mt(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*mt_info).enc_row_mt;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let sb_rows_in_frame: i32 = get_sb_rows_in_frame(cm) as i32;
    let thread_id_to_tile_id: *mut i32 = ((*enc_row_mt).thread_id_to_tile_id).as_mut_ptr();
    let mut max_sb_rows_in_tile: i32 = 0;
    let mut max_sb_cols_in_tile: i32 = 0;
    let mut num_workers: i32 = (*mt_info).num_mod_workers[MOD_ENC as i32 as usize];
    compute_max_sb_rows_cols(
        cm,
        &raw mut max_sb_rows_in_tile,
        &raw mut max_sb_cols_in_tile,
    );
    let alloc_row_mt_mem: bool = (*enc_row_mt).allocated_tile_cols != tile_cols
        || (*enc_row_mt).allocated_tile_rows != tile_rows
        || (*enc_row_mt).allocated_rows != max_sb_rows_in_tile
        || (*enc_row_mt).allocated_cols != max_sb_cols_in_tile - 1
        || (*enc_row_mt).allocated_sb_rows != sb_rows_in_frame;
    let alloc_tile_data: bool = (*cpi).allocated_tiles != tile_cols * tile_rows;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).tile_data).is_null() || alloc_tile_data as i32 != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->tile_data == NULL, alloc_tile_data)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1952 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_encode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).tile_data).is_null() || (*cpi).allocated_tiles == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->tile_data == NULL, cpi->allocated_tiles == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1953 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_encode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if alloc_tile_data {
        av1_alloc_tile_data(cpi as *mut AV1_COMP);
    }
    if cfg!(debug_assertions) as i32 != 0 && !(!alloc_tile_data || alloc_row_mt_mem as i32 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(alloc_tile_data, alloc_row_mt_mem)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            1958 as u32,
            (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                *b"av1_encode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if alloc_row_mt_mem {
        row_mt_mem_alloc(
            cpi,
            max_sb_rows_in_tile,
            max_sb_cols_in_tile,
            (*cpi).oxcf.algo_cfg.cdf_update_mode as i32,
        );
    }
    num_workers = if num_workers < (*mt_info).num_workers {
        num_workers
    } else {
        (*mt_info).num_workers
    };
    lpf_pipeline_mt_init(cpi, num_workers);
    av1_init_tile_data(cpi as *mut AV1_COMP);
    memset(
        thread_id_to_tile_id as *mut core::ffi::c_void,
        -1,
        (::core::mem::size_of::<i32>() as usize).wrapping_mul(MAX_NUM_THREADS as usize),
    );
    memset(
        (*enc_row_mt).num_tile_cols_done as *mut core::ffi::c_void,
        0,
        (::core::mem::size_of::<i32>() as usize).wrapping_mul(sb_rows_in_frame as usize),
    );
    (*enc_row_mt).row_mt_exit = 0 != 0;
    let mut tile_row: i32 = 0;
    while tile_row < tile_rows {
        let mut tile_col: i32 = 0;
        while tile_col < tile_cols {
            let tile_index: i32 = tile_row * tile_cols + tile_col;
            let this_tile: *mut TileDataEnc =
                &raw mut *((*cpi).tile_data).offset(tile_index as isize) as *mut TileDataEnc;
            let row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*this_tile).row_mt_sync;
            memset(
                (*row_mt_sync).num_finished_cols as *mut core::ffi::c_void,
                -1,
                (::core::mem::size_of::<i32>() as usize).wrapping_mul(max_sb_rows_in_tile as usize),
            );
            (*row_mt_sync).next_mi_row = (*this_tile).tile_info.mi_row_start;
            (*row_mt_sync).num_threads_working = 0;
            (*row_mt_sync).intrabc_extra_top_right_sb_delay =
                av1_get_intrabc_extra_top_right_sb_delay(cm);
            av1_inter_mode_data_init(this_tile as *mut TileDataEnc);
            av1_zero_above_context(
                cm,
                &raw mut (*cpi).td.mb.e_mbd,
                (*this_tile).tile_info.mi_col_start,
                (*this_tile).tile_info.mi_col_end,
                tile_row,
            );
            tile_col += 1;
        }
        tile_row += 1;
    }
    assign_tile_to_thread(thread_id_to_tile_id, tile_cols * tile_rows, num_workers);
    prepare_enc_workers(cpi, Some(enc_row_mt_worker_hook), num_workers);
    launch_workers(&raw mut (*cpi).mt_info, num_workers);
    sync_enc_workers(&raw mut (*cpi).mt_info, cm, num_workers);
    if (*cm).delta_q_info.delta_lf_present_flag != 0 {
        update_delta_lf_for_row_mt(cpi);
    }
    accumulate_counters_enc_workers(cpi, num_workers);
}
unsafe extern "C-unwind" fn dealloc_thread_data_src_diff_buf(cpi: *mut AV1_COMP, num_workers: i32) {
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let thread_data: *mut EncWorkerData =
            &raw mut *((*cpi).mt_info.tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        if (*thread_data).td != &raw mut (*cpi).td as *mut ThreadData {
            av1_dealloc_src_diff_buf(
                &raw mut (*(*thread_data).td).mb,
                av1_num_planes(&raw mut (*cpi).common),
            );
        }
        i -= 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_fp_encode_tiles_row_mt"
)]
pub unsafe extern "C-unwind" fn av1_fp_encode_tiles_row_mt(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*mt_info).enc_row_mt;
    let tile_cols: i32 = (*cm).tiles.cols;
    let tile_rows: i32 = (*cm).tiles.rows;
    let thread_id_to_tile_id: *mut i32 = ((*enc_row_mt).thread_id_to_tile_id).as_mut_ptr();
    let mut num_workers: i32 = 0;
    let mut max_mb_rows: i32 = 0;
    max_mb_rows = fp_compute_max_mb_rows(cm, (*cpi).fp_block_size);
    let alloc_row_mt_mem: bool = (*enc_row_mt).allocated_tile_cols != tile_cols
        || (*enc_row_mt).allocated_tile_rows != tile_rows
        || (*enc_row_mt).allocated_rows != max_mb_rows;
    let alloc_tile_data: bool = (*cpi).allocated_tiles != tile_cols * tile_rows;
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).tile_data).is_null() || alloc_tile_data as i32 != 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->tile_data == NULL, alloc_tile_data)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2031 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_fp_encode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!((*cpi).tile_data).is_null() || (*cpi).allocated_tiles == 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(cpi->tile_data == NULL, cpi->allocated_tiles == 0)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2032 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_fp_encode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if alloc_tile_data {
        av1_alloc_tile_data(cpi as *mut AV1_COMP);
    }
    if cfg!(debug_assertions) as i32 != 0 && !(!alloc_tile_data || alloc_row_mt_mem as i32 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(alloc_tile_data, alloc_row_mt_mem)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2037 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_fp_encode_tiles_row_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if alloc_row_mt_mem {
        row_mt_mem_alloc(cpi, max_mb_rows, -1, 0);
    }
    av1_init_tile_data(cpi as *mut AV1_COMP);
    if (*mt_info).num_mod_workers[MOD_FP as i32 as usize] == 0 {
        num_workers = av1_fp_compute_num_enc_workers(cpi);
    } else {
        num_workers = (*mt_info).num_mod_workers[MOD_FP as i32 as usize];
    }
    memset(
        thread_id_to_tile_id as *mut core::ffi::c_void,
        -1,
        (::core::mem::size_of::<i32>() as usize).wrapping_mul(MAX_NUM_THREADS as usize),
    );
    (*enc_row_mt).firstpass_mt_exit = 0 != 0;
    let mut tile_row: i32 = 0;
    while tile_row < tile_rows {
        let mut tile_col: i32 = 0;
        while tile_col < tile_cols {
            let tile_index: i32 = tile_row * tile_cols + tile_col;
            let this_tile: *mut TileDataEnc =
                &raw mut *((*cpi).tile_data).offset(tile_index as isize) as *mut TileDataEnc;
            let row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*this_tile).row_mt_sync;
            memset(
                (*row_mt_sync).num_finished_cols as *mut core::ffi::c_void,
                -1,
                (::core::mem::size_of::<i32>() as usize).wrapping_mul(max_mb_rows as usize),
            );
            (*row_mt_sync).next_mi_row = (*this_tile).tile_info.mi_row_start;
            (*row_mt_sync).num_threads_working = 0;
            (*row_mt_sync).intrabc_extra_top_right_sb_delay = 0;
            tile_col += 1;
        }
        tile_row += 1;
    }
    num_workers = if num_workers < (*mt_info).num_workers {
        num_workers
    } else {
        (*mt_info).num_workers
    };
    assign_tile_to_thread(thread_id_to_tile_id, tile_cols * tile_rows, num_workers);
    fp_prepare_enc_workers(cpi, Some(fp_enc_row_mt_worker_hook), num_workers);
    launch_workers(&raw mut (*cpi).mt_info, num_workers);
    sync_enc_workers(&raw mut (*cpi).mt_info, cm, num_workers);
    dealloc_thread_data_src_diff_buf(cpi, num_workers);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tpl_row_mt_sync_read_dummy"
)]
pub extern "C-unwind" fn av1_tpl_row_mt_sync_read_dummy(
    tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
    r: i32,
    c: i32,
) {
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tpl_row_mt_sync_write_dummy"
)]
pub extern "C-unwind" fn av1_tpl_row_mt_sync_write_dummy(
    tpl_mt_sync: *mut AV1TplRowMultiThreadSync,
    r: i32,
    c: i32,
    cols: i32,
) {
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tpl_row_mt_sync_read"
)]
pub unsafe extern "C-unwind" fn av1_tpl_row_mt_sync_read(
    tpl_row_mt_sync: *mut AV1TplRowMultiThreadSync,
    r: i32,
    c: i32,
) {
    let nsync: i32 = (*tpl_row_mt_sync).sync_range;
    if r != 0 {
        let mutex: *mut pthread_mutex_t =
            &raw mut *((*tpl_row_mt_sync).mutex_).offset((r - 1) as isize) as *mut pthread_mutex_t;
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(mutex));
        while c > *((*tpl_row_mt_sync).num_finished_cols).offset((r - 1) as isize) - nsync {
            crate::platform::sync_op(crate::platform::SyncOp::CondWait(
                &raw mut *((*tpl_row_mt_sync).cond_).offset((r - 1) as isize),
                mutex,
            ));
        }
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(mutex));
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tpl_row_mt_sync_write"
)]
pub unsafe extern "C-unwind" fn av1_tpl_row_mt_sync_write(
    tpl_row_mt_sync: *mut AV1TplRowMultiThreadSync,
    r: i32,
    c: i32,
    cols: i32,
) {
    let nsync: i32 = (*tpl_row_mt_sync).sync_range;
    let mut cur: i32 = 0;
    let mut sig: i32 = 1;
    if c < cols - 1 {
        cur = c;
        if c % nsync != 0 {
            sig = 0;
        }
    } else {
        cur = cols + nsync;
    }
    if sig != 0 {
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
            &raw mut *((*tpl_row_mt_sync).mutex_).offset(r as isize),
        ));
        *((*tpl_row_mt_sync).num_finished_cols).offset(r as isize) =
            if *((*tpl_row_mt_sync).num_finished_cols).offset(r as isize) > cur {
                *((*tpl_row_mt_sync).num_finished_cols).offset(r as isize)
            } else {
                cur
            };
        crate::platform::sync_op(crate::platform::SyncOp::CondSignal(
            &raw mut *((*tpl_row_mt_sync).cond_).offset(r as isize),
        ));
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
            &raw mut *((*tpl_row_mt_sync).mutex_).offset(r as isize),
        ));
    }
}
#[inline]
unsafe extern "C-unwind" fn set_mode_estimation_done(cpi: *mut AV1_COMP) {
    let mi_params: *const CommonModeInfoParams = &raw mut (*cpi).common.mi_params;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let bsize: BLOCK_SIZE =
        convert_length_to_bsize((*(*cpi).ppi).tpl_data.tpl_bsize_1d as i32) as BLOCK_SIZE;
    let mi_height: i32 = mi_size_high[bsize as usize] as i32;
    let tpl_row_mt: *mut AV1TplRowMultiThreadInfo = &raw mut (*cpi).mt_info.tpl_row_mt;
    let tplb_cols_in_tile: i32 = (*mi_params).mi_cols
        + (1 << mi_size_wide_log2[bsize as usize] as i32 >> 1)
        >> mi_size_wide_log2[bsize as usize] as i32;
    let mut mi_row: i32 = 0;
    let mut tplb_row: i32 = 0;
    while mi_row < (*mi_params).mi_rows {
        (Some(((*tpl_row_mt).sync_write_ptr).expect("non-null function pointer")))
            .expect("non-null function pointer")(
            &raw mut (*tpl_data).tpl_mt_sync,
            tplb_row,
            tplb_cols_in_tile - 1,
            tplb_cols_in_tile,
        );
        mi_row += mi_height;
        tplb_row += 1;
    }
}
unsafe extern "C-unwind" fn tpl_worker_hook(
    arg1: *mut core::ffi::c_void,
    unused: *mut core::ffi::c_void,
) -> i32 {
    let thread_data: *mut EncWorkerData = arg1 as *mut EncWorkerData;
    let cpi: *mut AV1_COMP = (*thread_data).cpi as *mut AV1_COMP;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let x: *mut MACROBLOCK = &raw mut (*(*thread_data).td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let tpl_txfm_stats: *mut TplTxfmStats = &raw mut (*(*thread_data).td).tpl_txfm_stats;
    let tpl_tmp_buffers: *mut TplBuffers = &raw mut (*(*thread_data).td).tpl_tmp_buffers;
    let mi_params: *mut CommonModeInfoParams = &raw mut (*cm).mi_params;
    let num_active_workers: i32 = (*(*cpi).ppi).tpl_data.tpl_mt_sync.num_threads_working;
    let error_info: *mut aom_internal_error_info = &raw mut (*thread_data).error_info;
    (*xd).error_info = error_info;
    let tpl_row_mt: *mut AV1TplRowMultiThreadInfo = &raw mut (*cpi).mt_info.tpl_row_mt;
    let tpl_error_mutex_: *mut pthread_mutex_t = (*tpl_row_mt).mutex_;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            let bsize: BLOCK_SIZE =
                convert_length_to_bsize((*(*cpi).ppi).tpl_data.tpl_bsize_1d as i32);
            let tx_size: TX_SIZE = max_txsize_lookup[bsize as usize];
            let mi_height: i32 = mi_size_high[bsize as usize] as i32;
            av1_init_tpl_txfm_stats(tpl_txfm_stats);
            let mut mi_row: i32 = (*thread_data).start * mi_height;
            while mi_row < (*mi_params).mi_rows {
                av1_set_mv_row_limits(
                    mi_params,
                    &raw mut (*x).mv_limits,
                    mi_row,
                    mi_height,
                    (*cpi).oxcf.border_in_pixels,
                );
                (*xd).mb_to_top_edge = -(mi_row * (1 << 2) * 8);
                (*xd).mb_to_bottom_edge =
                    ((*mi_params).mi_rows - mi_height - mi_row) * (1 << 2) * 8;
                av1_mc_flow_dispenser_row(
                    cpi as *mut AV1_COMP,
                    tpl_txfm_stats,
                    tpl_tmp_buffers,
                    x,
                    mi_row,
                    bsize,
                    tx_size,
                );
                mi_row += num_active_workers * mi_height;
            }
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(tpl_error_mutex_));
                (*tpl_row_mt).tpl_mt_exit = 1 != 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(tpl_error_mutex_));
                set_mode_estimation_done(cpi);
                return 0;
            }
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tpl_dealloc")]
pub unsafe extern "C-unwind" fn av1_tpl_dealloc(tpl_sync: *mut AV1TplRowMultiThreadSync) {
    if cfg!(debug_assertions) as i32 != 0 && tpl_sync.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"tpl_sync != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2234 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"av1_tpl_dealloc\0"))
                .as_ptr(),
        );
    } else {
    };
    if !((*tpl_sync).mutex_).is_null() {
        let mut i: i32 = 0;
        while i < (*tpl_sync).rows {
            crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                &raw mut *((*tpl_sync).mutex_).offset(i as isize),
            ));
            i += 1;
        }
        aom_free((*tpl_sync).mutex_ as *mut core::ffi::c_void);
    }
    if !((*tpl_sync).cond_).is_null() {
        let mut i_0: i32 = 0;
        while i_0 < (*tpl_sync).rows {
            crate::platform::sync_op(crate::platform::SyncOp::CondDestroy(
                &raw mut *((*tpl_sync).cond_).offset(i_0 as isize),
            ));
            i_0 += 1;
        }
        aom_free((*tpl_sync).cond_ as *mut core::ffi::c_void);
    }
    aom_free((*tpl_sync).num_finished_cols as *mut core::ffi::c_void);
    memset(
        tpl_sync as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<AV1TplRowMultiThreadSync>() as usize,
    );
}
unsafe extern "C-unwind" fn av1_tpl_alloc(
    tpl_sync: *mut AV1TplRowMultiThreadSync,
    cm: *mut AV1_COMMON,
    mb_rows: i32,
) {
    (*tpl_sync).rows = mb_rows;
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2262 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_tpl_alloc\0"))
                .as_ptr(),
        );
    } else {
    };
    (*tpl_sync).mutex_ = aom_malloc(
        (::core::mem::size_of::<pthread_mutex_t>() as usize).wrapping_mul(mb_rows as usize),
    ) as *mut pthread_mutex_t;
    if ((*tpl_sync).mutex_).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_sync->mutex_ at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                2262,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_sync->mutex_\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if !((*tpl_sync).mutex_).is_null() {
        let mut i: i32 = 0;
        while i < mb_rows {
            crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                &raw mut *((*tpl_sync).mutex_).offset(i as isize),
                0 as *const pthread_mutexattr_t,
            ));
            i += 1;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2269 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_tpl_alloc\0"))
                .as_ptr(),
        );
    } else {
    };
    (*tpl_sync).cond_ = aom_malloc(
        (::core::mem::size_of::<pthread_cond_t>() as usize).wrapping_mul(mb_rows as usize),
    ) as *mut pthread_cond_t;
    if ((*tpl_sync).cond_).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_sync->cond_ at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                2269,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_sync->cond_\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if !((*tpl_sync).cond_).is_null() {
        let mut i_0: i32 = 0;
        while i_0 < mb_rows {
            crate::platform::sync_op(crate::platform::SyncOp::CondInit(
                &raw mut *((*tpl_sync).cond_).offset(i_0 as isize),
                0 as *const pthread_condattr_t,
            ));
            i_0 += 1;
        }
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2277 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"av1_tpl_alloc\0"))
                .as_ptr(),
        );
    } else {
    };
    (*tpl_sync).num_finished_cols =
        aom_malloc((::core::mem::size_of::<i32>() as usize).wrapping_mul(mb_rows as usize))
            as *mut i32;
    if ((*tpl_sync).num_finished_cols).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_sync->num_finished_cols at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                2277,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate tpl_sync->num_finished_cols\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    (*tpl_sync).sync_range = 1;
}
#[inline]
unsafe extern "C-unwind" fn prepare_tpl_workers(
    cpi: *mut AV1_COMP,
    hook: AVxWorkerHook,
    num_workers: i32,
) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*mt_info).workers).offset(i as isize) as *mut AVxWorker;
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        (*worker).hook = hook;
        (*worker).data1 = thread_data as *mut core::ffi::c_void;
        (*worker).data2 = core::ptr::null_mut::<core::ffi::c_void>();
        (*thread_data).thread_id = i;
        (*thread_data).start = i;
        (*thread_data).cpi = cpi as *mut AV1_COMP;
        if i == 0 {
            (*thread_data).td = &raw mut (*cpi).td as *mut ThreadData;
        } else {
            (*thread_data).td = (*thread_data).original_td;
        }
        if (*thread_data).td != &raw mut (*cpi).td as *mut ThreadData {
            (*(*thread_data).td).mb = (*cpi).td.mb;
            av1_init_obmc_buffer(&raw mut (*(*thread_data).td).mb.obmc_buffer);
            if !tpl_alloc_temp_buffers(
                &raw mut (*(*thread_data).td).tpl_tmp_buffers,
                (*(*cpi).ppi).tpl_data.tpl_bsize_1d,
            ) {
                aom_internal_error(
                    (*cpi).common.error,
                    AOM_CODEC_MEM_ERROR,
                    b"Error allocating tpl data\0" as *const u8 as *const core::ffi::c_char,
                );
            }
            (*(*thread_data).td).mb.tmp_conv_dst = (*(*thread_data).td).tmp_conv_dst;
            (*(*thread_data).td).mb.e_mbd.tmp_conv_dst = (*(*thread_data).td).mb.tmp_conv_dst;
            (*(*thread_data).td).mb.upsample_pred = (*(*thread_data).td).upsample_pred;
            (*(*thread_data).td).mb.e_mbd.tmp_upsample_pred = (*(*thread_data).td).mb.upsample_pred;
        }
        i -= 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_mc_flow_dispenser_mt"
)]
pub unsafe extern "C-unwind" fn av1_mc_flow_dispenser_mt(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mi_params: *mut CommonModeInfoParams = &raw mut (*cm).mi_params;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let tpl_data: *mut TplParams = &raw mut (*(*cpi).ppi).tpl_data;
    let tpl_sync: *mut AV1TplRowMultiThreadSync = &raw mut (*tpl_data).tpl_mt_sync;
    let mb_rows: i32 = (*mi_params).mb_rows;
    let num_workers: i32 =
        if (*mt_info).num_mod_workers[MOD_TPL as i32 as usize] < (*mt_info).num_workers {
            (*mt_info).num_mod_workers[MOD_TPL as i32 as usize]
        } else {
            (*mt_info).num_workers
        };
    if mb_rows != (*tpl_sync).rows {
        av1_tpl_dealloc(tpl_sync);
        av1_tpl_alloc(tpl_sync, cm, mb_rows);
    }
    (*tpl_sync).num_threads_working = num_workers;
    (*mt_info).tpl_row_mt.tpl_mt_exit = 0 != 0;
    memset(
        (*tpl_sync).num_finished_cols as *mut core::ffi::c_void,
        -1,
        (::core::mem::size_of::<i32>() as usize).wrapping_mul(mb_rows as usize),
    );
    prepare_tpl_workers(cpi, Some(tpl_worker_hook), num_workers);
    launch_workers(&raw mut (*cpi).mt_info, num_workers);
    sync_enc_workers(&raw mut (*cpi).mt_info, cm, num_workers);
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
        if td != &raw mut (*cpi).td as *mut ThreadData {
            tpl_dealloc_temp_buffers(&raw mut (*td).tpl_tmp_buffers);
        }
        i -= 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_tf_mt_dealloc")]
pub unsafe extern "C-unwind" fn av1_tf_mt_dealloc(tf_sync: *mut AV1TemporalFilterSync) {
    if cfg!(debug_assertions) as i32 != 0 && tf_sync.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"tf_sync != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2382 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"av1_tf_mt_dealloc\0"))
                .as_ptr(),
        );
    } else {
    };
    if !((*tf_sync).mutex_).is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy((*tf_sync).mutex_));
        aom_free((*tf_sync).mutex_ as *mut core::ffi::c_void);
    }
    (*tf_sync).next_tf_row = 0;
}
#[inline]
unsafe extern "C-unwind" fn tf_get_next_job(
    tf_mt_sync: *mut AV1TemporalFilterSync,
    current_mb_row: *mut i32,
    mb_rows: i32,
) -> i32 {
    let mut do_next_row: i32 = 0;
    let tf_mutex_: *mut pthread_mutex_t = (*tf_mt_sync).mutex_;
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(tf_mutex_));
    if !(*tf_mt_sync).tf_mt_exit && (*tf_mt_sync).next_tf_row < mb_rows {
        *current_mb_row = (*tf_mt_sync).next_tf_row;
        (*tf_mt_sync).next_tf_row += 1;
        do_next_row = 1;
    }
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(tf_mutex_));
    return do_next_row;
}
unsafe extern "C-unwind" fn tf_worker_hook(
    arg1: *mut core::ffi::c_void,
    unused: *mut core::ffi::c_void,
) -> i32 {
    let thread_data: *mut EncWorkerData = arg1 as *mut EncWorkerData;
    let cpi: *mut AV1_COMP = (*thread_data).cpi as *mut AV1_COMP;
    let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
    let tf_ctx: *mut TemporalFilterCtx = &raw mut (*cpi).tf_ctx;
    let tf_sync: *mut AV1TemporalFilterSync = &raw mut (*cpi).mt_info.tf_sync;
    let scale: *const scale_factors = &raw mut (*cpi).tf_ctx.sf;
    let tf_mutex_: *mut pthread_mutex_t = (*tf_sync).mutex_;
    let xd: *mut MACROBLOCKD = &raw mut (*(*thread_data).td).mb.e_mbd;
    let error_info: *mut aom_internal_error_info = &raw mut (*thread_data).error_info;
    (*xd).error_info = error_info;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            let num_planes: i32 = av1_num_planes(&raw mut (*cpi).common) as i32;
            if cfg!(debug_assertions) as i32 != 0 && !(num_planes >= 1 && num_planes <= 3) {
                crate::platform::ferrisma_assert_fail(
                    b"num_planes >= 1 && num_planes <= MAX_MB_PLANE\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    2444 as u32,
                    (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(
                        *b"tf_worker_hook\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let mbd: *mut MACROBLOCKD = &raw mut (*td).mb.e_mbd;
            let mut input_buffer: [*mut u8; 3] = [0 as *mut u8; 3];
            let mut input_mb_mode_info: *mut *mut MB_MODE_INFO = 0 as *mut *mut MB_MODE_INFO;
            tf_save_state(
                mbd,
                &raw mut input_mb_mode_info,
                input_buffer.as_mut_ptr(),
                num_planes,
            );
            tf_setup_macroblockd(mbd, &raw mut (*td).tf_data, scale);
            let mut current_mb_row: i32 = -1;
            while tf_get_next_job(tf_sync, &raw mut current_mb_row, (*tf_ctx).mb_rows) != 0 {
                av1_tf_do_filtering_row(
                    cpi as *mut AV1_COMP,
                    td as *mut ThreadData,
                    current_mb_row,
                );
            }
            tf_restore_state(
                mbd,
                input_mb_mode_info,
                input_buffer.as_mut_ptr(),
                num_planes,
            );
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(tf_mutex_));
                (*tf_sync).tf_mt_exit = 1 != 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(tf_mutex_));
                return 0;
            }
        }
    }
}
unsafe extern "C-unwind" fn prepare_tf_workers(
    cpi: *mut AV1_COMP,
    hook: AVxWorkerHook,
    num_workers: i32,
    is_highbitdepth: i32,
) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    (*mt_info).tf_sync.next_tf_row = 0;
    (*mt_info).tf_sync.tf_mt_exit = 0 != 0;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*mt_info).workers).offset(i as isize) as *mut AVxWorker;
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        (*worker).hook = hook;
        (*worker).data1 = thread_data as *mut core::ffi::c_void;
        (*worker).data2 = core::ptr::null_mut::<core::ffi::c_void>();
        (*thread_data).thread_id = i;
        (*thread_data).start = i;
        (*thread_data).cpi = cpi as *mut AV1_COMP;
        if i == 0 {
            (*thread_data).td = &raw mut (*cpi).td as *mut ThreadData;
        } else {
            (*thread_data).td = (*thread_data).original_td;
        }
        if (*thread_data).td != &raw mut (*cpi).td as *mut ThreadData {
            (*(*thread_data).td).mb = (*cpi).td.mb;
            av1_init_obmc_buffer(&raw mut (*(*thread_data).td).mb.obmc_buffer);
            if !tf_alloc_and_reset_data(
                &raw mut (*(*thread_data).td).tf_data,
                (*cpi).tf_ctx.num_pels,
                is_highbitdepth,
            ) {
                aom_internal_error(
                    (*cpi).common.error,
                    AOM_CODEC_MEM_ERROR,
                    b"Error allocating temporal filter data\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
            (*(*thread_data).td).mb.upsample_pred = (*(*thread_data).td).upsample_pred;
            (*(*thread_data).td).mb.e_mbd.tmp_upsample_pred = (*(*thread_data).td).mb.upsample_pred;
        }
        i -= 1;
    }
}
unsafe extern "C-unwind" fn tf_dealloc_thread_data(
    cpi: *mut AV1_COMP,
    num_workers: i32,
    is_highbitdepth: i32,
) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
        if td != &raw mut (*cpi).td as *mut ThreadData {
            tf_dealloc_data(&raw mut (*td).tf_data, is_highbitdepth);
        }
        i -= 1;
    }
}
unsafe extern "C-unwind" fn tf_accumulate_frame_diff(cpi: *mut AV1_COMP, num_workers: i32) {
    let total_diff: *mut FRAME_DIFF = &raw mut (*cpi).td.tf_data.diff;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*cpi).mt_info.workers).offset(i as isize) as *mut AVxWorker;
        let thread_data: *mut EncWorkerData = (*worker).data1 as *mut EncWorkerData;
        let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
        let diff: *mut FRAME_DIFF = &raw mut (*td).tf_data.diff;
        if td != &raw mut (*cpi).td as *mut ThreadData {
            (*total_diff).sse += (*diff).sse;
            (*total_diff).sum += (*diff).sum;
        }
        i -= 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_tf_do_filtering_mt"
)]
pub unsafe extern "C-unwind" fn av1_tf_do_filtering_mt(cpi: *mut AV1_COMP) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let is_highbitdepth: i32 = (*cpi).tf_ctx.is_highbitdepth;
    let num_workers: i32 =
        if (*mt_info).num_mod_workers[MOD_TF as i32 as usize] < (*mt_info).num_workers {
            (*mt_info).num_mod_workers[MOD_TF as i32 as usize]
        } else {
            (*mt_info).num_workers
        };
    prepare_tf_workers(cpi, Some(tf_worker_hook), num_workers, is_highbitdepth);
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, cm, num_workers);
    tf_accumulate_frame_diff(cpi, num_workers);
    tf_dealloc_thread_data(cpi, num_workers, is_highbitdepth);
}
#[inline]
unsafe extern "C-unwind" fn get_next_gm_job(
    cpi: *mut AV1_COMP,
    frame_idx: *mut i32,
    cur_dir: i32,
) -> i32 {
    let gm_info: *mut GlobalMotionInfo = &raw mut (*cpi).gm_info;
    let job_info: *mut GlobalMotionJobInfo = &raw mut (*cpi).mt_info.gm_sync.job_info;
    let total_refs: i32 = (*gm_info).num_ref_frames[cur_dir as usize];
    let cur_frame_to_process: i8 = (*job_info).next_frame_to_process[cur_dir as usize];
    if (cur_frame_to_process as i32) < total_refs && (*job_info).early_exit[cur_dir as usize] == 0 {
        *frame_idx = (*gm_info).reference_frames[cur_dir as usize][cur_frame_to_process as usize]
            .frame as i32;
        (*job_info).next_frame_to_process[cur_dir as usize] =
            ((*job_info).next_frame_to_process[cur_dir as usize] as i32 + 1) as i8;
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn switch_direction(
    cpi: *mut AV1_COMP,
    frame_idx: *mut i32,
    cur_dir: *mut i32,
) {
    if (*cpi).sf.gm_sf.prune_ref_frame_for_gm_search != 0 {
        return;
    }
    *cur_dir = (*cur_dir == 0) as i32;
    get_next_gm_job(cpi, frame_idx, *cur_dir);
}
unsafe extern "C-unwind" fn gm_mt_worker_hook(
    arg1: *mut core::ffi::c_void,
    unused: *mut core::ffi::c_void,
) -> i32 {
    let thread_data: *mut EncWorkerData = arg1 as *mut EncWorkerData;
    let cpi: *mut AV1_COMP = (*thread_data).cpi as *mut AV1_COMP;
    let gm_info: *mut GlobalMotionInfo = &raw mut (*cpi).gm_info;
    let gm_sync: *mut AV1GlobalMotionSync = &raw mut (*cpi).mt_info.gm_sync;
    let job_info: *mut GlobalMotionJobInfo = &raw mut (*gm_sync).job_info;
    let thread_id: i32 = (*thread_data).thread_id;
    let gm_thread_data: *mut GlobalMotionData = &raw mut (*(*thread_data).td).gm_data;
    let gm_mt_mutex_: *mut pthread_mutex_t = (*gm_sync).mutex_;
    let xd: *mut MACROBLOCKD = &raw mut (*(*thread_data).td).mb.e_mbd;
    let error_info: *mut aom_internal_error_info = &raw mut (*thread_data).error_info;
    (*xd).error_info = error_info;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            let mut cur_dir: i32 = (*job_info).thread_id_to_dir[thread_id as usize] as i32;
            let mut gm_mt_exit: bool = 0 != 0;
            loop {
                let mut ref_buf_idx: i32 = -1;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(gm_mt_mutex_));
                gm_mt_exit = (*gm_sync).gm_mt_exit;
                if !gm_mt_exit && get_next_gm_job(cpi, &raw mut ref_buf_idx, cur_dir) == 0 {
                    switch_direction(cpi, &raw mut ref_buf_idx, &raw mut cur_dir);
                }
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(gm_mt_mutex_));
                if gm_mt_exit as i32 != 0 || ref_buf_idx == -1 {
                    break;
                }
                av1_compute_gm_for_valid_ref_frames(
                    cpi,
                    error_info,
                    ((*gm_info).ref_buf).as_mut_ptr(),
                    ref_buf_idx,
                    ((*gm_thread_data).motion_models).as_mut_ptr(),
                    (*gm_thread_data).segment_map,
                    (*gm_info).segment_map_w,
                    (*gm_info).segment_map_h,
                );
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(gm_mt_mutex_));
                if (*cpi).sf.gm_sf.prune_ref_frame_for_gm_search != 0
                    && (*cpi).common.global_motion[ref_buf_idx as usize].wmtype as i32
                        <= TRANSLATION as i32
                {
                    (*job_info).early_exit[cur_dir as usize] = 1 as i8;
                }
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(gm_mt_mutex_));
            }
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(gm_mt_mutex_));
                (*gm_sync).gm_mt_exit = 1 != 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(gm_mt_mutex_));
                return 0;
            }
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn prepare_gm_workers(
    cpi: *mut AV1_COMP,
    hook: AVxWorkerHook,
    num_workers: i32,
) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    (*mt_info).gm_sync.gm_mt_exit = 0 != 0;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*mt_info).workers).offset(i as isize) as *mut AVxWorker;
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        (*worker).hook = hook;
        (*worker).data1 = thread_data as *mut core::ffi::c_void;
        (*worker).data2 = core::ptr::null_mut::<core::ffi::c_void>();
        (*thread_data).thread_id = i;
        (*thread_data).start = i;
        (*thread_data).cpi = cpi as *mut AV1_COMP;
        if i == 0 {
            (*thread_data).td = &raw mut (*cpi).td as *mut ThreadData;
        } else {
            (*thread_data).td = (*thread_data).original_td;
        }
        if (*thread_data).td != &raw mut (*cpi).td as *mut ThreadData {
            gm_alloc_data(cpi, &raw mut (*(*thread_data).td).gm_data);
        }
        i -= 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn assign_thread_to_dir(thread_id_to_dir: *mut i8, num_workers: i32) {
    let mut frame_dir_idx: i8 = 0 as i8;
    let mut i: i32 = 0;
    while i < num_workers {
        let fresh4 = frame_dir_idx;
        frame_dir_idx = frame_dir_idx + 1;
        *thread_id_to_dir.offset(i as isize) = fresh4;
        if frame_dir_idx as i32 == MAX_DIRECTIONS {
            frame_dir_idx = 0 as i8;
        }
        i += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn compute_gm_workers(cpi: *const AV1_COMP) -> i32 {
    let total_refs: i32 = (*cpi).gm_info.num_ref_frames[0] + (*cpi).gm_info.num_ref_frames[1];
    let mut num_gm_workers: i32 = if (*cpi).sf.gm_sf.prune_ref_frame_for_gm_search != 0 {
        if 2 < total_refs {
            2
        } else {
            total_refs
        }
    } else {
        total_refs
    };
    num_gm_workers = if num_gm_workers < (*cpi).mt_info.num_workers {
        num_gm_workers
    } else {
        (*cpi).mt_info.num_workers
    };
    return num_gm_workers;
}
#[inline]
unsafe extern "C-unwind" fn gm_dealloc_thread_data(cpi: *mut AV1_COMP, num_workers: i32) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let mut j: i32 = 0;
    while j < num_workers {
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(j as isize) as *mut EncWorkerData;
        let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
        if td != &raw mut (*cpi).td as *mut ThreadData {
            gm_dealloc_data(&raw mut (*td).gm_data);
        }
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_global_motion_estimation_mt"
)]
pub unsafe extern "C-unwind" fn av1_global_motion_estimation_mt(cpi: *mut AV1_COMP) {
    let job_info: *mut GlobalMotionJobInfo = &raw mut (*cpi).mt_info.gm_sync.job_info;
    memset(
        job_info as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<GlobalMotionJobInfo>() as usize,
    );
    let num_workers: i32 = compute_gm_workers(cpi);
    assign_thread_to_dir(((*job_info).thread_id_to_dir).as_mut_ptr(), num_workers);
    prepare_gm_workers(cpi, Some(gm_mt_worker_hook), num_workers);
    launch_workers(&raw mut (*cpi).mt_info, num_workers);
    sync_enc_workers(&raw mut (*cpi).mt_info, &raw mut (*cpi).common, num_workers);
    gm_dealloc_thread_data(cpi, num_workers);
}
#[inline]
unsafe extern "C-unwind" fn get_next_job_allintra(
    row_mt_sync: *mut AV1EncRowMultiThreadSync,
    mi_row_end: i32,
    current_mi_row: *mut i32,
    mib_size: i32,
) -> i32 {
    if (*row_mt_sync).next_mi_row < mi_row_end {
        *current_mi_row = (*row_mt_sync).next_mi_row;
        (*row_mt_sync).num_threads_working += 1;
        (*row_mt_sync).next_mi_row += mib_size;
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C-unwind" fn prepare_wiener_var_workers(
    cpi: *mut AV1_COMP,
    hook: AVxWorkerHook,
    num_workers: i32,
) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*mt_info).workers).offset(i as isize) as *mut AVxWorker;
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        (*worker).hook = hook;
        (*worker).data1 = thread_data as *mut core::ffi::c_void;
        (*worker).data2 = core::ptr::null_mut::<core::ffi::c_void>();
        (*thread_data).thread_id = i;
        (*thread_data).start = 0;
        (*thread_data).cpi = cpi as *mut AV1_COMP;
        if i == 0 {
            (*thread_data).td = &raw mut (*cpi).td as *mut ThreadData;
        } else {
            (*thread_data).td = (*thread_data).original_td;
        }
        if (*thread_data).td != &raw mut (*cpi).td as *mut ThreadData {
            (*(*thread_data).td).mb = (*cpi).td.mb;
            av1_alloc_mb_wiener_var_pred_buf(
                &raw mut (*cpi).common,
                (*thread_data).td as *mut ThreadData,
            );
        }
        i -= 1;
    }
}
unsafe extern "C-unwind" fn set_mb_wiener_var_calc_done(cpi: *mut AV1_COMP) {
    let mi_params: *const CommonModeInfoParams = &raw mut (*cpi).common.mi_params;
    let bsize: BLOCK_SIZE = (*cpi).weber_bsize;
    let mb_step: i32 = mi_size_wide[bsize as usize] as i32;
    if cfg!(debug_assertions) as i32 != 0 && !((BLOCK_64X64 as i32) < BLOCK_SIZES_ALL as i32) {
        crate::platform::ferrisma_assert_fail(
            b"MB_WIENER_MT_UNIT_SIZE < BLOCK_SIZES_ALL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2782 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"set_mb_wiener_var_calc_done\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mt_unit_step: i32 = mi_size_wide[BLOCK_64X64 as i32 as usize] as i32;
    let mt_unit_cols: i32 = ((*mi_params).mi_cols + (mt_unit_step >> 1)) / mt_unit_step;
    let intra_mt: *const AV1EncAllIntraMultiThreadInfo = &raw mut (*cpi).mt_info.intra_mt;
    let intra_row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*(*cpi).ppi).intra_row_mt_sync;
    let mut mi_row: i32 = 0;
    let mut mt_thread_id: i32 = 0;
    while mi_row < (*mi_params).mi_rows {
        ((*intra_mt).intra_sync_write_ptr).expect("non-null function pointer")(
            intra_row_mt_sync,
            mt_thread_id,
            mt_unit_cols - 1,
            mt_unit_cols,
        );
        mi_row += mb_step;
        mt_thread_id += 1;
    }
}
unsafe extern "C-unwind" fn cal_mb_wiener_var_hook(
    arg1: *mut core::ffi::c_void,
    unused: *mut core::ffi::c_void,
) -> i32 {
    let thread_data: *mut EncWorkerData = arg1 as *mut EncWorkerData;
    let cpi: *mut AV1_COMP = (*thread_data).cpi as *mut AV1_COMP;
    let x: *mut MACROBLOCK = &raw mut (*(*thread_data).td).mb;
    let xd: *mut MACROBLOCKD = &raw mut (*x).e_mbd;
    let bsize: BLOCK_SIZE = (*cpi).weber_bsize;
    let mb_step: i32 = mi_size_wide[bsize as usize] as i32;
    let intra_row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*(*cpi).ppi).intra_row_mt_sync;
    let enc_row_mt: *mut AV1EncRowMultiThreadInfo = &raw mut (*cpi).mt_info.enc_row_mt;
    let enc_row_mt_mutex: *mut pthread_mutex_t = (*enc_row_mt).mutex_;
    let error_info: *mut aom_internal_error_info = &raw mut (*thread_data).error_info;
    (*xd).error_info = error_info;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            let mut src_diff: crate::platform::Aligned32<[i16; 1024]> =
                crate::platform::Aligned32([0; 1024]);
            let mut coeff: crate::platform::Aligned32<[tran_low_t; 1024]> =
                crate::platform::Aligned32([0; 1024]);
            let mut qcoeff: crate::platform::Aligned32<[tran_low_t; 1024]> =
                crate::platform::Aligned32([0; 1024]);
            let mut dqcoeff: crate::platform::Aligned32<[tran_low_t; 1024]> =
                crate::platform::Aligned32([0; 1024]);
            let mut sum_rec_distortion: f64 = 0 as f64;
            let mut sum_est_rate: f64 = 0 as f64;
            loop {
                let mut current_mi_row: i32 = -1;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(enc_row_mt_mutex));
                let has_jobs: i32 = if (*enc_row_mt).mb_wiener_mt_exit as i32 != 0 {
                    0
                } else {
                    get_next_job_allintra(
                        intra_row_mt_sync,
                        (*cpi).common.mi_params.mi_rows,
                        &raw mut current_mi_row,
                        mb_step,
                    )
                };
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(enc_row_mt_mutex));
                if has_jobs == 0 {
                    break;
                }
                av1_calc_mb_wiener_var_row(
                    cpi,
                    x,
                    xd,
                    current_mi_row,
                    src_diff.0.as_mut_ptr(),
                    coeff.0.as_mut_ptr(),
                    qcoeff.0.as_mut_ptr(),
                    dqcoeff.0.as_mut_ptr(),
                    &raw mut sum_rec_distortion,
                    &raw mut sum_est_rate,
                    (*(*thread_data).td).wiener_tmp_pred_buf,
                );
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(enc_row_mt_mutex));
                (*intra_row_mt_sync).num_threads_working -= 1;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(enc_row_mt_mutex));
            }
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(enc_row_mt_mutex));
                (*enc_row_mt).mb_wiener_mt_exit = 1 != 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(enc_row_mt_mutex));
                set_mb_wiener_var_calc_done(cpi);
                return 0;
            }
        }
    }
}
unsafe extern "C-unwind" fn dealloc_mb_wiener_var_mt_data(cpi: *mut AV1_COMP, num_workers: i32) {
    av1_row_mt_sync_mem_dealloc(&raw mut (*(*cpi).ppi).intra_row_mt_sync);
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let mut j: i32 = 0;
    while j < num_workers {
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(j as isize) as *mut EncWorkerData;
        let td: *mut ThreadData = (*thread_data).td as *mut ThreadData;
        if td != &raw mut (*cpi).td as *mut ThreadData {
            av1_dealloc_mb_wiener_var_pred_buf(td);
        }
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_calc_mb_wiener_var_mt"
)]
pub unsafe extern "C-unwind" fn av1_calc_mb_wiener_var_mt(
    cpi: *mut AV1_COMP,
    num_workers: i32,
    sum_rec_distortion: *mut f64,
    sum_est_rate: *mut f64,
) {
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let intra_row_mt_sync: *mut AV1EncRowMultiThreadSync = &raw mut (*(*cpi).ppi).intra_row_mt_sync;
    let mi_rows: i32 = (*cm).mi_params.mi_rows;
    row_mt_sync_mem_alloc(intra_row_mt_sync, cm, mi_rows);
    (*intra_row_mt_sync).intrabc_extra_top_right_sb_delay = 0;
    (*intra_row_mt_sync).num_threads_working = num_workers;
    (*intra_row_mt_sync).next_mi_row = 0;
    memset(
        (*intra_row_mt_sync).num_finished_cols as *mut core::ffi::c_void,
        -1,
        (::core::mem::size_of::<i32>() as usize).wrapping_mul(mi_rows as usize),
    );
    (*mt_info).enc_row_mt.mb_wiener_mt_exit = 0 != 0;
    prepare_wiener_var_workers(cpi, Some(cal_mb_wiener_var_hook), num_workers);
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, cm, num_workers);
    dealloc_mb_wiener_var_mt_data(cpi, num_workers);
}
unsafe extern "C-unwind" fn compare_tile_order(
    a: *const core::ffi::c_void,
    b: *const core::ffi::c_void,
) -> i32 {
    let tile_a: *const PackBSTileOrder = a as *const PackBSTileOrder;
    let tile_b: *const PackBSTileOrder = b as *const PackBSTileOrder;
    if (*tile_a).abs_sum_level > (*tile_b).abs_sum_level {
        return -1;
    } else if (*tile_a).abs_sum_level == (*tile_b).abs_sum_level {
        return if (*tile_a).tile_idx as i32 > (*tile_b).tile_idx as i32 {
            1
        } else {
            -1
        };
    } else {
        return 1;
    };
}
#[inline]
unsafe extern "C-unwind" fn get_next_pack_bs_tile_idx(
    pack_bs_sync: *mut AV1EncPackBSSync,
    num_tiles: i32,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !((*pack_bs_sync).next_job_idx <= num_tiles) {
        crate::platform::ferrisma_assert_fail(
            b"pack_bs_sync->next_job_idx <= num_tiles\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2930 as u32,
            (::core::mem::transmute::<[u8; 26], [core::ffi::c_char; 26]>(
                *b"get_next_pack_bs_tile_idx\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if (*pack_bs_sync).next_job_idx == num_tiles {
        return -1;
    }
    let fresh7 = (*pack_bs_sync).next_job_idx;
    (*pack_bs_sync).next_job_idx = (*pack_bs_sync).next_job_idx + 1;
    return (*pack_bs_sync).pack_bs_tile_order[fresh7 as usize].tile_idx as i32;
}
#[inline]
unsafe extern "C-unwind" fn get_bs_chunk_size(
    tg_or_tile_size: i32,
    frame_or_tg_size: i32,
    remain_buf_size: *mut usize,
    max_buf_size: usize,
    is_last_chunk: i32,
) -> usize {
    let mut this_chunk_size: usize = 0;
    if cfg!(debug_assertions) as i32 != 0 && !(*remain_buf_size > 0 as usize) {
        crate::platform::ferrisma_assert_fail(
            b"*remain_buf_size > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2944 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_bs_chunk_size\0"))
                .as_ptr(),
        );
    } else {
    };
    if is_last_chunk != 0 {
        this_chunk_size = *remain_buf_size;
        *remain_buf_size = 0 as usize;
    } else {
        let size_scale: u64 = (max_buf_size as u64).wrapping_mul(tg_or_tile_size as u64);
        this_chunk_size = size_scale.wrapping_div(frame_or_tg_size as u64) as usize;
        *remain_buf_size = (*remain_buf_size).wrapping_sub(this_chunk_size);
        if cfg!(debug_assertions) as i32 != 0 && !(*remain_buf_size > 0 as usize) {
            crate::platform::ferrisma_assert_fail(
                b"*remain_buf_size > 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
                2952 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"get_bs_chunk_size\0",
                ))
                .as_ptr(),
            );
        } else {
        };
    }
    if cfg!(debug_assertions) as i32 != 0 && !(this_chunk_size > 0 as usize) {
        crate::platform::ferrisma_assert_fail(
            b"this_chunk_size > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            2954 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"get_bs_chunk_size\0"))
                .as_ptr(),
        );
    } else {
    };
    return this_chunk_size;
}
unsafe extern "C-unwind" fn init_tile_pack_bs_params(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    saved_wb: *mut aom_write_bit_buffer,
    pack_bs_params_arr: *mut PackBSParams,
    obu_extn_header: u8,
) {
    let xd: *mut MACROBLOCKD = &raw mut (*cpi).td.mb.e_mbd;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let tiles: *const CommonTileParams = &raw mut (*cm).tiles;
    let num_tiles: i32 = (*tiles).cols * (*tiles).rows;
    let num_tg_hdrs: i32 = (*cpi).num_tg;
    let tg_size_in_tiles: i32 = (num_tiles + num_tg_hdrs - 1) / num_tg_hdrs;
    let mut tile_dst: *mut u8 = dst;
    let mut tile_data_curr: *mut u8 = dst;
    let mut tg_size_mi: [i32; 512] = [0; 512];
    let mut tile_idx: i32 = 0;
    let mut tg_idx: i32 = 0;
    let mut tile_count_in_tg: i32 = 0;
    let mut new_tg: i32 = 1;
    tile_idx = 0;
    while tile_idx < num_tiles {
        let tile_info: *const TileInfo =
            &raw mut (*((*cpi).tile_data).offset(tile_idx as isize)).tile_info;
        let pack_bs_params: *mut PackBSParams =
            &raw mut *pack_bs_params_arr.offset(tile_idx as isize) as *mut PackBSParams;
        let tile_size_mi: i32 = ((*tile_info).mi_col_end - (*tile_info).mi_col_start)
            * ((*tile_info).mi_row_end - (*tile_info).mi_row_start);
        let mut is_last_tile_in_tg: i32 = 0;
        tile_count_in_tg += 1;
        if tile_count_in_tg == tg_size_in_tiles || tile_idx == num_tiles - 1 {
            is_last_tile_in_tg = 1;
        }
        (*pack_bs_params).curr_tg_hdr_size = 0;
        (*pack_bs_params).obu_extn_header = obu_extn_header;
        (*pack_bs_params).saved_wb = saved_wb;
        (*pack_bs_params).obu_header_size = 0 as u32;
        (*pack_bs_params).is_last_tile_in_tg = is_last_tile_in_tg;
        (*pack_bs_params).new_tg = new_tg;
        (*pack_bs_params).tile_col = (*tile_info).tile_col;
        (*pack_bs_params).tile_row = (*tile_info).tile_row;
        (*pack_bs_params).tile_size_mi = tile_size_mi;
        tg_size_mi[tg_idx as usize] += tile_size_mi;
        if new_tg != 0 {
            new_tg = 0;
        }
        if is_last_tile_in_tg != 0 {
            tile_count_in_tg = 0;
            new_tg = 1;
            tg_idx += 1;
        }
        tile_idx += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && !(dst_size > 0 as usize) {
        crate::platform::ferrisma_assert_fail(
            b"dst_size > 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            3013 as u32,
            (::core::mem::transmute::<[u8; 25], [core::ffi::c_char; 25]>(
                *b"init_tile_pack_bs_params\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut tg_buf_size: [usize; 512] = [
        0 as usize, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0,
    ];
    let mut max_buf_size: usize = dst_size;
    let mut remain_buf_size: usize = max_buf_size;
    let frame_size_mi: i32 = (*cm).mi_params.mi_rows * (*cm).mi_params.mi_cols;
    tile_idx = 0;
    tg_idx = 0;
    while tg_idx < (*cpi).num_tg {
        let pack_bs_params_0: *mut PackBSParams =
            &raw mut *pack_bs_params_arr.offset(tile_idx as isize) as *mut PackBSParams;
        let is_last_tg: i32 = (tg_idx == (*cpi).num_tg - 1) as i32;
        tg_buf_size[tg_idx as usize] = get_bs_chunk_size(
            tg_size_mi[tg_idx as usize],
            frame_size_mi,
            &raw mut remain_buf_size,
            max_buf_size,
            is_last_tg,
        );
        (*pack_bs_params_0).dst = tile_dst;
        (*pack_bs_params_0).tile_data_curr = tile_dst;
        av1_write_obu_tg_tile_headers(cpi as *mut AV1_COMP, xd, pack_bs_params_0, tile_idx);
        tile_dst = tile_dst.offset(tg_buf_size[tg_idx as usize] as isize);
        tg_buf_size[tg_idx as usize] = (tg_buf_size[tg_idx as usize])
            .wrapping_sub((*pack_bs_params_0).curr_tg_hdr_size as usize);
        tile_idx += tg_size_in_tiles;
        tg_idx += 1;
    }
    tg_idx = 0;
    tile_idx = 0;
    while tile_idx < num_tiles {
        let pack_bs_params_1: *mut PackBSParams =
            &raw mut *pack_bs_params_arr.offset(tile_idx as isize) as *mut PackBSParams;
        if (*pack_bs_params_1).new_tg != 0 {
            max_buf_size = tg_buf_size[tg_idx as usize];
            remain_buf_size = max_buf_size;
        }
        let tile_buf_size: usize = get_bs_chunk_size(
            (*pack_bs_params_1).tile_size_mi,
            tg_size_mi[tg_idx as usize],
            &raw mut remain_buf_size,
            max_buf_size,
            (*pack_bs_params_1).is_last_tile_in_tg,
        ) as usize;
        (*pack_bs_params_1).tile_buf_size = tile_buf_size;
        if (*pack_bs_params_1).new_tg != 0 {
            tile_dst = (*pack_bs_params_1).dst;
            tile_data_curr = (*pack_bs_params_1).tile_data_curr;
            (*pack_bs_params_1).tile_buf_size = ((*pack_bs_params_1).tile_buf_size)
                .wrapping_add((*pack_bs_params_1).curr_tg_hdr_size as usize);
        } else {
            (*pack_bs_params_1).dst = tile_dst;
            (*pack_bs_params_1).tile_data_curr = tile_data_curr;
        }
        if (*pack_bs_params_1).is_last_tile_in_tg != 0 {
            tg_idx += 1;
        }
        tile_dst = tile_dst.offset((*pack_bs_params_1).tile_buf_size as isize);
        tile_idx += 1;
    }
}
unsafe extern "C-unwind" fn pack_bs_worker_hook(
    arg1: *mut core::ffi::c_void,
    arg2: *mut core::ffi::c_void,
) -> i32 {
    let thread_data: *mut EncWorkerData = arg1 as *mut EncWorkerData;
    let pack_bs_params: *mut PackBSParams = arg2 as *mut PackBSParams;
    let cpi: *mut AV1_COMP = (*thread_data).cpi as *mut AV1_COMP;
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let pack_bs_sync: *mut AV1EncPackBSSync = &raw mut (*cpi).mt_info.pack_bs_sync;
    let tiles: *const CommonTileParams = &raw mut (*cm).tiles;
    let num_tiles: i32 = (*tiles).cols * (*tiles).rows;
    let pack_bs_mutex: *mut pthread_mutex_t = (*pack_bs_sync).mutex_;
    let xd: *mut MACROBLOCKD = &raw mut (*(*thread_data).td).mb.e_mbd;
    let error_info: *mut aom_internal_error_info = &raw mut (*thread_data).error_info;
    (*xd).error_info = error_info;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            loop {
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(pack_bs_mutex));
                let tile_idx: i32 = if (*pack_bs_sync).pack_bs_mt_exit as i32 != 0 {
                    -1
                } else {
                    get_next_pack_bs_tile_idx(pack_bs_sync, num_tiles) as i32
                };
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(pack_bs_mutex));
                if tile_idx == -1 {
                    break;
                }
                let this_tile: *mut TileDataEnc =
                    &raw mut *((*cpi).tile_data).offset(tile_idx as isize) as *mut TileDataEnc;
                (*(*thread_data).td).mb.e_mbd.tile_ctx = &raw mut (*this_tile).tctx;
                av1_pack_tile_info(
                    cpi as *mut AV1_COMP,
                    (*thread_data).td,
                    &raw mut *pack_bs_params.offset(tile_idx as isize),
                );
            }
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(pack_bs_mutex));
                (*pack_bs_sync).pack_bs_mt_exit = 1 != 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(pack_bs_mutex));
                return 0;
            }
        }
    }
}
unsafe extern "C-unwind" fn prepare_pack_bs_workers(
    cpi: *mut AV1_COMP,
    pack_bs_params: *mut PackBSParams,
    hook: AVxWorkerHook,
    num_workers: i32,
) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*mt_info).workers).offset(i as isize) as *mut AVxWorker;
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        if i == 0 {
            (*thread_data).td = &raw mut (*cpi).td as *mut ThreadData;
        } else {
            (*thread_data).td = (*thread_data).original_td;
        }
        if (*thread_data).td != &raw mut (*cpi).td as *mut ThreadData {
            (*(*thread_data).td).mb = (*cpi).td.mb;
        }
        (*thread_data).cpi = cpi as *mut AV1_COMP;
        (*thread_data).start = i;
        (*thread_data).thread_id = i;
        av1_reset_pack_bs_thread_data((*thread_data).td);
        (*worker).hook = hook;
        (*worker).data1 = thread_data as *mut core::ffi::c_void;
        (*worker).data2 = pack_bs_params as *mut core::ffi::c_void;
        i -= 1;
    }
    let cm: *mut AV1_COMMON = &raw mut (*cpi).common;
    let pack_bs_sync: *mut AV1EncPackBSSync = &raw mut (*mt_info).pack_bs_sync;
    let num_tiles: u16 = ((*cm).tiles.rows * (*cm).tiles.cols) as u16;
    (*pack_bs_sync).next_job_idx = 0;
    (*pack_bs_sync).pack_bs_mt_exit = 0 != 0;
    let pack_bs_tile_order: *mut PackBSTileOrder =
        ((*pack_bs_sync).pack_bs_tile_order).as_mut_ptr();
    memset(
        pack_bs_tile_order as *mut core::ffi::c_void,
        0,
        (num_tiles as usize).wrapping_mul(::core::mem::size_of::<PackBSTileOrder>() as usize),
    );
    let mut tile_idx: u16 = 0 as u16;
    while (tile_idx as i32) < num_tiles as i32 {
        (*pack_bs_tile_order.offset(tile_idx as isize)).abs_sum_level =
            (*((*cpi).tile_data).offset(tile_idx as isize)).abs_sum_level;
        (*pack_bs_tile_order.offset(tile_idx as isize)).tile_idx = tile_idx;
        tile_idx = tile_idx.wrapping_add(1);
    }
    qsort(
        pack_bs_tile_order as *mut core::ffi::c_void,
        num_tiles as usize,
        ::core::mem::size_of::<PackBSTileOrder>() as usize,
        Some(compare_tile_order),
    );
}
unsafe extern "C-unwind" fn accumulate_pack_bs_data(
    cpi: *mut AV1_COMP,
    pack_bs_params_arr: *const PackBSParams,
    dst: *mut u8,
    total_size: *mut u32,
    fh_info: *const FrameHeaderInfo,
    largest_tile_id: *mut i32,
    max_tile_size: *mut u32,
    obu_header_size: *mut u32,
    tile_data_start: *mut *mut u8,
    num_workers: i32,
) {
    let cm: *const AV1_COMMON = &raw mut (*cpi).common;
    let tiles: *const CommonTileParams = &(*cm).tiles;
    let tile_count: i32 = (*tiles).cols * (*tiles).rows;
    let mut curr_tg_data_size: usize = 0 as usize;
    let mut is_first_tg: i32 = 1;
    let mut curr_tg_start: *mut u8 = dst;
    let mut src_offset: usize = 0 as usize;
    let mut dst_offset: usize = 0 as usize;
    let mut tile_idx: i32 = 0;
    while tile_idx < tile_count {
        let pack_bs_params: *const PackBSParams =
            &*pack_bs_params_arr.offset(tile_idx as isize) as *const PackBSParams;
        let mut tile_size: u32 = 0 as u32;
        if (*pack_bs_params).new_tg != 0 {
            curr_tg_start = dst.offset(*total_size as isize);
            curr_tg_data_size = (*pack_bs_params).curr_tg_hdr_size as usize;
            *tile_data_start =
                (*tile_data_start).offset((*pack_bs_params).curr_tg_hdr_size as isize);
            *obu_header_size = (*pack_bs_params).obu_header_size;
        }
        curr_tg_data_size =
            curr_tg_data_size.wrapping_add(((*pack_bs_params).buf.size).wrapping_add(
                (if (*pack_bs_params).is_last_tile_in_tg != 0 {
                    0
                } else {
                    4
                }) as usize,
            ));
        if (*pack_bs_params).buf.size > *max_tile_size as usize {
            *largest_tile_id = tile_idx;
            *max_tile_size = (*pack_bs_params).buf.size as u32;
        }
        tile_size = tile_size.wrapping_add(
            ((*pack_bs_params).buf.size as u32).wrapping_add(*(*pack_bs_params).total_size),
        );
        if tile_idx != 0 {
            memmove(
                dst.offset(dst_offset as isize) as *mut core::ffi::c_void,
                dst.offset(src_offset as isize) as *const core::ffi::c_void,
                tile_size as usize,
            );
        }
        if (*pack_bs_params).is_last_tile_in_tg != 0 {
            av1_write_last_tile_info(
                cpi as *mut AV1_COMP,
                fh_info,
                (*pack_bs_params).saved_wb,
                &raw mut curr_tg_data_size,
                curr_tg_start,
                &raw mut tile_size,
                tile_data_start,
                largest_tile_id,
                &raw mut is_first_tg,
                *obu_header_size,
                (*pack_bs_params).obu_extn_header,
            );
        }
        src_offset = src_offset.wrapping_add((*pack_bs_params).tile_buf_size);
        dst_offset = dst_offset.wrapping_add(tile_size as usize);
        *total_size = (*total_size).wrapping_add(tile_size);
        tile_idx += 1;
    }
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let mut idx: i32 = num_workers - 1;
    while idx >= 0 {
        let td: *const ThreadData = (*((*mt_info).tile_thr_data).offset(idx as isize)).td;
        av1_accumulate_pack_bs_thread_data(cpi as *mut AV1_COMP, td as *const ThreadData);
        idx -= 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_write_tile_obu_mt")]
pub unsafe extern "C-unwind" fn av1_write_tile_obu_mt(
    cpi: *mut AV1_COMP,
    dst: *mut u8,
    dst_size: usize,
    total_size: *mut u32,
    saved_wb: *mut aom_write_bit_buffer,
    obu_extn_header: u8,
    fh_info: *const FrameHeaderInfo,
    largest_tile_id: *mut i32,
    max_tile_size: *mut u32,
    obu_header_size: *mut u32,
    tile_data_start: *mut *mut u8,
    num_workers: i32,
) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let mut pack_bs_params: [PackBSParams; 512] = [PackBSParams {
        saved_wb: 0 as *mut aom_write_bit_buffer,
        buf: TileBufferEnc {
            data: 0 as *mut u8,
            size: 0,
        },
        total_size: 0 as *mut u32,
        dst: 0 as *mut u8,
        tile_data_curr: 0 as *mut u8,
        tile_buf_size: 0,
        obu_extn_header: 0,
        obu_header_size: 0,
        curr_tg_hdr_size: 0,
        tile_size_mi: 0,
        tile_row: 0,
        tile_col: 0,
        is_last_tile_in_tg: 0,
        new_tg: 0,
    }; 512];
    let mut tile_size: [u32; 512] = [
        0 as u32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0,
    ];
    let mut tile_idx: i32 = 0;
    while tile_idx < MAX_TILES {
        pack_bs_params[tile_idx as usize].total_size =
            &raw mut *tile_size.as_mut_ptr().offset(tile_idx as isize) as *mut u32;
        tile_idx += 1;
    }
    init_tile_pack_bs_params(
        cpi,
        dst,
        dst_size,
        saved_wb,
        pack_bs_params.as_mut_ptr(),
        obu_extn_header,
    );
    prepare_pack_bs_workers(
        cpi,
        pack_bs_params.as_mut_ptr(),
        Some(pack_bs_worker_hook),
        num_workers,
    );
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, &raw mut (*cpi).common, num_workers);
    accumulate_pack_bs_data(
        cpi,
        pack_bs_params.as_mut_ptr(),
        dst,
        total_size,
        fh_info,
        largest_tile_id,
        max_tile_size,
        obu_header_size,
        tile_data_start,
        num_workers,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cdef_mt_dealloc")]
pub unsafe extern "C-unwind" fn av1_cdef_mt_dealloc(cdef_sync: *mut AV1CdefSync) {
    if cfg!(debug_assertions) as i32 != 0 && cdef_sync.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"cdef_sync != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/ethread.c\0" as *const u8 as *const core::ffi::c_char,
            3270 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_cdef_mt_dealloc\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if !((*cdef_sync).mutex_).is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy((*cdef_sync).mutex_));
        aom_free((*cdef_sync).mutex_ as *mut core::ffi::c_void);
    }
}
unsafe extern "C-unwind" fn update_next_job_info(
    cdef_sync: *mut AV1CdefSync,
    nvfb: i32,
    nhfb: i32,
) {
    (*cdef_sync).fbc += 1;
    if (*cdef_sync).fbc == nhfb {
        (*cdef_sync).fbr += 1;
        if (*cdef_sync).fbr == nvfb {
            (*cdef_sync).end_of_frame = 1;
        } else {
            (*cdef_sync).fbc = 0;
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn cdef_reset_job_info(cdef_sync: *mut AV1CdefSync) {
    if !((*cdef_sync).mutex_).is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
            (*cdef_sync).mutex_,
            0 as *const pthread_mutexattr_t,
        ));
    }
    (*cdef_sync).end_of_frame = 0;
    (*cdef_sync).fbr = 0;
    (*cdef_sync).fbc = 0;
    (*cdef_sync).cdef_mt_exit = 0 != 0;
}
#[inline]
unsafe extern "C-unwind" fn cdef_get_next_job(
    cdef_sync: *mut AV1CdefSync,
    cdef_search_ctx: *mut CdefSearchCtx,
    cur_fbr: *mut i32,
    cur_fbc: *mut i32,
    sb_count: *mut i32,
) -> i32 {
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*cdef_sync).mutex_));
    let mut do_next_block: i32 = 0;
    let nvfb: i32 = (*cdef_search_ctx).nvfb;
    let nhfb: i32 = (*cdef_search_ctx).nhfb;
    while !(*cdef_sync).cdef_mt_exit
        && (*cdef_sync).end_of_frame == 0
        && cdef_sb_skip(
            (*cdef_search_ctx).mi_params,
            (*cdef_sync).fbr,
            (*cdef_sync).fbc,
        ) != 0
    {
        update_next_job_info(cdef_sync, nvfb, nhfb);
    }
    if !(*cdef_sync).cdef_mt_exit && (*cdef_sync).end_of_frame == 0 {
        do_next_block = 1;
        ::core::ptr::write_volatile(cur_fbr, (*cdef_sync).fbr);
        ::core::ptr::write_volatile(cur_fbc, (*cdef_sync).fbc);
        ::core::ptr::write_volatile(sb_count, (*cdef_search_ctx).sb_count);
        (*cdef_search_ctx).sb_count += 1;
        update_next_job_info(cdef_sync, nvfb, nhfb);
    }
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*cdef_sync).mutex_));
    return do_next_block;
}
unsafe extern "C-unwind" fn cdef_filter_block_worker_hook(
    arg1: *mut core::ffi::c_void,
    arg2: *mut core::ffi::c_void,
) -> i32 {
    let thread_data: *mut EncWorkerData = arg1 as *mut EncWorkerData;
    let cdef_sync: *mut AV1CdefSync = arg2 as *mut AV1CdefSync;
    let cdef_mutex_: *mut pthread_mutex_t = (*cdef_sync).mutex_;
    let error_info: *mut aom_internal_error_info = &raw mut (*thread_data).error_info;
    let cdef_search_ctx: *mut CdefSearchCtx = (*(*thread_data).cpi).cdef_search_ctx;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            let mut cur_fbr: i32 = 0;
            let mut cur_fbc: i32 = 0;
            let mut sb_count: i32 = 0;
            while cdef_get_next_job(
                cdef_sync,
                cdef_search_ctx,
                &raw mut cur_fbr,
                &raw mut cur_fbc,
                &raw mut sb_count,
            ) != 0
            {
                av1_cdef_mse_calc_block(
                    cdef_search_ctx,
                    error_info,
                    cur_fbr,
                    cur_fbc,
                    sb_count,
                    (*(*thread_data).cpi).sf.lpf_sf.adaptive_cdef_mode,
                );
            }
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(cdef_mutex_));
                (*cdef_sync).cdef_mt_exit = 1 != 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(cdef_mutex_));
                return 0;
            }
        }
    }
}
unsafe extern "C-unwind" fn prepare_cdef_workers(
    cpi: *mut AV1_COMP,
    hook: AVxWorkerHook,
    num_workers: i32,
) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker =
            &raw mut *((*mt_info).workers).offset(i as isize) as *mut AVxWorker;
        let thread_data: *mut EncWorkerData =
            &raw mut *((*mt_info).tile_thr_data).offset(i as isize) as *mut EncWorkerData;
        (*thread_data).cpi = cpi as *mut AV1_COMP;
        (*worker).hook = hook;
        (*worker).data1 = thread_data as *mut core::ffi::c_void;
        (*worker).data2 =
            &raw mut (*mt_info).cdef_sync as *mut AV1CdefSync as *mut core::ffi::c_void;
        i -= 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cdef_mse_calc_frame_mt"
)]
pub unsafe extern "C-unwind" fn av1_cdef_mse_calc_frame_mt(cpi: *mut AV1_COMP) {
    let mt_info: *mut MultiThreadInfo = &raw mut (*cpi).mt_info;
    let cdef_sync: *mut AV1CdefSync = &raw mut (*mt_info).cdef_sync;
    let num_workers: i32 = (*mt_info).num_mod_workers[MOD_CDEF_SEARCH as i32 as usize];
    cdef_reset_job_info(cdef_sync);
    prepare_cdef_workers(cpi, Some(cdef_filter_block_worker_hook), num_workers);
    launch_workers(mt_info, num_workers);
    sync_enc_workers(mt_info, &raw mut (*cpi).common, num_workers);
}
#[inline]
unsafe extern "C-unwind" fn compute_num_tf_workers(cpi: *const AV1_COMP) -> i32 {
    if ((*cpi).oxcf.pass as u32) < AOM_RC_SECOND_PASS as i32 as u32 {
        return compute_num_enc_workers(cpi, (*cpi).oxcf.max_threads);
    }
    if (*cpi).oxcf.max_threads <= 1 {
        return 1;
    }
    let frame_height: i32 = (*cpi).common.height;
    let block_size: BLOCK_SIZE = BLOCK_64X64;
    let mb_height: i32 = block_size_high[block_size as usize] as i32;
    let mb_rows: i32 = get_num_blocks(frame_height, mb_height) as i32;
    return if (*cpi).oxcf.max_threads < mb_rows {
        (*cpi).oxcf.max_threads
    } else {
        mb_rows
    };
}
#[inline]
unsafe extern "C-unwind" fn compute_num_tpl_workers(cpi: *mut AV1_COMP) -> i32 {
    return compute_num_enc_workers(cpi, (*cpi).oxcf.max_threads);
}
#[inline]
unsafe extern "C-unwind" fn compute_num_lf_workers(cpi: *mut AV1_COMP) -> i32 {
    return compute_num_enc_workers(cpi, (*cpi).oxcf.max_threads);
}
#[inline]
unsafe extern "C-unwind" fn compute_num_cdef_workers(cpi: *mut AV1_COMP) -> i32 {
    return compute_num_enc_workers(cpi, (*cpi).oxcf.max_threads);
}
#[inline]
unsafe extern "C-unwind" fn compute_num_lr_workers(cpi: *mut AV1_COMP) -> i32 {
    return compute_num_enc_workers(cpi, (*cpi).oxcf.max_threads);
}
#[inline]
unsafe extern "C-unwind" fn compute_num_pack_bs_workers(cpi: *mut AV1_COMP) -> i32 {
    if (*cpi).oxcf.max_threads <= 1 {
        return 1;
    }
    return compute_num_enc_tile_mt_workers(&raw mut (*cpi).common, (*cpi).oxcf.max_threads);
}
#[inline]
unsafe extern "C-unwind" fn compute_num_ai_workers(cpi: *mut AV1_COMP) -> i32 {
    if (*cpi).oxcf.max_threads <= 1 {
        return 1;
    }
    if !(*cpi).oxcf.row_mt {
        return 1;
    }
    (*cpi).weber_bsize = BLOCK_8X8;
    let bsize: BLOCK_SIZE = (*cpi).weber_bsize;
    let mb_step: i32 = mi_size_wide[bsize as usize] as i32;
    let num_mb_rows: i32 = (*cpi).common.mi_params.mi_rows / mb_step;
    return if num_mb_rows < (*cpi).oxcf.max_threads {
        num_mb_rows
    } else {
        (*cpi).oxcf.max_threads
    };
}
unsafe extern "C-unwind" fn compute_num_mod_workers(
    cpi: *mut AV1_COMP,
    mod_name: MULTI_THREADED_MODULES,
) -> i32 {
    let mut num_mod_workers: i32 = 0;
    match mod_name as u32 {
        0 => {
            if (*cpi).oxcf.pass as u32 >= AOM_RC_SECOND_PASS as i32 as u32 {
                num_mod_workers = 0;
            } else {
                num_mod_workers = compute_num_enc_workers(cpi, (*cpi).oxcf.max_threads);
            }
        }
        1 => {
            num_mod_workers = compute_num_tf_workers(cpi);
        }
        2 => {
            num_mod_workers = compute_num_tpl_workers(cpi);
        }
        3 => {
            num_mod_workers = 1;
        }
        4 => {
            num_mod_workers = compute_num_enc_workers(cpi, (*cpi).oxcf.max_threads);
        }
        5 => {
            num_mod_workers = compute_num_lf_workers(cpi);
        }
        6 => {
            num_mod_workers = compute_num_cdef_workers(cpi);
        }
        7 => {
            num_mod_workers = compute_num_cdef_workers(cpi);
        }
        8 => {
            num_mod_workers = compute_num_lr_workers(cpi);
        }
        9 => {
            num_mod_workers = compute_num_pack_bs_workers(cpi);
        }
        10 => {
            num_mod_workers =
                (*(*cpi).ppi).p_mt_info.num_mod_workers[MOD_FRAME_ENC as i32 as usize];
        }
        11 => {
            if (*cpi).oxcf.pass as u32 == AOM_RC_ONE_PASS as i32 as u32 {
                num_mod_workers = compute_num_ai_workers(cpi);
            } else {
                num_mod_workers = 0;
            }
        }
        _ => {
            if cfg!(debug_assertions) as i32 != 0 && 0 == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"0\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/encoder/ethread.c\0" as *const u8
                        as *const core::ffi::c_char,
                    3494 as u32,
                    (::core::mem::transmute::<[u8; 24], [core::ffi::c_char; 24]>(
                        *b"compute_num_mod_workers\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
        }
    }
    return num_mod_workers;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_compute_num_workers_for_mt"
)]
pub unsafe extern "C-unwind" fn av1_compute_num_workers_for_mt(cpi: *mut AV1_COMP) {
    let mut i: i32 = MOD_FP as i32;
    while i < NUM_MT_MODULES as i32 {
        (*(*cpi).ppi).p_mt_info.num_mod_workers[i as usize] =
            compute_num_mod_workers(cpi, i as MULTI_THREADED_MODULES);
        i += 1;
    }
}
