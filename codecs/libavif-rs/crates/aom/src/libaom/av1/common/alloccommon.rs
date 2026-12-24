/*
 *
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/common/alloccommon.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;
use crate::av1::common::restoration::av1_free_restoration_struct;
use crate::platform::{pthread_cond_t, pthread_condattr_t, pthread_mutex_t, pthread_mutexattr_t};
use crate::types::*;
use libc::memcpy;

static mi_size_wide: [u8; 22] = [
    1, 1, 2, 2, 2, 4, 4, 4, 8, 8, 8, 16, 16, 16, 32, 32, 1, 4, 2, 8, 4, 16,
];
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
extern "C-unwind" fn calc_mi_size(len: i32) -> i32 {
    return len + ((1 << 7 - 2) - 1) & !((1 << 7 - 2) - 1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_MBs")]
pub extern "C-unwind" fn av1_get_MBs(width: i32, height: i32) -> i32 {
    let aligned_width: i32 = width + ((1 << 3) - 1) & !((1 << 3) - 1);
    let aligned_height: i32 = height + ((1 << 3) - 1) & !((1 << 3) - 1);
    let mi_cols: i32 = aligned_width >> MI_SIZE_LOG2;
    let mi_rows: i32 = aligned_height >> MI_SIZE_LOG2;
    let mb_cols: i32 = mi_cols + (1 << 2 >> 1) >> 2;
    let mb_rows: i32 = mi_rows + (1 << 2 >> 1) >> 2;
    return mb_rows * mb_cols;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_free_ref_frame_buffers"
)]
pub unsafe extern "C-unwind" fn av1_free_ref_frame_buffers(pool: *mut BufferPool) {
    let mut i: i32 = 0;
    i = 0;
    while i < (*pool).num_frame_bufs as i32 {
        if (*((*pool).frame_bufs).offset(i as isize)).ref_count > 0
            && !((*((*pool).frame_bufs).offset(i as isize))
                .raw_frame_buffer
                .data)
                .is_null()
        {
            ((*pool).release_fb_cb).expect("non-null function pointer")(
                (*pool).cb_priv,
                &raw mut (*((*pool).frame_bufs).offset(i as isize)).raw_frame_buffer,
            );
            let fresh6 = &raw mut (*((*pool).frame_bufs).offset(i as isize))
                .raw_frame_buffer
                .data;
            *fresh6 = 0 as *mut u8;
            (*((*pool).frame_bufs).offset(i as isize))
                .raw_frame_buffer
                .size = 0 as usize;
            let fresh7 = &raw mut (*((*pool).frame_bufs).offset(i as isize))
                .raw_frame_buffer
                .priv_0;
            *fresh7 = core::ptr::null_mut::<core::ffi::c_void>();
            (*((*pool).frame_bufs).offset(i as isize)).ref_count = 0;
        }
        aom_free((*((*pool).frame_bufs).offset(i as isize)).mvs as *mut core::ffi::c_void);
        let fresh8 = &raw mut (*((*pool).frame_bufs).offset(i as isize)).mvs;
        *fresh8 = 0 as *mut MV_REF;
        aom_free((*((*pool).frame_bufs).offset(i as isize)).seg_map as *mut core::ffi::c_void);
        let fresh9 = &raw mut (*((*pool).frame_bufs).offset(i as isize)).seg_map;
        *fresh9 = 0 as *mut u8;
        aom_free_frame_buffer(&raw mut (*((*pool).frame_bufs).offset(i as isize)).buf);
        i += 1;
    }
    aom_free((*pool).frame_bufs as *mut core::ffi::c_void);
    (*pool).frame_bufs = 0 as *mut RefCntBuffer;
    (*pool).num_frame_bufs = 0 as u8;
}
#[inline]
unsafe extern "C-unwind" fn free_cdef_linebuf_conditional(
    cm: *mut AV1_COMMON,
    new_linebuf_size: *const usize,
) {
    let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    let mut plane: i32 = 0;
    while plane < MAX_MB_PLANE {
        if *new_linebuf_size.offset(plane as isize)
            != (*cdef_info).allocated_linebuf_size[plane as usize]
        {
            aom_free((*cdef_info).linebuf[plane as usize] as *mut core::ffi::c_void);
            (*cdef_info).linebuf[plane as usize] = 0 as *mut u16;
        }
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn free_cdef_bufs_conditional(
    cm: *mut AV1_COMMON,
    colbuf: *mut *mut u16,
    srcbuf: *mut *mut u16,
    new_colbuf_size: *const usize,
    new_srcbuf_size: usize,
) {
    let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    if new_srcbuf_size != (*cdef_info).allocated_srcbuf_size {
        aom_free(*srcbuf as *mut core::ffi::c_void);
        *srcbuf = 0 as *mut u16;
    }
    let mut plane: i32 = 0;
    while plane < MAX_MB_PLANE {
        if *new_colbuf_size.offset(plane as isize)
            != (*cdef_info).allocated_colbuf_size[plane as usize]
        {
            aom_free(*colbuf.offset(plane as isize) as *mut core::ffi::c_void);
            let fresh14 = &raw mut *colbuf.offset(plane as isize);
            *fresh14 = 0 as *mut u16;
        }
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn free_cdef_bufs(colbuf: *mut *mut u16, srcbuf: *mut *mut u16) {
    aom_free(*srcbuf as *mut core::ffi::c_void);
    *srcbuf = 0 as *mut u16;
    let mut plane: i32 = 0;
    while plane < MAX_MB_PLANE {
        aom_free(*colbuf.offset(plane as isize) as *mut core::ffi::c_void);
        let fresh15 = &raw mut *colbuf.offset(plane as isize);
        *fresh15 = 0 as *mut u16;
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn free_cdef_row_sync(
    cdef_row_mt: *mut *mut AV1CdefRowSync,
    num_mi_rows: i32,
) {
    if (*cdef_row_mt).is_null() {
        return;
    }
    let mut row_idx: i32 = 0;
    while row_idx < num_mi_rows {
        if !((*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_).is_null() {
            crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                (*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_,
            ));
            aom_free(
                (*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_ as *mut core::ffi::c_void,
            );
        }
        if !((*(*cdef_row_mt).offset(row_idx as isize)).row_cond_).is_null() {
            crate::platform::sync_op(crate::platform::SyncOp::CondDestroy(
                (*(*cdef_row_mt).offset(row_idx as isize)).row_cond_,
            ));
            aom_free(
                (*(*cdef_row_mt).offset(row_idx as isize)).row_cond_ as *mut core::ffi::c_void,
            );
        }
        row_idx += 1;
    }
    aom_free(*cdef_row_mt as *mut core::ffi::c_void);
    *cdef_row_mt = 0 as *mut AV1CdefRowSync;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_free_cdef_buffers")]
pub unsafe extern "C-unwind" fn av1_free_cdef_buffers(
    cm: *mut AV1_COMMON,
    cdef_worker: *mut *mut AV1CdefWorkerData,
    cdef_sync: *mut AV1CdefSync,
) {
    let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    let num_mi_rows: i32 = (*cdef_info).allocated_mi_rows;
    let mut plane: i32 = 0;
    while plane < MAX_MB_PLANE {
        aom_free((*cdef_info).linebuf[plane as usize] as *mut core::ffi::c_void);
        (*cdef_info).linebuf[plane as usize] = 0 as *mut u16;
        plane += 1;
    }
    free_cdef_bufs(
        ((*cdef_info).colbuf).as_mut_ptr(),
        &raw mut (*cdef_info).srcbuf,
    );
    free_cdef_row_sync(&raw mut (*cdef_sync).cdef_row_mt, num_mi_rows);
    if (*cdef_info).allocated_num_workers < 2 {
        return;
    }
    if !(*cdef_worker).is_null() {
        let mut idx: i32 = (*cdef_info).allocated_num_workers - 1;
        while idx >= 1 {
            free_cdef_bufs(
                ((*(*cdef_worker).offset(idx as isize)).colbuf).as_mut_ptr(),
                &raw mut (*(*cdef_worker).offset(idx as isize)).srcbuf,
            );
            idx -= 1;
        }
        aom_free(*cdef_worker as *mut core::ffi::c_void);
        *cdef_worker = 0 as *mut AV1CdefWorkerData;
    }
}
#[inline]
unsafe extern "C-unwind" fn alloc_cdef_linebuf(
    cm: *mut AV1_COMMON,
    linebuf: *mut *mut u16,
    num_planes: i32,
) {
    let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    let mut plane: i32 = 0;
    while plane < num_planes {
        if (*linebuf.offset(plane as isize)).is_null() {
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    154 as u32,
                    (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                        *b"alloc_cdef_linebuf\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let fresh13 = &raw mut *linebuf.offset(plane as isize);
            *fresh13 = aom_malloc((*cdef_info).allocated_linebuf_size[plane as usize]) as *mut u16;
            if (*linebuf.offset(plane as isize)).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate linebuf[plane] at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                            as *const core::ffi::c_char,
                        154,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate linebuf[plane]\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
        }
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn alloc_cdef_bufs(
    cm: *mut AV1_COMMON,
    colbuf: *mut *mut u16,
    srcbuf: *mut *mut u16,
    num_planes: i32,
) {
    let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    if (*srcbuf).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8 as *const core::ffi::c_char,
                163 as u32,
                (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                    *b"alloc_cdef_bufs\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        *srcbuf = aom_memalign(16 as usize, (*cdef_info).allocated_srcbuf_size) as *mut u16;
        if (*srcbuf).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate *srcbuf at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    163,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate *srcbuf\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
    }
    let mut plane: i32 = 0;
    while plane < num_planes {
        if (*colbuf.offset(plane as isize)).is_null() {
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    168 as u32,
                    (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(
                        *b"alloc_cdef_bufs\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let fresh12 = &raw mut *colbuf.offset(plane as isize);
            *fresh12 = aom_malloc((*cdef_info).allocated_colbuf_size[plane as usize]) as *mut u16;
            if (*colbuf.offset(plane as isize)).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate colbuf[plane] at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                            as *const core::ffi::c_char,
                        168,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate colbuf[plane]\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
        }
        plane += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn alloc_cdef_row_sync(
    cm: *mut AV1_COMMON,
    cdef_row_mt: *mut *mut AV1CdefRowSync,
    num_mi_rows: i32,
) {
    if !(*cdef_row_mt).is_null() {
        return;
    }
    if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
        crate::platform::ferrisma_assert_fail(
            b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/alloccommon.c\0" as *const u8 as *const core::ffi::c_char,
            178 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"alloc_cdef_row_sync\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    *cdef_row_mt = aom_calloc(
        num_mi_rows as usize,
        ::core::mem::size_of::<AV1CdefRowSync>() as usize,
    ) as *mut AV1CdefRowSync;
    if (*cdef_row_mt).is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate *cdef_row_mt at %s:%d\0" as *const u8
                    as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8 as *const core::ffi::c_char,
                178,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate *cdef_row_mt\0" as *const u8 as *const core::ffi::c_char,
            );
        }
    }
    let mut row_idx: i32 = 0;
    while row_idx < num_mi_rows {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8 as *const core::ffi::c_char,
                182 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"alloc_cdef_row_sync\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let fresh10 = &raw mut (*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_;
        *fresh10 =
            aom_malloc(::core::mem::size_of::<pthread_mutex_t>() as usize) as *mut pthread_mutex_t;
        if ((*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate (*cdef_row_mt)[row_idx].row_mutex_ at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    182,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate (*cdef_row_mt)[row_idx].row_mutex_\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
            (*(*cdef_row_mt).offset(row_idx as isize)).row_mutex_,
            0 as *const pthread_mutexattr_t,
        ));
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8 as *const core::ffi::c_char,
                186 as u32,
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"alloc_cdef_row_sync\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        let fresh11 = &raw mut (*(*cdef_row_mt).offset(row_idx as isize)).row_cond_;
        *fresh11 =
            aom_malloc(::core::mem::size_of::<pthread_cond_t>() as usize) as *mut pthread_cond_t;
        if ((*(*cdef_row_mt).offset(row_idx as isize)).row_cond_).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate (*cdef_row_mt)[row_idx].row_cond_ at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    186,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate (*cdef_row_mt)[row_idx].row_cond_\0" as *const u8
                        as *const core::ffi::c_char,
                );
            }
        }
        crate::platform::sync_op(crate::platform::SyncOp::CondInit(
            (*(*cdef_row_mt).offset(row_idx as isize)).row_cond_,
            0 as *const pthread_condattr_t,
        ));
        row_idx += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_alloc_cdef_buffers"
)]
pub unsafe extern "C-unwind" fn av1_alloc_cdef_buffers(
    cm: *mut AV1_COMMON,
    cdef_worker: *mut *mut AV1CdefWorkerData,
    cdef_sync: *mut AV1CdefSync,
    num_workers: i32,
    init_worker: i32,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    let mut new_linebuf_size: [usize; 3] = [0 as usize, 0, 0];
    let mut new_colbuf_size: [usize; 3] = [0 as usize, 0, 0];
    let mut new_srcbuf_size: usize = 0 as usize;
    let cdef_info: *mut CdefInfo = &raw mut (*cm).cdef_info;
    let num_mi_rows: i32 = ((*cm).mi_params.mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let is_num_workers_changed: i32 = ((*cdef_info).allocated_num_workers != num_workers) as i32;
    let is_cdef_enabled: i32 = ((*(*cm).seq_params).enable_cdef as i32 != 0
        && (*cm).tiles.single_tile_decoding == 0) as i32;
    let mut num_bufs: i32 = 3;
    if num_workers > 1 {
        num_bufs = ((*cm).mi_params.mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    }
    if is_cdef_enabled != 0 {
        new_srcbuf_size = (::core::mem::size_of::<u16>() as usize)
            .wrapping_mul(CDEF_INBUF_SIZE as usize) as usize;
        let mut plane: i32 = 0;
        while plane < num_planes {
            let shift: i32 = if plane == AOM_PLANE_Y {
                0
            } else {
                (*(*cm).seq_params).subsampling_x
            };
            let luma_stride: i32 =
                ((*cm).mi_params.mi_cols << 2) + ((1 << 4) - 1) & !((1 << 4) - 1);
            new_linebuf_size[plane as usize] = (::core::mem::size_of::<*mut u16>() as usize)
                .wrapping_mul(num_bufs as usize)
                .wrapping_mul((CDEF_VBORDER << 1) as usize)
                .wrapping_mul((luma_stride >> shift) as usize)
                as usize;
            let block_height: i32 = (CDEF_BLOCKSIZE << MI_SIZE_LOG2 - shift) * 2 * CDEF_VBORDER;
            new_colbuf_size[plane as usize] = (::core::mem::size_of::<u16>() as usize)
                .wrapping_mul(block_height as usize)
                .wrapping_mul(CDEF_HBORDER as usize)
                as usize;
            plane += 1;
        }
    }
    free_cdef_linebuf_conditional(cm, new_linebuf_size.as_mut_ptr());
    free_cdef_bufs_conditional(
        cm,
        ((*cdef_info).colbuf).as_mut_ptr(),
        &raw mut (*cdef_info).srcbuf,
        new_colbuf_size.as_mut_ptr(),
        new_srcbuf_size,
    );
    if !(*cdef_worker).is_null() && init_worker != 0 {
        if is_num_workers_changed != 0 {
            let mut idx: i32 = (*cdef_info).allocated_num_workers - 1;
            while idx >= 1 {
                free_cdef_bufs(
                    ((*(*cdef_worker).offset(idx as isize)).colbuf).as_mut_ptr(),
                    &raw mut (*(*cdef_worker).offset(idx as isize)).srcbuf,
                );
                idx -= 1;
            }
            aom_free(*cdef_worker as *mut core::ffi::c_void);
            *cdef_worker = 0 as *mut AV1CdefWorkerData;
        } else if num_workers > 1 {
            let mut idx_0: i32 = num_workers - 1;
            while idx_0 >= 1 {
                free_cdef_bufs_conditional(
                    cm,
                    ((*(*cdef_worker).offset(idx_0 as isize)).colbuf).as_mut_ptr(),
                    &raw mut (*(*cdef_worker).offset(idx_0 as isize)).srcbuf,
                    new_colbuf_size.as_mut_ptr(),
                    new_srcbuf_size,
                );
                idx_0 -= 1;
            }
        }
    }
    if (*cdef_info).allocated_mi_rows != num_mi_rows {
        free_cdef_row_sync(
            &raw mut (*cdef_sync).cdef_row_mt,
            (*cdef_info).allocated_mi_rows,
        );
    }
    (*cdef_info).allocated_srcbuf_size = new_srcbuf_size;
    memcpy(
        ((*cdef_info).allocated_colbuf_size).as_mut_ptr() as *mut core::ffi::c_void,
        new_colbuf_size.as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[usize; 3]>() as usize,
    );
    memcpy(
        ((*cdef_info).allocated_linebuf_size).as_mut_ptr() as *mut core::ffi::c_void,
        new_linebuf_size.as_mut_ptr() as *const core::ffi::c_void,
        ::core::mem::size_of::<[usize; 3]>() as usize,
    );
    (*cdef_info).allocated_mi_rows = num_mi_rows;
    (*cdef_info).allocated_num_workers = num_workers;
    if is_cdef_enabled == 0 {
        return;
    }
    alloc_cdef_bufs(
        cm,
        ((*cdef_info).colbuf).as_mut_ptr(),
        &raw mut (*cdef_info).srcbuf,
        num_planes,
    );
    alloc_cdef_linebuf(cm, ((*cdef_info).linebuf).as_mut_ptr(), num_planes);
    if num_workers < 2 {
        return;
    }
    if init_worker != 0 {
        if (*cdef_worker).is_null() {
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    285 as u32,
                    (::core::mem::transmute::<[u8; 23], [core::ffi::c_char; 23]>(
                        *b"av1_alloc_cdef_buffers\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            *cdef_worker = aom_calloc(
                num_workers as usize,
                ::core::mem::size_of::<AV1CdefWorkerData>() as usize,
            ) as *mut AV1CdefWorkerData;
            if (*cdef_worker).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate *cdef_worker at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                            as *const core::ffi::c_char,
                        285,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate *cdef_worker\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
        }
        let mut idx_1: i32 = num_workers - 1;
        while idx_1 >= 1 {
            alloc_cdef_bufs(
                cm,
                ((*(*cdef_worker).offset(idx_1 as isize)).colbuf).as_mut_ptr(),
                &raw mut (*(*cdef_worker).offset(idx_1 as isize)).srcbuf,
                num_planes,
            );
            idx_1 -= 1;
        }
    }
    alloc_cdef_row_sync(
        cm,
        &raw mut (*cdef_sync).cdef_row_mt,
        (*cdef_info).allocated_mi_rows,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_alloc_restoration_buffers"
)]
pub unsafe extern "C-unwind" fn av1_alloc_restoration_buffers(
    cm: *mut AV1_COMMON,
    is_sgr_enabled: bool,
) {
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if ((*cm).rst_tmpbuf).is_null() && is_sgr_enabled as i32 != 0 {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8 as *const core::ffi::c_char,
                304 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"av1_alloc_restoration_buffers\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cm).rst_tmpbuf = aom_memalign(
            16 as usize,
            (((256 * 3 / 2 + 2 * 3 + 16) * (256 * 3 / 2 + 2 * 3 + 8) * 2) as usize)
                .wrapping_mul(::core::mem::size_of::<i32>() as usize),
        ) as *mut i32;
        if ((*cm).rst_tmpbuf).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->rst_tmpbuf at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    304,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->rst_tmpbuf\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
    }
    if ((*cm).rlbs).is_null() {
        if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
            crate::platform::ferrisma_assert_fail(
                b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/common/alloccommon.c\0" as *const u8 as *const core::ffi::c_char,
                308 as u32,
                (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                    *b"av1_alloc_restoration_buffers\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*cm).rlbs = aom_malloc(::core::mem::size_of::<RestorationLineBuffers>() as usize)
            as *mut RestorationLineBuffers;
        if ((*cm).rlbs).is_null() {
            if cfg!(debug_assertions) {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->rlbs at %s:%d\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    308,
                );
            } else {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate cm->rlbs\0" as *const u8 as *const core::ffi::c_char,
                );
            }
        }
    }
    let mi_h: i32 = (*cm).mi_params.mi_rows;
    let ext_h: i32 = RESTORATION_UNIT_OFFSET + (mi_h << MI_SIZE_LOG2);
    let num_stripes: i32 = (ext_h + 63) / 64;
    let frame_w: i32 = (*cm).superres_upscaled_width;
    let use_highbd: i32 = (*(*cm).seq_params).use_highbitdepth as i32;
    let mut p: i32 = 0;
    while p < num_planes {
        let is_uv: i32 = (p > 0) as i32;
        let ss_x: i32 = (is_uv != 0 && (*(*cm).seq_params).subsampling_x != 0) as i32;
        let plane_w: i32 = (frame_w + ss_x >> ss_x) + 2 * RESTORATION_EXTRA_HORZ;
        let stride: i32 = plane_w + ((1 << 5) - 1) & !((1 << 5) - 1);
        let buf_size: i32 = num_stripes * stride * RESTORATION_CTX_VERT << use_highbd;
        let boundaries: *mut RestorationStripeBoundaries =
            &raw mut (*((*cm).rst_info).as_mut_ptr().offset(p as isize)).boundaries;
        if buf_size != (*boundaries).stripe_boundary_size
            || ((*boundaries).stripe_boundary_above).is_null()
            || ((*boundaries).stripe_boundary_below).is_null()
        {
            aom_free((*boundaries).stripe_boundary_above as *mut core::ffi::c_void);
            aom_free((*boundaries).stripe_boundary_below as *mut core::ffi::c_void);
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    340 as u32,
                    (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                        *b"av1_alloc_restoration_buffers\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*boundaries).stripe_boundary_above =
                aom_memalign(32 as usize, buf_size as usize) as *mut u8;
            if ((*boundaries).stripe_boundary_above).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate boundaries->stripe_boundary_above at %s:%d\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                            as *const core::ffi::c_char,
                        340,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate boundaries->stripe_boundary_above\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            if cfg!(debug_assertions) as i32 != 0 && (*(*cm).error).setjmp == 0 {
                crate::platform::ferrisma_assert_fail(
                    b"((cm)->error)->setjmp\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                        as *const core::ffi::c_char,
                    342 as u32,
                    (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                        *b"av1_alloc_restoration_buffers\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            (*boundaries).stripe_boundary_below =
                aom_memalign(32 as usize, buf_size as usize) as *mut u8;
            if ((*boundaries).stripe_boundary_below).is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate boundaries->stripe_boundary_below at %s:%d\0"
                            as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/av1/common/alloccommon.c\0" as *const u8
                            as *const core::ffi::c_char,
                        342,
                    );
                } else {
                    aom_internal_error(
                        (*cm).error,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate boundaries->stripe_boundary_below\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            (*boundaries).stripe_boundary_size = buf_size;
        }
        (*boundaries).stripe_boundary_stride = stride;
        p += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_free_restoration_buffers"
)]
pub unsafe extern "C-unwind" fn av1_free_restoration_buffers(cm: *mut AV1_COMMON) {
    let mut p: i32 = 0;
    p = 0;
    while p < MAX_MB_PLANE {
        av1_free_restoration_struct(&raw mut *((*cm).rst_info).as_mut_ptr().offset(p as isize));
        p += 1;
    }
    aom_free((*cm).rst_tmpbuf as *mut core::ffi::c_void);
    (*cm).rst_tmpbuf = 0 as *mut i32;
    aom_free((*cm).rlbs as *mut core::ffi::c_void);
    (*cm).rlbs = 0 as *mut RestorationLineBuffers;
    p = 0;
    while p < MAX_MB_PLANE {
        let boundaries: *mut RestorationStripeBoundaries =
            &raw mut (*((*cm).rst_info).as_mut_ptr().offset(p as isize)).boundaries;
        aom_free((*boundaries).stripe_boundary_above as *mut core::ffi::c_void);
        aom_free((*boundaries).stripe_boundary_below as *mut core::ffi::c_void);
        (*boundaries).stripe_boundary_above = 0 as *mut u8;
        (*boundaries).stripe_boundary_below = 0 as *mut u8;
        p += 1;
    }
    aom_free_frame_buffer(&raw mut (*cm).rst_frame);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_free_above_context_buffers"
)]
pub unsafe extern "C-unwind" fn av1_free_above_context_buffers(
    above_contexts: *mut CommonContexts,
) {
    let mut i: i32 = 0;
    let num_planes: i32 = (*above_contexts).num_planes;
    let mut tile_row: i32 = 0;
    while tile_row < (*above_contexts).num_tile_rows {
        i = 0;
        while i < num_planes {
            if ((*above_contexts).entropy[i as usize]).is_null() {
                break;
            }
            aom_free(
                *((*above_contexts).entropy[i as usize]).offset(tile_row as isize)
                    as *mut core::ffi::c_void,
            );
            let fresh0 =
                &raw mut *((*above_contexts).entropy[i as usize]).offset(tile_row as isize);
            *fresh0 = 0 as *mut ENTROPY_CONTEXT;
            i += 1;
        }
        if !((*above_contexts).partition).is_null() {
            aom_free(
                *((*above_contexts).partition).offset(tile_row as isize) as *mut core::ffi::c_void
            );
            let fresh1 = &raw mut *((*above_contexts).partition).offset(tile_row as isize);
            *fresh1 = 0 as *mut PARTITION_CONTEXT;
        }
        if !((*above_contexts).txfm).is_null() {
            aom_free(*((*above_contexts).txfm).offset(tile_row as isize) as *mut core::ffi::c_void);
            let fresh2 = &raw mut *((*above_contexts).txfm).offset(tile_row as isize);
            *fresh2 = 0 as *mut TXFM_CONTEXT;
        }
        tile_row += 1;
    }
    i = 0;
    while i < num_planes {
        aom_free((*above_contexts).entropy[i as usize] as *mut core::ffi::c_void);
        (*above_contexts).entropy[i as usize] = 0 as *mut *mut ENTROPY_CONTEXT;
        i += 1;
    }
    aom_free((*above_contexts).partition as *mut core::ffi::c_void);
    (*above_contexts).partition = 0 as *mut *mut PARTITION_CONTEXT;
    aom_free((*above_contexts).txfm as *mut core::ffi::c_void);
    (*above_contexts).txfm = 0 as *mut *mut TXFM_CONTEXT;
    (*above_contexts).num_tile_rows = 0;
    (*above_contexts).num_mi_cols = 0;
    (*above_contexts).num_planes = 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_free_context_buffers"
)]
pub unsafe extern "C-unwind" fn av1_free_context_buffers(cm: *mut AV1_COMMON) {
    if ((*cm).mi_params.free_mi).is_some() {
        ((*cm).mi_params.free_mi).expect("non-null function pointer")(&raw mut (*cm).mi_params);
    }
    av1_free_above_context_buffers(&raw mut (*cm).above_contexts);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_alloc_above_context_buffers"
)]
pub unsafe extern "C-unwind" fn av1_alloc_above_context_buffers(
    above_contexts: *mut CommonContexts,
    num_tile_rows: i32,
    num_mi_cols: i32,
    num_planes: i32,
) -> i32 {
    let aligned_mi_cols: i32 = num_mi_cols + ((1 << 7 - 2) - 1) & !((1 << 7 - 2) - 1);
    (*above_contexts).num_tile_rows = num_tile_rows;
    (*above_contexts).num_mi_cols = aligned_mi_cols;
    (*above_contexts).num_planes = num_planes;
    let mut plane_idx: i32 = 0;
    while plane_idx < num_planes {
        (*above_contexts).entropy[plane_idx as usize] = aom_calloc(
            num_tile_rows as usize,
            ::core::mem::size_of::<*mut *mut ENTROPY_CONTEXT>() as usize,
        ) as *mut *mut ENTROPY_CONTEXT;
        if ((*above_contexts).entropy[plane_idx as usize]).is_null() {
            return 1;
        }
        plane_idx += 1;
    }
    (*above_contexts).partition = aom_calloc(
        num_tile_rows as usize,
        ::core::mem::size_of::<*mut *mut PARTITION_CONTEXT>() as usize,
    ) as *mut *mut PARTITION_CONTEXT;
    if ((*above_contexts).partition).is_null() {
        return 1;
    }
    (*above_contexts).txfm = aom_calloc(
        num_tile_rows as usize,
        ::core::mem::size_of::<*mut *mut TXFM_CONTEXT>() as usize,
    ) as *mut *mut TXFM_CONTEXT;
    if ((*above_contexts).txfm).is_null() {
        return 1;
    }
    let mut tile_row: i32 = 0;
    while tile_row < num_tile_rows {
        let mut plane_idx_0: i32 = 0;
        while plane_idx_0 < num_planes {
            let fresh3 = &raw mut *((*above_contexts).entropy[plane_idx_0 as usize])
                .offset(tile_row as isize);
            *fresh3 = aom_calloc(
                aligned_mi_cols as usize,
                ::core::mem::size_of::<ENTROPY_CONTEXT>() as usize,
            ) as *mut ENTROPY_CONTEXT;
            if (*((*above_contexts).entropy[plane_idx_0 as usize]).offset(tile_row as isize))
                .is_null()
            {
                return 1;
            }
            plane_idx_0 += 1;
        }
        let fresh4 = &raw mut *((*above_contexts).partition).offset(tile_row as isize);
        *fresh4 = aom_calloc(
            aligned_mi_cols as usize,
            ::core::mem::size_of::<PARTITION_CONTEXT>() as usize,
        ) as *mut PARTITION_CONTEXT;
        if (*((*above_contexts).partition).offset(tile_row as isize)).is_null() {
            return 1;
        }
        let fresh5 = &raw mut *((*above_contexts).txfm).offset(tile_row as isize);
        *fresh5 = aom_calloc(
            aligned_mi_cols as usize,
            ::core::mem::size_of::<TXFM_CONTEXT>() as usize,
        ) as *mut TXFM_CONTEXT;
        if (*((*above_contexts).txfm).offset(tile_row as isize)).is_null() {
            return 1;
        }
        tile_row += 1;
    }
    return 0;
}
unsafe extern "C-unwind" fn alloc_mi(mi_params: *mut CommonModeInfoParams) -> i32 {
    let aligned_mi_rows: i32 = calc_mi_size((*mi_params).mi_rows) as i32;
    let mi_grid_size: i32 = (*mi_params).mi_stride * aligned_mi_rows;
    let alloc_size_1d: i32 = mi_size_wide[(*mi_params).mi_alloc_bsize as usize] as i32;
    let alloc_mi_size: i32 = (*mi_params).mi_alloc_stride * (aligned_mi_rows / alloc_size_1d);
    if (*mi_params).mi_alloc_size < alloc_mi_size || (*mi_params).mi_grid_size < mi_grid_size {
        ((*mi_params).free_mi).expect("non-null function pointer")(
            mi_params as *mut CommonModeInfoParams,
        );
        (*mi_params).mi_alloc = aom_calloc(
            alloc_mi_size as usize,
            ::core::mem::size_of::<MB_MODE_INFO>() as usize,
        ) as *mut MB_MODE_INFO;
        if ((*mi_params).mi_alloc).is_null() {
            return 1;
        }
        (*mi_params).mi_alloc_size = alloc_mi_size;
        (*mi_params).mi_grid_base = aom_calloc(
            mi_grid_size as usize,
            ::core::mem::size_of::<*mut MB_MODE_INFO>() as usize,
        ) as *mut *mut MB_MODE_INFO;
        if ((*mi_params).mi_grid_base).is_null() {
            return 1;
        }
        (*mi_params).tx_type_map = aom_calloc(
            mi_grid_size as usize,
            ::core::mem::size_of::<TX_TYPE>() as usize,
        ) as *mut TX_TYPE;
        if ((*mi_params).tx_type_map).is_null() {
            return 1;
        }
        (*mi_params).mi_grid_size = mi_grid_size;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_alloc_context_buffers"
)]
pub unsafe extern "C-unwind" fn av1_alloc_context_buffers(
    cm: *mut AV1_COMMON,
    width: i32,
    height: i32,
    min_partition_size: BLOCK_SIZE,
) -> i32 {
    let mi_params: *mut CommonModeInfoParams = &raw mut (*cm).mi_params;
    ((*mi_params).set_mb_mi).expect("non-null function pointer")(
        mi_params as *mut CommonModeInfoParams,
        width,
        height,
        min_partition_size,
    );
    if alloc_mi(mi_params) != 0 {
        ((*mi_params).set_mb_mi).expect("non-null function pointer")(
            mi_params as *mut CommonModeInfoParams,
            0,
            0,
            BLOCK_4X4,
        );
        av1_free_context_buffers(cm);
        return 1;
    } else {
        return 0;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_remove_common")]
pub unsafe extern "C-unwind" fn av1_remove_common(cm: *mut AV1_COMMON) {
    av1_free_context_buffers(cm);
    aom_free((*cm).fc as *mut core::ffi::c_void);
    (*cm).fc = 0 as *mut FRAME_CONTEXT;
    aom_free((*cm).default_frame_context as *mut core::ffi::c_void);
    (*cm).default_frame_context = 0 as *mut FRAME_CONTEXT;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_init_mi_buffers")]
pub unsafe extern "C-unwind" fn av1_init_mi_buffers(mi_params: *mut CommonModeInfoParams) {
    ((*mi_params).setup_mi).expect("non-null function pointer")(
        mi_params as *mut CommonModeInfoParams,
    );
}
