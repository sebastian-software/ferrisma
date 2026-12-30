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

// Ported from upstream/aom/av1/common/thread_common.c and thread_common.h.
// Scheduling, row-sync state machines, geometry, allocation orchestration, and
// job-queue bookkeeping live in `#[forbid(unsafe_code)] mod core_impl`; narrow
// `// SAFETY:`-documented shims handle raw-pointer projections, OS sync, and
// C-ABI worker hooks at the boundary.

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};

use crate::aom::aom_codec::{aom_internal_error, aom_internal_error_copy};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_scale::generic::yv12extend::{
    aom_extend_frame_borders_plane_row_c, aom_yv12_partial_coloc_copy_u_c,
    aom_yv12_partial_coloc_copy_v_c, aom_yv12_partial_coloc_copy_y_c,
};
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::av1_loopfilter::{
    av1_filter_block_plane_horz, av1_filter_block_plane_horz_opt,
    av1_filter_block_plane_horz_opt_chroma, av1_filter_block_plane_vert,
    av1_filter_block_plane_vert_opt, av1_filter_block_plane_vert_opt_chroma,
    av1_loop_filter_frame_init,
};
use crate::av1::common::cdef::{av1_cdef_copy_sb8_16, av1_cdef_fb_row};
use crate::av1::common::reconinter::av1_setup_dst_planes;
use crate::av1::common::reconintra::av1_allow_intrabc;
use crate::av1::common::restoration::{
    av1_foreach_rest_unit_in_row, av1_loop_restoration_filter_frame_init, av1_lr_count_units,
    av1_lr_sync_read_dummy, av1_lr_sync_write_dummy,
};
use crate::platform::{c_assert, pthread_cond_t, pthread_mutex_t, sync_op, SyncOp};
use crate::types::*;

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

