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

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;
use crate::av1::common::av1_common_int::{av1_num_planes, calc_mi_size};
use crate::av1::common::common_data::mi_size_wide;
use crate::av1::common::restoration::av1_free_restoration_struct;
use crate::platform::{c_assert, pthread_cond_t, pthread_mutex_t, sync_op, SyncOp};
use crate::types::*;

const RESTORATION_TMPBUF_ELEMS: usize =
    ((256 * 3 / 2 + 2 * 3 + 16) * (256 * 3 / 2 + 2 * 3 + 8) * 2) as usize;

pub extern "C-unwind" fn av1_get_MBs(width: i32, height: i32) -> i32 {
    let aligned_width = (width + ((1 << 3) - 1)) & !((1 << 3) - 1);
    let aligned_height = (height + ((1 << 3) - 1)) & !((1 << 3) - 1);
    let mi_cols = aligned_width >> MI_SIZE_LOG2;
    let mi_rows = aligned_height >> MI_SIZE_LOG2;
    let mb_cols = (mi_cols + ((1 << 2) >> 1)) >> 2;
    let mb_rows = (mi_rows + ((1 << 2) >> 1)) >> 2;
    mb_rows * mb_cols
}

macro_rules! report_oom {
    ($error:expr, $msg_debug:expr, $msg_release:expr, $line:expr $(,)?) => {
        if cfg!(debug_assertions) {
            aom_internal_error(
                $error,
                AOM_CODEC_MEM_ERROR,
                $msg_debug.as_ptr(),
                c"upstream/aom/av1/common/alloccommon.c".as_ptr(),
                $line,
            );
        } else {
            aom_internal_error($error, AOM_CODEC_MEM_ERROR, $msg_release.as_ptr());
        }
    };
}

// SAFETY: caller guarantees `pool` points to an initialized writable
// `BufferPool` whose `frame_bufs` (when `num_frame_bufs > 0`) was allocated by
// `aom_calloc`/`aom_malloc` with `num_frame_bufs` entries, and `release_fb_cb`
// is valid whenever any buffer has `ref_count > 0 && !raw_frame_buffer.data.is_null()`.
pub unsafe extern "C-unwind" fn av1_free_ref_frame_buffers(pool: *mut BufferPool) {
    let pool_ref = &mut *pool;
    let count = usize::from(pool_ref.num_frame_bufs);
    if count > 0 {
        let bufs = core::slice::from_raw_parts_mut(pool_ref.frame_bufs, count);
        for fb in bufs {
            if fb.ref_count > 0 && !fb.raw_frame_buffer.data.is_null() {
                pool_ref.release_fb_cb.expect("non-null function pointer")(
                    pool_ref.cb_priv,
                    &raw mut fb.raw_frame_buffer,
                );
                fb.raw_frame_buffer.data = ptr::null_mut();
                fb.raw_frame_buffer.size = 0;
                fb.raw_frame_buffer.priv_0 = ptr::null_mut();
                fb.ref_count = 0;
            }
            aom_free(fb.mvs.cast::<c_void>());
            fb.mvs = ptr::null_mut();
            aom_free(fb.seg_map.cast::<c_void>());
            fb.seg_map = ptr::null_mut();
            aom_free_frame_buffer(&raw mut fb.buf);
        }
    }
    aom_free(pool_ref.frame_bufs.cast::<c_void>());
    pool_ref.frame_bufs = ptr::null_mut();
    pool_ref.num_frame_bufs = 0;
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) struct CdefBufferSizes {
    pub num_mi_rows: i32,
    pub srcbuf_size: usize,
    pub linebuf_size: [usize; 3],
    pub colbuf_size: [usize; 3],
}

