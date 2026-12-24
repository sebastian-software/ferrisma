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

// Ported from upstream/aom/av1/common/thread_common.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::{aom_internal_error, aom_internal_error_copy};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_scale::generic::yv12extend::{
    aom_extend_frame_borders_plane_row_c, aom_yv12_partial_coloc_copy_u_c,
    aom_yv12_partial_coloc_copy_v_c, aom_yv12_partial_coloc_copy_y_c,
};
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::av1_loopfilter::{
    av1_filter_block_plane_horz, av1_filter_block_plane_horz_opt,
    av1_filter_block_plane_horz_opt_chroma, av1_filter_block_plane_vert,
    av1_filter_block_plane_vert_opt, av1_filter_block_plane_vert_opt_chroma,
    av1_loop_filter_frame_init,
};
use crate::av1::common::cdef::{av1_cdef_copy_sb8_16, av1_cdef_fb_row};
use crate::av1::common::reconinter::av1_setup_dst_planes;
use crate::av1::common::restoration::{
    av1_foreach_rest_unit_in_row, av1_loop_restoration_filter_frame_init, av1_lr_count_units,
    av1_lr_sync_read_dummy, av1_lr_sync_write_dummy,
};
use crate::platform::{pthread_cond_t, pthread_condattr_t, pthread_mutex_t, pthread_mutexattr_t};
use crate::types::*;
use libc::memset;

pub type copy_fun = Option<
    unsafe extern "C-unwind" fn(
        *const YV12_BUFFER_CONFIG,
        *mut YV12_BUFFER_CONFIG,
        i32,
        i32,
        i32,
        i32,
    ) -> (),