#[forbid(unsafe_code)]
mod core_impl {
    use core::ffi::{c_void, CStr};
    use core::mem::{size_of, MaybeUninit};

    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) const MAX_PLANES: usize = MAX_MB_PLANE as usize;

    /// Matches upstream `RESTORATION_TMPBUF_SIZE` in `av1/common/restoration.h`.
    pub(super) const RESTORATION_TMPBUF_BYTES: usize =
        (256 * 3 / 2 + 2 * 3 + 16) * (256 * 3 / 2 + 2 * 3 + 8) * 2 * size_of::<i32>();

    #[derive(Clone, Copy, Debug)]
    pub(super) struct MemErr {
        pub(super) debug_fmt: &'static CStr,
        pub(super) release_fmt: &'static CStr,
        pub(super) line: u32,
        pub(super) func: &'static CStr,
    }

    pub(super) const ERR_LF_MUTEX: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lf_sync->mutex_[j] at %s:%d",
        release_fmt: c"Failed to allocate lf_sync->mutex_[j]",
        line: 77,
        func: c"av1_loop_filter_alloc",
    };
    pub(super) const ERR_LF_COND: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lf_sync->cond_[j] at %s:%d",
        release_fmt: c"Failed to allocate lf_sync->cond_[j]",
        line: 85,
        func: c"av1_loop_filter_alloc",
    };
    pub(super) const ERR_LF_JOB_MUTEX: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lf_sync->job_mutex at %s:%d",
        release_fmt: c"Failed to allocate lf_sync->job_mutex",
        line: 94,
        func: c"av1_loop_filter_alloc",
    };
    pub(super) const ERR_LF_DATA: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lf_sync->lfdata at %s:%d",
        release_fmt: c"Failed to allocate lf_sync->lfdata",
        line: 101,
        func: c"av1_loop_filter_alloc",
    };
    pub(super) const ERR_LF_CUR_SB_COL: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lf_sync->cur_sb_col[j] at %s:%d",
        release_fmt: c"Failed to allocate lf_sync->cur_sb_col[j]",
        line: 106,
        func: c"av1_loop_filter_alloc",
    };
    pub(super) const ERR_LF_JOB_QUEUE: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lf_sync->job_queue at %s:%d",
        release_fmt: c"Failed to allocate lf_sync->job_queue",
        line: 110,
        func: c"av1_loop_filter_alloc",
    };
    pub(super) const ERR_CDEF_MUTEX: MemErr = MemErr {
        debug_fmt: c"Failed to allocate cdef_sync->mutex_ at %s:%d",
        release_fmt: c"Failed to allocate cdef_sync->mutex_",
        line: 158,
        func: c"av1_alloc_cdef_sync",
    };
    pub(super) const ERR_LR_MUTEX: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lr_sync->mutex_[j] at %s:%d",
        release_fmt: c"Failed to allocate lr_sync->mutex_[j]",
        line: 600,
        func: c"av1_loop_restoration_alloc",
    };
    pub(super) const ERR_LR_COND: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lr_sync->cond_[j] at %s:%d",
        release_fmt: c"Failed to allocate lr_sync->cond_[j]",
        line: 608,
        func: c"av1_loop_restoration_alloc",
    };
    pub(super) const ERR_LR_JOB_MUTEX: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lr_sync->job_mutex at %s:%d",
        release_fmt: c"Failed to allocate lr_sync->job_mutex",
        line: 617,
        func: c"av1_loop_restoration_alloc",
    };
    pub(super) const ERR_LR_WORKERDATA: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lr_sync->lrworkerdata at %s:%d",
        release_fmt: c"Failed to allocate lr_sync->lrworkerdata",
        line: 624,
        func: c"av1_loop_restoration_alloc",
    };
    pub(super) const ERR_LR_TMPBUF: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lr_sync->lrworkerdata[worker_idx].rst_tmpbuf at %s:%d",
        release_fmt: c"Failed to allocate lr_sync->lrworkerdata[worker_idx].rst_tmpbuf",
        line: 630,
        func: c"av1_loop_restoration_alloc",
    };
    pub(super) const ERR_LR_RLBS: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lr_sync->lrworkerdata[worker_idx].rlbs at %s:%d",
        release_fmt: c"Failed to allocate lr_sync->lrworkerdata[worker_idx].rlbs",
        line: 632,
        func: c"av1_loop_restoration_alloc",
    };
    pub(super) const ERR_LR_CUR_SB_COL: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lr_sync->cur_sb_col[j] at %s:%d",
        release_fmt: c"Failed to allocate lr_sync->cur_sb_col[j]",
        line: 643,
        func: c"av1_loop_restoration_alloc",
    };
    pub(super) const ERR_LR_JOB_QUEUE: MemErr = MemErr {
        debug_fmt: c"Failed to allocate lr_sync->job_queue at %s:%d",
        release_fmt: c"Failed to allocate lr_sync->job_queue",
        line: 647,
        func: c"av1_loop_restoration_alloc",
    };

    #[inline]
    pub(super) const fn get_sync_range(width: i32) -> i32 {
        if width < 640 {
            1
        } else if width <= 1280 {
            2
        } else if width <= 4096 {
            4
        } else {
            8
        }
    }

    #[inline]
    pub(super) const fn get_lr_sync_range(_width: i32) -> i32 {
        1
    }

    #[inline]
    pub(super) const fn ceil_pow2(value: i32, log2: i32) -> i32 {
        (value + (1 << log2) - 1) >> log2
    }

    #[inline]
    pub(super) fn checked_alloc_bytes<T>(count: i32) -> Option<usize> {
        usize::try_from(count).ok()?.checked_mul(size_of::<T>())
    }

    #[inline]
    pub(super) fn checked_mul3(a: i32, b: i32, c: usize) -> Option<usize> {
        usize::try_from(a)
            .ok()?
            .checked_mul(usize::try_from(b).ok()?)?
            .checked_mul(c)
    }

    #[inline]
    pub(super) fn lf_job_queue_capacity(rows: i32) -> usize {
        usize::try_from(rows)
            .ok()
            .and_then(|r| r.checked_mul(MAX_PLANES * 2))
            .unwrap_or(0)
    }

    #[inline]
    pub(super) fn lr_job_queue_capacity(rows: i32, num_planes: i32) -> usize {
        usize::try_from(rows)
            .ok()
            .zip(usize::try_from(num_planes).ok())
            .and_then(|(r, p)| r.checked_mul(p))
            .unwrap_or(0)
    }

    /// Runs the multi-step fallible allocation sequence for `av1_loop_filter_alloc`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sequence_lf_alloc(
        mut alloc_plane_mutex: impl FnMut(usize) -> bool,
        mut alloc_plane_cond: impl FnMut(usize) -> bool,
        alloc_job_mutex: impl FnOnce() -> bool,
        alloc_lfdata: impl FnOnce() -> bool,
        mut alloc_cur_sb_col: impl FnMut(usize) -> bool,
        alloc_job_queue: impl FnOnce() -> bool,
    ) -> Result<(), MemErr> {
        for j in 0..MAX_PLANES {
            if !alloc_plane_mutex(j) {
                return Err(ERR_LF_MUTEX);
            }
            if !alloc_plane_cond(j) {
                return Err(ERR_LF_COND);
            }
        }
        if !alloc_job_mutex() {
            return Err(ERR_LF_JOB_MUTEX);
        }
        if !alloc_lfdata() {
            return Err(ERR_LF_DATA);
        }
        for j in 0..MAX_PLANES {
            if !alloc_cur_sb_col(j) {
                return Err(ERR_LF_CUR_SB_COL);
            }
        }
        if !alloc_job_queue() {
            return Err(ERR_LF_JOB_QUEUE);
        }
        Ok(())
    }

    /// Runs the multi-step fallible allocation sequence for `av1_loop_restoration_alloc`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sequence_lr_alloc(
        num_planes: i32,
        num_workers: i32,
        mut alloc_plane_mutex: impl FnMut(usize) -> bool,
        mut alloc_plane_cond: impl FnMut(usize) -> bool,
        alloc_job_mutex: impl FnOnce() -> bool,
        alloc_workerdata: impl FnOnce() -> bool,
        mut alloc_worker_tmpbuf: impl FnMut(usize) -> bool,
        mut alloc_worker_rlbs: impl FnMut(usize) -> bool,
        mut borrow_last_worker: impl FnMut(usize),
        mut alloc_cur_sb_col: impl FnMut(usize) -> bool,
        alloc_job_queue: impl FnOnce() -> bool,
    ) -> Result<(), MemErr> {
        if !(0..=MAX_MB_PLANE).contains(&num_planes) {
            return Err(ERR_LR_MUTEX);
        }
        let num_planes_u = num_planes as usize;
        for j in 0..num_planes_u {
            if !alloc_plane_mutex(j) {
                return Err(ERR_LR_MUTEX);
            }
            if !alloc_plane_cond(j) {
                return Err(ERR_LR_COND);
            }
        }
        if !alloc_job_mutex() {
            return Err(ERR_LR_JOB_MUTEX);
        }
        if num_workers < 0 || !alloc_workerdata() {
            return Err(ERR_LR_WORKERDATA);
        }
        for worker_idx in 0..num_workers {
            let idx = worker_idx as usize;
            if worker_idx < num_workers - 1 {
                if !alloc_worker_tmpbuf(idx) {
                    return Err(ERR_LR_TMPBUF);
                }
                if !alloc_worker_rlbs(idx) {
                    return Err(ERR_LR_RLBS);
                }
            } else {
                borrow_last_worker(idx);
            }
        }
        for j in 0..num_planes_u {
            if !alloc_cur_sb_col(j) {
                return Err(ERR_LR_CUR_SB_COL);
            }
        }
        if !alloc_job_queue() {
            return Err(ERR_LR_JOB_QUEUE);
        }
        Ok(())
    }

    /// Runs a worker's `jump::scope` job-claiming loop and error-recovery path
    /// in safe Rust so LF, LR, and CDEF workers share one uniform state machine.
    pub(super) fn run_mt_worker_loop<J>(
        jmp_target: *mut c_void,
        mut set_setjmp: impl FnMut(i32),
        mut next_job: impl FnMut() -> Option<J>,
        mut run_job: impl FnMut(J),
        on_abort: impl FnOnce(),
    ) -> i32 {
        match crate::jump::scope(jmp_target, || {
            set_setjmp(1);
            while let Some(job) = next_job() {
                run_job(job);
            }
            set_setjmp(0);
            1
        }) {
            Some(status) => status,
            None => {
                set_setjmp(0);
                on_abort();
                0
            }
        }
    }

    /// Dispatches workers `num_workers - 1` down to `1` asynchronously and runs
    /// worker `0` synchronously on the calling thread.
    pub(super) fn dispatch_worker_order(
        num_workers: i32,
        mut execute_main: impl FnMut(usize),
        mut launch_bg: impl FnMut(usize),
    ) {
        if num_workers <= 0 {
            return;
        }
        for i in (0..num_workers as usize).rev() {
            if i == 0 {
                execute_main(i);
            } else {
                launch_bg(i);
            }
        }
    }

    /// Synchronizes workers `num_workers - 1` down to `1` after main worker `0`
    /// has finished, returning the last failing worker's error info (matching
    /// upstream `sync_{lf,lr,cdef}_workers`).
    pub(super) fn collect_worker_errors(
        num_workers: i32,
        main_failed: impl FnOnce() -> Option<aom_internal_error_info>,
        mut sync_bg: impl FnMut(usize) -> Option<aom_internal_error_info>,
    ) -> Option<aom_internal_error_info> {
        if num_workers <= 0 {
            return None;
        }
        let mut last_error = main_failed();
        for i in (1..num_workers as usize).rev() {
            if let Some(err) = sync_bg(i) {
                last_error = Some(err);
            }
        }
        last_error
    }

    #[inline]
    pub(super) fn skip_loop_filter_plane(
        planes_to_lf: &[i32; MAX_PLANES],
        plane: i32,
        lpf_opt_level: i32,
    ) -> bool {
        if lpf_opt_level == 2 {
            if plane == AOM_PLANE_Y {
                return planes_to_lf[AOM_PLANE_Y as usize] == 0;
            }
            if plane == AOM_PLANE_U {
                return planes_to_lf[AOM_PLANE_U as usize] == 0
                    && planes_to_lf[AOM_PLANE_V as usize] == 0;
            }
            c_assert!(
                plane == AOM_PLANE_V,
                c"plane == AOM_PLANE_V",
                c"upstream/aom/av1/common/thread_common.h",
                224,
                c"skip_loop_filter_plane"
            );
            if plane == AOM_PLANE_V {
                return true;
            }
        }
        planes_to_lf[plane as usize] == 0
    }

    #[inline]
    pub(super) fn compute_planes_to_loop_filter(
        lf: &loopfilter,
        plane_start: i32,
        plane_end: i32,
    ) -> [i32; MAX_PLANES] {
        [
            i32::from(
                (lf.filter_level[0] != 0 || lf.filter_level[1] != 0)
                    && plane_start <= 0
                    && 0 < plane_end,
            ),
            i32::from(lf.filter_level_u != 0 && plane_start <= 1 && 1 < plane_end),
            i32::from(lf.filter_level_v != 0 && plane_start <= 2 && 2 < plane_end),
        ]
    }

    #[inline]
    pub(super) fn should_loop_filter_planes(
        planes_to_lf: &[i32; MAX_PLANES],
        plane_start: i32,
        plane_end: i32,
    ) -> bool {
        if planes_to_lf[0] == 0 && plane_start <= 0 && 0 < plane_end {
            return false;
        }
        planes_to_lf[0] != 0 || planes_to_lf[1] != 0 || planes_to_lf[2] != 0
    }

    #[inline]
    pub(super) fn compute_lf_row_range(mi_rows: i32, partial_frame: i32) -> (i32, i32) {
        let mut start_mi_row = 0;
        let mut mi_rows_to_filter = mi_rows;
        if partial_frame != 0 && mi_rows > 8 {
            start_mi_row = ((mi_rows >> 1) as u32 & 0xffff_fff8_u32) as i32;
            mi_rows_to_filter = (mi_rows / 8).max(8);
        }
        (start_mi_row, start_mi_row + mi_rows_to_filter)
    }

    #[inline]
    pub(super) const fn lf_sync_needs_realloc(
        sync_range: i32,
        allocated_rows: i32,
        allocated_workers: i32,
        sb_rows: i32,
        num_workers: i32,
    ) -> bool {
        sync_range == 0 || sb_rows != allocated_rows || num_workers > allocated_workers
    }

    #[inline]
    pub(super) const fn lr_sync_needs_realloc(
        sync_range: i32,
        allocated_rows: i32,
        allocated_workers: i32,
        allocated_planes: i32,
        num_rows_lr: i32,
        num_workers: i32,
        num_planes: i32,
    ) -> bool {
        sync_range == 0
            || num_rows_lr > allocated_rows
            || num_workers > allocated_workers
            || num_planes > allocated_planes
    }

    #[inline]
    pub(super) fn reset_sb_col_progress(cols: &mut [MaybeUninit<i32>]) {
        cols.fill(MaybeUninit::new(-1));
    }

    /// Enqueues all vertical jobs before horizontal jobs, top row first across
    /// active planes, matching upstream `enqueue_lf_jobs`.
    pub(super) fn fill_lf_job_queue(
        queue: &mut [MaybeUninit<AV1LfMTInfo>],
        start: i32,
        stop: i32,
        planes_to_lf: &[i32; MAX_PLANES],
        lpf_opt_level: i32,
        num_mis_in_lpf_unit_height: i32,
    ) -> i32 {
        assert!(num_mis_in_lpf_unit_height > 0);
        let mut enqueued = 0usize;
        for dir in 0..2 {
            let mut mi_row = start;
            while mi_row < stop {
                for plane in 0..MAX_MB_PLANE {
                    if skip_loop_filter_plane(planes_to_lf, plane, lpf_opt_level) {
                        continue;
                    }
                    if planes_to_lf[plane as usize] == 0 {
                        continue;
                    }
                    queue[enqueued].write(AV1LfMTInfo {
                        mi_row,
                        plane,
                        dir,
                        lpf_opt_level,
                    });
                    enqueued += 1;
                }
                mi_row += num_mis_in_lpf_unit_height;
            }
        }
        enqueued as i32
    }

    /// Iterates single-threaded loop-filter jobs in top-row-first order.
    pub(super) fn for_each_st_lf_job(
        start: i32,
        stop: i32,
        planes_to_lf: &[i32; MAX_PLANES],
        lpf_opt_level: i32,
        mut run: impl FnMut(i32, i32, i32),
    ) {
        let mut mi_row = start;
        while mi_row < stop {
            for plane in 0..MAX_MB_PLANE {
                if skip_loop_filter_plane(planes_to_lf, plane, lpf_opt_level) {
                    continue;
                }
                for dir in 0..2 {
                    run(mi_row, plane, dir);
                }
            }
            mi_row += MAX_MIB_SIZE;
        }
    }

    /// Advances a bounded job queue cursor unless exit was signaled or all
    /// enqueued jobs have been claimed.
    #[inline]
    pub(super) fn try_dequeue_job_index(
        exit_flag: bool,
        jobs_dequeued: &mut i32,
        jobs_enqueued: i32,
    ) -> Option<usize> {
        if !exit_flag && *jobs_dequeued < jobs_enqueued {
            let idx = *jobs_dequeued as usize;
            *jobs_dequeued += 1;
            Some(idx)
        } else {
            None
        }
    }

    #[inline]
    pub(super) const fn should_wait_above_row(row: i32, col: i32, nsync: i32) -> bool {
        row != 0 && (col & (nsync - 1)) == 0
    }

    #[inline]
    pub(super) const fn needs_above_row_progress(col: i32, cur_above_col: i32, nsync: i32) -> bool {
        col > cur_above_col - nsync
    }

    /// Computes the column progress value to publish for `(col, sb_cols, nsync)`,
    /// or `None` when this superblock does not trigger a broadcast.
    #[inline]
    pub(super) const fn row_sync_publish_value(col: i32, sb_cols: i32, nsync: i32) -> Option<i32> {
        if col < sb_cols - 1 {
            if col % nsync == 0 {
                Some(col)
            } else {
                None
            }
        } else {
            Some(sb_cols + nsync)
        }
    }

    #[inline]
    pub(super) fn advance_sb_col(prev: i32, next: i32) -> i32 {
        prev.max(next)
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct LfRowPlan {
        pub(super) sb_cols: i32,
        pub(super) row_idx: i32,
        pub(super) joint_filter_chroma: bool,
        pub(super) num_planes: i32,
    }

    #[inline]
    pub(super) fn plan_lf_row(
        mi_cols: i32,
        mi_row: i32,
        plane: i32,
        lpf_opt_level: i32,
        num_mis_in_lpf_unit_height_log2: i32,
    ) -> LfRowPlan {
        let sb_cols = ceil_pow2(mi_cols, MAX_MIB_SIZE_LOG2);
        let row_idx = mi_row >> num_mis_in_lpf_unit_height_log2;
        let joint_filter_chroma = lpf_opt_level == 2 && plane > AOM_PLANE_Y;
        let num_planes = if joint_filter_chroma { 2 } else { 1 };
        c_assert!(
            !joint_filter_chroma || plane == AOM_PLANE_U,
            c"IMPLIES(joint_filter_chroma, plane == AOM_PLANE_U)",
            c"upstream/aom/av1/common/thread_common.c",
            284,
            c"av1_thread_loop_filter_rows"
        );
        LfRowPlan {
            sb_cols,
            row_idx,
            joint_filter_chroma,
            num_planes,
        }
    }

    /// Drives the vertical (`dir == 0`) or horizontal (`dir == 1`) SB-column
    /// pass for one loop-filter row with row-sync hooks and exit polling.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_lf_row_columns(
        mi_cols: i32,
        dir: i32,
        plan: LfRowPlan,
        mut sync_read_row: impl FnMut(i32, i32),
        mut sync_write_row: impl FnMut(i32, i32, i32),
        mut should_exit: impl FnMut() -> bool,
        mut filter_vert: impl FnMut(i32),
        mut filter_horz: impl FnMut(i32),
    ) {
        if dir == 0 {
            let mut mi_col = 0;
            while mi_col < mi_cols {
                let c = mi_col >> MAX_MIB_SIZE_LOG2;
                filter_vert(mi_col);
                sync_write_row(plan.row_idx, c, plan.sb_cols);
                mi_col += MAX_MIB_SIZE;
            }
        } else if dir == 1 {
            let mut mi_col = 0;
            while mi_col < mi_cols {
                let c = mi_col >> MAX_MIB_SIZE_LOG2;
                sync_read_row(plan.row_idx, c);
                sync_read_row(plan.row_idx + 1, c);
                if should_exit() {
                    return;
                }
                filter_horz(mi_col);
                mi_col += MAX_MIB_SIZE;
            }
        }
    }

    #[inline]
    pub(super) fn reset_lf_worker_data(
        lf_data: &mut LFWorkerData,
        frame_buffer: *mut YV12_BUFFER_CONFIG,
        cm: *mut AV1Common,
        xd: *mut MACROBLOCKD,
        xd_planes: &[macroblockd_plane; MAX_PLANES],
    ) {
        lf_data.frame_buffer = frame_buffer;
        lf_data.cm = cm;
        lf_data.xd = xd;
        for (dst_plane, src_plane) in lf_data.planes.iter_mut().zip(xd_planes.iter()) {
            dst_plane.dst = src_plane.dst;
            dst_plane.subsampling_x = src_plane.subsampling_x;
            dst_plane.subsampling_y = src_plane.subsampling_y;
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct LrPlanePlan {
        pub(super) active: bool,
        pub(super) vert_units: i32,
        pub(super) unit_size: i32,
        pub(super) plane_h: i32,
        pub(super) ss_y: i32,
    }

    impl LrPlanePlan {
        pub(super) const INACTIVE: Self = Self {
            active: false,
            vert_units: 0,
            unit_size: 0,
            plane_h: 0,
            ss_y: 0,
        };
    }

    /// Computes loop-restoration jobs, placing all even unit rows (`sync_mode = 0`)
    /// ahead of all odd unit rows (`sync_mode = 1`) in `queue`, matching upstream
    /// `enqueue_lr_jobs`.
    pub(super) fn fill_lr_job_queue(
        planes: &[LrPlanePlan],
        queue: &mut [MaybeUninit<AV1LrMTInfo>],
    ) -> i32 {
        let mut num_even_lr_jobs = 0i32;
        for plan in planes {
            if plan.active {
                num_even_lr_jobs += (plan.vert_units + 1) >> 1;
            }
        }
        let mut lr_job_counter = [0usize, num_even_lr_jobs as usize];
        let mut jobs_enqueued = 0i32;

        for (plane_idx, plan) in planes.iter().enumerate() {
            if !plan.active {
                continue;
            }
            let ext_size = plan.unit_size * 3 / 2;
            let voffset = RESTORATION_UNIT_OFFSET >> plan.ss_y;
            let mut y0 = 0i32;
            let mut row = 0i32;
            while y0 < plan.plane_h {
                let remaining_h = plan.plane_h - y0;
                let h = if remaining_h < ext_size {
                    remaining_h
                } else {
                    plan.unit_size
                };
                let mut v_start = y0;
                let mut v_end = y0 + h;
                c_assert!(
                    v_end <= plan.plane_h,
                    c"limits.v_end <= plane_h",
                    c"upstream/aom/av1/common/thread_common.c",
                    735,
                    c"enqueue_lr_jobs"
                );
                v_start = (v_start - voffset).max(0);
                if v_end < plan.plane_h {
                    v_end -= voffset;
                }
                c_assert!(
                    lr_job_counter[0] <= num_even_lr_jobs as usize,
                    c"lr_job_counter[0] <= num_even_lr_jobs",
                    c"upstream/aom/av1/common/thread_common.c",
                    741,
                    c"enqueue_lr_jobs"
                );

                let parity = (row & 1) as usize;
                let (v_copy_start, v_copy_end) = if parity == 0 {
                    let start = if row == 0 {
                        c_assert!(
                            v_start == 0,
                            c"limits.v_start == 0",
                            c"upstream/aom/av1/common/thread_common.c",
                            754,
                            c"enqueue_lr_jobs"
                        );
                        0
                    } else {
                        v_start + RESTORATION_BORDER
                    };
                    let end = if row == plan.vert_units - 1 {
                        c_assert!(
                            v_end == plan.plane_h,
                            c"limits.v_end == plane_h",
                            c"upstream/aom/av1/common/thread_common.c",
                            758,
                            c"enqueue_lr_jobs"
                        );
                        plan.plane_h
                    } else {
                        v_end - RESTORATION_BORDER
                    };
                    (start, end)
                } else {
                    (
                        (v_start - RESTORATION_BORDER).max(0),
                        (v_end + RESTORATION_BORDER).min(plan.plane_h),
                    )
                };

                let slot = lr_job_counter[parity];
                queue[slot].write(AV1LrMTInfo {
                    v_start,
                    v_end,
                    lr_unit_row: row,
                    plane: plane_idx as i32,
                    sync_mode: row & 1,
                    v_copy_start,
                    v_copy_end,
                });
                lr_job_counter[parity] += 1;
                jobs_enqueued += 1;
                y0 += h;
                row += 1;
            }
        }
        jobs_enqueued
    }

    /// Counts loop-restoration unit rows traversed by `set_loop_restoration_done`.
    #[inline]
    pub(super) fn count_lr_unit_rows(unit_size: i32, plane_h: i32) -> i32 {
        let ext_size = unit_size * 3 / 2;
        let mut y0 = 0;
        let mut rows = 0;
        while y0 < plane_h {
            let remaining_h = plane_h - y0;
            let h = if remaining_h < ext_size {
                remaining_h
            } else {
                unit_size
            };
            y0 += h;
            rows += 1;
        }
        rows
    }

    #[inline]
    pub(super) fn reset_cdef_sync_state(cdef_sync: &mut AV1CdefSync) {
        cdef_sync.end_of_frame = 0;
        cdef_sync.fbr = 0;
        cdef_sync.fbc = 0;
        cdef_sync.cdef_mt_exit = false;
    }

    #[inline]
    pub(super) const fn cdef_nvfb(mi_rows: i32) -> i32 {
        (mi_rows + MI_SIZE_64X64 - 1) / MI_SIZE_64X64
    }

    /// Claims the next 64x64 CDEF filter-block row unless exit or end-of-frame is set.
    #[inline]
    pub(super) fn try_claim_cdef_row(
        exit_flag: bool,
        end_of_frame: &mut i32,
        fbr: &mut i32,
        nvfb: i32,
    ) -> Option<i32> {
        if !exit_flag && *end_of_frame == 0 && *fbr < nvfb {
            let cur = *fbr;
            *fbr += 1;
            if *fbr >= nvfb {
                *end_of_frame = 1;
            }
            Some(cur)
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn cdef_extend_border_vrange(
        cur_fbr: i32,
        subsampling_y: i32,
        crop_height: i32,
    ) -> (i32, i32) {
        let mi_high = MI_SIZE_LOG2 - subsampling_y;
        let unit_height = MI_SIZE_64X64 << mi_high;
        let v_start = cur_fbr * unit_height;
        let v_end = (v_start + unit_height).min(crop_height);
        (v_start, v_end)
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct CdefRowInitPlan {
        pub(super) nvfb: i32,
        pub(super) luma_stride: i32,
        pub(super) top_boundary: i32,
        pub(super) bottom_boundary: i32,
        pub(super) coeff_shift: i32,
        pub(super) copy_neighbors: bool,
    }

    #[inline]
    pub(super) fn plan_cdef_row_init(
        mi_rows: i32,
        mi_cols: i32,
        fbr: i32,
        bit_depth: aom_bit_depth_t,
    ) -> CdefRowInitPlan {
        let nvfb = cdef_nvfb(mi_rows);
        let luma_stride = ((mi_cols << MI_SIZE_LOG2) + ((1 << 4) - 1)) & !((1 << 4) - 1);
        let top_boundary = i32::from(MI_SIZE_64X64 * fbr == 0);
        let bottom_boundary = if fbr != nvfb - 1 {
            i32::from(MI_SIZE_64X64 * (fbr + 1) == mi_rows)
        } else {
            1
        };
        let coeff_shift = bit_depth.saturating_sub(8) as i32;
        CdefRowInitPlan {
            nvfb,
            luma_stride,
            top_boundary,
            bottom_boundary,
            coeff_shift,
            copy_neighbors: fbr != nvfb - 1,
        }
    }

    #[inline]
    pub(super) fn init_cdef_block_info(
        fb_info: &mut CdefBlockInfo,
        plan: CdefRowInitPlan,
        src: *mut u16,
        damping: i32,
    ) {
        fb_info.frame_boundary[TOP as usize] = plan.top_boundary;
        fb_info.frame_boundary[BOTTOM as usize] = plan.bottom_boundary;
        fb_info.src = src;
        fb_info.damping = damping;
        fb_info.coeff_shift = plan.coeff_shift;
        fb_info.dir = [[0; 16]; 16];
        fb_info.var = [[0; 16]; 16];
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct CdefPlaneLinebufOffsets {
        pub(super) stride: i32,
        pub(super) top_copy_dst_offset: usize,
        pub(super) bot_copy_dst_offset: usize,
        pub(super) src_top_voffset: i32,
        pub(super) src_bot_voffset: i32,
        pub(super) fb_top_offset: usize,
        pub(super) fb_bot_offset: usize,
    }

    #[inline]
    pub(super) fn plan_cdef_plane_linebuf_offsets(
        nvfb: i32,
        luma_stride: i32,
        fbr: i32,
        subsampling_x: i32,
        subsampling_y: i32,
    ) -> CdefPlaneLinebufOffsets {
        let stride = luma_stride >> subsampling_x;
        let row_elems = (CDEF_VBORDER * stride) as usize;
        let bot_base = (nvfb as usize) * row_elems;
        let mi_high_l2 = MI_SIZE_LOG2 - subsampling_y;
        let next_row_y = (MI_SIZE_64X64 * (fbr + 1)) << mi_high_l2;
        let fbr_u = fbr as usize;
        CdefPlaneLinebufOffsets {
            stride,
            top_copy_dst_offset: (fbr_u + 1) * row_elems,
            bot_copy_dst_offset: bot_base + fbr_u * row_elems,
            src_top_voffset: next_row_y - CDEF_VBORDER,
            src_bot_voffset: next_row_y,
            fb_top_offset: fbr_u * row_elems,
            fb_bot_offset: bot_base + fbr_u * row_elems,
        }
    }

    #[inline]
    pub(super) const fn intrabc_extra_top_right_sb_delay(
        allow_intrabc: bool,
        sb_size: BLOCK_SIZE,
    ) -> i32 {
        if !allow_intrabc {
            0
        } else if sb_size as i32 == BLOCK_128X128 as i32 {
            2
        } else {
            4
        }
    }
}

// ---- Narrow raw-pointer, OS-sync, and worker-dispatch helpers ----

// SAFETY: caller guarantees `error` points to a valid `aom_internal_error_info`
// whose `jmp` frame is live when `setjmp != 0`. Format strings in `err` are
// static NUL-terminated C strings.
#[cold]
unsafe fn report_mem_error(error: *mut aom_internal_error_info, err: core_impl::MemErr) {
    c_assert!(
        (*error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/common/thread_common.c",
        err.line,
        err.func
    );
    if cfg!(debug_assertions) {
        aom_internal_error(
            error,
            AOM_CODEC_MEM_ERROR,
            err.debug_fmt.as_ptr(),
            c"upstream/aom/av1/common/thread_common.c".as_ptr(),
            err.line as i32,
        );
    } else {
        aom_internal_error(error, AOM_CODEC_MEM_ERROR, err.release_fmt.as_ptr());
    }
}

// SAFETY: allocates `count` `pthread_mutex_t` entries via `aom_malloc` and
// initializes every element in place. On allocation or OS init failure, any
// previously initialized mutexes are destroyed and the block is freed before
// returning `None`.
unsafe fn alloc_mutex_array(count: i32) -> Option<*mut pthread_mutex_t> {
    let bytes = core_impl::checked_alloc_bytes::<pthread_mutex_t>(count)?;
    let ptr = aom_malloc(bytes).cast::<pthread_mutex_t>();
    if ptr.is_null() {
        return None;
    }
    for i in 0..count as usize {
        if sync_op(SyncOp::MutexInit(ptr.add(i), core::ptr::null())) != 0 {
            for k in 0..i {
                let _ = sync_op(SyncOp::MutexDestroy(ptr.add(k)));
            }
            aom_free(ptr.cast());
            return None;
        }
    }
    Some(ptr)
}

// SAFETY: caller guarantees `ptr` is either null or an `aom_malloc` block of
// `count` initialized, unlocked `pthread_mutex_t` instances with no concurrent
// users.
unsafe fn destroy_mutex_array(ptr: *mut pthread_mutex_t, count: usize) {
    if !ptr.is_null() {
        for i in 0..count {
            let _ = sync_op(SyncOp::MutexDestroy(ptr.add(i)));
        }
        aom_free(ptr.cast());
    }
}

// SAFETY: allocates `count` `pthread_cond_t` entries via `aom_malloc` and
// initializes every element in place. On allocation or OS init failure, any
// previously initialized condition variables are destroyed and the block is
// freed before returning `None`.
unsafe fn alloc_cond_array(count: i32) -> Option<*mut pthread_cond_t> {
    let bytes = core_impl::checked_alloc_bytes::<pthread_cond_t>(count)?;
    let ptr = aom_malloc(bytes).cast::<pthread_cond_t>();
    if ptr.is_null() {
        return None;
    }
    for i in 0..count as usize {
        if sync_op(SyncOp::CondInit(ptr.add(i), core::ptr::null())) != 0 {
            for k in 0..i {
                let _ = sync_op(SyncOp::CondDestroy(ptr.add(k)));
            }
            aom_free(ptr.cast());
            return None;
        }
    }
    Some(ptr)
}

// SAFETY: caller guarantees `ptr` is either null or an `aom_malloc` block of
// `count` initialized `pthread_cond_t` instances with no active waiters.
unsafe fn destroy_cond_array(ptr: *mut pthread_cond_t, count: usize) {
    if !ptr.is_null() {
        for i in 0..count {
            let _ = sync_op(SyncOp::CondDestroy(ptr.add(i)));
        }
        aom_free(ptr.cast());
    }
}

// SAFETY: caller guarantees `mutex_row`, `cond_row`, and `cur_col_slot` point
// to the live, initialized synchronization primitives and progress slot for
// row `r - 1` of the requested plane. No whole-struct or whole-array borrows
// are formed across the mutex/condvar operations.
#[inline]
unsafe fn row_sync_read_raw(
    mutex_row: *mut pthread_mutex_t,
    cond_row: *mut pthread_cond_t,
    cur_col_slot: *const i32,
    col: i32,
    nsync: i32,
) {
    sync_op(SyncOp::MutexLock(mutex_row));
    while core_impl::needs_above_row_progress(col, cur_col_slot.read(), nsync) {
        sync_op(SyncOp::CondWait(cond_row, mutex_row));
    }
    sync_op(SyncOp::MutexUnlock(mutex_row));
}

// SAFETY: caller guarantees `mutex_row`, `cond_row`, and `cur_col_slot` point
// to the live, initialized synchronization primitives and progress slot for
// row `r` of the requested plane. Accesses only the single `cur_col_slot` under
// `mutex_row` without borrowing sibling rows.
#[inline]
unsafe fn row_sync_write_raw(
    mutex_row: *mut pthread_mutex_t,
    cond_row: *mut pthread_cond_t,
    cur_col_slot: *mut i32,
    col: i32,
    sb_cols: i32,
    nsync: i32,
) {
    let Some(cur) = core_impl::row_sync_publish_value(col, sb_cols, nsync) else {
        return;
    };
    sync_op(SyncOp::MutexLock(mutex_row));
    let updated = core_impl::advance_sb_col(cur_col_slot.read(), cur);
    cur_col_slot.write(updated);
    sync_op(SyncOp::CondBroadcast(cond_row));
    sync_op(SyncOp::MutexUnlock(mutex_row));
}

// SAFETY: caller guarantees `workers` points to `num_workers` initialized
// `AVxWorker` records whose `hook`, `data1`, and `data2` are fully prepared
// before dispatch and remain valid until `sync_workers` completes. No `&mut`
// reference to any worker is held across `launch` or `execute`.
#[inline]
unsafe fn launch_workers(workers: *mut AVxWorker, num_workers: i32) {
    let winterface = aom_get_worker_interface();
    let execute = (*winterface).execute.expect("non-null function pointer");
    let launch = (*winterface).launch.expect("non-null function pointer");
    core_impl::dispatch_worker_order(
        num_workers,
        |i| {
            let worker = workers.add(i);
            (&raw mut (*worker).had_error).write(0);
            execute(worker);
        },
        |i| {
            let worker = workers.add(i);
            (&raw mut (*worker).had_error).write(0);
            launch(worker);
        },
    );
}

// SAFETY: caller guarantees `workers` points to `num_workers` `AVxWorker`
// records previously dispatched by `launch_workers`, with worker 0 executed
// synchronously on the calling thread and each worker's `data2` pointing to a
// valid `T` whose error state is safe to read once that worker has finished.
// `cm` and `(*cm).error` must be valid if any worker failed. No `&mut` borrow
// is held across `winterface.sync`.
#[inline]
unsafe fn sync_workers<T>(
    workers: *mut AVxWorker,
    cm: *mut AV1_COMMON,
    num_workers: i32,
    extract_error: fn(&T) -> aom_internal_error_info,
) {
    let winterface = aom_get_worker_interface();
    let sync_fn = (*winterface).sync.expect("non-null function pointer");
    let error = core_impl::collect_worker_errors(
        num_workers,
        || ((*workers).had_error != 0).then(|| extract_error(&*(*workers).data2.cast::<T>())),
        |i| {
            let worker = workers.add(i);
            (sync_fn(worker) == 0).then(|| extract_error(&*(*worker).data2.cast::<T>()))
        },
    );
    if let Some(info) = error {
        aom_internal_error_copy((*cm).error, &raw const info);
    }
}

// ---- Loop-filter multi-threading ----

// SAFETY: caller guarantees `lf` points to a valid readable `loopfilter` and
// `planes_to_lf` points to 3 writable (possibly uninitialized) `i32` slots.
#[inline]
pub(crate) unsafe extern "C-unwind" fn set_planes_to_loop_filter(
    lf: *const loopfilter,
    planes_to_lf: *mut i32,
    plane_start: i32,
    plane_end: i32,
) {
    let planes = core_impl::compute_planes_to_loop_filter(&*lf, plane_start, plane_end);
    planes_to_lf
        .cast::<[i32; core_impl::MAX_PLANES]>()
        .write(planes);
}

// SAFETY: caller guarantees `lf_data` is exclusively owned (no concurrent
// worker running), `xd` is valid for reading its 3 plane descriptors, and
// `frame_buffer`/`cm`/`xd` remain valid for the upcoming loop-filter pass.
#[inline]
pub(crate) unsafe extern "C-unwind" fn loop_filter_data_reset(
    lf_data: *mut LFWorkerData,
    frame_buffer: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1Common,
    xd: *mut MACROBLOCKD,
) {
    let xd_planes = &*(&raw const (*xd).plane);
    core_impl::reset_lf_worker_data(&mut *lf_data, frame_buffer, cm, xd, xd_planes);
}

// SAFETY: caller guarantees `lf_sync` points to a live, allocated `AV1LfSync`
// whose `job_mutex` is initialized and whose `job_queue` has at least
// `jobs_enqueued` initialized entries. Uses field-level raw projections so
// concurrent workers accessing sibling fields or mutexes never alias a
// whole-struct `&mut AV1LfSync`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_lf_job_info(
    lf_sync: *mut AV1LfSync,
) -> *mut AV1LfMTInfo {
    let job_mutex = (&raw const (*lf_sync).job_mutex).read();
    sync_op(SyncOp::MutexLock(job_mutex));
    let exit = (&raw const (*lf_sync).lf_mt_exit).read();
    let mut dequeued = (&raw const (*lf_sync).jobs_dequeued).read();
    let enqueued = (&raw const (*lf_sync).jobs_enqueued).read();
    let cur_job_info =
        if let Some(idx) = core_impl::try_dequeue_job_index(exit, &mut dequeued, enqueued) {
            (&raw mut (*lf_sync).jobs_dequeued).write(dequeued);
            (&raw const (*lf_sync).job_queue).read().add(idx)
        } else {
            core::ptr::null_mut()
        };
    sync_op(SyncOp::MutexUnlock(job_mutex));
    cur_job_info
}

// SAFETY: caller guarantees `lf_sync` is exclusively owned (zeroed or freshly
// deallocated) and `cm` has a valid `(*cm).error` jump target. On any
// allocation or mutex/condvar init failure, partial allocations are rolled back
// via `av1_loop_filter_dealloc` before raising `AOM_CODEC_MEM_ERROR`.
pub unsafe extern "C-unwind" fn av1_loop_filter_alloc(
    lf_sync: *mut AV1LfSync,
    cm: *mut AV1_COMMON,
    rows: i32,
    width: i32,
    num_workers: i32,
) {
    let error = (*cm).error;
    (*lf_sync).rows = rows;
    let res = core_impl::sequence_lf_alloc(
        |j| {
            alloc_mutex_array(rows).is_some_and(|p| {
                (*lf_sync).mutex_[j] = p;
                true
            })
        },
        |j| {
            alloc_cond_array(rows).is_some_and(|p| {
                (*lf_sync).cond_[j] = p;
                true
            })
        },
        || {
            alloc_mutex_array(1).is_some_and(|p| {
                (*lf_sync).job_mutex = p;
                true
            })
        },
        || {
            let ptr = usize::try_from(num_workers)
                .ok()
                .map(|n| aom_calloc(n, size_of::<LFWorkerData>()).cast::<LFWorkerData>())
                .unwrap_or(core::ptr::null_mut());
            if ptr.is_null() {
                return false;
            }
            (*lf_sync).lfdata = ptr;
            (*lf_sync).num_workers = num_workers;
            true
        },
        |j| {
            let ptr = core_impl::checked_alloc_bytes::<i32>(rows)
                .map(|b| aom_malloc(b).cast::<i32>())
                .unwrap_or(core::ptr::null_mut());
            if ptr.is_null() {
                return false;
            }
            (*lf_sync).cur_sb_col[j] = ptr;
            true
        },
        || {
            let ptr = core_impl::checked_mul3(rows, MAX_MB_PLANE * 2, size_of::<AV1LfMTInfo>())
                .map(|b| aom_malloc(b).cast::<AV1LfMTInfo>())
                .unwrap_or(core::ptr::null_mut());
            if ptr.is_null() {
                return false;
            }
            (*lf_sync).job_queue = ptr;
            true
        },
    );
    match res {
        Ok(()) => (*lf_sync).sync_range = core_impl::get_sync_range(width),
        Err(err) => {
            av1_loop_filter_dealloc(lf_sync);
            report_mem_error(error, err);
        }
    }
}

// SAFETY: caller guarantees `lf_sync` is either null or exclusively owned (no
// worker threads using its mutexes/condvars/buffers) and in a zeroed or
// `av1_loop_filter_alloc`-initialized state. Always leaves `*lf_sync` zeroed so
// repeated deallocation or subsequent reallocation is safe.
pub unsafe extern "C-unwind" fn av1_loop_filter_dealloc(lf_sync: *mut AV1LfSync) {
    if lf_sync.is_null() {
        return;
    }
    let rows = (*lf_sync).rows.max(0) as usize;
    for j in 0..core_impl::MAX_PLANES {
        destroy_mutex_array((*lf_sync).mutex_[j], rows);
        destroy_cond_array((*lf_sync).cond_[j], rows);
    }
    destroy_mutex_array((*lf_sync).job_mutex, 1);
    aom_free((*lf_sync).lfdata.cast());
    for j in 0..core_impl::MAX_PLANES {
        aom_free((*lf_sync).cur_sb_col[j].cast());
    }
    aom_free((*lf_sync).job_queue.cast());
    core::ptr::write_bytes(lf_sync, 0, 1);
}

// SAFETY: caller guarantees `cm` and `lf_sync` are valid and exclusively owned
// for initialization (no loop-filter worker threads are active), and
// `planes_to_lf` points to 3 initialized `i32` flags.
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
    let sb_rows = core_impl::ceil_pow2((*cm).mi_params.mi_rows, num_mis_in_lpf_unit_height_log2);
    if core_impl::lf_sync_needs_realloc(
        (*lf_sync).sync_range,
        (*lf_sync).rows,
        (*lf_sync).num_workers,
        sb_rows,
        num_workers,
    ) {
        av1_loop_filter_dealloc(lf_sync);
        av1_loop_filter_alloc(lf_sync, cm, sb_rows, (*cm).width, num_workers);
    }
    (*lf_sync).lf_mt_exit = false;
    if sb_rows > 0 {
        for plane in 0..core_impl::MAX_PLANES {
            let cols = core::slice::from_raw_parts_mut(
                (*lf_sync).cur_sb_col[plane].cast::<MaybeUninit<i32>>(),
                sb_rows as usize,
            );
            core_impl::reset_sb_col_progress(cols);
        }
    }
    let queue_cap = core_impl::lf_job_queue_capacity((*lf_sync).rows);
    let queue = if queue_cap == 0 {
        &mut [][..]
    } else {
        core::slice::from_raw_parts_mut(
            (*lf_sync).job_queue.cast::<MaybeUninit<AV1LfMTInfo>>(),
            queue_cap,
        )
    };
    let planes = planes_to_lf.cast::<[i32; core_impl::MAX_PLANES]>().read();
    (*lf_sync).jobs_enqueued = core_impl::fill_lf_job_queue(
        queue,
        start_mi_row,
        end_mi_row,
        &planes,
        lpf_opt_level,
        1 << num_mis_in_lpf_unit_height_log2,
    );
    (*lf_sync).jobs_dequeued = 0;
}

// SAFETY: caller guarantees `lf_sync` is allocated for `r > 0 => r - 1 < rows`
// and `0 <= plane < MAX_MB_PLANE`. Uses raw per-row element projections only.
#[inline]
unsafe fn lf_sync_read(lf_sync: *mut AV1LfSync, r: i32, c: i32, plane: i32) {
    let nsync = (&raw const (*lf_sync).sync_range).read();
    if !core_impl::should_wait_above_row(r, c, nsync) {
        return;
    }
    let p = plane as usize;
    let row = (r - 1) as isize;
    row_sync_read_raw(
        (&raw const (*lf_sync).mutex_)
            .cast::<*mut pthread_mutex_t>()
            .add(p)
            .read()
            .offset(row),
        (&raw const (*lf_sync).cond_)
            .cast::<*mut pthread_cond_t>()
            .add(p)
            .read()
            .offset(row),
        (&raw const (*lf_sync).cur_sb_col)
            .cast::<*mut i32>()
            .add(p)
            .read()
            .offset(row),
        c,
        nsync,
    );
}

// SAFETY: caller guarantees `lf_sync` is allocated for `0 <= r < rows` and
// `0 <= plane < MAX_MB_PLANE`. Uses raw per-row element projections only.
#[inline]
unsafe fn lf_sync_write(lf_sync: *mut AV1LfSync, r: i32, c: i32, sb_cols: i32, plane: i32) {
    let nsync = (&raw const (*lf_sync).sync_range).read();
    let p = plane as usize;
    let row = r as isize;
    row_sync_write_raw(
        (&raw const (*lf_sync).mutex_)
            .cast::<*mut pthread_mutex_t>()
            .add(p)
            .read()
            .offset(row),
        (&raw const (*lf_sync).cond_)
            .cast::<*mut pthread_cond_t>()
            .add(p)
            .read()
            .offset(row),
        (&raw const (*lf_sync).cur_sb_col)
            .cast::<*mut i32>()
            .add(p)
            .read()
            .offset(row),
        c,
        sb_cols,
        nsync,
    );
}

// SAFETY: caller guarantees `frame_buffer`, `cm`, `xd` remain valid for the
// filter pass (concurrent workers operate on synchronized disjoint row/column
// windows without whole-frame borrows), `planes` points to this worker's 3
// `macroblockd_plane` entries, `params_buf`/`tx_buf` are this worker's scratch
// buffers, and `lf_sync` (when non-null) is allocated for the frame's SB rows.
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
    _error_info: *mut aom_internal_error_info,
    params_buf: *mut AV1_DEBLOCKING_PARAMETERS,
    tx_buf: *mut TX_SIZE,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let sb_size = (&raw const (*(&raw const (*cm).seq_params).read()).sb_size).read();
    let plan = core_impl::plan_lf_row(
        mi_cols,
        mi_row,
        plane,
        lpf_opt_level,
        num_mis_in_lpf_unit_height_log2,
    );
    let plane_ptr = planes.offset(plane as isize);

    core_impl::run_lf_row_columns(
        mi_cols,
        dir,
        plan,
        |r, c| {
            if !lf_sync.is_null() {
                lf_sync_read(lf_sync, r, c, plane);
            }
        },
        |r, c, sb_cols| {
            if !lf_sync.is_null() {
                lf_sync_write(lf_sync, r, c, sb_cols, plane);
            }
        },
        || {
            if !lf_sync.is_null() && (&raw const (*lf_sync).num_workers).read() > 1 {
                let job_mutex = (&raw const (*lf_sync).job_mutex).read();
                sync_op(SyncOp::MutexLock(job_mutex));
                let exit = (&raw const (*lf_sync).lf_mt_exit).read();
                sync_op(SyncOp::MutexUnlock(job_mutex));
                exit
            } else {
                false
            }
        },
        |mi_col| {
            av1_setup_dst_planes(
                planes,
                sb_size,
                frame_buffer,
                mi_row,
                mi_col,
                plane,
                plane + plan.num_planes,
            );
            if lpf_opt_level == 0 {
                av1_filter_block_plane_vert(cm, xd, plane, plane_ptr, mi_row as u32, mi_col as u32);
            } else if plane == AOM_PLANE_Y {
                av1_filter_block_plane_vert_opt(
                    cm,
                    xd,
                    plane_ptr,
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
                    plane_ptr,
                    mi_row as u32,
                    mi_col as u32,
                    params_buf,
                    tx_buf,
                    plane,
                    plan.joint_filter_chroma,
                    num_mis_in_lpf_unit_height_log2,
                );
            }
        },
        |mi_col| {
            av1_setup_dst_planes(
                planes,
                sb_size,
                frame_buffer,
                mi_row,
                mi_col,
                plane,
                plane + plan.num_planes,
            );
            if lpf_opt_level == 0 {
                av1_filter_block_plane_horz(cm, xd, plane, plane_ptr, mi_row as u32, mi_col as u32);
            } else if plane == AOM_PLANE_Y {
                av1_filter_block_plane_horz_opt(
                    cm,
                    xd,
                    plane_ptr,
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
                    plane_ptr,
                    mi_row as u32,
                    mi_col as u32,
                    params_buf,
                    tx_buf,
                    plane,
                    plan.joint_filter_chroma,
                    num_mis_in_lpf_unit_height_log2,
                );
            }
        },
    );
}

// SAFETY: caller guarantees `cm` is readable for `mi_params` and `lf_sync` is
// allocated for the frame's SB rows. Only writes per-row sync slots under their
// row mutexes so concurrent workers unblock cleanly on error.
pub unsafe extern "C-unwind" fn av1_set_vert_loop_filter_done(
    cm: *mut AV1_COMMON,
    lf_sync: *mut AV1LfSync,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let mi_rows = (&raw const (*cm).mi_params.mi_rows).read();
    let sb_cols = core_impl::ceil_pow2(mi_cols, num_mis_in_lpf_unit_height_log2);
    let sb_rows = core_impl::ceil_pow2(mi_rows, num_mis_in_lpf_unit_height_log2);
    for sb_row in 0..sb_rows {
        for plane in 0..MAX_MB_PLANE {
            lf_sync_write(lf_sync, sb_row, sb_cols - 1, sb_cols, plane);
        }
    }
}

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to the shared initialized
// `AV1LfSync` and `arg2` pointing to this worker's exclusively owned
// `LFWorkerData`. No `&mut` borrow of shared state is held across `jump::scope`,
// mutex locks, or row filtering.
unsafe extern "C-unwind" fn loop_filter_row_worker(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    let lf_sync = arg1.cast::<AV1LfSync>();
    let lf_data = arg2.cast::<LFWorkerData>();
    let job_mutex = (&raw const (*lf_sync).job_mutex).read();
    let error_info = &raw mut (*lf_data).error_info;
    let jmp_target = (&raw mut (*error_info).jmp).cast::<c_void>();

    core_impl::run_mt_worker_loop(
        jmp_target,
        |flag| (*error_info).setjmp = flag,
        || {
            let p = get_lf_job_info(lf_sync);
            (!p.is_null()).then(|| p.read())
        },
        |job| {
            av1_thread_loop_filter_rows(
                (*lf_data).frame_buffer,
                (*lf_data).cm as *mut AV1_COMMON,
                (&raw mut (*lf_data).planes).cast::<macroblockd_plane>(),
                (*lf_data).xd,
                job.mi_row,
                job.plane,
                job.dir,
                job.lpf_opt_level,
                lf_sync,
                error_info,
                (&raw mut (*lf_data).params_buf).cast::<AV1_DEBLOCKING_PARAMETERS>(),
                (&raw mut (*lf_data).tx_buf).cast::<TX_SIZE>(),
                MAX_MIB_SIZE_LOG2,
            );
        },
        || {
            sync_op(SyncOp::MutexLock(job_mutex));
            (&raw mut (*lf_sync).lf_mt_exit).write(true);
            sync_op(SyncOp::MutexUnlock(job_mutex));
            av1_set_vert_loop_filter_done(
                (*lf_data).cm as *mut AV1_COMMON,
                lf_sync,
                MAX_MIB_SIZE_LOG2,
            );
        },
    )
}

// SAFETY: caller guarantees `frame`, `cm`, `xd` are valid for the frame pass;
// when `num_workers > 1`, `workers` points to `num_workers` initialized
// `AVxWorker` records and `lf_sync` is valid for allocation/synchronization.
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
    let planes_to_lf =
        core_impl::compute_planes_to_loop_filter(&*(&raw const (*cm).lf), plane_start, plane_end);
    if !core_impl::should_loop_filter_planes(&planes_to_lf, plane_start, plane_end) {
        return;
    }
    let (start_mi_row, end_mi_row) =
        core_impl::compute_lf_row_range((*cm).mi_params.mi_rows, partial_frame);
    av1_loop_filter_frame_init(cm as *mut AV1Common, plane_start, plane_end);

    if num_workers > 1 {
        loop_filter_frame_mt_init(
            cm,
            start_mi_row,
            end_mi_row,
            planes_to_lf.as_ptr(),
            num_workers,
            lf_sync,
            lpf_opt_level,
            MAX_MIB_SIZE_LOG2,
        );
        for i in (0..num_workers as usize).rev() {
            let worker = workers.add(i);
            let lf_data = (*lf_sync).lfdata.add(i);
            (*worker).hook = Some(loop_filter_row_worker);
            (*worker).data1 = lf_sync.cast();
            (*worker).data2 = lf_data.cast();
            loop_filter_data_reset(lf_data, frame, cm as *mut AV1Common, xd);
        }
        launch_workers(workers, num_workers);
        sync_workers::<LFWorkerData>(workers, cm, num_workers, |d| d.error_info);
    } else {
        let mut params_buf = [AV1_DEBLOCKING_PARAMETERS {
            filter_length: 0,
            lfthr: core::ptr::null(),
        }; MAX_MIB_SIZE as usize];
        let mut tx_buf = [0 as TX_SIZE; MAX_MIB_SIZE as usize];
        core_impl::for_each_st_lf_job(
            start_mi_row,
            end_mi_row,
            &planes_to_lf,
            lpf_opt_level,
            |mi_row, plane, dir| {
                av1_thread_loop_filter_rows(
                    frame,
                    cm,
                    (&raw mut (*xd).plane).cast::<macroblockd_plane>(),
                    xd,
                    mi_row,
                    plane,
                    dir,
                    lpf_opt_level,
                    core::ptr::null_mut(),
                    (*xd).error_info,
                    params_buf.as_mut_ptr(),
                    tx_buf.as_mut_ptr(),
                    MAX_MIB_SIZE_LOG2,
                );
            },
        );
    }
}

// ---- Loop-restoration multi-threading ----

// SAFETY: callback passed to `av1_foreach_rest_unit_in_row`; caller guarantees
// `lr_sync` points to an allocated `AV1LrSync` covering `r - 1` when `r != 0`
// and `0 <= plane < num_planes`. Uses raw per-row element projections only.
#[inline]
unsafe extern "C-unwind" fn lr_sync_read(lr_sync: *mut c_void, r: i32, c: i32, plane: i32) {
    let s = lr_sync.cast::<AV1LrSync>();
    let nsync = (&raw const (*s).sync_range).read();
    if !core_impl::should_wait_above_row(r, c, nsync) {
        return;
    }
    let p = plane as usize;
    let row = (r - 1) as isize;
    row_sync_read_raw(
        (&raw const (*s).mutex_)
            .cast::<*mut pthread_mutex_t>()
            .add(p)
            .read()
            .offset(row),
        (&raw const (*s).cond_)
            .cast::<*mut pthread_cond_t>()
            .add(p)
            .read()
            .offset(row),
        (&raw const (*s).cur_sb_col)
            .cast::<*mut i32>()
            .add(p)
            .read()
            .offset(row),
        c,
        nsync,
    );
}

// SAFETY: callback passed to `av1_foreach_rest_unit_in_row`; caller guarantees
// `lr_sync` points to an allocated `AV1LrSync` covering `0 <= r < rows` and
// `0 <= plane < num_planes`. Uses raw per-row element projections only.
#[inline]
unsafe extern "C-unwind" fn lr_sync_write(
    lr_sync: *mut c_void,
    r: i32,
    c: i32,
    sb_cols: i32,
    plane: i32,
) {
    let s = lr_sync.cast::<AV1LrSync>();
    let nsync = (&raw const (*s).sync_range).read();
    let p = plane as usize;
    let row = r as isize;
    row_sync_write_raw(
        (&raw const (*s).mutex_)
            .cast::<*mut pthread_mutex_t>()
            .add(p)
            .read()
            .offset(row),
        (&raw const (*s).cond_)
            .cast::<*mut pthread_cond_t>()
            .add(p)
            .read()
            .offset(row),
        (&raw const (*s).cur_sb_col)
            .cast::<*mut i32>()
            .add(p)
            .read()
            .offset(row),
        c,
        sb_cols,
        nsync,
    );
}

// SAFETY: caller guarantees `lr_sync` is exclusively owned (zeroed or freshly
// deallocated), `cm` has a valid `(*cm).error` jump target and `rst_tmpbuf`/
// `rlbs`, and `0 <= num_planes <= MAX_MB_PLANE`. On any allocation or OS sync
// init failure, owned partial allocations are rolled back via
// `av1_loop_restoration_dealloc` without freeing `cm`'s borrowed buffers.
pub unsafe extern "C-unwind" fn av1_loop_restoration_alloc(
    lr_sync: *mut AV1LrSync,
    cm: *mut AV1_COMMON,
    num_workers: i32,
    num_rows_lr: i32,
    num_planes: i32,
    width: i32,
) {
    let error = (*cm).error;
    (*lr_sync).rows = num_rows_lr;
    (*lr_sync).num_planes = num_planes;
    let res = core_impl::sequence_lr_alloc(
        num_planes,
        num_workers,
        |j| {
            alloc_mutex_array(num_rows_lr).is_some_and(|p| {
                (*lr_sync).mutex_[j] = p;
                true
            })
        },
        |j| {
            alloc_cond_array(num_rows_lr).is_some_and(|p| {
                (*lr_sync).cond_[j] = p;
                true
            })
        },
        || {
            alloc_mutex_array(1).is_some_and(|p| {
                (*lr_sync).job_mutex = p;
                true
            })
        },
        || {
            let ptr =
                aom_calloc(num_workers as usize, size_of::<LRWorkerData>()).cast::<LRWorkerData>();
            if ptr.is_null() {
                return false;
            }
            (*lr_sync).lrworkerdata = ptr;
            (*lr_sync).num_workers = num_workers;
            true
        },
        |idx| {
            let p = aom_memalign(16, core_impl::RESTORATION_TMPBUF_BYTES).cast::<i32>();
            if p.is_null() {
                return false;
            }
            (*(*lr_sync).lrworkerdata.add(idx)).rst_tmpbuf = p;
            true
        },
        |idx| {
            let p = aom_malloc(size_of::<RestorationLineBuffers>());
            if p.is_null() {
                return false;
            }
            (*(*lr_sync).lrworkerdata.add(idx)).rlbs = p;
            true
        },
        |idx| {
            let slot = (*lr_sync).lrworkerdata.add(idx);
            (*slot).rst_tmpbuf = (*cm).rst_tmpbuf;
            (*slot).rlbs = (*cm).rlbs.cast();
        },
        |j| {
            let ptr = core_impl::checked_alloc_bytes::<i32>(num_rows_lr)
                .map(|b| aom_malloc(b).cast::<i32>())
                .unwrap_or(core::ptr::null_mut());
            if ptr.is_null() {
                return false;
            }
            (*lr_sync).cur_sb_col[j] = ptr;
            true
        },
        || {
            let ptr = core_impl::checked_mul3(num_rows_lr, num_planes, size_of::<AV1LrMTInfo>())
                .map(|b| aom_malloc(b).cast::<AV1LrMTInfo>())
                .unwrap_or(core::ptr::null_mut());
            if ptr.is_null() {
                return false;
            }
            (*lr_sync).job_queue = ptr;
            true
        },
    );
    match res {
        Ok(()) => (*lr_sync).sync_range = core_impl::get_lr_sync_range(width),
        Err(err) => {
            av1_loop_restoration_dealloc(lr_sync);
            report_mem_error(error, err);
        }
    }
}

// SAFETY: caller guarantees `lr_sync` is either null or exclusively owned (no
// active worker threads) and in a zeroed or `av1_loop_restoration_alloc`-
// initialized state. Only workers `0..num_workers - 1` own `rst_tmpbuf`/`rlbs`;
// the final worker borrows `cm`'s buffers and is not freed here.
pub unsafe extern "C-unwind" fn av1_loop_restoration_dealloc(lr_sync: *mut AV1LrSync) {
    if lr_sync.is_null() {
        return;
    }
    let rows = (*lr_sync).rows.max(0) as usize;
    for j in 0..core_impl::MAX_PLANES {
        destroy_mutex_array((*lr_sync).mutex_[j], rows);
        destroy_cond_array((*lr_sync).cond_[j], rows);
    }
    destroy_mutex_array((*lr_sync).job_mutex, 1);
    for j in 0..core_impl::MAX_PLANES {
        aom_free((*lr_sync).cur_sb_col[j].cast());
    }
    aom_free((*lr_sync).job_queue.cast());
    if !(*lr_sync).lrworkerdata.is_null() {
        let owned_workers = ((*lr_sync).num_workers - 1).max(0) as usize;
        for worker_idx in 0..owned_workers {
            let workerdata = (*lr_sync).lrworkerdata.add(worker_idx);
            aom_free((*workerdata).rst_tmpbuf.cast());
            aom_free((*workerdata).rlbs);
        }
        aom_free((*lr_sync).lrworkerdata.cast());
    }
    core::ptr::write_bytes(lr_sync, 0, 1);
}

// SAFETY: caller guarantees `lr_sync` points to a live allocated `AV1LrSync`
// with an initialized `job_mutex` and `job_queue` covering `jobs_enqueued`
// entries. Field-level raw projections avoid whole-struct aliasing across
// concurrent worker threads.
unsafe fn get_lr_job_info(lr_sync: *mut AV1LrSync) -> Option<AV1LrMTInfo> {
    let job_mutex = (&raw const (*lr_sync).job_mutex).read();
    sync_op(SyncOp::MutexLock(job_mutex));
    let exit = (&raw const (*lr_sync).lr_mt_exit).read();
    let mut dequeued = (&raw const (*lr_sync).jobs_dequeued).read();
    let enqueued = (&raw const (*lr_sync).jobs_enqueued).read();
    let job = core_impl::try_dequeue_job_index(exit, &mut dequeued, enqueued).map(|idx| {
        (&raw mut (*lr_sync).jobs_dequeued).write(dequeued);
        (&raw const (*lr_sync).job_queue).read().add(idx).read()
    });
    sync_op(SyncOp::MutexUnlock(job_mutex));
    job
}

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to the shared initialized
// `AV1LrSync` and `arg2` pointing to this worker's exclusively owned
// `LRWorkerData` referencing the immutable `AV1LrStruct` plane contexts. No
// `&mut` reference to shared state is held across synchronization or filter
// calls.
unsafe extern "C-unwind" fn loop_restoration_row_worker(
    arg1: *mut c_void,
    arg2: *mut c_void,
) -> i32 {
    let lr_sync = arg1.cast::<AV1LrSync>();
    let lrworkerdata = arg2.cast::<LRWorkerData>();
    let lr_ctxt = (*lrworkerdata).lr_ctxt.cast::<AV1LrStruct>();
    let ctxt = (&raw mut (*lr_ctxt).ctxt).cast::<FilterFrameCtxt>();
    let job_mutex = (&raw const (*lr_sync).job_mutex).read();
    let error_info = &raw mut (*lrworkerdata).error_info;
    let jmp_target = (&raw mut (*error_info).jmp).cast::<c_void>();

    static COPY_FUNS: [copy_fun; core_impl::MAX_PLANES] = [
        Some(aom_yv12_partial_coloc_copy_y_c),
        Some(aom_yv12_partial_coloc_copy_u_c),
        Some(aom_yv12_partial_coloc_copy_v_c),
    ];

    core_impl::run_mt_worker_loop(
        jmp_target,
        |flag| (*error_info).setjmp = flag,
        || get_lr_job_info(lr_sync),
        |job| {
            let mut limits = RestorationTileLimits {
                h_start: 0,
                h_end: 0,
                v_start: job.v_start,
                v_end: job.v_end,
            };
            let plane = job.plane;
            let plane_ctxt = ctxt.add(plane as usize);
            let plane_w = (&raw const (*plane_ctxt).plane_w).read();
            let rsi = (&raw const (*plane_ctxt).rsi).read();
            av1_foreach_rest_unit_in_row(
                &raw mut limits,
                plane_w,
                (&raw const (*lr_ctxt).on_rest_unit).read(),
                job.lr_unit_row,
                (*rsi).restoration_unit_size,
                (*rsi).horz_units,
                (*rsi).vert_units,
                plane,
                plane_ctxt.cast(),
                (*lrworkerdata).rst_tmpbuf,
                (*lrworkerdata).rlbs.cast::<RestorationLineBuffers>(),
                Some(if job.sync_mode == 1 {
                    lr_sync_read
                } else {
                    av1_lr_sync_read_dummy
                }),
                Some(if job.sync_mode == 0 {
                    lr_sync_write
                } else {
                    av1_lr_sync_write_dummy
                }),
                lr_sync,
                error_info,
            );
            let dst = (&raw const (*lr_ctxt).dst).read();
            let frame = (&raw const (*lr_ctxt).frame).read();
            (COPY_FUNS[plane as usize].expect("non-null function pointer"))(
                dst,
                frame,
                0,
                plane_w,
                job.v_copy_start,
                job.v_copy_end,
            );
            if (*lrworkerdata).do_extend_border != 0 {
                aom_extend_frame_borders_plane_row_c(
                    frame,
                    plane,
                    job.v_copy_start,
                    job.v_copy_end,
                );
            }
        },
        || {
            sync_op(SyncOp::MutexLock(job_mutex));
            (&raw mut (*lr_sync).lr_mt_exit).write(true);
            sync_op(SyncOp::MutexUnlock(job_mutex));
            let num_planes = (&raw const (*lr_sync).num_planes)
                .read()
                .clamp(0, MAX_MB_PLANE);
            for plane in 0..num_planes {
                let plane_ctxt = ctxt.add(plane as usize);
                let rsi = (&raw const (*plane_ctxt).rsi).read();
                if rsi.is_null() || (*rsi).frame_restoration_type == RESTORE_NONE {
                    continue;
                }
                let hnum = (*rsi).horz_units;
                let rows = core_impl::count_lr_unit_rows(
                    (*rsi).restoration_unit_size,
                    (&raw const (*plane_ctxt).plane_h).read(),
                );
                for row_number in 0..rows {
                    lr_sync_write(lr_sync.cast(), row_number, hnum - 1, hnum, plane);
                }
            }
        },
    )
}

// SAFETY: caller guarantees `frame`, `cm`, `lr_sync`, and `lr_ctxt` (pointing
// to `AV1LrStruct`) are valid and exclusively owned by the calling thread prior
// to worker launch, and `workers` points to `num_workers` initialized
// `AVxWorker` records.
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_frame_mt(
    frame: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    optimized_lr: i32,
    workers: *mut AVxWorker,
    num_workers: i32,
    lr_sync: *mut AV1LrSync,
    lr_ctxt: *mut c_void,
    do_extend_border: i32,
) {
    c_assert!(
        !(*cm).features.all_lossless,
        c"!cm->features.all_lossless",
        c"upstream/aom/av1/common/thread_common.c",
        987,
        c"av1_loop_restoration_filter_frame_mt"
    );
    let num_planes = av1_num_planes(cm) as i32;
    let loop_rest_ctxt = lr_ctxt.cast::<AV1LrStruct>();
    av1_loop_restoration_filter_frame_init(
        loop_rest_ctxt,
        frame,
        cm as *mut AV1Common,
        optimized_lr,
        num_planes,
    );

    let ctxt = (&raw mut (*loop_rest_ctxt).ctxt).cast::<FilterFrameCtxt>();
    let mut num_rows_lr = 0i32;
    let mut plane_plans = [core_impl::LrPlanePlan::INACTIVE; core_impl::MAX_PLANES];
    let subsampling_y = (*(*cm).seq_params).subsampling_y;

    for plane in 0..num_planes as usize {
        if (*cm).rst_info[plane].frame_restoration_type == RESTORE_NONE {
            continue;
        }
        let plane_h = (*ctxt.add(plane)).plane_h;
        let unit_size = (*cm).rst_info[plane].restoration_unit_size;
        num_rows_lr = num_rows_lr.max(av1_lr_count_units(unit_size, plane_h));
        let rsi = (*ctxt.add(plane)).rsi;
        plane_plans[plane] = core_impl::LrPlanePlan {
            active: true,
            vert_units: (*rsi).vert_units,
            unit_size: (*rsi).restoration_unit_size,
            plane_h,
            ss_y: i32::from(plane > 0 && subsampling_y != 0),
        };
    }

    if core_impl::lr_sync_needs_realloc(
        (*lr_sync).sync_range,
        (*lr_sync).rows,
        (*lr_sync).num_workers,
        (*lr_sync).num_planes,
        num_rows_lr,
        num_workers,
        num_planes,
    ) {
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
    (*lr_sync).lr_mt_exit = false;
    if num_rows_lr > 0 {
        for plane in 0..num_planes as usize {
            let cols = core::slice::from_raw_parts_mut(
                (*lr_sync).cur_sb_col[plane].cast::<MaybeUninit<i32>>(),
                num_rows_lr as usize,
            );
            core_impl::reset_sb_col_progress(cols);
        }
    }

    let queue_cap = core_impl::lr_job_queue_capacity((*lr_sync).rows, (*lr_sync).num_planes);
    let queue = if queue_cap == 0 {
        &mut [][..]
    } else {
        core::slice::from_raw_parts_mut(
            (*lr_sync).job_queue.cast::<MaybeUninit<AV1LrMTInfo>>(),
            queue_cap,
        )
    };
    (*lr_sync).jobs_enqueued =
        core_impl::fill_lr_job_queue(&plane_plans[..num_planes as usize], queue);
    (*lr_sync).jobs_dequeued = 0;

    if num_workers <= 0 {
        return;
    }
    for i in (0..num_workers as usize).rev() {
        let worker = workers.add(i);
        let workerdata = (*lr_sync).lrworkerdata.add(i);
        (*workerdata).lr_ctxt = loop_rest_ctxt.cast();
        (*workerdata).do_extend_border = do_extend_border;
        (*worker).hook = Some(loop_restoration_row_worker);
        (*worker).data1 = lr_sync.cast();
        (*worker).data2 = workerdata.cast();
    }
    launch_workers(workers, num_workers);
    sync_workers::<LRWorkerData>(workers, cm, num_workers, |d| d.error_info);
}

// ---- CDEF multi-threading ----

// SAFETY: caller guarantees `cdef_sync` is exclusively owned (valid pointer)
// and `cm` has a valid `(*cm).error` jump target when `num_workers >= 1`.
// Allocation or mutex-init failure rolls back cleanly before raising
// `AOM_CODEC_MEM_ERROR`.
pub unsafe extern "C-unwind" fn av1_alloc_cdef_sync(
    cm: *mut AV1_COMMON,
    cdef_sync: *mut AV1CdefSync,
    num_workers: i32,
) {
    if num_workers < 1 {
        return;
    }
    if (*cdef_sync).mutex_.is_null() {
        match alloc_mutex_array(1) {
            Some(mutex) => (*cdef_sync).mutex_ = mutex,
            None => report_mem_error((*cm).error, core_impl::ERR_CDEF_MUTEX),
        }
    }
}

// SAFETY: caller guarantees `cdef_sync` is either null or exclusively owned
// with no active worker threads. Clears `mutex_` to null so repeated calls are
// idempotent.
pub unsafe extern "C-unwind" fn av1_free_cdef_sync(cdef_sync: *mut AV1CdefSync) {
    if cdef_sync.is_null() {
        return;
    }
    let mutex = core::ptr::replace(&raw mut (*cdef_sync).mutex_, core::ptr::null_mut());
    destroy_mutex_array(mutex, 1);
}

// SAFETY: caller guarantees `cdef_sync` has a live `cdef_row_mt` array with an
// initialized `AV1CdefRowSync` at `row - 1` when `row != 0`. Accesses only that
// single element via raw pointers so sibling rows accessed concurrently never
// alias.
#[inline]
unsafe fn cdef_row_mt_sync_read(cdef_sync: *mut AV1CdefSync, row: i32) {
    if row == 0 {
        return;
    }
    let row_sync = (&raw const (*cdef_sync).cdef_row_mt)
        .read()
        .offset((row - 1) as isize);
    let row_mutex = (&raw const (*row_sync).row_mutex_).read();
    let row_cond = (&raw const (*row_sync).row_cond_).read();
    let is_row_done = &raw mut (*row_sync).is_row_done;

    sync_op(SyncOp::MutexLock(row_mutex));
    while is_row_done.read() != 1 {
        sync_op(SyncOp::CondWait(row_cond, row_mutex));
    }
    is_row_done.write(0);
    sync_op(SyncOp::MutexUnlock(row_mutex));
}

// SAFETY: caller guarantees `cdef_sync` has a live `cdef_row_mt` array with an
// initialized `AV1CdefRowSync` at `row`. Accesses only that single element via
// raw pointers so sibling rows accessed concurrently never alias.
#[inline]
unsafe fn cdef_row_mt_sync_write(cdef_sync: *mut AV1CdefSync, row: i32) {
    let row_sync = (&raw const (*cdef_sync).cdef_row_mt)
        .read()
        .offset(row as isize);
    let row_mutex = (&raw const (*row_sync).row_mutex_).read();
    let row_cond = (&raw const (*row_sync).row_cond_).read();
    let is_row_done = &raw mut (*row_sync).is_row_done;

    sync_op(SyncOp::MutexLock(row_mutex));
    is_row_done.write(1);
    sync_op(SyncOp::CondSignal(row_cond));
    sync_op(SyncOp::MutexUnlock(row_mutex));
}

// SAFETY: caller guarantees `cdef_sync` points to a live `AV1CdefSync` whose
// `mutex_` is initialized. Uses field-level raw projections under `mutex_` so
// concurrent workers never form aliasing references to `cdef_sync`.
#[inline]
unsafe fn get_cdef_row_next_job(cdef_sync: *mut AV1CdefSync, nvfb: i32) -> Option<i32> {
    let mutex = (&raw const (*cdef_sync).mutex_).read();
    sync_op(SyncOp::MutexLock(mutex));
    let exit = (&raw const (*cdef_sync).cdef_mt_exit).read();
    let mut end_of_frame = (&raw const (*cdef_sync).end_of_frame).read();
    let mut fbr = (&raw const (*cdef_sync).fbr).read();
    let next_row = core_impl::try_claim_cdef_row(exit, &mut end_of_frame, &mut fbr, nvfb);
    if next_row.is_some() {
        (&raw mut (*cdef_sync).end_of_frame).write(end_of_frame);
        (&raw mut (*cdef_sync).fbr).write(fbr);
    }
    sync_op(SyncOp::MutexUnlock(mutex));
    next_row
}

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to the shared initialized
// `AV1CdefSync` and `arg2` pointing to this worker's exclusively owned
// `AV1CdefWorkerData`. All shared struct reads use field-level raw pointers and
// no `&mut` borrow is held across `jump::scope`, locks, or row filtering.
unsafe extern "C-unwind" fn cdef_sb_row_worker_hook(arg1: *mut c_void, arg2: *mut c_void) -> i32 {
    let cdef_sync = arg1.cast::<AV1CdefSync>();
    let cdef_worker = arg2.cast::<AV1CdefWorkerData>();
    let cm = (*cdef_worker).cm;
    let nvfb = core_impl::cdef_nvfb((&raw const (*cm).mi_params.mi_rows).read());
    let job_mutex = (&raw const (*cdef_sync).mutex_).read();
    let error_info = &raw mut (*cdef_worker).error_info;
    let jmp_target = (&raw mut (*error_info).jmp).cast::<c_void>();
    let num_planes = av1_num_planes(cm) as i32;

    core_impl::run_mt_worker_loop(
        jmp_target,
        |flag| (*error_info).setjmp = flag,
        || get_cdef_row_next_job(cdef_sync, nvfb),
        |cur_fbr| {
            let xd = (*cdef_worker).xd;
            av1_cdef_fb_row(
                cm,
                xd,
                (&raw mut (*cdef_worker).linebuf).cast::<*mut u16>(),
                (&raw mut (*cdef_worker).colbuf).cast::<*mut u16>(),
                (*cdef_worker).srcbuf,
                cur_fbr,
                (*cdef_worker).cdef_init_fb_row_fn,
                cdef_sync,
                error_info,
            );
            if (*cdef_worker).do_extend_border != 0 {
                let ybf = &raw const (*(&raw const (*cm).cur_frame).read()).buf;
                for plane in 0..num_planes {
                    let is_uv = usize::from(plane > 0);
                    let subsampling_y = (&raw const (*xd).plane)
                        .cast::<macroblockd_plane>()
                        .add(plane as usize)
                        .read()
                        .subsampling_y;
                    let crop_height = (&raw const (*ybf).c2rust_unnamed_2.crop_heights)
                        .cast::<i32>()
                        .add(is_uv)
                        .read();
                    let (v_start, v_end) =
                        core_impl::cdef_extend_border_vrange(cur_fbr, subsampling_y, crop_height);
                    aom_extend_frame_borders_plane_row_c(ybf, plane, v_start, v_end);
                }
            }
        },
        || {
            sync_op(SyncOp::MutexLock(job_mutex));
            (&raw mut (*cdef_sync).cdef_mt_exit).write(true);
            sync_op(SyncOp::MutexUnlock(job_mutex));
            for fbr in 0..nvfb {
                cdef_row_mt_sync_write(cdef_sync, fbr);
            }
        },
    )
}

// SAFETY: callback passed as `cdef_init_fb_row_t` to `av1_cdef_fb_row`; caller
// guarantees `cm` and `xd` are valid for concurrent read-only metadata/plane
// descriptor access, `fb_info` is exclusively owned by this worker thread,
// `linebuf` has `num_planes` buffers sized for `2 * nvfb * CDEF_VBORDER * stride`,
// `src` is this worker's scratch buffer, and `cdef_sync` has `nvfb` initialized
// `AV1CdefRowSync` entries. Pointer offsets derive directly from each plane's
// `linebuf[plane]` base pointer, preserving full allocation provenance.
pub unsafe extern "C-unwind" fn av1_cdef_init_fb_row_mt(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    fb_info: *mut CdefBlockInfo,
    linebuf: *mut *mut u16,
    src: *mut u16,
    cdef_sync: *mut AV1CdefSyncData,
    fbr: i32,
) {
    let num_planes = av1_num_planes(cm) as i32;
    let mi_rows = (&raw const (*cm).mi_params.mi_rows).read();
    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let damping = (&raw const (*cm).cdef_info.cdef_damping).read();
    let bit_depth = (&raw const (*(&raw const (*cm).seq_params).read()).bit_depth).read();

    let plan = core_impl::plan_cdef_row_init(mi_rows, mi_cols, fbr, bit_depth);
    core_impl::init_cdef_block_info(&mut *fb_info, plan, src, damping);

    let xd_planes = (&raw const (*xd).plane).cast::<macroblockd_plane>();
    for plane in 0..num_planes as usize {
        let pd = xd_planes.add(plane);
        let offsets = core_impl::plan_cdef_plane_linebuf_offsets(
            plan.nvfb,
            plan.luma_stride,
            fbr,
            (&raw const (*pd).subsampling_x).read(),
            (&raw const (*pd).subsampling_y).read(),
        );
        let plane_linebuf = linebuf.add(plane).read();

        if plan.copy_neighbors {
            let dst_buf = (&raw const (*pd).dst.buf).read();
            let dst_stride = (&raw const (*pd).dst.stride).read();
            av1_cdef_copy_sb8_16(
                cm,
                plane_linebuf.add(offsets.top_copy_dst_offset),
                offsets.stride,
                dst_buf,
                offsets.src_top_voffset,
                0,
                dst_stride,
                CDEF_VBORDER,
                offsets.stride,
            );
            av1_cdef_copy_sb8_16(
                cm,
                plane_linebuf.add(offsets.bot_copy_dst_offset),
                offsets.stride,
                dst_buf,
                offsets.src_bot_voffset,
                0,
                dst_stride,
                CDEF_VBORDER,
                offsets.stride,
            );
        }

        (&raw mut (*fb_info).top_linebuf)
            .cast::<*mut u16>()
            .add(plane)
            .write(plane_linebuf.add(offsets.fb_top_offset));
        (&raw mut (*fb_info).bot_linebuf)
            .cast::<*mut u16>()
            .add(plane)
            .write(plane_linebuf.add(offsets.fb_bot_offset));
    }

    cdef_row_mt_sync_write(cdef_sync, fbr);
    cdef_row_mt_sync_read(cdef_sync, fbr);
}

// SAFETY: caller guarantees `cm`, `xd`, and `cdef_sync` are valid and
// exclusively owned prior to worker launch; when `num_workers > 0`,
// `cdef_worker` and `workers` each point to `num_workers` initialized records
// and `cdef_sync` has its job mutex and row-sync array allocated.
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
    let frame = &raw mut (*(*cm).cur_frame).buf;
    let num_planes = av1_num_planes(cm) as i32;
    av1_setup_dst_planes(
        (&raw mut (*xd).plane).cast::<macroblockd_plane>(),
        (*(*cm).seq_params).sb_size,
        frame,
        0,
        0,
        0,
        num_planes,
    );
    core_impl::reset_cdef_sync_state(&mut *cdef_sync);
    if num_workers <= 0 {
        return;
    }

    (*cdef_worker).srcbuf = (*cm).cdef_info.srcbuf;
    for plane in 0..num_planes as usize {
        (*cdef_worker).colbuf[plane] = (*cm).cdef_info.colbuf[plane];
    }
    for i in (0..num_workers as usize).rev() {
        let worker = workers.add(i);
        let cw = cdef_worker.add(i);
        (*cw).cm = cm;
        (*cw).xd = xd;
        (*cw).cdef_init_fb_row_fn = cdef_init_fb_row_fn;
        (*cw).do_extend_border = do_extend_border;
        for plane in 0..num_planes as usize {
            (*cw).linebuf[plane] = (*cm).cdef_info.linebuf[plane];
        }
        (*worker).hook = Some(cdef_sb_row_worker_hook);
        (*worker).data1 = cdef_sync.cast();
        (*worker).data2 = cw.cast();
    }

    launch_workers(workers, num_workers);
    sync_workers::<AV1CdefWorkerData>(workers, cm, num_workers, |d| d.error_info);
}

// ---- IntraBC row-MT delay helper ----

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` point to valid readable
// `AV1_COMMON` and `SequenceHeader` instances.
pub unsafe extern "C-unwind" fn av1_get_intrabc_extra_top_right_sb_delay(
    cm: *const AV1_COMMON,
) -> i32 {
    let allow_intrabc = av1_allow_intrabc(cm) != 0;
    let sb_size = (&raw const (*(&raw const (*cm).seq_params).read()).sb_size).read();
    core_impl::intrabc_extra_top_right_sb_delay(allow_intrabc, sb_size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;
    use std::sync::atomic::{AtomicI32, Ordering};

    #[test]
    fn sync_range_thresholds() {
        assert_eq!(core_impl::get_sync_range(0), 1);
        assert_eq!(core_impl::get_sync_range(639), 1);
        assert_eq!(core_impl::get_sync_range(640), 2);
        assert_eq!(core_impl::get_sync_range(1280), 2);
        assert_eq!(core_impl::get_sync_range(1281), 4);
        assert_eq!(core_impl::get_sync_range(4096), 4);
        assert_eq!(core_impl::get_sync_range(4097), 8);
        assert_eq!(core_impl::get_lr_sync_range(3840), 1);
    }

    #[test]
    fn loop_filter_plane_selection_and_skip_rules() {
        let mut lf: loopfilter = unsafe { core::mem::zeroed() };
        lf.filter_level = [10, 0];
        lf.filter_level_u = 4;
        lf.filter_level_v = 0;

        let planes = core_impl::compute_planes_to_loop_filter(&lf, 0, 3);
        assert_eq!(planes, [1, 1, 0]);
        assert!(core_impl::should_loop_filter_planes(&planes, 0, 3));

        // Joint chroma (lpf_opt_level == 2) folds V into U and always skips V.
        assert!(!core_impl::skip_loop_filter_plane(&planes, AOM_PLANE_Y, 2));
        assert!(!core_impl::skip_loop_filter_plane(&planes, AOM_PLANE_U, 2));
        assert!(core_impl::skip_loop_filter_plane(&planes, AOM_PLANE_V, 2));

        // When only V is non-zero, opt-level 2 still checks U's skip as false
        // (matching upstream thread_common.h), while non-opt skips U and runs V.
        let v_only = [1, 0, 1];
        assert!(!core_impl::skip_loop_filter_plane(&v_only, AOM_PLANE_U, 2));
        assert!(core_impl::skip_loop_filter_plane(&v_only, AOM_PLANE_U, 1));
        assert!(!core_impl::skip_loop_filter_plane(&v_only, AOM_PLANE_V, 1));

        // When luma is in range [plane_start, plane_end) and has level 0,
        // should_loop_filter_planes exits early even if chroma levels are set.
        lf.filter_level = [0, 0];
        let chroma_only = core_impl::compute_planes_to_loop_filter(&lf, 0, 3);
        assert_eq!(chroma_only, [0, 1, 0]);
        assert!(!core_impl::should_loop_filter_planes(&chroma_only, 0, 3));
        // If plane_start excludes Y, chroma planes are allowed to run.
        let chroma_subrange = core_impl::compute_planes_to_loop_filter(&lf, 1, 3);
        assert_eq!(chroma_subrange, [0, 1, 0]);
        assert!(core_impl::should_loop_filter_planes(&chroma_subrange, 1, 3));
    }

    #[test]
    fn lf_row_range_and_job_queue_ordering() {
        assert_eq!(core_impl::compute_lf_row_range(64, 0), (0, 64));
        assert_eq!(core_impl::compute_lf_row_range(8, 1), (0, 8));
        assert_eq!(core_impl::compute_lf_row_range(16, 1), (8, 16));
        assert_eq!(core_impl::compute_lf_row_range(24, 1), (8, 16));
        assert_eq!(core_impl::compute_lf_row_range(128, 1), (64, 80));

        // 2 SB rows (mi_row = 0, 32), all 3 planes active, opt_level = 0 -> 12 jobs.
        let mut queue = [MaybeUninit::<AV1LfMTInfo>::uninit(); 12];
        let count = core_impl::fill_lf_job_queue(&mut queue, 0, 64, &[1, 1, 1], 0, 32);
        assert_eq!(count, 12);
        let jobs: Vec<_> = queue[..count as usize]
            .iter()
            .map(|j| unsafe { j.assume_init() })
            .collect();
        let expected = [
            (0, 0, 0),
            (0, 1, 0),
            (0, 2, 0),
            (32, 0, 0),
            (32, 1, 0),
            (32, 2, 0),
            (0, 0, 1),
            (0, 1, 1),
            (0, 2, 1),
            (32, 0, 1),
            (32, 1, 1),
            (32, 2, 1),
        ];
        for (job, (row, plane, dir)) in jobs.iter().zip(expected) {
            assert_eq!((job.mi_row, job.plane, job.dir), (row, plane, dir));
            assert_eq!(job.lpf_opt_level, 0);
        }

        // With opt_level == 2 and [1, 0, 1], upstream skips U (planes_to_lf[1]==0)
        // and skips V (skip_loop_filter_plane), leaving only Y jobs.
        let count_opt2 = core_impl::fill_lf_job_queue(&mut queue, 0, 64, &[1, 0, 1], 2, 32);
        assert_eq!(count_opt2, 4);
        for item in &queue[..4] {
            let job = unsafe { item.assume_init() };
            assert_eq!(job.plane, AOM_PLANE_Y);
            assert_eq!(job.lpf_opt_level, 2);
        }

        // Empty range enqueues 0 jobs even on an empty slice.
        assert_eq!(
            core_impl::fill_lf_job_queue(&mut [], 32, 32, &[1, 1, 1], 0, 32),
            0
        );
    }

    #[test]
    fn row_sync_protocol_and_dequeue_boundaries() {
        assert!(!core_impl::should_wait_above_row(0, 0, 4));
        assert!(core_impl::should_wait_above_row(1, 0, 4));
        assert!(!core_impl::should_wait_above_row(1, 1, 4));
        assert!(!core_impl::should_wait_above_row(1, 3, 4));
        assert!(core_impl::should_wait_above_row(1, 4, 4));

        assert!(core_impl::needs_above_row_progress(0, -1, 4));
        assert!(core_impl::needs_above_row_progress(0, 3, 4));
        assert!(!core_impl::needs_above_row_progress(0, 4, 4));

        assert_eq!(core_impl::row_sync_publish_value(0, 6, 4), Some(0));
        assert_eq!(core_impl::row_sync_publish_value(1, 6, 4), None);
        assert_eq!(core_impl::row_sync_publish_value(4, 6, 4), Some(4));
        assert_eq!(core_impl::row_sync_publish_value(5, 6, 4), Some(10));
        assert_eq!(core_impl::advance_sb_col(10, 4), 10);
        assert_eq!(core_impl::advance_sb_col(-1, 0), 0);

        let mut dequeued = 0;
        assert_eq!(
            core_impl::try_dequeue_job_index(false, &mut dequeued, 2),
            Some(0)
        );
        assert_eq!(
            core_impl::try_dequeue_job_index(false, &mut dequeued, 2),
            Some(1)
        );
        assert_eq!(
            core_impl::try_dequeue_job_index(false, &mut dequeued, 2),
            None
        );
        let mut aborted = 0;
        assert_eq!(
            core_impl::try_dequeue_job_index(true, &mut aborted, 5),
            None
        );
        assert_eq!(aborted, 0);
    }

    #[test]
    fn lr_job_queue_even_before_odd_and_copy_ranges() {
        let plans = [
            core_impl::LrPlanePlan {
                active: true,
                vert_units: 3,
                unit_size: 64,
                plane_h: 192,
                ss_y: 0,
            },
            core_impl::LrPlanePlan::INACTIVE,
            core_impl::LrPlanePlan {
                active: true,
                vert_units: 2,
                unit_size: 64,
                plane_h: 128,
                ss_y: 1,
            },
        ];
        let mut queue = [MaybeUninit::<AV1LrMTInfo>::uninit(); 5];
        let count = core_impl::fill_lr_job_queue(&plans, &mut queue);
        assert_eq!(count, 5);
        let jobs: Vec<_> = queue.iter().map(|j| unsafe { j.assume_init() }).collect();

        assert_eq!(
            jobs.iter()
                .map(|j| (j.plane, j.lr_unit_row, j.sync_mode))
                .collect::<Vec<_>>(),
            vec![(0, 0, 0), (0, 2, 0), (2, 0, 0), (0, 1, 1), (2, 1, 1)]
        );
        assert_eq!((jobs[0].v_start, jobs[0].v_end), (0, 56));
        assert_eq!((jobs[0].v_copy_start, jobs[0].v_copy_end), (0, 53));
        assert_eq!((jobs[1].v_start, jobs[1].v_end), (120, 192));
        assert_eq!((jobs[1].v_copy_start, jobs[1].v_copy_end), (123, 192));
        assert_eq!((jobs[3].v_start, jobs[3].v_end), (56, 120));
        assert_eq!((jobs[3].v_copy_start, jobs[3].v_copy_end), (53, 123));
        assert_eq!((jobs[2].v_start, jobs[2].v_end), (0, 60));
        assert_eq!((jobs[2].v_copy_start, jobs[2].v_copy_end), (0, 57));
        assert_eq!((jobs[4].v_start, jobs[4].v_end), (60, 128));
        assert_eq!((jobs[4].v_copy_start, jobs[4].v_copy_end), (57, 128));
    }

    #[test]
    fn cdef_row_planning_and_claiming() {
        let mut end = 0;
        let mut fbr = 0;
        assert_eq!(
            core_impl::try_claim_cdef_row(false, &mut end, &mut fbr, 2),
            Some(0)
        );
        assert_eq!(end, 0);
        assert_eq!(
            core_impl::try_claim_cdef_row(false, &mut end, &mut fbr, 2),
            Some(1)
        );
        assert_eq!(end, 1);
        assert_eq!(
            core_impl::try_claim_cdef_row(false, &mut end, &mut fbr, 2),
            None
        );

        let (mut end0, mut fbr0) = (0, 0);
        assert_eq!(
            core_impl::try_claim_cdef_row(false, &mut end0, &mut fbr0, 0),
            None
        );

        let top_plan = core_impl::plan_cdef_row_init(32, 48, 0, AOM_BITS_10);
        assert_eq!(top_plan.nvfb, 2);
        assert_eq!(top_plan.luma_stride, 192);
        assert_eq!((top_plan.top_boundary, top_plan.bottom_boundary), (1, 0));
        assert_eq!(top_plan.coeff_shift, 2);
        assert!(top_plan.copy_neighbors);

        let bot_plan = core_impl::plan_cdef_row_init(32, 48, 1, AOM_BITS_8);
        assert_eq!((bot_plan.top_boundary, bot_plan.bottom_boundary), (0, 1));
        assert_eq!(bot_plan.coeff_shift, 0);
        assert!(!bot_plan.copy_neighbors);

        let uv = core_impl::plan_cdef_plane_linebuf_offsets(2, 192, 0, 1, 1);
        assert_eq!(uv.stride, 96);
        assert_eq!(uv.top_copy_dst_offset, 2 * 96);
        assert_eq!(uv.bot_copy_dst_offset, 2 * 2 * 96);
        assert_eq!((uv.src_top_voffset, uv.src_bot_voffset), (30, 32));
        assert_eq!((uv.fb_top_offset, uv.fb_bot_offset), (0, 2 * 2 * 96));

        assert_eq!(core_impl::cdef_extend_border_vrange(0, 0, 100), (0, 64));
        assert_eq!(core_impl::cdef_extend_border_vrange(1, 0, 100), (64, 100));
        assert_eq!(core_impl::cdef_extend_border_vrange(1, 1, 50), (32, 50));

        assert_eq!(
            core_impl::intrabc_extra_top_right_sb_delay(false, BLOCK_128X128),
            0
        );
        assert_eq!(
            core_impl::intrabc_extra_top_right_sb_delay(true, BLOCK_128X128),
            2
        );
        assert_eq!(
            core_impl::intrabc_extra_top_right_sb_delay(true, BLOCK_64X64),
            4
        );

        assert!(core_impl::checked_alloc_bytes::<i32>(-1).is_none());
        assert_eq!(core_impl::checked_alloc_bytes::<i32>(0), Some(0));
        assert!(core_impl::checked_mul3(-1, 3, 4).is_none());
    }

    #[test]
    fn core_impl_orchestration_state_machines() {
        // Verify LF allocation sequencer stops at the exact failing step.
        let err =
            core_impl::sequence_lf_alloc(|_| true, |j| j != 1, || true, || true, |_| true, || true)
                .unwrap_err();
        assert_eq!(err.line, core_impl::ERR_LF_COND.line);

        // Verify LR allocation sequencer borrows only the final worker and rejects invalid plane counts.
        let mut owned = Vec::new();
        let mut borrowed = Vec::new();
        core_impl::sequence_lr_alloc(
            3,
            3,
            |_| true,
            |_| true,
            || true,
            || true,
            |idx| {
                owned.push(idx);
                true
            },
            |_| true,
            |idx| borrowed.push(idx),
            |_| true,
            || true,
        )
        .unwrap();
        assert_eq!(owned, vec![0, 1]);
        assert_eq!(borrowed, vec![2]);
        assert!(core_impl::sequence_lr_alloc(
            4,
            1,
            |_| true,
            |_| true,
            || true,
            || true,
            |_| true,
            |_| true,
            |_| {},
            |_| true,
            || true,
        )
        .is_err());

        // Verify dispatch order: background workers in reverse, main worker 0 last.
        let order = core::cell::RefCell::new(Vec::new());
        core_impl::dispatch_worker_order(
            4,
            |i| order.borrow_mut().push(("exec", i)),
            |i| order.borrow_mut().push(("launch", i)),
        );
        assert_eq!(
            *order.borrow(),
            vec![("launch", 3), ("launch", 2), ("launch", 1), ("exec", 0)]
        );
        order.borrow_mut().clear();
        core_impl::dispatch_worker_order(
            0,
            |i| order.borrow_mut().push(("exec", i)),
            |i| order.borrow_mut().push(("launch", i)),
        );
        assert!(order.borrow().is_empty());

        // Verify worker loop normal completion and jump::scope abort recovery.
        let mut jmp = 0u64;
        let mut setjmp_log = Vec::new();
        let mut jobs = vec![10, 20].into_iter();
        let mut ran = Vec::new();
        let mut aborted = false;
        let ok = core_impl::run_mt_worker_loop(
            (&raw mut jmp).cast(),
            |v| setjmp_log.push(v),
            || jobs.next(),
            |j| ran.push(j),
            || aborted = true,
        );
        assert_eq!(ok, 1);
        assert_eq!(setjmp_log, vec![1, 0]);
        assert_eq!(ran, vec![10, 20]);
        assert!(!aborted);

        let mut abort_setjmp = Vec::new();
        let mut jobs2 = vec![1, 2].into_iter();
        let mut aborted2 = false;
        let fail = core_impl::run_mt_worker_loop(
            (&raw mut jmp).cast(),
            |v| abort_setjmp.push(v),
            || jobs2.next(),
            |_| crate::jump::raise(&raw mut jmp, 1),
            || aborted2 = true,
        );
        assert_eq!(fail, 0);
        assert_eq!(abort_setjmp, vec![1, 0]);
        assert!(aborted2);

        // Verify run_lf_row_columns stops horizontally when should_exit becomes true.
        let plan = core_impl::plan_lf_row(3 * MAX_MIB_SIZE, MAX_MIB_SIZE, 0, 0, MAX_MIB_SIZE_LOG2);
        let mut reads = Vec::new();
        let horz_cols = core::cell::RefCell::new(Vec::new());
        core_impl::run_lf_row_columns(
            3 * MAX_MIB_SIZE,
            1,
            plan,
            |r, c| reads.push((r, c)),
            |_, _, _| panic!("unexpected write"),
            || horz_cols.borrow().len() == 1,
            |_| panic!("unexpected vert"),
            |mi_col| horz_cols.borrow_mut().push(mi_col),
        );
        assert_eq!(*horz_cols.borrow(), vec![0]);
        assert_eq!(reads, vec![(1, 0), (2, 0), (1, 1), (2, 1)]);
    }

    #[test]
    fn alloc_dealloc_and_zero_workers() {
        // SAFETY: exercises alloc/dealloc and zero-worker boundaries using a
        // single raw pointer `err_ptr` to keep Stacked Borrows valid.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            let err_ptr = &raw mut err;
            (*err_ptr).setjmp = 1;
            let mut cm: AV1_COMMON = core::mem::zeroed();
            cm.error = err_ptr;

            av1_loop_filter_dealloc(core::ptr::null_mut());
            av1_loop_restoration_dealloc(core::ptr::null_mut());
            av1_free_cdef_sync(core::ptr::null_mut());

            let mut cdef_sync: AV1CdefSync = core::mem::zeroed();
            av1_alloc_cdef_sync(&raw mut cm, &raw mut cdef_sync, 0);
            assert!(cdef_sync.mutex_.is_null());
            av1_alloc_cdef_sync(&raw mut cm, &raw mut cdef_sync, 2);
            assert!(!cdef_sync.mutex_.is_null());
            av1_alloc_cdef_sync(&raw mut cm, &raw mut cdef_sync, 2);
            av1_free_cdef_sync(&raw mut cdef_sync);
            assert!(cdef_sync.mutex_.is_null());
            av1_free_cdef_sync(&raw mut cdef_sync);

            let mut lf_sync: AV1LfSync = core::mem::zeroed();
            let ok = crate::jump::scope((&raw mut (*err_ptr).jmp).cast(), || {
                av1_loop_filter_alloc(&raw mut lf_sync, &raw mut cm, 0, 640, 0);
            });
            assert!(ok.is_some());
            assert_eq!(lf_sync.sync_range, 2);
            av1_loop_filter_dealloc(&raw mut lf_sync);
            assert_eq!(lf_sync.sync_range, 0);

            let mut sentinel_tmp = 0i32;
            let mut sentinel_rlbs = 0u8;
            cm.rst_tmpbuf = &raw mut sentinel_tmp;
            cm.rlbs = (&raw mut sentinel_rlbs).cast();
            let mut lr_sync: AV1LrSync = core::mem::zeroed();
            let lr_ok = crate::jump::scope((&raw mut (*err_ptr).jmp).cast(), || {
                av1_loop_restoration_alloc(&raw mut lr_sync, &raw mut cm, 1, 2, 3, 1920);
            });
            assert!(lr_ok.is_some());
            assert_eq!((*lr_sync.lrworkerdata).rst_tmpbuf, &raw mut sentinel_tmp);
            av1_loop_restoration_dealloc(&raw mut lr_sync);
            assert_eq!(lr_sync.sync_range, 0);
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "aom_internal_error formats detail via libc::vsnprintf")]
    fn oom_rollback_lf_and_lr() {
        // SAFETY: exercises OOM rollback via `crate::jump::scope` with
        // exclusively owned stack structs.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            let err_ptr = &raw mut err;
            (*err_ptr).setjmp = 1;
            let mut cm: AV1_COMMON = core::mem::zeroed();
            cm.error = err_ptr;

            // Trigger OOM at lfdata after mutex_/cond_/job_mutex are allocated.
            let mut lf_sync: AV1LfSync = core::mem::zeroed();
            let oom = crate::jump::scope((&raw mut (*err_ptr).jmp).cast(), || {
                av1_loop_filter_alloc(&raw mut lf_sync, &raw mut cm, 2, 1280, -1);
            });
            assert!(oom.is_none());
            assert_eq!((*err_ptr).error_code, AOM_CODEC_MEM_ERROR);
            assert!(lf_sync.mutex_[0].is_null());
            assert!(lf_sync.job_mutex.is_null());
            assert_eq!(lf_sync.sync_range, 0);
            av1_loop_filter_dealloc(&raw mut lf_sync);

            // Trigger OOM at lrworkerdata after mutex_/cond_/job_mutex are allocated.
            let mut lr_sync: AV1LrSync = core::mem::zeroed();
            (*err_ptr).error_code = AOM_CODEC_OK;
            let lr_oom = crate::jump::scope((&raw mut (*err_ptr).jmp).cast(), || {
                av1_loop_restoration_alloc(&raw mut lr_sync, &raw mut cm, -1, 2, 3, 1920);
            });
            assert!(lr_oom.is_none());
            assert_eq!((*err_ptr).error_code, AOM_CODEC_MEM_ERROR);
            assert!(lr_sync.mutex_[0].is_null());
            assert!(lr_sync.job_mutex.is_null());
            av1_loop_restoration_dealloc(&raw mut lr_sync);
        }
    }

    #[test]
    fn multithreaded_sync_primitives_under_miri() {
        // Runs concurrent LF, LR, and CDEF row-sync workers using `std::thread::scope`
        // so Miri's Stacked Borrows, Tree Borrows, and data-race detectors verify
        // every shared raw-pointer projection and lock/condvar protocol directly.
        #[derive(Clone, Copy)]
        struct SendPtr<T>(*mut T);
        unsafe impl<T> Send for SendPtr<T> {}
        unsafe impl<T> Sync for SendPtr<T> {}

        // SAFETY: all sync structs live on this stack frame until `std::thread::scope`
        // joins every thread, and are explicitly torn down afterward.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            let err_ptr = &raw mut err;
            (*err_ptr).setjmp = 1;
            let mut cm: AV1_COMMON = core::mem::zeroed();
            cm.error = err_ptr;
            cm.width = 640;
            cm.mi_params.mi_rows = 4 * MAX_MIB_SIZE;
            cm.mi_params.mi_cols = 4 * MAX_MIB_SIZE;

            // 1. LF multi-row sync across 3 concurrent threads.
            let mut lf_sync: AV1LfSync = core::mem::zeroed();
            let planes_to_lf = [1, 0, 0];
            loop_filter_frame_mt_init(
                &raw mut cm,
                0,
                cm.mi_params.mi_rows,
                planes_to_lf.as_ptr(),
                3,
                &raw mut lf_sync,
                0,
                MAX_MIB_SIZE_LOG2,
            );
            let lf_ptr = SendPtr(&raw mut lf_sync);
            let vert_done: [AtomicI32; 4] = Default::default();
            let horz_done = AtomicI32::new(0);
            std::thread::scope(|s| {
                for _ in 0..3 {
                    let vert_done = &vert_done;
                    let horz_done = &horz_done;
                    s.spawn(move || {
                        let ptr = lf_ptr;
                        while let Some(job_ptr) = core::ptr::NonNull::new(get_lf_job_info(ptr.0)) {
                            let job = job_ptr.as_ptr().read();
                            let r = job.mi_row >> MAX_MIB_SIZE_LOG2;
                            if job.dir == 0 {
                                for c in 0..4 {
                                    vert_done[r as usize].fetch_add(1, Ordering::Release);
                                    lf_sync_write(ptr.0, r, c, 4, job.plane);
                                }
                            } else {
                                for c in 0..4 {
                                    lf_sync_read(ptr.0, r, c, job.plane);
                                    lf_sync_read(ptr.0, r + 1, c, job.plane);
                                }
                                assert_eq!(vert_done[r as usize].load(Ordering::Acquire), 4);
                                horz_done.fetch_add(1, Ordering::AcqRel);
                            }
                        }
                    });
                }
            });
            assert_eq!(horz_done.load(Ordering::Acquire), 4);
            av1_set_vert_loop_filter_done(&raw mut cm, &raw mut lf_sync, MAX_MIB_SIZE_LOG2);
            av1_loop_filter_dealloc(&raw mut lf_sync);

            // 2. LR multi-row sync across 3 concurrent threads.
            let mut lr_sync: AV1LrSync = core::mem::zeroed();
            av1_loop_restoration_alloc(&raw mut lr_sync, &raw mut cm, 1, 4, 1, 640);
            lr_sync.lr_mt_exit = false;
            core_impl::reset_sb_col_progress(core::slice::from_raw_parts_mut(
                lr_sync.cur_sb_col[0].cast::<MaybeUninit<i32>>(),
                4,
            ));
            let plan = [core_impl::LrPlanePlan {
                active: true,
                vert_units: 4,
                unit_size: 64,
                plane_h: 256,
                ss_y: 0,
            }];
            let queue = core::slice::from_raw_parts_mut(
                lr_sync.job_queue.cast::<MaybeUninit<AV1LrMTInfo>>(),
                4,
            );
            lr_sync.jobs_enqueued = core_impl::fill_lr_job_queue(&plan, queue);
            lr_sync.jobs_dequeued = 0;
            let lr_ptr = SendPtr(&raw mut lr_sync);
            let even_done: [AtomicI32; 4] = Default::default();
            let odd_done = AtomicI32::new(0);
            std::thread::scope(|s| {
                for _ in 0..3 {
                    let even_done = &even_done;
                    let odd_done = &odd_done;
                    s.spawn(move || {
                        let ptr = lr_ptr;
                        while let Some(job) = get_lr_job_info(ptr.0) {
                            let row = job.lr_unit_row;
                            if job.sync_mode == 0 {
                                for c in 0..4 {
                                    even_done[row as usize].fetch_add(1, Ordering::Release);
                                    lr_sync_write(ptr.0.cast(), row, c, 4, job.plane);
                                }
                            } else {
                                for c in 0..4 {
                                    lr_sync_read(ptr.0.cast(), row, c, job.plane);
                                    if row + 1 < 4 {
                                        lr_sync_read(ptr.0.cast(), row + 2, c, job.plane);
                                    }
                                }
                                assert_eq!(
                                    even_done[(row - 1) as usize].load(Ordering::Acquire),
                                    4
                                );
                                if row + 1 < 4 {
                                    assert_eq!(
                                        even_done[(row + 1) as usize].load(Ordering::Acquire),
                                        4
                                    );
                                }
                                odd_done.fetch_add(1, Ordering::AcqRel);
                            }
                        }
                    });
                }
            });
            assert_eq!(odd_done.load(Ordering::Acquire), 2);
            av1_loop_restoration_dealloc(&raw mut lr_sync);

            // 3. CDEF multi-row sync across 3 concurrent threads.
            let mut cdef_sync: AV1CdefSync = core::mem::zeroed();
            av1_alloc_cdef_sync(&raw mut cm, &raw mut cdef_sync, 3);
            let mut row_syncs: [AV1CdefRowSync; 4] = core::mem::zeroed();
            for rs in &mut row_syncs {
                rs.row_mutex_ = alloc_mutex_array(1).unwrap();
                rs.row_cond_ = alloc_cond_array(1).unwrap();
                rs.is_row_done = 0;
            }
            cdef_sync.cdef_row_mt = row_syncs.as_mut_ptr();
            core_impl::reset_cdef_sync_state(&mut cdef_sync);
            let cdef_ptr = SendPtr(&raw mut cdef_sync);
            let copied: [AtomicI32; 4] = Default::default();
            let completed = AtomicI32::new(0);
            std::thread::scope(|s| {
                for _ in 0..3 {
                    let copied = &copied;
                    let completed = &completed;
                    s.spawn(move || {
                        let ptr = cdef_ptr;
                        while let Some(fbr) = get_cdef_row_next_job(ptr.0, 4) {
                            copied[fbr as usize].store(1, Ordering::Release);
                            cdef_row_mt_sync_write(ptr.0, fbr);
                            cdef_row_mt_sync_read(ptr.0, fbr);
                            if fbr > 0 {
                                assert_eq!(copied[(fbr - 1) as usize].load(Ordering::Acquire), 1);
                            }
                            completed.fetch_add(1, Ordering::AcqRel);
                        }
                    });
                }
            });
            assert_eq!(completed.load(Ordering::Acquire), 4);
            for rs in &mut row_syncs {
                destroy_mutex_array(rs.row_mutex_, 1);
                destroy_cond_array(rs.row_cond_, 1);
            }
            av1_free_cdef_sync(&raw mut cdef_sync);
        }
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "aom_thread::reset calls libc::pthread_attr_init on macOS"
    )]
    fn multithreaded_lf_row_sync_and_error_unblock() {
        struct TestCtx {
            lf_sync: *mut AV1LfSync,
            sb_cols: i32,
            vert_done: [AtomicI32; 4],
            horz_verified: AtomicI32,
        }

        unsafe extern "C-unwind" fn worker_hook(arg1: *mut c_void, _arg2: *mut c_void) -> i32 {
            let ctx = &*arg1.cast::<TestCtx>();
            let lf_sync = ctx.lf_sync;
            while let Some(job_ptr) = core::ptr::NonNull::new(get_lf_job_info(lf_sync)) {
                let job = job_ptr.as_ptr().read();
                let r = job.mi_row >> MAX_MIB_SIZE_LOG2;
                if job.dir == 0 {
                    for c in 0..ctx.sb_cols {
                        ctx.vert_done[r as usize].fetch_add(1, Ordering::Release);
                        lf_sync_write(lf_sync, r, c, ctx.sb_cols, job.plane);
                    }
                } else {
                    for c in 0..ctx.sb_cols {
                        lf_sync_read(lf_sync, r, c, job.plane);
                        lf_sync_read(lf_sync, r + 1, c, job.plane);
                    }
                    assert_eq!(
                        ctx.vert_done[r as usize].load(Ordering::Acquire),
                        ctx.sb_cols
                    );
                    ctx.horz_verified.fetch_add(1, Ordering::AcqRel);
                }
            }
            1
        }

        // SAFETY: all structs live on this stack frame until every worker thread
        // is synced and joined via `winterface.end`.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            let err_ptr = &raw mut err;
            (*err_ptr).setjmp = 1;
            let mut cm: AV1_COMMON = core::mem::zeroed();
            cm.error = err_ptr;
            cm.width = 640; // sync_range = 2
            cm.mi_params.mi_rows = 4 * MAX_MIB_SIZE;
            cm.mi_params.mi_cols = 4 * MAX_MIB_SIZE;

            let mut lf_sync: AV1LfSync = core::mem::zeroed();
            let planes_to_lf = [1, 0, 0];
            let num_workers = 3;
            loop_filter_frame_mt_init(
                &raw mut cm,
                0,
                cm.mi_params.mi_rows,
                planes_to_lf.as_ptr(),
                num_workers,
                &raw mut lf_sync,
                0,
                MAX_MIB_SIZE_LOG2,
            );
            assert_eq!(lf_sync.jobs_enqueued, 8);

            let mut ctx = TestCtx {
                lf_sync: &raw mut lf_sync,
                sb_cols: 4,
                vert_done: [
                    AtomicI32::new(0),
                    AtomicI32::new(0),
                    AtomicI32::new(0),
                    AtomicI32::new(0),
                ],
                horz_verified: AtomicI32::new(0),
            };

            let winterface = &*aom_get_worker_interface();
            let mut workers: [AVxWorker; 3] = core::mem::zeroed();
            for (i, w) in workers.iter_mut().enumerate() {
                (winterface.init.unwrap())(w);
                if i > 0 {
                    assert_eq!((winterface.reset.unwrap())(w), 1);
                }
                w.hook = Some(worker_hook);
                w.data1 = (&raw mut ctx).cast();
                w.data2 = core::ptr::null_mut();
            }

            launch_workers(workers.as_mut_ptr(), num_workers);
            for i in (1..num_workers as usize).rev() {
                assert_eq!((winterface.sync.unwrap())(workers.as_mut_ptr().add(i)), 1);
            }
            assert_eq!(ctx.horz_verified.load(Ordering::Acquire), 4);

            av1_set_vert_loop_filter_done(&raw mut cm, &raw mut lf_sync, MAX_MIB_SIZE_LOG2);
            for r in 0..4 {
                assert_eq!(*lf_sync.cur_sb_col[0].add(r), 4 + lf_sync.sync_range);
            }

            for w in &mut workers {
                (winterface.end.unwrap())(w);
            }
            av1_loop_filter_dealloc(&raw mut lf_sync);
        }
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "aom_thread::reset calls libc::pthread_attr_init on macOS"
    )]
    fn multithreaded_lr_row_sync_ordering() {
        struct LrTestCtx {
            lr_sync: *mut AV1LrSync,
            horz_units: i32,
            even_done: [AtomicI32; 4],
            odd_verified: AtomicI32,
        }

        unsafe extern "C-unwind" fn lr_hook(arg1: *mut c_void, _arg2: *mut c_void) -> i32 {
            let ctx = &*arg1.cast::<LrTestCtx>();
            let lr_sync = ctx.lr_sync;
            while let Some(job) = get_lr_job_info(lr_sync) {
                let row = job.lr_unit_row;
                if job.sync_mode == 0 {
                    for c in 0..ctx.horz_units {
                        ctx.even_done[row as usize].fetch_add(1, Ordering::Release);
                        lr_sync_write(lr_sync.cast(), row, c, ctx.horz_units, job.plane);
                    }
                } else {
                    for c in 0..ctx.horz_units {
                        lr_sync_read(lr_sync.cast(), row, c, job.plane);
                        if row + 1 < 4 {
                            lr_sync_read(lr_sync.cast(), row + 2, c, job.plane);
                        }
                    }
                    assert_eq!(
                        ctx.even_done[(row - 1) as usize].load(Ordering::Acquire),
                        ctx.horz_units
                    );
                    if row + 1 < 4 {
                        assert_eq!(
                            ctx.even_done[(row + 1) as usize].load(Ordering::Acquire),
                            ctx.horz_units
                        );
                    }
                    ctx.odd_verified.fetch_add(1, Ordering::AcqRel);
                }
            }
            1
        }

        // SAFETY: all sync primitives and workers live until joined and freed.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            let err_ptr = &raw mut err;
            (*err_ptr).setjmp = 1;
            let mut cm: AV1_COMMON = core::mem::zeroed();
            cm.error = err_ptr;

            let mut lr_sync: AV1LrSync = core::mem::zeroed();
            let num_workers = 3;
            av1_loop_restoration_alloc(&raw mut lr_sync, &raw mut cm, num_workers, 4, 1, 640);
            lr_sync.lr_mt_exit = false;
            core_impl::reset_sb_col_progress(core::slice::from_raw_parts_mut(
                lr_sync.cur_sb_col[0].cast::<MaybeUninit<i32>>(),
                4,
            ));
            let plan = [core_impl::LrPlanePlan {
                active: true,
                vert_units: 4,
                unit_size: 64,
                plane_h: 256,
                ss_y: 0,
            }];
            let queue = core::slice::from_raw_parts_mut(
                lr_sync.job_queue.cast::<MaybeUninit<AV1LrMTInfo>>(),
                4,
            );
            lr_sync.jobs_enqueued = core_impl::fill_lr_job_queue(&plan, queue);
            lr_sync.jobs_dequeued = 0;

            let mut ctx = LrTestCtx {
                lr_sync: &raw mut lr_sync,
                horz_units: 4,
                even_done: [
                    AtomicI32::new(0),
                    AtomicI32::new(0),
                    AtomicI32::new(0),
                    AtomicI32::new(0),
                ],
                odd_verified: AtomicI32::new(0),
            };

            let winterface = &*aom_get_worker_interface();
            let mut workers: [AVxWorker; 3] = core::mem::zeroed();
            for (i, w) in workers.iter_mut().enumerate() {
                (winterface.init.unwrap())(w);
                if i > 0 {
                    assert_eq!((winterface.reset.unwrap())(w), 1);
                }
                w.hook = Some(lr_hook);
                w.data1 = (&raw mut ctx).cast();
                w.data2 = core::ptr::null_mut();
            }

            launch_workers(workers.as_mut_ptr(), num_workers);
            for i in (1..num_workers as usize).rev() {
                assert_eq!((winterface.sync.unwrap())(workers.as_mut_ptr().add(i)), 1);
            }
            assert_eq!(ctx.odd_verified.load(Ordering::Acquire), 2);

            for w in &mut workers {
                (winterface.end.unwrap())(w);
            }
            av1_loop_restoration_dealloc(&raw mut lr_sync);
        }
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "aom_thread::reset calls libc::pthread_attr_init on macOS"
    )]
    fn multithreaded_cdef_row_sync_ordering() {
        struct CdefTestCtx {
            cdef_sync: *mut AV1CdefSync,
            nvfb: i32,
            copied: [AtomicI32; 4],
            completed: AtomicI32,
        }

        unsafe extern "C-unwind" fn cdef_hook(arg1: *mut c_void, _arg2: *mut c_void) -> i32 {
            let ctx = &*arg1.cast::<CdefTestCtx>();
            while let Some(fbr) = get_cdef_row_next_job(ctx.cdef_sync, ctx.nvfb) {
                ctx.copied[fbr as usize].store(1, Ordering::Release);
                cdef_row_mt_sync_write(ctx.cdef_sync, fbr);
                cdef_row_mt_sync_read(ctx.cdef_sync, fbr);
                if fbr > 0 {
                    assert_eq!(ctx.copied[(fbr - 1) as usize].load(Ordering::Acquire), 1);
                }
                ctx.completed.fetch_add(1, Ordering::AcqRel);
            }
            1
        }

        // SAFETY: all sync primitives and workers stay live until joined and
        // explicitly destroyed before returning.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            let err_ptr = &raw mut err;
            (*err_ptr).setjmp = 1;
            let mut cm: AV1_COMMON = core::mem::zeroed();
            cm.error = err_ptr;

            let mut cdef_sync: AV1CdefSync = core::mem::zeroed();
            av1_alloc_cdef_sync(&raw mut cm, &raw mut cdef_sync, 3);
            let mut row_syncs: [AV1CdefRowSync; 4] = core::mem::zeroed();
            for rs in &mut row_syncs {
                rs.row_mutex_ = alloc_mutex_array(1).unwrap();
                rs.row_cond_ = alloc_cond_array(1).unwrap();
                rs.is_row_done = 0;
            }
            cdef_sync.cdef_row_mt = row_syncs.as_mut_ptr();
            core_impl::reset_cdef_sync_state(&mut cdef_sync);

            let mut ctx = CdefTestCtx {
                cdef_sync: &raw mut cdef_sync,
                nvfb: 4,
                copied: [
                    AtomicI32::new(0),
                    AtomicI32::new(0),
                    AtomicI32::new(0),
                    AtomicI32::new(0),
                ],
                completed: AtomicI32::new(0),
            };

            let winterface = &*aom_get_worker_interface();
            let mut workers: [AVxWorker; 3] = core::mem::zeroed();
            for (i, w) in workers.iter_mut().enumerate() {
                (winterface.init.unwrap())(w);
                if i > 0 {
                    assert_eq!((winterface.reset.unwrap())(w), 1);
                }
                w.hook = Some(cdef_hook);
                w.data1 = (&raw mut ctx).cast();
                w.data2 = core::ptr::null_mut();
            }

            launch_workers(workers.as_mut_ptr(), 3);
            for i in (1..3usize).rev() {
                assert_eq!((winterface.sync.unwrap())(workers.as_mut_ptr().add(i)), 1);
            }
            assert_eq!(ctx.completed.load(Ordering::Acquire), 4);

            for w in &mut workers {
                (winterface.end.unwrap())(w);
            }
            for rs in &mut row_syncs {
                destroy_mutex_array(rs.row_mutex_, 1);
                destroy_cond_array(rs.row_cond_, 1);
            }
            av1_free_cdef_sync(&raw mut cdef_sync);
        }
    }
}