pub(crate) fn compute_cdef_buffer_sizes(
    mi_rows: i32,
    mi_cols: i32,
    subsampling_x: i32,
    num_planes: i32,
    num_workers: i32,
    is_cdef_enabled: bool,
) -> CdefBufferSizes {
    let num_mi_rows = (mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64;
    let num_bufs = if num_workers > 1 { num_mi_rows } else { 3 };
    let mut srcbuf_size = 0usize;
    let mut linebuf_size = [0usize; 3];
    let mut colbuf_size = [0usize; 3];

    if is_cdef_enabled {
        srcbuf_size = size_of::<u16>() * (CDEF_INBUF_SIZE as usize);
        let luma_stride = ((mi_cols << 2) + ((1 << 4) - 1)) & !((1 << 4) - 1);
        for plane in 0..(num_planes as usize) {
            let shift = if plane == AOM_PLANE_Y as usize {
                0
            } else {
                subsampling_x
            };
            linebuf_size[plane] = size_of::<*mut u16>()
                * (num_bufs as usize)
                * ((CDEF_VBORDER << 1) as usize)
                * ((luma_stride >> shift) as usize);
            let block_height = (CDEF_BLOCKSIZE << (MI_SIZE_LOG2 - shift)) * 2 * CDEF_VBORDER;
            colbuf_size[plane] =
                size_of::<u16>() * (block_height as usize) * (CDEF_HBORDER as usize);
        }
    }

    CdefBufferSizes {
        num_mi_rows,
        srcbuf_size,
        linebuf_size,
        colbuf_size,
    }
}

// SAFETY: caller guarantees `cdef_info` points to an initialized writable
// `CdefInfo` whose non-null `linebuf` entries were allocated by `aom_malloc`.
#[inline]
unsafe fn free_cdef_linebuf_conditional(cdef_info: &mut CdefInfo, new_linebuf_size: &[usize; 3]) {
    for plane in 0..(MAX_MB_PLANE as usize) {
        if new_linebuf_size[plane] != cdef_info.allocated_linebuf_size[plane] {
            aom_free(cdef_info.linebuf[plane].cast::<c_void>());
            cdef_info.linebuf[plane] = ptr::null_mut();
        }
    }
}

// SAFETY: caller guarantees `cdef_info` is initialized, `colbuf` and `srcbuf`
// hold pointers allocated by `aom_malloc`/`aom_memalign` (or null).
#[inline]
unsafe fn free_cdef_bufs_conditional(
    cdef_info: &CdefInfo,
    colbuf: &mut [*mut u16; 3],
    srcbuf: &mut *mut u16,
    new_colbuf_size: &[usize; 3],
    new_srcbuf_size: usize,
) {
    if new_srcbuf_size != cdef_info.allocated_srcbuf_size {
        aom_free((*srcbuf).cast::<c_void>());
        *srcbuf = ptr::null_mut();
    }
    for plane in 0..(MAX_MB_PLANE as usize) {
        if new_colbuf_size[plane] != cdef_info.allocated_colbuf_size[plane] {
            aom_free(colbuf[plane].cast::<c_void>());
            colbuf[plane] = ptr::null_mut();
        }
    }
}

// SAFETY: caller guarantees `colbuf` and `srcbuf` hold pointers allocated by
// `aom_malloc`/`aom_memalign` (or null).
#[inline]
unsafe fn free_cdef_bufs(colbuf: &mut [*mut u16; 3], srcbuf: &mut *mut u16) {
    aom_free((*srcbuf).cast::<c_void>());
    *srcbuf = ptr::null_mut();
    for slot in colbuf.iter_mut() {
        aom_free((*slot).cast::<c_void>());
        *slot = ptr::null_mut();
    }
}

// SAFETY: caller guarantees `*cdef_row_mt` is null or points to `num_mi_rows`
// `AV1CdefRowSync` entries allocated by `aom_calloc`, whose non-null
// `row_mutex_` and `row_cond_` fields are initialized POSIX sync primitives
// allocated by `aom_malloc`.
#[inline]
unsafe fn free_cdef_row_sync(cdef_row_mt: &mut *mut AV1CdefRowSync, num_mi_rows: i32) {
    if cdef_row_mt.is_null() {
        return;
    }
    if num_mi_rows > 0 {
        let rows = core::slice::from_raw_parts_mut(*cdef_row_mt, num_mi_rows as usize);
        for row in rows {
            if !row.row_mutex_.is_null() {
                sync_op(SyncOp::MutexDestroy(row.row_mutex_));
                aom_free(row.row_mutex_.cast::<c_void>());
                row.row_mutex_ = ptr::null_mut();
            }
            if !row.row_cond_.is_null() {
                sync_op(SyncOp::CondDestroy(row.row_cond_));
                aom_free(row.row_cond_.cast::<c_void>());
                row.row_cond_ = ptr::null_mut();
            }
        }
    }
    aom_free((*cdef_row_mt).cast::<c_void>());
    *cdef_row_mt = ptr::null_mut();
}

// SAFETY: caller guarantees `cm`, `cdef_worker`, and `cdef_sync` point to
// initialized structs whose CDEF buffers and row sync objects were allocated
// by `av1_alloc_cdef_buffers` (or zero-initialized).
pub unsafe extern "C-unwind" fn av1_free_cdef_buffers(
    cm: *mut AV1_COMMON,
    cdef_worker: *mut *mut AV1CdefWorkerData,
    cdef_sync: *mut AV1CdefSync,
) {
    let cdef_info = &mut (*cm).cdef_info;
    let num_mi_rows = cdef_info.allocated_mi_rows;
    for slot in &mut cdef_info.linebuf {
        aom_free((*slot).cast::<c_void>());
        *slot = ptr::null_mut();
    }
    free_cdef_bufs(&mut cdef_info.colbuf, &mut cdef_info.srcbuf);
    free_cdef_row_sync(&mut (*cdef_sync).cdef_row_mt, num_mi_rows);
    if cdef_info.allocated_num_workers < 2 {
        return;
    }
    if !(*cdef_worker).is_null() {
        let workers =
            core::slice::from_raw_parts_mut(*cdef_worker, cdef_info.allocated_num_workers as usize);
        for worker in workers.iter_mut().skip(1).rev() {
            free_cdef_bufs(&mut worker.colbuf, &mut worker.srcbuf);
        }
        aom_free((*cdef_worker).cast::<c_void>());
        *cdef_worker = ptr::null_mut();
    }
}

// SAFETY: caller guarantees `cm` points to an initialized writable `AV1_COMMON`
// with a valid `error` setjmp frame, and `num_planes` is in `0..=MAX_MB_PLANE`.
#[inline]
unsafe fn alloc_cdef_linebuf(cm: &mut AV1_COMMON, num_planes: i32) {
    let error = cm.error;
    let cdef_info = &mut cm.cdef_info;
    for plane in 0..(num_planes as usize) {
        if cdef_info.linebuf[plane].is_null() {
            c_assert!(
                (*error).setjmp != 0,
                c"((cm)->error)->setjmp",
                c"upstream/aom/av1/common/alloccommon.c",
                154,
                c"alloc_cdef_linebuf"
            );
            cdef_info.linebuf[plane] =
                aom_malloc(cdef_info.allocated_linebuf_size[plane]).cast::<u16>();
            if cdef_info.linebuf[plane].is_null() {
                report_oom!(
                    error,
                    c"Failed to allocate linebuf[plane] at %s:%d",
                    c"Failed to allocate linebuf[plane]",
                    154,
                );
            }
        }
    }
}

// SAFETY: caller guarantees `error` has an active setjmp frame, `colbuf` and
// `srcbuf` are writable slots (null when needing allocation), and `num_planes`
// is in `0..=MAX_MB_PLANE`.
#[inline]
unsafe fn alloc_cdef_bufs(
    error: *mut aom_internal_error_info,
    allocated_srcbuf_size: usize,
    allocated_colbuf_size: &[usize; 3],
    colbuf: &mut [*mut u16; 3],
    srcbuf: &mut *mut u16,
    num_planes: i32,
) {
    if srcbuf.is_null() {
        c_assert!(
            (*error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/common/alloccommon.c",
            163,
            c"alloc_cdef_bufs"
        );
        *srcbuf = aom_memalign(16, allocated_srcbuf_size).cast::<u16>();
        if srcbuf.is_null() {
            report_oom!(
                error,
                c"Failed to allocate *srcbuf at %s:%d",
                c"Failed to allocate *srcbuf",
                163,
            );
        }
    }
    for plane in 0..(num_planes as usize) {
        if colbuf[plane].is_null() {
            c_assert!(
                (*error).setjmp != 0,
                c"((cm)->error)->setjmp",
                c"upstream/aom/av1/common/alloccommon.c",
                168,
                c"alloc_cdef_bufs"
            );
            colbuf[plane] = aom_malloc(allocated_colbuf_size[plane]).cast::<u16>();
            if colbuf[plane].is_null() {
                report_oom!(
                    error,
                    c"Failed to allocate colbuf[plane] at %s:%d",
                    c"Failed to allocate colbuf[plane]",
                    168,
                );
            }
        }
    }
}

// SAFETY: caller guarantees `error` has an active setjmp frame and
// `cdef_row_mt` is a valid writable slot (null or already initialized).
#[inline]
unsafe fn alloc_cdef_row_sync(
    error: *mut aom_internal_error_info,
    cdef_row_mt: &mut *mut AV1CdefRowSync,
    num_mi_rows: i32,
) {
    if !cdef_row_mt.is_null() {
        return;
    }
    c_assert!(
        (*error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/common/alloccommon.c",
        178,
        c"alloc_cdef_row_sync"
    );
    *cdef_row_mt =
        aom_calloc(num_mi_rows as usize, size_of::<AV1CdefRowSync>()).cast::<AV1CdefRowSync>();
    if cdef_row_mt.is_null() {
        report_oom!(
            error,
            c"Failed to allocate *cdef_row_mt at %s:%d",
            c"Failed to allocate *cdef_row_mt",
            178,
        );
    }
    if num_mi_rows <= 0 {
        return;
    }
    let rows = core::slice::from_raw_parts_mut(*cdef_row_mt, num_mi_rows as usize);
    for row in rows {
        c_assert!(
            (*error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/common/alloccommon.c",
            182,
            c"alloc_cdef_row_sync"
        );
        row.row_mutex_ = aom_malloc(size_of::<pthread_mutex_t>()).cast::<pthread_mutex_t>();
        if row.row_mutex_.is_null() {
            report_oom!(
                error,
                c"Failed to allocate (*cdef_row_mt)[row_idx].row_mutex_ at %s:%d",
                c"Failed to allocate (*cdef_row_mt)[row_idx].row_mutex_",
                182,
            );
        }
        sync_op(SyncOp::MutexInit(row.row_mutex_, ptr::null()));

        c_assert!(
            (*error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/common/alloccommon.c",
            186,
            c"alloc_cdef_row_sync"
        );
        row.row_cond_ = aom_malloc(size_of::<pthread_cond_t>()).cast::<pthread_cond_t>();
        if row.row_cond_.is_null() {
            report_oom!(
                error,
                c"Failed to allocate (*cdef_row_mt)[row_idx].row_cond_ at %s:%d",
                c"Failed to allocate (*cdef_row_mt)[row_idx].row_cond_",
                186,
            );
        }
        sync_op(SyncOp::CondInit(row.row_cond_, ptr::null()));
    }
}

// SAFETY: caller guarantees `cm` (including `cm.seq_params` and `cm.error`),
// `cdef_worker`, and `cdef_sync` point to initialized writable structs, and
// `cm.error` has an active setjmp frame when allocations are needed.
pub unsafe extern "C-unwind" fn av1_alloc_cdef_buffers(
    cm: *mut AV1_COMMON,
    cdef_worker: *mut *mut AV1CdefWorkerData,
    cdef_sync: *mut AV1CdefSync,
    num_workers: i32,
    init_worker: i32,
) {
    let num_planes = av1_num_planes(cm);
    let cm_ref = &mut *cm;
    let seq_params = &*cm_ref.seq_params;
    let is_cdef_enabled = seq_params.enable_cdef != 0 && cm_ref.tiles.single_tile_decoding == 0;
    let sizes = compute_cdef_buffer_sizes(
        cm_ref.mi_params.mi_rows,
        cm_ref.mi_params.mi_cols,
        seq_params.subsampling_x,
        num_planes,
        num_workers,
        is_cdef_enabled,
    );

    let is_num_workers_changed = cm_ref.cdef_info.allocated_num_workers != num_workers;
    free_cdef_linebuf_conditional(&mut cm_ref.cdef_info, &sizes.linebuf_size);
    let mut main_colbuf = cm_ref.cdef_info.colbuf;
    let mut main_srcbuf = cm_ref.cdef_info.srcbuf;
    free_cdef_bufs_conditional(
        &cm_ref.cdef_info,
        &mut main_colbuf,
        &mut main_srcbuf,
        &sizes.colbuf_size,
        sizes.srcbuf_size,
    );
    cm_ref.cdef_info.colbuf = main_colbuf;
    cm_ref.cdef_info.srcbuf = main_srcbuf;

    if !(*cdef_worker).is_null() && init_worker != 0 {
        if is_num_workers_changed {
            let old_workers = cm_ref.cdef_info.allocated_num_workers as usize;
            if old_workers > 1 {
                let workers = core::slice::from_raw_parts_mut(*cdef_worker, old_workers);
                for worker in workers.iter_mut().skip(1).rev() {
                    free_cdef_bufs(&mut worker.colbuf, &mut worker.srcbuf);
                }
            }
            aom_free((*cdef_worker).cast::<c_void>());
            *cdef_worker = ptr::null_mut();
        } else if num_workers > 1 {
            let workers = core::slice::from_raw_parts_mut(*cdef_worker, num_workers as usize);
            for worker in workers.iter_mut().skip(1).rev() {
                free_cdef_bufs_conditional(
                    &cm_ref.cdef_info,
                    &mut worker.colbuf,
                    &mut worker.srcbuf,
                    &sizes.colbuf_size,
                    sizes.srcbuf_size,
                );
            }
        }
    }

    if cm_ref.cdef_info.allocated_mi_rows != sizes.num_mi_rows {
        free_cdef_row_sync(
            &mut (*cdef_sync).cdef_row_mt,
            cm_ref.cdef_info.allocated_mi_rows,
        );
    }

    cm_ref.cdef_info.allocated_srcbuf_size = sizes.srcbuf_size;
    cm_ref.cdef_info.allocated_colbuf_size = sizes.colbuf_size;
    cm_ref.cdef_info.allocated_linebuf_size = sizes.linebuf_size;
    cm_ref.cdef_info.allocated_mi_rows = sizes.num_mi_rows;
    cm_ref.cdef_info.allocated_num_workers = num_workers;

    if !is_cdef_enabled {
        return;
    }

    let error = cm_ref.error;
    let src_sz = cm_ref.cdef_info.allocated_srcbuf_size;
    let col_sz = cm_ref.cdef_info.allocated_colbuf_size;
    alloc_cdef_bufs(
        error,
        src_sz,
        &col_sz,
        &mut cm_ref.cdef_info.colbuf,
        &mut cm_ref.cdef_info.srcbuf,
        num_planes,
    );
    alloc_cdef_linebuf(cm_ref, num_planes);
    if num_workers < 2 {
        return;
    }

    if init_worker != 0 {
        if (*cdef_worker).is_null() {
            c_assert!(
                (*error).setjmp != 0,
                c"((cm)->error)->setjmp",
                c"upstream/aom/av1/common/alloccommon.c",
                285,
                c"av1_alloc_cdef_buffers"
            );
            *cdef_worker = aom_calloc(num_workers as usize, size_of::<AV1CdefWorkerData>())
                .cast::<AV1CdefWorkerData>();
            if (*cdef_worker).is_null() {
                report_oom!(
                    error,
                    c"Failed to allocate *cdef_worker at %s:%d",
                    c"Failed to allocate *cdef_worker",
                    285,
                );
            }
        }
        let workers = core::slice::from_raw_parts_mut(*cdef_worker, num_workers as usize);
        for worker in workers.iter_mut().skip(1).rev() {
            alloc_cdef_bufs(
                error,
                src_sz,
                &col_sz,
                &mut worker.colbuf,
                &mut worker.srcbuf,
                num_planes,
            );
        }
    }

    alloc_cdef_row_sync(
        error,
        &mut (*cdef_sync).cdef_row_mt,
        cm_ref.cdef_info.allocated_mi_rows,
    );
}

#[inline]
pub(crate) fn restoration_stripe_boundary_layout(
    mi_rows: i32,
    frame_w: i32,
    use_highbd: i32,
    subsampling_x: i32,
    plane: i32,
) -> (i32, i32) {
    let ext_h = RESTORATION_UNIT_OFFSET + (mi_rows << MI_SIZE_LOG2);
    let num_stripes = (ext_h + 63) / 64;
    let ss_x = i32::from(plane > 0 && subsampling_x != 0);
    let plane_w = ((frame_w + ss_x) >> ss_x) + 2 * RESTORATION_EXTRA_HORZ;
    let stride = (plane_w + ((1 << 5) - 1)) & !((1 << 5) - 1);
    let buf_size = (num_stripes * stride * RESTORATION_CTX_VERT) << use_highbd;
    (stride, buf_size)
}

// SAFETY: caller guarantees `cm` (including `cm.seq_params` and `cm.error`)
// points to an initialized writable `AV1_COMMON` with an active setjmp frame.
pub unsafe extern "C-unwind" fn av1_alloc_restoration_buffers(
    cm: *mut AV1_COMMON,
    is_sgr_enabled: bool,
) {
    let num_planes = av1_num_planes(cm);
    let cm_ref = &mut *cm;
    let error = cm_ref.error;

    if cm_ref.rst_tmpbuf.is_null() && is_sgr_enabled {
        c_assert!(
            (*error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/common/alloccommon.c",
            304,
            c"av1_alloc_restoration_buffers"
        );
        cm_ref.rst_tmpbuf =
            aom_memalign(16, RESTORATION_TMPBUF_ELEMS * size_of::<i32>()).cast::<i32>();
        if cm_ref.rst_tmpbuf.is_null() {
            report_oom!(
                error,
                c"Failed to allocate cm->rst_tmpbuf at %s:%d",
                c"Failed to allocate cm->rst_tmpbuf",
                304,
            );
        }
    }

    if cm_ref.rlbs.is_null() {
        c_assert!(
            (*error).setjmp != 0,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/common/alloccommon.c",
            308,
            c"av1_alloc_restoration_buffers"
        );
        cm_ref.rlbs =
            aom_malloc(size_of::<RestorationLineBuffers>()).cast::<RestorationLineBuffers>();
        if cm_ref.rlbs.is_null() {
            report_oom!(
                error,
                c"Failed to allocate cm->rlbs at %s:%d",
                c"Failed to allocate cm->rlbs",
                308,
            );
        }
    }

    let mi_h = cm_ref.mi_params.mi_rows;
    let frame_w = cm_ref.superres_upscaled_width;
    let seq_params = &*cm_ref.seq_params;
    let use_highbd = i32::from(seq_params.use_highbitdepth);
    let subsampling_x = seq_params.subsampling_x;

    for p in 0..(num_planes as usize) {
        let (stride, buf_size) =
            restoration_stripe_boundary_layout(mi_h, frame_w, use_highbd, subsampling_x, p as i32);
        let boundaries = &mut cm_ref.rst_info[p].boundaries;
        if buf_size != boundaries.stripe_boundary_size
            || boundaries.stripe_boundary_above.is_null()
            || boundaries.stripe_boundary_below.is_null()
        {
            aom_free(boundaries.stripe_boundary_above.cast::<c_void>());
            boundaries.stripe_boundary_above = ptr::null_mut();
            aom_free(boundaries.stripe_boundary_below.cast::<c_void>());
            boundaries.stripe_boundary_below = ptr::null_mut();

            c_assert!(
                (*error).setjmp != 0,
                c"((cm)->error)->setjmp",
                c"upstream/aom/av1/common/alloccommon.c",
                340,
                c"av1_alloc_restoration_buffers"
            );
            boundaries.stripe_boundary_above = aom_memalign(32, buf_size as usize).cast::<u8>();
            if boundaries.stripe_boundary_above.is_null() {
                report_oom!(
                    error,
                    c"Failed to allocate boundaries->stripe_boundary_above at %s:%d",
                    c"Failed to allocate boundaries->stripe_boundary_above",
                    340,
                );
            }

            c_assert!(
                (*error).setjmp != 0,
                c"((cm)->error)->setjmp",
                c"upstream/aom/av1/common/alloccommon.c",
                342,
                c"av1_alloc_restoration_buffers"
            );
            boundaries.stripe_boundary_below = aom_memalign(32, buf_size as usize).cast::<u8>();
            if boundaries.stripe_boundary_below.is_null() {
                report_oom!(
                    error,
                    c"Failed to allocate boundaries->stripe_boundary_below at %s:%d",
                    c"Failed to allocate boundaries->stripe_boundary_below",
                    342,
                );
            }
            boundaries.stripe_boundary_size = buf_size;
        }
        boundaries.stripe_boundary_stride = stride;
    }
}

// SAFETY: caller guarantees `cm` points to an initialized writable `AV1_COMMON`
// whose restoration buffers were allocated by `av1_alloc_restoration_buffers`
// (or zero-initialized).
pub unsafe extern "C-unwind" fn av1_free_restoration_buffers(cm: *mut AV1_COMMON) {
    for p in 0..(MAX_MB_PLANE as usize) {
        av1_free_restoration_struct(&raw mut (*cm).rst_info[p]);
    }
    aom_free((*cm).rst_tmpbuf.cast::<c_void>());
    (*cm).rst_tmpbuf = ptr::null_mut();
    aom_free((*cm).rlbs.cast::<c_void>());
    (*cm).rlbs = ptr::null_mut();
    for p in 0..(MAX_MB_PLANE as usize) {
        let boundaries = &raw mut (*cm).rst_info[p].boundaries;
        aom_free((*boundaries).stripe_boundary_above.cast::<c_void>());
        aom_free((*boundaries).stripe_boundary_below.cast::<c_void>());
        (*boundaries).stripe_boundary_above = ptr::null_mut();
        (*boundaries).stripe_boundary_below = ptr::null_mut();
    }
    aom_free_frame_buffer(&raw mut (*cm).rst_frame);
}

// SAFETY: caller guarantees `above_contexts` points to an initialized writable
// `CommonContexts` whose non-null arrays were allocated by
// `av1_alloc_above_context_buffers`.
pub unsafe extern "C-unwind" fn av1_free_above_context_buffers(
    above_contexts: *mut CommonContexts,
) {
    let ctx = &mut *above_contexts;
    let num_planes = ctx.num_planes as usize;
    let num_tile_rows = ctx.num_tile_rows;

    for tile_row in 0..num_tile_rows {
        let row = tile_row as isize;
        for i in 0..num_planes {
            if ctx.entropy[i].is_null() {
                break;
            }
            let slot = ctx.entropy[i].offset(row);
            aom_free((*slot).cast::<c_void>());
            *slot = ptr::null_mut();
        }
        if !ctx.partition.is_null() {
            let slot = ctx.partition.offset(row);
            aom_free((*slot).cast::<c_void>());
            *slot = ptr::null_mut();
        }
        if !ctx.txfm.is_null() {
            let slot = ctx.txfm.offset(row);
            aom_free((*slot).cast::<c_void>());
            *slot = ptr::null_mut();
        }
    }

    for i in 0..num_planes {
        aom_free(ctx.entropy[i].cast::<c_void>());
        ctx.entropy[i] = ptr::null_mut();
    }
    aom_free(ctx.partition.cast::<c_void>());
    ctx.partition = ptr::null_mut();
    aom_free(ctx.txfm.cast::<c_void>());
    ctx.txfm = ptr::null_mut();
    ctx.num_tile_rows = 0;
    ctx.num_mi_cols = 0;
    ctx.num_planes = 0;
}

// SAFETY: caller guarantees `cm` points to an initialized writable `AV1_COMMON`
// whose `mi_params.free_mi` callback (if `Some`) is valid for `&raw mut (*cm).mi_params`.
pub unsafe extern "C-unwind" fn av1_free_context_buffers(cm: *mut AV1_COMMON) {
    if let Some(free_mi) = (*cm).mi_params.free_mi {
        free_mi(&raw mut (*cm).mi_params);
    }
    av1_free_above_context_buffers(&raw mut (*cm).above_contexts);
}

#[inline]
pub(crate) fn align_above_context_mi_cols(num_mi_cols: i32) -> i32 {
    (num_mi_cols + ((1 << (7 - 2)) - 1)) & !((1 << (7 - 2)) - 1)
}

// SAFETY: caller guarantees `above_contexts` points to a writable
// `CommonContexts` (whose previously allocated buffers have already been freed),
// `num_tile_rows >= 0`, `num_mi_cols >= 0`, and `num_planes` is in `0..=MAX_MB_PLANE`.
// On OOM, returns `1` with all allocated pointers stored so the caller can clean
// up via `av1_free_above_context_buffers` without leaks.
pub unsafe extern "C-unwind" fn av1_alloc_above_context_buffers(
    above_contexts: *mut CommonContexts,
    num_tile_rows: i32,
    num_mi_cols: i32,
    num_planes: i32,
) -> i32 {
    let ctx = &mut *above_contexts;
    let aligned_mi_cols = align_above_context_mi_cols(num_mi_cols);
    ctx.num_tile_rows = num_tile_rows;
    ctx.num_mi_cols = aligned_mi_cols;
    ctx.num_planes = num_planes;

    let planes = num_planes as usize;
    let rows = num_tile_rows as usize;
    let cols = aligned_mi_cols as usize;

    for plane_idx in 0..planes {
        ctx.entropy[plane_idx] =
            aom_calloc(rows, size_of::<*mut ENTROPY_CONTEXT>()).cast::<*mut ENTROPY_CONTEXT>();
        if ctx.entropy[plane_idx].is_null() {
            return 1;
        }
    }
    ctx.partition =
        aom_calloc(rows, size_of::<*mut PARTITION_CONTEXT>()).cast::<*mut PARTITION_CONTEXT>();
    if ctx.partition.is_null() {
        return 1;
    }
    ctx.txfm = aom_calloc(rows, size_of::<*mut TXFM_CONTEXT>()).cast::<*mut TXFM_CONTEXT>();
    if ctx.txfm.is_null() {
        return 1;
    }

    for tile_row in 0..num_tile_rows {
        let row = tile_row as isize;
        for plane_idx in 0..planes {
            let slot = ctx.entropy[plane_idx].offset(row);
            *slot = aom_calloc(cols, size_of::<ENTROPY_CONTEXT>()).cast::<ENTROPY_CONTEXT>();
            if (*slot).is_null() {
                return 1;
            }
        }
        let part_slot = ctx.partition.offset(row);
        *part_slot = aom_calloc(cols, size_of::<PARTITION_CONTEXT>()).cast::<PARTITION_CONTEXT>();
        if (*part_slot).is_null() {
            return 1;
        }
        let txfm_slot = ctx.txfm.offset(row);
        *txfm_slot = aom_calloc(cols, size_of::<TXFM_CONTEXT>()).cast::<TXFM_CONTEXT>();
        if (*txfm_slot).is_null() {
            return 1;
        }
    }
    0
}

#[inline]
pub(crate) fn mi_buffer_sizes(mi_params: &CommonModeInfoParams) -> (i32, i32) {
    let aligned_mi_rows = calc_mi_size(mi_params.mi_rows);
    let mi_grid_size = mi_params.mi_stride * aligned_mi_rows;
    let alloc_size_1d = i32::from(mi_size_wide[mi_params.mi_alloc_bsize as usize]);
    let alloc_mi_size = mi_params.mi_alloc_stride * (aligned_mi_rows / alloc_size_1d);
    (mi_grid_size, alloc_mi_size)
}

// SAFETY: caller guarantees `mi_params` points to an initialized writable
// `CommonModeInfoParams` with a valid `free_mi` callback. On OOM, returns `1`
// with any partial allocations stored on `mi_params` for `free_mi` cleanup.
unsafe fn alloc_mi(mi_params: *mut CommonModeInfoParams) -> i32 {
    let (mi_grid_size, alloc_mi_size) = mi_buffer_sizes(&*mi_params);
    if (*mi_params).mi_alloc_size < alloc_mi_size || (*mi_params).mi_grid_size < mi_grid_size {
        let free_mi = (*mi_params).free_mi.expect("non-null function pointer");
        free_mi(mi_params);
        (*mi_params).mi_alloc =
            aom_calloc(alloc_mi_size as usize, size_of::<MB_MODE_INFO>()).cast::<MB_MODE_INFO>();
        if (*mi_params).mi_alloc.is_null() {
            return 1;
        }
        (*mi_params).mi_alloc_size = alloc_mi_size;

        (*mi_params).mi_grid_base =
            aom_calloc(mi_grid_size as usize, size_of::<*mut MB_MODE_INFO>())
                .cast::<*mut MB_MODE_INFO>();
        if (*mi_params).mi_grid_base.is_null() {
            return 1;
        }

        (*mi_params).tx_type_map =
            aom_calloc(mi_grid_size as usize, size_of::<TX_TYPE>()).cast::<TX_TYPE>();
        if (*mi_params).tx_type_map.is_null() {
            return 1;
        }
        (*mi_params).mi_grid_size = mi_grid_size;
    }
    0
}

// SAFETY: caller guarantees `cm` points to an initialized writable `AV1_COMMON`
// with valid `mi_params.set_mb_mi` and `mi_params.free_mi` callbacks.
pub unsafe extern "C-unwind" fn av1_alloc_context_buffers(
    cm: *mut AV1_COMMON,
    width: i32,
    height: i32,
    min_partition_size: BLOCK_SIZE,
) -> i32 {
    let mi_params = &raw mut (*cm).mi_params;
    let set_mb_mi = (*mi_params).set_mb_mi.expect("non-null function pointer");
    set_mb_mi(mi_params, width, height, min_partition_size);
    if alloc_mi(mi_params) != 0 {
        set_mb_mi(mi_params, 0, 0, BLOCK_4X4);
        av1_free_context_buffers(cm);
        1
    } else {
        0
    }
}

// SAFETY: caller guarantees `cm` points to an initialized writable `AV1_COMMON`
// whose `fc` and `default_frame_context` were allocated by `aom_calloc`/`aom_malloc`
// (or are null).
pub unsafe extern "C-unwind" fn av1_remove_common(cm: *mut AV1_COMMON) {
    av1_free_context_buffers(cm);
    let cm_ref = &mut *cm;
    aom_free(cm_ref.fc.cast::<c_void>());
    cm_ref.fc = ptr::null_mut();
    aom_free(cm_ref.default_frame_context.cast::<c_void>());
    cm_ref.default_frame_context = ptr::null_mut();
}

// SAFETY: caller guarantees `mi_params` points to an initialized writable
// `CommonModeInfoParams` with a valid `setup_mi` callback.
pub unsafe extern "C-unwind" fn av1_init_mi_buffers(mi_params: *mut CommonModeInfoParams) {
    (*mi_params).setup_mi.expect("non-null function pointer")(mi_params);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mb_count_and_alignment() {
        assert_eq!(av1_get_MBs(16, 16), 1);
        assert_eq!(av1_get_MBs(64, 64), 16);
        assert_eq!(av1_get_MBs(1920, 1080), 120 * 68);
        assert_eq!(align_above_context_mi_cols(1), 32);
        assert_eq!(align_above_context_mi_cols(32), 32);
        assert_eq!(align_above_context_mi_cols(33), 64);
    }

    #[test]
    fn cdef_and_restoration_size_calculations() {
        let disabled = compute_cdef_buffer_sizes(32, 32, 1, 3, 1, false);
        assert_eq!(disabled.num_mi_rows, 2);
        assert_eq!(disabled.srcbuf_size, 0);
        assert_eq!(disabled.linebuf_size, [0, 0, 0]);
        assert_eq!(disabled.colbuf_size, [0, 0, 0]);

        let single = compute_cdef_buffer_sizes(32, 32, 1, 3, 1, true);
        assert_eq!(single.num_mi_rows, 2);
        assert_eq!(
            single.srcbuf_size,
            size_of::<u16>() * (CDEF_INBUF_SIZE as usize)
        );
        assert!(single.linebuf_size[0] > 0);
        assert_eq!(single.linebuf_size[1], single.linebuf_size[0] / 2);
        assert_eq!(single.linebuf_size[2], single.linebuf_size[1]);

        let (stride_8, size_8) = restoration_stripe_boundary_layout(32, 128, 0, 1, 0);
        let (stride_10, size_10) = restoration_stripe_boundary_layout(32, 128, 1, 1, 0);
        assert_eq!(stride_8, stride_10);
        assert_eq!(stride_8 % 32, 0);
        assert_eq!(size_10, size_8 * 2);
    }

    #[test]
    fn alloc_mi_reallocation_with_real_free_mi() {
        unsafe extern "C-unwind" fn test_free_mi(mi_params: *mut CommonModeInfoParams) {
            aom_free((*mi_params).mi_alloc.cast::<c_void>());
            (*mi_params).mi_alloc = ptr::null_mut();
            (*mi_params).mi_alloc_size = 0;
            aom_free((*mi_params).mi_grid_base.cast::<c_void>());
            (*mi_params).mi_grid_base = ptr::null_mut();
            aom_free((*mi_params).tx_type_map.cast::<c_void>());
            (*mi_params).tx_type_map = ptr::null_mut();
            (*mi_params).mi_grid_size = 0;
        }

        // SAFETY: `CommonModeInfoParams` is a C-layout POD struct; all-zero is valid.
        let mut mp: CommonModeInfoParams = unsafe { core::mem::zeroed() };
        mp.free_mi = Some(test_free_mi);
        mp.mi_rows = 16;
        mp.mi_cols = 16;
        mp.mi_stride = 32;
        mp.mi_alloc_bsize = BLOCK_4X4;
        mp.mi_alloc_stride = 32;

        // SAFETY: `mp` is valid and `test_free_mi` frees and nulls all buffers cleanly.
        unsafe {
            assert_eq!(alloc_mi(&raw mut mp), 0);
            assert!(!mp.mi_alloc.is_null());
            assert!(!mp.mi_grid_base.is_null());
            assert!(!mp.tx_type_map.is_null());
            assert_eq!(mp.mi_grid_size, 32 * 32);
            assert_eq!(mp.mi_alloc_size, 32 * 32);

            // Trigger a second allocation that invokes `free_mi` before allocating larger buffers.
            mp.mi_rows = 40;
            mp.mi_stride = 64;
            mp.mi_alloc_stride = 64;
            assert_eq!(alloc_mi(&raw mut mp), 0);
            assert_eq!(mp.mi_grid_size, 64 * 64);
            assert_eq!(mp.mi_alloc_size, 64 * 64);

            test_free_mi(&raw mut mp);
            assert!(mp.mi_alloc.is_null());
            assert!(mp.mi_grid_base.is_null());
            assert!(mp.tx_type_map.is_null());
        }
    }
}