>;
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
#[inline(always)]
pub(crate) unsafe extern "C-unwind" fn skip_loop_filter_plane(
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
pub(crate) unsafe extern "C-unwind" fn enqueue_lf_jobs(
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
pub(crate) unsafe extern "C-unwind" fn loop_filter_frame_mt_init(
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
pub(crate) unsafe extern "C-unwind" fn get_lf_job_info(
    lf_sync: *mut AV1LfSync,
) -> *mut AV1LfMTInfo {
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
pub(crate) unsafe extern "C-unwind" fn loop_filter_data_reset(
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
pub(crate) unsafe extern "C-unwind" fn set_planes_to_loop_filter(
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
unsafe extern "C-unwind" fn check_planes_to_loop_filter(
    lf: *const loopfilter,
    planes_to_lf: *mut i32,
    plane_start: i32,
    plane_end: i32,
) -> i32 {
    set_planes_to_loop_filter(lf, planes_to_lf, plane_start, plane_end);
    if *planes_to_lf.offset(0) == 0 && plane_start <= 0 && 0 < plane_end {
        return 0;
    }
    if *planes_to_lf.offset(0) == 0 && *planes_to_lf.offset(1) == 0 && *planes_to_lf.offset(2) == 0
    {
        return 0;
    }
    return 1;
}
#[inline]
unsafe extern "C-unwind" fn av1_allow_intrabc(cm: *const AV1_COMMON) -> i32 {
    return (frame_is_intra_only(cm) != 0
        && (*cm).features.allow_screen_content_tools as i32 != 0
        && (*cm).features.allow_intrabc as i32 != 0) as i32;
}
#[inline]
extern "C-unwind" fn get_sync_range(width: i32) -> i32 {
    if width < 640 {
        return 1;
    } else if width <= 1280 {
        return 2;
    } else if width <= 4096 {
        return 4;
    } else {
        return 8;
    };
}
#[inline]
extern "C-unwind" fn get_lr_sync_range(width: i32) -> i32 {
    return 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_loop_filter_alloc")]
pub unsafe extern "C-unwind" fn av1_loop_filter_alloc(
    lf_sync: *mut AV1LfSync,
    cm: *mut AV1_COMMON,
    rows: i32,
    width: i32,
    num_workers: i32,
) {
    (*lf_sync).rows = rows;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    j = 0;
    while j < MAX_MB_PLANE {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                77 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"av1_loop_filter_alloc\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*lf_sync).mutex_[j as usize] = aom_malloc(
            (::core::mem::size_of::<pthread_mutex_t>() as usize).wrapping_mul(rows as usize),
        ) as *mut pthread_mutex_t;
        if ((*lf_sync).mutex_[j as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lf_sync->mutex_[j] at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                        as *const core::ffi::c_char,
                    77,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lf_sync->mutex_[j]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if !((*lf_sync).mutex_[j as usize]).is_null() {
            i = 0;
            while i < rows {
                crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                    &raw mut *(*((*lf_sync).mutex_).as_mut_ptr().offset(j as isize))
                        .offset(i as isize),
                    0 as *const pthread_mutexattr_t,
                ));
                i += 1;
            }
        }
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                85 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"av1_loop_filter_alloc\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*lf_sync).cond_[j as usize] = aom_malloc(
            (::core::mem::size_of::<pthread_cond_t>() as usize).wrapping_mul(rows as usize),
        ) as *mut pthread_cond_t;
        if ((*lf_sync).cond_[j as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lf_sync->cond_[j] at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                        as *const core::ffi::c_char,
                    85,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lf_sync->cond_[j]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if !((*lf_sync).cond_[j as usize]).is_null() {
            i = 0;
            while i < rows {
                crate::platform::sync_op(crate::platform::SyncOp::CondInit(
                    &raw mut *(*((*lf_sync).cond_).as_mut_ptr().offset(j as isize))
                        .offset(i as isize),
                    0 as *const pthread_condattr_t,
                ));
                i += 1;
            }
        }
        j += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/thread_common.c\0" as *const u8 as *const core::ffi::c_char,
            94 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_loop_filter_alloc\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*lf_sync).job_mutex =
        aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as usize) as *mut pthread_mutex_t;
    if ((*lf_sync).job_mutex).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lf_sync->job_mutex at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                94,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lf_sync->job_mutex\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if !((*lf_sync).job_mutex).is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
            (*lf_sync).job_mutex,
            0 as *const pthread_mutexattr_t,
        ));
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/thread_common.c\0" as *const u8 as *const core::ffi::c_char,
            101 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_loop_filter_alloc\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*lf_sync).lfdata = aom_calloc(
        num_workers as usize,
        ::core::mem::size_of::<LFWorkerData>() as usize,
    ) as *mut LFWorkerData;
    if ((*lf_sync).lfdata).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lf_sync->lfdata at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                101,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lf_sync->lfdata\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    (*lf_sync).num_workers = num_workers;
    let mut j_0: i32 = 0;
    while j_0 < MAX_MB_PLANE {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                106 as u32,
                (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                    *b"av1_loop_filter_alloc\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*lf_sync).cur_sb_col[j_0 as usize] =
            aom_malloc((::core::mem::size_of::<i32>() as usize).wrapping_mul(rows as usize))
                as *mut i32;
        if ((*lf_sync).cur_sb_col[j_0 as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lf_sync->cur_sb_col[j] at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                        as *const core::ffi::c_char,
                    106,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lf_sync->cur_sb_col[j]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        j_0 += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/thread_common.c\0" as *const u8 as *const core::ffi::c_char,
            110 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"av1_loop_filter_alloc\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*lf_sync).job_queue = aom_malloc(
        (::core::mem::size_of::<AV1LfMTInfo>() as usize)
            .wrapping_mul(rows as usize)
            .wrapping_mul(3 as usize)
            .wrapping_mul(2 as usize),
    ) as *mut AV1LfMTInfo;
    if ((*lf_sync).job_queue).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lf_sync->job_queue at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                110,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lf_sync->job_queue\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    (*lf_sync).sync_range = get_sync_range(width);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_filter_dealloc"
)]
pub unsafe extern "C-unwind" fn av1_loop_filter_dealloc(lf_sync: *mut AV1LfSync) {
    if !lf_sync.is_null() {
        let mut j: i32 = 0;
        let mut i: i32 = 0;
        j = 0;
        while j < MAX_MB_PLANE {
            if !((*lf_sync).mutex_[j as usize]).is_null() {
                i = 0;
                while i < (*lf_sync).rows {
                    crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                        &raw mut *(*((*lf_sync).mutex_).as_mut_ptr().offset(j as isize))
                            .offset(i as isize),
                    ));
                    i += 1;
                }
                aom_free((*lf_sync).mutex_[j as usize] as *mut core::ffi::c_void);
            }
            if !((*lf_sync).cond_[j as usize]).is_null() {
                i = 0;
                while i < (*lf_sync).rows {
                    crate::platform::sync_op(crate::platform::SyncOp::CondDestroy(
                        &raw mut *(*((*lf_sync).cond_).as_mut_ptr().offset(j as isize))
                            .offset(i as isize),
                    ));
                    i += 1;
                }
                aom_free((*lf_sync).cond_[j as usize] as *mut core::ffi::c_void);
            }
            j += 1;
        }
        if !((*lf_sync).job_mutex).is_null() {
            crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy((*lf_sync).job_mutex));
            aom_free((*lf_sync).job_mutex as *mut core::ffi::c_void);
        }
        aom_free((*lf_sync).lfdata as *mut core::ffi::c_void);
        j = 0;
        while j < MAX_MB_PLANE {
            aom_free((*lf_sync).cur_sb_col[j as usize] as *mut core::ffi::c_void);
            j += 1;
        }
        aom_free((*lf_sync).job_queue as *mut core::ffi::c_void);
        memset(
            lf_sync as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<AV1LfSync>() as usize,
        );
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_alloc_cdef_sync")]
pub unsafe extern "C-unwind" fn av1_alloc_cdef_sync(
    cm: *mut AV1_COMMON,
    cdef_sync: *mut AV1CdefSync,
    num_workers: i32,
) {
    if num_workers < 1 {
        return;
    }
    if ((*cdef_sync).mutex_).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                158 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"av1_alloc_cdef_sync\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cdef_sync).mutex_ =
            aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as usize) as *mut pthread_mutex_t;
        if ((*cdef_sync).mutex_).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cdef_sync->mutex_ at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                        as *const core::ffi::c_char,
                    158,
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
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_cdef_sync")]
pub unsafe extern "C-unwind" fn av1_free_cdef_sync(cdef_sync: *mut AV1CdefSync) {
    if cdef_sync.is_null() {
        return;
    }
    if !((*cdef_sync).mutex_).is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy((*cdef_sync).mutex_));
        aom_free((*cdef_sync).mutex_ as *mut core::ffi::c_void);
    }
}
#[inline]
unsafe extern "C-unwind" fn cdef_row_mt_sync_read(cdef_sync: *mut AV1CdefSync, row: i32) {
    if row == 0 {
        return;
    }
    let cdef_row_mt: *mut AV1CdefRowSync = (*cdef_sync).cdef_row_mt;
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        (*cdef_row_mt.offset((row - 1) as isize)).row_mutex_,
    ));
    while (*cdef_row_mt.offset((row - 1) as isize)).is_row_done != 1 {
        crate::platform::sync_op(crate::platform::SyncOp::CondWait(
            (*cdef_row_mt.offset((row - 1) as isize)).row_cond_,
            (*cdef_row_mt.offset((row - 1) as isize)).row_mutex_,
        ));
    }
    (*cdef_row_mt.offset((row - 1) as isize)).is_row_done = 0;
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        (*cdef_row_mt.offset((row - 1) as isize)).row_mutex_,
    ));
}
#[inline]
unsafe extern "C-unwind" fn cdef_row_mt_sync_write(cdef_sync: *mut AV1CdefSync, row: i32) {
    let cdef_row_mt: *mut AV1CdefRowSync = (*cdef_sync).cdef_row_mt;
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        (*cdef_row_mt.offset(row as isize)).row_mutex_,
    ));
    crate::platform::sync_op(crate::platform::SyncOp::CondSignal(
        (*cdef_row_mt.offset(row as isize)).row_cond_,
    ));
    (*cdef_row_mt.offset(row as isize)).is_row_done = 1;
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        (*cdef_row_mt.offset(row as isize)).row_mutex_,
    ));
}
#[inline]
unsafe extern "C-unwind" fn sync_read(lf_sync: *mut AV1LfSync, r: i32, c: i32, plane: i32) {
    let nsync: i32 = (*lf_sync).sync_range;
    if r != 0 && c & nsync - 1 == 0 {
        let mutex: *mut pthread_mutex_t =
            &raw mut *(*((*lf_sync).mutex_).as_mut_ptr().offset(plane as isize))
                .offset((r - 1) as isize) as *mut pthread_mutex_t;
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(mutex));
        while c > *((*lf_sync).cur_sb_col[plane as usize]).offset((r - 1) as isize) - nsync {
            crate::platform::sync_op(crate::platform::SyncOp::CondWait(
                &raw mut *(*((*lf_sync).cond_).as_mut_ptr().offset(plane as isize))
                    .offset((r - 1) as isize),
                mutex,
            ));
        }
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(mutex));
    }
}
#[inline]
unsafe extern "C-unwind" fn sync_write(
    lf_sync: *mut AV1LfSync,
    r: i32,
    c: i32,
    sb_cols: i32,
    plane: i32,
) {
    let nsync: i32 = (*lf_sync).sync_range;
    let mut cur: i32 = 0;
    let mut sig: i32 = 1;
    if c < sb_cols - 1 {
        cur = c;
        if c % nsync != 0 {
            sig = 0;
        }
    } else {
        cur = sb_cols + nsync;
    }
    if sig != 0 {
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
            &raw mut *(*((*lf_sync).mutex_).as_mut_ptr().offset(plane as isize)).offset(r as isize),
        ));
        *((*lf_sync).cur_sb_col[plane as usize]).offset(r as isize) =
            if *((*lf_sync).cur_sb_col[plane as usize]).offset(r as isize) > cur {
                *((*lf_sync).cur_sb_col[plane as usize]).offset(r as isize)
            } else {
                cur
            };
        crate::platform::sync_op(crate::platform::SyncOp::CondBroadcast(
            &raw mut *(*((*lf_sync).cond_).as_mut_ptr().offset(plane as isize)).offset(r as isize),
        ));
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
            &raw mut *(*((*lf_sync).mutex_).as_mut_ptr().offset(plane as isize)).offset(r as isize),
        ));
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_thread_loop_filter_rows"
)]
pub unsafe extern "C-unwind" fn av1_thread_loop_filter_rows(
    frame_buffer: *const YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    planes: *mut macroblockd_plane,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    plane: i32,
    dir: i32,
    lpf_opt_level: i32,
    lf_sync: *mut AV1LfSync,
    error_info: *mut aom_internal_error_info,
    params_buf: *mut AV1_DEBLOCKING_PARAMETERS,
    tx_buf: *mut TX_SIZE,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let sb_cols: i32 = (*cm).mi_params.mi_cols + (1 << 7 - 2) - 1 >> 7 - 2;
    let r: i32 = mi_row >> num_mis_in_lpf_unit_height_log2;
    let mut mi_col: i32 = 0;
    let mut c: i32 = 0;
    let joint_filter_chroma: bool = lpf_opt_level == 2 && plane > AOM_PLANE_Y;
    let num_planes: i32 = if joint_filter_chroma as i32 != 0 {
        2
    } else {
        1
    };
    if cfg!(debug_assertions) as i32 != 0 && !(!joint_filter_chroma || plane == 1) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(joint_filter_chroma, plane == AOM_PLANE_U)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/av1/common/thread_common.c\0" as *const u8 as *const core::ffi::c_char,
            284 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"av1_thread_loop_filter_rows\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if dir == 0 {
        mi_col = 0;
        while mi_col < (*cm).mi_params.mi_cols {
            c = mi_col >> MAX_MIB_SIZE_LOG2;
            av1_setup_dst_planes(
                planes,
                (*(*cm).seq_params).sb_size,
                frame_buffer,
                mi_row,
                mi_col,
                plane,
                plane + num_planes,
            );
            if lpf_opt_level != 0 {
                if plane == AOM_PLANE_Y {
                    av1_filter_block_plane_vert_opt(
                        cm,
                        xd,
                        &raw mut *planes.offset(plane as isize),
                        mi_row as u32,
                        mi_col as u32,
                        params_buf,
                        tx_buf,
                        num_mis_in_lpf_unit_height_log2,
                    );
                } else {
                    av1_filter_block_plane_vert_opt_chroma(
                        cm,
                        xd,
                        &raw mut *planes.offset(plane as isize),
                        mi_row as u32,
                        mi_col as u32,
                        params_buf,
                        tx_buf,
                        plane,
                        joint_filter_chroma,
                        num_mis_in_lpf_unit_height_log2,
                    );
                }
            } else {
                av1_filter_block_plane_vert(
                    cm,
                    xd,
                    plane,
                    &raw mut *planes.offset(plane as isize),
                    mi_row as u32,
                    mi_col as u32,
                );
            }
            if !lf_sync.is_null() {
                sync_write(lf_sync, r, c, sb_cols, plane);
            }
            mi_col += MAX_MIB_SIZE;
        }
    } else if dir == 1 {
        mi_col = 0;
        while mi_col < (*cm).mi_params.mi_cols {
            c = mi_col >> MAX_MIB_SIZE_LOG2;
            if !lf_sync.is_null() {
                sync_read(lf_sync, r, c, plane);
                sync_read(lf_sync, r + 1, c, plane);
            }
            if !lf_sync.is_null() && (*lf_sync).num_workers > 1 {
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*lf_sync).job_mutex));
                let lf_mt_exit: bool = (*lf_sync).lf_mt_exit;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                    (*lf_sync).job_mutex,
                ));
                if lf_mt_exit {
                    return;
                }
            }
            av1_setup_dst_planes(
                planes,
                (*(*cm).seq_params).sb_size,
                frame_buffer,
                mi_row,
                mi_col,
                plane,
                plane + num_planes,
            );
            if lpf_opt_level != 0 {
                if plane == AOM_PLANE_Y {
                    av1_filter_block_plane_horz_opt(
                        cm,
                        xd,
                        &raw mut *planes.offset(plane as isize),
                        mi_row as u32,
                        mi_col as u32,
                        params_buf,
                        tx_buf,
                        num_mis_in_lpf_unit_height_log2,
                    );
                } else {
                    av1_filter_block_plane_horz_opt_chroma(
                        cm,
                        xd,
                        &raw mut *planes.offset(plane as isize),
                        mi_row as u32,
                        mi_col as u32,
                        params_buf,
                        tx_buf,
                        plane,
                        joint_filter_chroma,
                        num_mis_in_lpf_unit_height_log2,
                    );
                }
            } else {
                av1_filter_block_plane_horz(
                    cm,
                    xd,
                    plane,
                    &raw mut *planes.offset(plane as isize),
                    mi_row as u32,
                    mi_col as u32,
                );
            }
            mi_col += MAX_MIB_SIZE;
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_set_vert_loop_filter_done"
)]
pub unsafe extern "C-unwind" fn av1_set_vert_loop_filter_done(
    cm: *mut AV1_COMMON,
    lf_sync: *mut AV1LfSync,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let mut plane: i32 = 0;
    let mut sb_row: i32 = 0;
    let sb_cols: i32 = (*cm).mi_params.mi_cols + (1 << num_mis_in_lpf_unit_height_log2) - 1
        >> num_mis_in_lpf_unit_height_log2;
    let sb_rows: i32 = (*cm).mi_params.mi_rows + (1 << num_mis_in_lpf_unit_height_log2) - 1
        >> num_mis_in_lpf_unit_height_log2;
    sb_row = 0;
    while sb_row < sb_rows {
        plane = 0;
        while plane < MAX_MB_PLANE {
            sync_write(lf_sync, sb_row, sb_cols - 1, sb_cols, plane);
            plane += 1;
        }
        sb_row += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn sync_lf_workers(
    workers: *mut AVxWorker,
    cm: *mut AV1_COMMON,
    num_workers: i32,
) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let mut had_error: i32 = (*workers.offset(0)).had_error;
    let mut error_info: aom_internal_error_info = aom_internal_error_info {
        error_code: AOM_CODEC_OK,
        has_detail: 0,
        detail: [0; 200],
        setjmp: 0,
        jmp: core::mem::zeroed(),
    };
    if had_error != 0 {
        let worker: *mut AVxWorker = &raw mut *workers.offset(0) as *mut AVxWorker;
        error_info = (*((*worker).data2 as *mut LFWorkerData)).error_info;
    }
    let mut i: i32 = num_workers - 1;
    while i > 0 {
        let worker_0: *mut AVxWorker = &raw mut *workers.offset(i as isize) as *mut AVxWorker;
        if ((*winterface).sync).expect("non-null function pointer")(worker_0) == 0 {
            had_error = 1;
            error_info = (*((*worker_0).data2 as *mut LFWorkerData)).error_info;
        }
        i -= 1;
    }
    if had_error != 0 {
        aom_internal_error_copy((*cm).error, &raw mut error_info);
    }
}
unsafe extern "C-unwind" fn loop_filter_row_worker(
    arg1: *mut core::ffi::c_void,
    arg2: *mut core::ffi::c_void,
) -> i32 {
    let lf_sync: *mut AV1LfSync = arg1 as *mut AV1LfSync;
    let lf_data: *mut LFWorkerData = arg2 as *mut LFWorkerData;
    let mut cur_job_info: *mut AV1LfMTInfo = 0 as *mut AV1LfMTInfo;
    let job_mutex_: *mut pthread_mutex_t = (*lf_sync).job_mutex;
    let error_info: *mut aom_internal_error_info = &raw mut (*lf_data).error_info;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            loop {
                cur_job_info = get_lf_job_info(lf_sync);
                if cur_job_info.is_null() {
                    break;
                }
                let lpf_opt_level: i32 = (*cur_job_info).lpf_opt_level;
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
                    error_info,
                    ((*lf_data).params_buf).as_mut_ptr(),
                    ((*lf_data).tx_buf).as_mut_ptr(),
                    MAX_MIB_SIZE_LOG2,
                );
            }
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(job_mutex_));
                (*lf_sync).lf_mt_exit = 1 != 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(job_mutex_));
                av1_set_vert_loop_filter_done(
                    (*lf_data).cm as *mut AV1_COMMON,
                    lf_sync,
                    MAX_MIB_SIZE_LOG2,
                );
                return 0;
            }
        }
    }
}
unsafe extern "C-unwind" fn loop_filter_rows_mt(
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    start: i32,
    stop: i32,
    planes_to_lf: *const i32,
    workers: *mut AVxWorker,
    num_workers: i32,
    lf_sync: *mut AV1LfSync,
    lpf_opt_level: i32,
) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let mut i: i32 = 0;
    loop_filter_frame_mt_init(
        cm,
        start,
        stop,
        planes_to_lf,
        num_workers,
        lf_sync,
        lpf_opt_level,
        MAX_MIB_SIZE_LOG2,
    );
    i = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker = &raw mut *workers.offset(i as isize) as *mut AVxWorker;
        let lf_data: *mut LFWorkerData =
            &raw mut *((*lf_sync).lfdata).offset(i as isize) as *mut LFWorkerData;
        (*worker).hook = Some(loop_filter_row_worker);
        (*worker).data1 = lf_sync as *mut core::ffi::c_void;
        (*worker).data2 = lf_data as *mut core::ffi::c_void;
        loop_filter_data_reset(lf_data, frame, cm as *mut AV1Common, xd);
        (*worker).had_error = 0;
        if i == 0 {
            ((*winterface).execute).expect("non-null function pointer")(worker);
        } else {
            ((*winterface).launch).expect("non-null function pointer")(worker);
        }
        i -= 1;
    }
    sync_lf_workers(workers, cm, num_workers);
}
unsafe extern "C-unwind" fn loop_filter_rows(
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    start: i32,
    stop: i32,
    planes_to_lf: *const i32,
    lpf_opt_level: i32,
) {
    let mut mi_row: i32 = 0;
    let mut plane: i32 = 0;
    let mut dir: i32 = 0;
    let mut params_buf: [AV1_DEBLOCKING_PARAMETERS; 32] = [AV1_DEBLOCKING_PARAMETERS {
        filter_length: 0,
        lfthr: 0 as *const loop_filter_thresh,
    }; 32];
    let mut tx_buf: [TX_SIZE; 32] = [0; 32];
    mi_row = start;
    while mi_row < stop {
        plane = 0;
        while plane < MAX_MB_PLANE {
            if !skip_loop_filter_plane(planes_to_lf, plane, lpf_opt_level) {
                dir = 0;
                while dir < 2 {
                    av1_thread_loop_filter_rows(
                        frame,
                        cm,
                        ((*xd).plane).as_mut_ptr(),
                        xd,
                        mi_row,
                        plane,
                        dir,
                        lpf_opt_level,
                        0 as *mut AV1LfSync,
                        (*xd).error_info,
                        params_buf.as_mut_ptr(),
                        tx_buf.as_mut_ptr(),
                        MAX_MIB_SIZE_LOG2,
                    );
                    dir += 1;
                }
            }
            plane += 1;
        }
        mi_row += MAX_MIB_SIZE;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_filter_frame_mt"
)]
pub unsafe extern "C-unwind" fn av1_loop_filter_frame_mt(
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    plane_start: i32,
    plane_end: i32,
    partial_frame: i32,
    workers: *mut AVxWorker,
    num_workers: i32,
    lf_sync: *mut AV1LfSync,
    lpf_opt_level: i32,
) {
    let mut start_mi_row: i32 = 0;
    let mut end_mi_row: i32 = 0;
    let mut mi_rows_to_filter: i32 = 0;
    let mut planes_to_lf: [i32; 3] = [0; 3];
    if check_planes_to_loop_filter(
        &raw mut (*cm).lf,
        planes_to_lf.as_mut_ptr(),
        plane_start,
        plane_end,
    ) == 0
    {
        return;
    }
    start_mi_row = 0;
    mi_rows_to_filter = (*cm).mi_params.mi_rows;
    if partial_frame != 0 && (*cm).mi_params.mi_rows > 8 {
        start_mi_row = (*cm).mi_params.mi_rows >> 1;
        start_mi_row = (start_mi_row as u32 & 0xfffffff8 as u32) as i32;
        mi_rows_to_filter = if (*cm).mi_params.mi_rows / 8 > 8 {
            (*cm).mi_params.mi_rows / 8
        } else {
            8
        };
    }
    end_mi_row = start_mi_row + mi_rows_to_filter;
    av1_loop_filter_frame_init(cm as *mut AV1Common, plane_start, plane_end);
    if num_workers > 1 {
        loop_filter_rows_mt(
            frame,
            cm,
            xd,
            start_mi_row,
            end_mi_row,
            planes_to_lf.as_mut_ptr() as *const i32,
            workers,
            num_workers,
            lf_sync,
            lpf_opt_level,
        );
    } else {
        loop_filter_rows(
            frame,
            cm,
            xd,
            start_mi_row,
            end_mi_row,
            planes_to_lf.as_mut_ptr() as *const i32,
            lpf_opt_level,
        );
    };
}
#[inline]
unsafe extern "C-unwind" fn lr_sync_read(
    lr_sync: *mut core::ffi::c_void,
    r: i32,
    c: i32,
    plane: i32,
) {
    let loop_res_sync: *mut AV1LrSync = lr_sync as *mut AV1LrSync;
    let nsync: i32 = (*loop_res_sync).sync_range;
    if r != 0 && c & nsync - 1 == 0 {
        let mutex: *mut pthread_mutex_t = &raw mut *(*((*loop_res_sync).mutex_)
            .as_mut_ptr()
            .offset(plane as isize))
        .offset((r - 1) as isize) as *mut pthread_mutex_t;
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(mutex));
        while c > *((*loop_res_sync).cur_sb_col[plane as usize]).offset((r - 1) as isize) - nsync {
            crate::platform::sync_op(crate::platform::SyncOp::CondWait(
                &raw mut *(*((*loop_res_sync).cond_).as_mut_ptr().offset(plane as isize))
                    .offset((r - 1) as isize),
                mutex,
            ));
        }
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(mutex));
    }
}
#[inline]
unsafe extern "C-unwind" fn lr_sync_write(
    lr_sync: *mut core::ffi::c_void,
    r: i32,
    c: i32,
    sb_cols: i32,
    plane: i32,
) {
    let loop_res_sync: *mut AV1LrSync = lr_sync as *mut AV1LrSync;
    let nsync: i32 = (*loop_res_sync).sync_range;
    let mut cur: i32 = 0;
    let mut sig: i32 = 1;
    if c < sb_cols - 1 {
        cur = c;
        if c % nsync != 0 {
            sig = 0;
        }
    } else {
        cur = sb_cols + nsync;
    }
    if sig != 0 {
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
            &raw mut *(*((*loop_res_sync).mutex_)
                .as_mut_ptr()
                .offset(plane as isize))
            .offset(r as isize),
        ));
        *((*loop_res_sync).cur_sb_col[plane as usize]).offset(r as isize) =
            if *((*loop_res_sync).cur_sb_col[plane as usize]).offset(r as isize) > cur {
                *((*loop_res_sync).cur_sb_col[plane as usize]).offset(r as isize)
            } else {
                cur
            };
        crate::platform::sync_op(crate::platform::SyncOp::CondBroadcast(
            &raw mut *(*((*loop_res_sync).cond_).as_mut_ptr().offset(plane as isize))
                .offset(r as isize),
        ));
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
            &raw mut *(*((*loop_res_sync).mutex_)
                .as_mut_ptr()
                .offset(plane as isize))
            .offset(r as isize),
        ));
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_restoration_alloc"
)]
pub unsafe extern "C-unwind" fn av1_loop_restoration_alloc(
    lr_sync: *mut AV1LrSync,
    cm: *mut AV1_COMMON,
    num_workers: i32,
    num_rows_lr: i32,
    num_planes: i32,
    width: i32,
) {
    (*lr_sync).rows = num_rows_lr;
    (*lr_sync).num_planes = num_planes;
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    j = 0;
    while j < num_planes {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                600 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"av1_loop_restoration_alloc\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*lr_sync).mutex_[j as usize] = aom_malloc(
            (::core::mem::size_of::<pthread_mutex_t>() as usize).wrapping_mul(num_rows_lr as usize),
        ) as *mut pthread_mutex_t;
        if ((*lr_sync).mutex_[j as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lr_sync->mutex_[j] at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                        as *const core::ffi::c_char,
                    600,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lr_sync->mutex_[j]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if !((*lr_sync).mutex_[j as usize]).is_null() {
            i = 0;
            while i < num_rows_lr {
                crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                    &raw mut *(*((*lr_sync).mutex_).as_mut_ptr().offset(j as isize))
                        .offset(i as isize),
                    0 as *const pthread_mutexattr_t,
                ));
                i += 1;
            }
        }
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                608 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"av1_loop_restoration_alloc\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*lr_sync).cond_[j as usize] = aom_malloc(
            (::core::mem::size_of::<pthread_cond_t>() as usize).wrapping_mul(num_rows_lr as usize),
        ) as *mut pthread_cond_t;
        if ((*lr_sync).cond_[j as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lr_sync->cond_[j] at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                        as *const core::ffi::c_char,
                    608,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lr_sync->cond_[j]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        if !((*lr_sync).cond_[j as usize]).is_null() {
            i = 0;
            while i < num_rows_lr {
                crate::platform::sync_op(crate::platform::SyncOp::CondInit(
                    &raw mut *(*((*lr_sync).cond_).as_mut_ptr().offset(j as isize))
                        .offset(i as isize),
                    0 as *const pthread_condattr_t,
                ));
                i += 1;
            }
        }
        j += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/thread_common.c\0" as *const u8 as *const core::ffi::c_char,
            617 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_loop_restoration_alloc\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*lr_sync).job_mutex =
        aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as usize) as *mut pthread_mutex_t;
    if ((*lr_sync).job_mutex).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lr_sync->job_mutex at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                617,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lr_sync->job_mutex\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    if !((*lr_sync).job_mutex).is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
            (*lr_sync).job_mutex,
            0 as *const pthread_mutexattr_t,
        ));
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/thread_common.c\0" as *const u8 as *const core::ffi::c_char,
            624 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_loop_restoration_alloc\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*lr_sync).lrworkerdata = aom_calloc(
        num_workers as usize,
        ::core::mem::size_of::<LRWorkerData>() as usize,
    ) as *mut LRWorkerData;
    if ((*lr_sync).lrworkerdata).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lr_sync->lrworkerdata at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                624,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lr_sync->lrworkerdata\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
    }
    (*lr_sync).num_workers = num_workers;
    let mut worker_idx: i32 = 0;
    while worker_idx < num_workers {
        if worker_idx < num_workers - 1 {
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                        as *const core::ffi::c_char,
                    630 as u32,
                    (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                        *b"av1_loop_restoration_alloc\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let fresh7 =
                &raw mut (*((*lr_sync).lrworkerdata).offset(worker_idx as isize)).rst_tmpbuf;
            *fresh7 = aom_memalign(
                16 as usize,
                (((256 * 3 / 2 + 2 * 3 + 16) * (256 * 3 / 2 + 2 * 3 + 8) * 2) as usize)
                    .wrapping_mul(::core::mem::size_of::<i32>() as usize),
            ) as *mut i32;
            if ((*((*lr_sync).lrworkerdata).offset(worker_idx as isize)).rst_tmpbuf).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate lr_sync->lrworkerdata[worker_idx].rst_tmpbuf at %s:%d\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                            as *const core::ffi::c_char,
                        630,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate lr_sync->lrworkerdata[worker_idx].rst_tmpbuf\0"
                            as *const u8 as *const core::ffi::c_char,
                    );
                }
            }
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                        as *const core::ffi::c_char,
                    632 as u32,
                    (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                        *b"av1_loop_restoration_alloc\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let fresh8 = &raw mut (*((*lr_sync).lrworkerdata).offset(worker_idx as isize)).rlbs;
            *fresh8 = aom_malloc(::core::mem::size_of::<RestorationLineBuffers>() as usize);
            if ((*((*lr_sync).lrworkerdata).offset(worker_idx as isize)).rlbs).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate lr_sync->lrworkerdata[worker_idx].rlbs at %s:%d\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                            as *const core::ffi::c_char,
                        632,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate lr_sync->lrworkerdata[worker_idx].rlbs\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
        } else {
            let fresh9 =
                &raw mut (*((*lr_sync).lrworkerdata).offset(worker_idx as isize)).rst_tmpbuf;
            *fresh9 = (*cm).rst_tmpbuf;
            let fresh10 = &raw mut (*((*lr_sync).lrworkerdata).offset(worker_idx as isize)).rlbs;
            *fresh10 = (*cm).rlbs as *mut core::ffi::c_void;
        }
        worker_idx += 1;
    }
    let mut j_0: i32 = 0;
    while j_0 < num_planes {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                643 as u32,
                (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                    *b"av1_loop_restoration_alloc\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*lr_sync).cur_sb_col[j_0 as usize] =
            aom_malloc((::core::mem::size_of::<i32>() as usize).wrapping_mul(num_rows_lr as usize))
                as *mut i32;
        if ((*lr_sync).cur_sb_col[j_0 as usize]).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lr_sync->cur_sb_col[j] at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                        as *const core::ffi::c_char,
                    643,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate lr_sync->cur_sb_col[j]\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        j_0 += 1;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/thread_common.c\0" as *const u8 as *const core::ffi::c_char,
            647 as u32,
            (::core::mem::transmute::<[u8; 27], [core::ffi::c_char; 27]>(
                *b"av1_loop_restoration_alloc\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    (*lr_sync).job_queue = aom_malloc(
        (::core::mem::size_of::<AV1LrMTInfo>() as usize)
            .wrapping_mul(num_rows_lr as usize)
            .wrapping_mul(num_planes as usize),
    ) as *mut AV1LrMTInfo;
    if ((*lr_sync).job_queue).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lr_sync->job_queue at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                    as *const core::ffi::c_char,
                647,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate lr_sync->job_queue\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    (*lr_sync).sync_range = get_lr_sync_range(width);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_restoration_dealloc"
)]
pub unsafe extern "C-unwind" fn av1_loop_restoration_dealloc(lr_sync: *mut AV1LrSync) {
    if !lr_sync.is_null() {
        let mut j: i32 = 0;
        let mut i: i32 = 0;
        j = 0;
        while j < MAX_MB_PLANE {
            if !((*lr_sync).mutex_[j as usize]).is_null() {
                i = 0;
                while i < (*lr_sync).rows {
                    crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                        &raw mut *(*((*lr_sync).mutex_).as_mut_ptr().offset(j as isize))
                            .offset(i as isize),
                    ));
                    i += 1;
                }
                aom_free((*lr_sync).mutex_[j as usize] as *mut core::ffi::c_void);
            }
            if !((*lr_sync).cond_[j as usize]).is_null() {
                i = 0;
                while i < (*lr_sync).rows {
                    crate::platform::sync_op(crate::platform::SyncOp::CondDestroy(
                        &raw mut *(*((*lr_sync).cond_).as_mut_ptr().offset(j as isize))
                            .offset(i as isize),
                    ));
                    i += 1;
                }
                aom_free((*lr_sync).cond_[j as usize] as *mut core::ffi::c_void);
            }
            j += 1;
        }
        if !((*lr_sync).job_mutex).is_null() {
            crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy((*lr_sync).job_mutex));
            aom_free((*lr_sync).job_mutex as *mut core::ffi::c_void);
        }
        j = 0;
        while j < MAX_MB_PLANE {
            aom_free((*lr_sync).cur_sb_col[j as usize] as *mut core::ffi::c_void);
            j += 1;
        }
        aom_free((*lr_sync).job_queue as *mut core::ffi::c_void);
        if !((*lr_sync).lrworkerdata).is_null() {
            let mut worker_idx: i32 = 0;
            while worker_idx < (*lr_sync).num_workers - 1 {
                let workerdata_data: *mut LRWorkerData =
                    ((*lr_sync).lrworkerdata).offset(worker_idx as isize);
                aom_free((*workerdata_data).rst_tmpbuf as *mut core::ffi::c_void);
                aom_free((*workerdata_data).rlbs);
                worker_idx += 1;
            }
            aom_free((*lr_sync).lrworkerdata as *mut core::ffi::c_void);
        }
        memset(
            lr_sync as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<AV1LrSync>() as usize,
        );
    }
}
unsafe extern "C-unwind" fn enqueue_lr_jobs(
    lr_sync: *mut AV1LrSync,
    lr_ctxt: *mut AV1LrStruct,
    cm: *mut AV1_COMMON,
) {
    let ctxt: *mut FilterFrameCtxt = ((*lr_ctxt).ctxt).as_mut_ptr();
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let lr_job_queue: *mut AV1LrMTInfo = (*lr_sync).job_queue;
    let mut lr_job_counter: [i32; 2] = [0; 2];
    let mut num_even_lr_jobs: i32 = 0;
    (*lr_sync).jobs_enqueued = 0;
    (*lr_sync).jobs_dequeued = 0;
    let mut plane: i32 = 0;
    while plane < num_planes {
        if !((*cm).rst_info[plane as usize].frame_restoration_type as u32
            == RESTORE_NONE as i32 as u32)
        {
            num_even_lr_jobs = num_even_lr_jobs
                + ((*(*ctxt.offset(plane as isize)).rsi).vert_units as i32 + 1 >> 1);
        }
        plane += 1;
    }
    lr_job_counter[0] = 0;
    lr_job_counter[1] = num_even_lr_jobs;
    let mut plane_0: i32 = 0;
    while plane_0 < num_planes {
        if !((*cm).rst_info[plane_0 as usize].frame_restoration_type as u32
            == RESTORE_NONE as i32 as u32)
        {
            let is_uv: i32 = (plane_0 > 0) as i32;
            let ss_y: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_y != 0) as i32;
            let unit_size: i32 = (*(*ctxt.offset(plane_0 as isize)).rsi).restoration_unit_size;
            let plane_h: i32 = (*ctxt.offset(plane_0 as isize)).plane_h;
            let ext_size: i32 = unit_size * 3 / 2;
            let mut y0: i32 = 0;
            let mut i: i32 = 0;
            while y0 < plane_h {
                let remaining_h: i32 = plane_h - y0;
                let h: i32 = if remaining_h < ext_size {
                    remaining_h
                } else {
                    unit_size
                };
                let mut limits: RestorationTileLimits = RestorationTileLimits {
                    h_start: 0,
                    h_end: 0,
                    v_start: 0,
                    v_end: 0,
                };
                limits.v_start = y0;
                limits.v_end = y0 + h;
                if cfg!(debug_assertions) as i32 != 0 && !(limits.v_end <= plane_h) {
                    crate::platform::ferrisma_assert_fail(
                        b"limits.v_end <= plane_h\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                            as *const core::ffi::c_char,
                        735 as u32,
                        (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                            *b"enqueue_lr_jobs\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                let voffset: i32 = RESTORATION_UNIT_OFFSET >> ss_y;
                limits.v_start = if 0 > limits.v_start - voffset {
                    0
                } else {
                    limits.v_start - voffset
                };
                if limits.v_end < plane_h {
                    limits.v_end -= voffset;
                }
                if cfg!(debug_assertions) as i32 != 0 && !(lr_job_counter[0] <= num_even_lr_jobs) {
                    crate::platform::ferrisma_assert_fail(
                        b"lr_job_counter[0] <= num_even_lr_jobs\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                            as *const core::ffi::c_char,
                        741 as u32,
                        (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                            *b"enqueue_lr_jobs\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                (*lr_job_queue.offset(lr_job_counter[(i & 1) as usize] as isize)).lr_unit_row = i;
                (*lr_job_queue.offset(lr_job_counter[(i & 1) as usize] as isize)).plane = plane_0;
                (*lr_job_queue.offset(lr_job_counter[(i & 1) as usize] as isize)).v_start =
                    limits.v_start;
                (*lr_job_queue.offset(lr_job_counter[(i & 1) as usize] as isize)).v_end =
                    limits.v_end;
                (*lr_job_queue.offset(lr_job_counter[(i & 1) as usize] as isize)).sync_mode = i & 1;
                if i & 1 == 0 {
                    (*lr_job_queue.offset(lr_job_counter[(i & 1) as usize] as isize))
                        .v_copy_start = limits.v_start + RESTORATION_BORDER;
                    (*lr_job_queue.offset(lr_job_counter[(i & 1) as usize] as isize)).v_copy_end =
                        limits.v_end - RESTORATION_BORDER;
                    if i == 0 {
                        if cfg!(debug_assertions) as i32 != 0 && !(limits.v_start == 0) {
                            crate::platform::ferrisma_assert_fail(
                                b"limits.v_start == 0\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                754 as u32,
                                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                                    *b"enqueue_lr_jobs\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        (*lr_job_queue.offset(lr_job_counter[(i & 1) as usize] as isize))
                            .v_copy_start = 0;
                    }
                    if i == (*(*ctxt.offset(plane_0 as isize)).rsi).vert_units - 1 {
                        if cfg!(debug_assertions) as i32 != 0 && !(limits.v_end == plane_h) {
                            crate::platform::ferrisma_assert_fail(
                                b"limits.v_end == plane_h\0" as *const u8
                                    as *const core::ffi::c_char,
                                b"upstream/aom/av1/common/thread_common.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                758 as u32,
                                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                                    *b"enqueue_lr_jobs\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        (*lr_job_queue.offset(lr_job_counter[(i & 1) as usize] as isize))
                            .v_copy_end = plane_h;
                    }
                } else {
                    (*lr_job_queue.offset(lr_job_counter[(i & 1) as usize] as isize))
                        .v_copy_start = if limits.v_start - 3 > 0 {
                        limits.v_start - 3
                    } else {
                        0
                    };
                    (*lr_job_queue.offset(lr_job_counter[(i & 1) as usize] as isize)).v_copy_end =
                        if (limits.v_end + 3) < plane_h {
                            limits.v_end + 3
                        } else {
                            plane_h
                        };
                }
                lr_job_counter[(i & 1) as usize] += 1;
                (*lr_sync).jobs_enqueued += 1;
                y0 += h;
                i += 1;
            }
        }
        plane_0 += 1;
    }
}
unsafe extern "C-unwind" fn get_lr_job_info(lr_sync: *mut AV1LrSync) -> *mut AV1LrMTInfo {
    let mut cur_job_info: *mut AV1LrMTInfo = 0 as *mut AV1LrMTInfo;
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*lr_sync).job_mutex));
    if !(*lr_sync).lr_mt_exit && (*lr_sync).jobs_dequeued < (*lr_sync).jobs_enqueued {
        cur_job_info = ((*lr_sync).job_queue).offset((*lr_sync).jobs_dequeued as isize);
        (*lr_sync).jobs_dequeued += 1;
    }
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*lr_sync).job_mutex));
    return cur_job_info;
}
unsafe extern "C-unwind" fn set_loop_restoration_done(
    lr_sync: *mut AV1LrSync,
    ctxt: *mut FilterFrameCtxt,
) {
    let mut plane: i32 = 0;
    while plane < MAX_MB_PLANE {
        if !((*(*ctxt.offset(plane as isize)).rsi).frame_restoration_type as u32
            == RESTORE_NONE as i32 as u32)
        {
            let mut y0: i32 = 0;
            let mut row_number: i32 = 0;
            let unit_size: i32 = (*(*ctxt.offset(plane as isize)).rsi).restoration_unit_size;
            let plane_h: i32 = (*ctxt.offset(plane as isize)).plane_h;
            let ext_size: i32 = unit_size * 3 / 2;
            let hnum_rest_units: i32 = (*(*ctxt.offset(plane as isize)).rsi).horz_units;
            while y0 < plane_h {
                let remaining_h: i32 = plane_h - y0;
                let h: i32 = if remaining_h < ext_size {
                    remaining_h
                } else {
                    unit_size
                };
                lr_sync_write(
                    lr_sync as *mut core::ffi::c_void,
                    row_number,
                    hnum_rest_units - 1,
                    hnum_rest_units,
                    plane,
                );
                y0 += h;
                row_number += 1;
            }
        }
        plane += 1;
    }
}
unsafe extern "C-unwind" fn loop_restoration_row_worker(
    arg1: *mut core::ffi::c_void,
    arg2: *mut core::ffi::c_void,
) -> i32 {
    let lr_sync: *mut AV1LrSync = arg1 as *mut AV1LrSync;
    let lrworkerdata: *mut LRWorkerData = arg2 as *mut LRWorkerData;
    let lr_ctxt: *mut AV1LrStruct = (*lrworkerdata).lr_ctxt as *mut AV1LrStruct;
    let ctxt: *mut FilterFrameCtxt = ((*lr_ctxt).ctxt).as_mut_ptr();
    let mut lr_unit_row: i32 = 0;
    let mut plane: i32 = 0;
    let mut plane_w: i32 = 0;
    let job_mutex_: *mut pthread_mutex_t = (*lr_sync).job_mutex;
    let error_info: *mut aom_internal_error_info = &raw mut (*lrworkerdata).error_info;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            static copy_funs: [copy_fun; 3] = [
                Some(aom_yv12_partial_coloc_copy_y_c),
                Some(aom_yv12_partial_coloc_copy_u_c),
                Some(aom_yv12_partial_coloc_copy_v_c),
            ];
            loop {
                let cur_job_info: *mut AV1LrMTInfo = get_lr_job_info(lr_sync);
                if cur_job_info.is_null() {
                    break;
                }
                let mut limits: RestorationTileLimits = RestorationTileLimits {
                    h_start: 0,
                    h_end: 0,
                    v_start: 0,
                    v_end: 0,
                };
                let mut on_sync_read: sync_read_fn_t = None;
                let mut on_sync_write: sync_write_fn_t = None;
                limits.v_start = (*cur_job_info).v_start;
                limits.v_end = (*cur_job_info).v_end;
                lr_unit_row = (*cur_job_info).lr_unit_row;
                plane = (*cur_job_info).plane;
                plane_w = (*ctxt.offset(plane as isize)).plane_w;
                on_sync_read = (if (*cur_job_info).sync_mode == 1 {
                    Some(
                        lr_sync_read
                            as unsafe extern "C-unwind" fn(
                                *mut core::ffi::c_void,
                                i32,
                                i32,
                                i32,
                            ) -> (),
                    )
                } else {
                    Some(
                        av1_lr_sync_read_dummy
                            as unsafe extern "C-unwind" fn(
                                *mut core::ffi::c_void,
                                i32,
                                i32,
                                i32,
                            ) -> (),
                    )
                }) as sync_read_fn_t;
                on_sync_write = (if (*cur_job_info).sync_mode == 0 {
                    Some(
                        lr_sync_write
                            as unsafe extern "C-unwind" fn(
                                *mut core::ffi::c_void,
                                i32,
                                i32,
                                i32,
                                i32,
                            ) -> (),
                    )
                } else {
                    Some(
                        av1_lr_sync_write_dummy
                            as unsafe extern "C-unwind" fn(
                                *mut core::ffi::c_void,
                                i32,
                                i32,
                                i32,
                                i32,
                            ) -> (),
                    )
                }) as sync_write_fn_t;
                av1_foreach_rest_unit_in_row(
                    &raw mut limits,
                    plane_w,
                    (*lr_ctxt).on_rest_unit,
                    lr_unit_row,
                    (*(*ctxt.offset(plane as isize)).rsi).restoration_unit_size,
                    (*(*ctxt.offset(plane as isize)).rsi).horz_units,
                    (*(*ctxt.offset(plane as isize)).rsi).vert_units,
                    plane,
                    &raw mut *ctxt.offset(plane as isize) as *mut FilterFrameCtxt
                        as *mut core::ffi::c_void,
                    (*lrworkerdata).rst_tmpbuf,
                    (*lrworkerdata).rlbs as *mut RestorationLineBuffers,
                    on_sync_read,
                    on_sync_write,
                    lr_sync as *mut AV1LrSyncData,
                    error_info,
                );
                (copy_funs[plane as usize]).expect("non-null function pointer")(
                    (*lr_ctxt).dst,
                    (*lr_ctxt).frame,
                    0,
                    plane_w,
                    (*cur_job_info).v_copy_start,
                    (*cur_job_info).v_copy_end,
                );
                if (*lrworkerdata).do_extend_border != 0 {
                    aom_extend_frame_borders_plane_row_c(
                        (*lr_ctxt).frame,
                        plane,
                        (*cur_job_info).v_copy_start,
                        (*cur_job_info).v_copy_end,
                    );
                }
            }
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(job_mutex_));
                (*lr_sync).lr_mt_exit = 1 != 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(job_mutex_));
                set_loop_restoration_done(lr_sync, ((*lr_ctxt).ctxt).as_mut_ptr());
                return 0;
            }
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn sync_lr_workers(
    workers: *mut AVxWorker,
    cm: *mut AV1_COMMON,
    num_workers: i32,
) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let mut had_error: i32 = (*workers.offset(0)).had_error;
    let mut error_info: aom_internal_error_info = aom_internal_error_info {
        error_code: AOM_CODEC_OK,
        has_detail: 0,
        detail: [0; 200],
        setjmp: 0,
        jmp: core::mem::zeroed(),
    };
    if had_error != 0 {
        let worker: *mut AVxWorker = &raw mut *workers.offset(0) as *mut AVxWorker;
        error_info = (*((*worker).data2 as *mut LRWorkerData)).error_info;
    }
    let mut i: i32 = num_workers - 1;
    while i > 0 {
        let worker_0: *mut AVxWorker = &raw mut *workers.offset(i as isize) as *mut AVxWorker;
        if ((*winterface).sync).expect("non-null function pointer")(worker_0) == 0 {
            had_error = 1;
            error_info = (*((*worker_0).data2 as *mut LRWorkerData)).error_info;
        }
        i -= 1;
    }
    if had_error != 0 {
        aom_internal_error_copy((*cm).error, &raw mut error_info);
    }
}
unsafe extern "C-unwind" fn foreach_rest_unit_in_planes_mt(
    lr_ctxt: *mut AV1LrStruct,
    workers: *mut AVxWorker,
    num_workers: i32,
    lr_sync: *mut AV1LrSync,
    cm: *mut AV1_COMMON,
    do_extend_border: i32,
) {
    let ctxt: *mut FilterFrameCtxt = ((*lr_ctxt).ctxt).as_mut_ptr();
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let mut num_rows_lr: i32 = 0;
    let mut plane: i32 = 0;
    while plane < num_planes {
        if !((*cm).rst_info[plane as usize].frame_restoration_type as u32
            == RESTORE_NONE as i32 as u32)
        {
            let plane_h: i32 = (*ctxt.offset(plane as isize)).plane_h;
            let unit_size: i32 = (*cm).rst_info[plane as usize].restoration_unit_size;
            num_rows_lr = if num_rows_lr > av1_lr_count_units(unit_size, plane_h) {
                num_rows_lr
            } else {
                av1_lr_count_units(unit_size, plane_h)
            };
        }
        plane += 1;
    }
    let mut i: i32 = 0;
    if (*lr_sync).sync_range == 0
        || num_rows_lr > (*lr_sync).rows
        || num_workers > (*lr_sync).num_workers
        || num_planes > (*lr_sync).num_planes
    {
        av1_loop_restoration_dealloc(lr_sync);
        av1_loop_restoration_alloc(
            lr_sync,
            cm,
            num_workers,
            num_rows_lr,
            num_planes,
            (*cm).width,
        );
    }
    (*lr_sync).lr_mt_exit = 0 != 0;
    i = 0;
    while i < num_planes {
        memset(
            (*lr_sync).cur_sb_col[i as usize] as *mut core::ffi::c_void,
            -1,
            (::core::mem::size_of::<i32>() as usize).wrapping_mul(num_rows_lr as usize),
        );
        i += 1;
    }
    enqueue_lr_jobs(lr_sync, lr_ctxt, cm);
    i = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker = &raw mut *workers.offset(i as isize) as *mut AVxWorker;
        let fresh6 = &raw mut (*((*lr_sync).lrworkerdata).offset(i as isize)).lr_ctxt;
        *fresh6 = lr_ctxt as *mut core::ffi::c_void;
        (*((*lr_sync).lrworkerdata).offset(i as isize)).do_extend_border = do_extend_border;
        (*worker).hook = Some(loop_restoration_row_worker);
        (*worker).data1 = lr_sync as *mut core::ffi::c_void;
        (*worker).data2 = &raw mut *((*lr_sync).lrworkerdata).offset(i as isize)
            as *mut LRWorkerData as *mut core::ffi::c_void;
        (*worker).had_error = 0;
        if i == 0 {
            ((*winterface).execute).expect("non-null function pointer")(worker);
        } else {
            ((*winterface).launch).expect("non-null function pointer")(worker);
        }
        i -= 1;
    }
    sync_lr_workers(workers, cm, num_workers);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_loop_restoration_filter_frame_mt"
)]
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_frame_mt(
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    optimized_lr: i32,
    workers: *mut AVxWorker,
    num_workers: i32,
    lr_sync: *mut AV1LrSync,
    lr_ctxt: *mut core::ffi::c_void,
    do_extend_border: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && (*cm).features.all_lossless {
        crate::platform::ferrisma_assert_fail(
            b"!cm->features.all_lossless\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/thread_common.c\0" as *const u8 as *const core::ffi::c_char,
            987 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"av1_loop_restoration_filter_frame_mt\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let loop_rest_ctxt: *mut AV1LrStruct = lr_ctxt as *mut AV1LrStruct;
    av1_loop_restoration_filter_frame_init(
        loop_rest_ctxt,
        frame,
        cm as *mut AV1Common,
        optimized_lr,
        num_planes,
    );
    foreach_rest_unit_in_planes_mt(
        loop_rest_ctxt,
        workers,
        num_workers,
        lr_sync,
        cm,
        do_extend_border,
    );
}
#[inline]
unsafe extern "C-unwind" fn reset_cdef_job_info(cdef_sync: *mut AV1CdefSync) {
    (*cdef_sync).end_of_frame = 0;
    (*cdef_sync).fbr = 0;
    (*cdef_sync).fbc = 0;
    (*cdef_sync).cdef_mt_exit = 0 != 0;
}
#[inline]
unsafe extern "C-unwind" fn launch_cdef_workers(workers: *mut AVxWorker, num_workers: i32) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker = &raw mut *workers.offset(i as isize) as *mut AVxWorker;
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
unsafe extern "C-unwind" fn sync_cdef_workers(
    workers: *mut AVxWorker,
    cm: *mut AV1_COMMON,
    num_workers: i32,
) {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let mut had_error: i32 = (*workers.offset(0)).had_error;
    let mut error_info: aom_internal_error_info = aom_internal_error_info {
        error_code: AOM_CODEC_OK,
        has_detail: 0,
        detail: [0; 200],
        setjmp: 0,
        jmp: core::mem::zeroed(),
    };
    if had_error != 0 {
        let worker: *mut AVxWorker = &raw mut *workers.offset(0) as *mut AVxWorker;
        error_info = (*((*worker).data2 as *mut AV1CdefWorkerData)).error_info;
    }
    let mut i: i32 = num_workers - 1;
    while i > 0 {
        let worker_0: *mut AVxWorker = &raw mut *workers.offset(i as isize) as *mut AVxWorker;
        if ((*winterface).sync).expect("non-null function pointer")(worker_0) == 0 {
            had_error = 1;
            error_info = (*((*worker_0).data2 as *mut AV1CdefWorkerData)).error_info;
        }
        i -= 1;
    }
    if had_error != 0 {
        aom_internal_error_copy((*cm).error, &raw mut error_info);
    }
}
unsafe extern "C-unwind" fn update_cdef_row_next_job_info(cdef_sync: *mut AV1CdefSync, nvfb: i32) {
    (*cdef_sync).fbr += 1;
    if (*cdef_sync).fbr == nvfb {
        (*cdef_sync).end_of_frame = 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn get_cdef_row_next_job(
    cdef_sync: *mut AV1CdefSync,
    cur_fbr: *mut i32,
    nvfb: i32,
) -> i32 {
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*cdef_sync).mutex_));
    let mut do_next_row: i32 = 0;
    if !(*cdef_sync).cdef_mt_exit && (*cdef_sync).end_of_frame == 0 {
        do_next_row = 1;
        ::core::ptr::write_volatile(cur_fbr, (*cdef_sync).fbr);
        update_cdef_row_next_job_info(cdef_sync, nvfb);
    }
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*cdef_sync).mutex_));
    return do_next_row;
}
unsafe extern "C-unwind" fn set_cdef_init_fb_row_done(cdef_sync: *mut AV1CdefSync, nvfb: i32) {
    let mut fbr: i32 = 0;
    while fbr < nvfb {
        cdef_row_mt_sync_write(cdef_sync, fbr);
        fbr += 1;
    }
}
unsafe extern "C-unwind" fn cdef_sb_row_worker_hook(
    arg1: *mut core::ffi::c_void,
    arg2: *mut core::ffi::c_void,
) -> i32 {
    let cdef_sync: *mut AV1CdefSync = arg1 as *mut AV1CdefSync;
    let cdef_worker: *mut AV1CdefWorkerData = arg2 as *mut AV1CdefWorkerData;
    let cm: *mut AV1_COMMON = (*cdef_worker).cm;
    let nvfb: i32 = ((*cm).mi_params.mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let job_mutex_: *mut pthread_mutex_t = (*cdef_sync).mutex_;
    let error_info: *mut aom_internal_error_info = &raw mut (*cdef_worker).error_info;
    loop {
        match crate::jump::scope((((*error_info).jmp).as_mut_ptr()).cast(), || {
            (*error_info).setjmp = 1;
            let mut cur_fbr: i32 = 0;
            let num_planes: i32 = av1_num_planes(cm) as i32;
            while get_cdef_row_next_job(cdef_sync, &raw mut cur_fbr, nvfb) != 0 {
                let xd: *mut MACROBLOCKD = (*cdef_worker).xd;
                av1_cdef_fb_row(
                    cm,
                    xd,
                    ((*cdef_worker).linebuf).as_mut_ptr(),
                    ((*cdef_worker).colbuf).as_mut_ptr(),
                    (*cdef_worker).srcbuf,
                    cur_fbr,
                    (*cdef_worker).cdef_init_fb_row_fn,
                    cdef_sync as *mut AV1CdefSyncData,
                    error_info,
                );
                if (*cdef_worker).do_extend_border != 0 {
                    let mut plane: i32 = 0;
                    while plane < num_planes {
                        let ybf: *const YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
                        let is_uv: i32 = (plane > 0) as i32;
                        let mi_high: i32 = MI_SIZE_LOG2 - (*xd).plane[plane as usize].subsampling_y;
                        let unit_height: i32 = MI_SIZE_64X64 << mi_high;
                        let v_start: i32 = cur_fbr * unit_height;
                        let v_end: i32 = if v_start + unit_height
                            < (*ybf).c2rust_unnamed_2.crop_heights[is_uv as usize]
                        {
                            v_start + unit_height
                        } else {
                            (*ybf).c2rust_unnamed_2.crop_heights[is_uv as usize]
                        };
                        aom_extend_frame_borders_plane_row_c(
                            ybf as *const yv12_buffer_config,
                            plane,
                            v_start,
                            v_end,
                        );
                        plane += 1;
                    }
                }
            }
            (*error_info).setjmp = 0;
            return 1;
        }) {
            Some(value) => return value,
            None => {
                (*error_info).setjmp = 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(job_mutex_));
                (*cdef_sync).cdef_mt_exit = 1 != 0;
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(job_mutex_));
                set_cdef_init_fb_row_done(cdef_sync, nvfb);
                return 0;
            }
        }
    }
}
unsafe extern "C-unwind" fn prepare_cdef_frame_workers(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    cdef_worker: *mut AV1CdefWorkerData,
    hook: AVxWorkerHook,
    workers: *mut AVxWorker,
    cdef_sync: *mut AV1CdefSync,
    num_workers: i32,
    cdef_init_fb_row_fn: cdef_init_fb_row_t,
    do_extend_border: i32,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let fresh0 = &raw mut (*cdef_worker.offset(0)).srcbuf;
    *fresh0 = (*cm).cdef_info.srcbuf;
    let mut plane: i32 = 0;
    while plane < num_planes {
        let fresh1 = &raw mut (*cdef_worker.offset(0)).colbuf[plane as usize];
        *fresh1 = (*cm).cdef_info.colbuf[plane as usize];
        plane += 1;
    }
    let mut i: i32 = num_workers - 1;
    while i >= 0 {
        let worker: *mut AVxWorker = &raw mut *workers.offset(i as isize) as *mut AVxWorker;
        let fresh2 = &raw mut (*cdef_worker.offset(i as isize)).cm;
        *fresh2 = cm;
        let fresh3 = &raw mut (*cdef_worker.offset(i as isize)).xd;
        *fresh3 = xd;
        let fresh4 = &raw mut (*cdef_worker.offset(i as isize)).cdef_init_fb_row_fn;
        *fresh4 = cdef_init_fb_row_fn;
        (*cdef_worker.offset(i as isize)).do_extend_border = do_extend_border;
        let mut plane_0: i32 = 0;
        while plane_0 < num_planes {
            let fresh5 = &raw mut (*cdef_worker.offset(i as isize)).linebuf[plane_0 as usize];
            *fresh5 = (*cm).cdef_info.linebuf[plane_0 as usize];
            plane_0 += 1;
        }
        (*worker).hook = hook;
        (*worker).data1 = cdef_sync as *mut core::ffi::c_void;
        (*worker).data2 = &raw mut *cdef_worker.offset(i as isize) as *mut AV1CdefWorkerData
            as *mut core::ffi::c_void;
        i -= 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_cdef_init_fb_row_mt"
)]
pub unsafe extern "C-unwind" fn av1_cdef_init_fb_row_mt(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    fb_info: *mut CdefBlockInfo,
    linebuf: *mut *mut u16,
    src: *mut u16,
    cdef_sync: *mut AV1CdefSyncData,
    fbr: i32,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let nvfb: i32 = ((*cm).mi_params.mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let luma_stride: i32 = ((*cm).mi_params.mi_cols << 2) + ((1 << 4) - 1) & !((1 << 4) - 1);
    (*fb_info).frame_boundary[TOP as i32 as usize] = if MI_SIZE_64X64 * fbr == 0 { 1 } else { 0 };
    if fbr != nvfb - 1 {
        (*fb_info).frame_boundary[BOTTOM as i32 as usize] =
            if MI_SIZE_64X64 * (fbr + 1) == (*cm).mi_params.mi_rows {
                1
            } else {
                0
            };
    } else {
        (*fb_info).frame_boundary[BOTTOM as i32 as usize] = 1;
    }
    (*fb_info).src = src;
    (*fb_info).damping = (*cm).cdef_info.cdef_damping;
    (*fb_info).coeff_shift =
        (if ((*(*cm).seq_params).bit_depth as u32).wrapping_sub(8 as u32) > 0 as u32 {
            ((*(*cm).seq_params).bit_depth as u32).wrapping_sub(8 as u32)
        } else {
            0 as u32
        }) as i32;
    memset(
        &raw mut (*fb_info).dir as *mut [[i32; 16]; 16] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 16]; 16]>() as usize,
    );
    memset(
        &raw mut (*fb_info).var as *mut [[i32; 16]; 16] as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<[[i32; 16]; 16]>() as usize,
    );
    let mut plane: i32 = 0;
    while plane < num_planes {
        let stride: i32 = luma_stride >> (*xd).plane[plane as usize].subsampling_x;
        let top_linebuf: *mut u16 =
            &raw mut *(*linebuf.offset(plane as isize)).offset(0) as *mut u16;
        let bot_linebuf: *mut u16 = &raw mut *(*linebuf.offset(plane as isize))
            .offset((nvfb * CDEF_VBORDER * stride) as isize)
            as *mut u16;
        let mi_high_l2: i32 = MI_SIZE_LOG2 - (*xd).plane[plane as usize].subsampling_y;
        let top_offset: i32 = MI_SIZE_64X64 * (fbr + 1) << mi_high_l2;
        let bot_offset: i32 = MI_SIZE_64X64 * (fbr + 1) << mi_high_l2;
        if fbr != nvfb - 1 {
            av1_cdef_copy_sb8_16(
                cm,
                &raw mut *top_linebuf.offset(((fbr + 1) * CDEF_VBORDER * stride) as isize),
                stride,
                (*xd).plane[plane as usize].dst.buf,
                top_offset - CDEF_VBORDER,
                0,
                (*xd).plane[plane as usize].dst.stride,
                CDEF_VBORDER,
                stride,
            );
        }
        if fbr != nvfb - 1 {
            av1_cdef_copy_sb8_16(
                cm,
                &raw mut *bot_linebuf.offset((fbr * CDEF_VBORDER * stride) as isize),
                stride,
                (*xd).plane[plane as usize].dst.buf,
                bot_offset,
                0,
                (*xd).plane[plane as usize].dst.stride,
                CDEF_VBORDER,
                stride,
            );
        }
        (*fb_info).top_linebuf[plane as usize] = &raw mut *(*linebuf.offset(plane as isize))
            .offset((fbr * CDEF_VBORDER * stride) as isize)
            as *mut u16;
        (*fb_info).bot_linebuf[plane as usize] = &raw mut *(*linebuf.offset(plane as isize))
            .offset((nvfb * CDEF_VBORDER * stride + fbr * CDEF_VBORDER * stride) as isize)
            as *mut u16;
        plane += 1;
    }
    cdef_row_mt_sync_write(cdef_sync as *mut AV1CdefSync, fbr);
    cdef_row_mt_sync_read(cdef_sync as *mut AV1CdefSync, fbr);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_cdef_frame_mt")]
pub unsafe extern "C-unwind" fn av1_cdef_frame_mt(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    cdef_worker: *mut AV1CdefWorkerData,
    workers: *mut AVxWorker,
    cdef_sync: *mut AV1CdefSync,
    num_workers: i32,
    cdef_init_fb_row_fn: cdef_init_fb_row_t,
    do_extend_border: i32,
) {
    let frame: *mut YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
    let num_planes: i32 = av1_num_planes(cm) as i32;
    av1_setup_dst_planes(
        ((*xd).plane).as_mut_ptr(),
        (*(*cm).seq_params).sb_size,
        frame,
        0,
        0,
        0,
        num_planes,
    );
    reset_cdef_job_info(cdef_sync);
    prepare_cdef_frame_workers(
        cm,
        xd,
        cdef_worker,
        Some(cdef_sb_row_worker_hook),
        workers,
        cdef_sync,
        num_workers,
        cdef_init_fb_row_fn,
        do_extend_border,
    );
    launch_cdef_workers(workers, num_workers);
    sync_cdef_workers(workers, cm, num_workers);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_get_intrabc_extra_top_right_sb_delay"
)]
pub unsafe extern "C-unwind" fn av1_get_intrabc_extra_top_right_sb_delay(
    cm: *const AV1_COMMON,
) -> i32 {
    if av1_allow_intrabc(cm) == 0 {
        return 0;
    }
    return if (*(*cm).seq_params).sb_size as i32 == BLOCK_128X128 as i32 {
        2
    } else {
        4
    };
}
