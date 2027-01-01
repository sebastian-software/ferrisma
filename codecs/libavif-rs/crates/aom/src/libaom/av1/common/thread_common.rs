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
use core::mem::size_of;
use core::ptr::{null as np, null_mut as nm};

use crate::aom::aom_codec::{aom_internal_error, aom_internal_error_copy};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_scale::generic::yv12extend::{
    aom_yv12_partial_coloc_copy_u_c, aom_yv12_partial_coloc_copy_v_c,
    aom_yv12_partial_coloc_copy_y_c,
};
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::av1_common_int::{av1_num_planes, num_planes_from_seq};
use crate::av1::common::reconintra::av1_allow_intrabc;
use crate::av1::common::restoration::{
    av1_lr_count_units, av1_lr_sync_read_dummy, av1_lr_sync_write_dummy,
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
    #[cfg(test)]
    use core::ffi::c_void;
    use core::ffi::CStr;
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
    #[cfg(test)]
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
    pub(super) fn reset_cdef_sync_scalars(
        end_of_frame: &mut i32,
        fbr: &mut i32,
        fbc: &mut i32,
        cdef_mt_exit: &mut bool,
    ) {
        *end_of_frame = 0;
        *fbr = 0;
        *fbc = 0;
        *cdef_mt_exit = false;
    }

    #[cfg(test)]
    #[inline]
    pub(super) fn reset_cdef_sync_state(cdef_sync: &mut AV1CdefSync) {
        reset_cdef_sync_scalars(
            &mut cdef_sync.end_of_frame,
            &mut cdef_sync.fbr,
            &mut cdef_sync.fbc,
            &mut cdef_sync.cdef_mt_exit,
        );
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

    #[cold]
    pub(super) fn prepare_mem_err(
        setjmp: i32,
        err: MemErr,
    ) -> (*const core::ffi::c_char, *const core::ffi::c_char, i32) {
        let f = c"upstream/aom/av1/common/thread_common.c";
        c_assert!(setjmp != 0, c"((cm)->error)->setjmp", f, err.line, err.func);
        let m = if cfg!(debug_assertions) {
            err.debug_fmt
        } else {
            err.release_fmt
        };
        (m.as_ptr(), f.as_ptr(), err.line as i32)
    }

    #[inline]
    pub(super) fn for_range(n: usize, mut f: impl FnMut(usize)) {
        for i in 0..n {
            f(i);
        }
    }

    #[inline]
    pub(super) fn init_sync_loop(
        count: usize,
        mut init_one: impl FnMut(usize) -> i32,
        mut rollback: impl FnMut(usize),
    ) -> bool {
        for i in 0..count {
            if init_one(i) != 0 {
                rollback(i);
                return false;
            }
        }
        true
    }

    #[inline]
    pub(super) fn collect_lr_abort_plans(
        n: i32,
        mut read_plane: impl FnMut(usize) -> Option<(i32, i32, i32)>,
    ) -> [Option<(i32, i32, i32)>; MAX_PLANES] {
        let mut out = [None; MAX_PLANES];
        for p in 0..n.clamp(0, MAX_MB_PLANE) as usize {
            out[p] = read_plane(p);
        }
        out
    }

    #[inline]
    pub(super) fn run_workers_safe(
        n: i32,
        do_sync: bool,
        run_one: impl Fn(usize, bool),
        err_at: impl Fn(usize, bool) -> Option<aom_internal_error_info>,
    ) -> Option<aom_internal_error_info> {
        dispatch_worker_order(n, |i| run_one(i, true), |i| run_one(i, false));
        if !do_sync {
            return None;
        }
        collect_worker_errors(n, || err_at(0, true), |i| err_at(i, false))
    }

    #[inline]
    pub(super) fn collect_cdef_ss(
        n: i32,
        mut f: impl FnMut(usize) -> (i32, i32),
    ) -> [(i32, i32); 3] {
        let mut ss = [(0, 0); 3];
        for p in 0..n.min(3) as usize {
            ss[p] = f(p);
        }
        ss
    }

    #[inline]
    pub(super) fn plane_sync_target(
        r: i32,
        c: i32,
        sc: Option<i32>,
        ns: i32,
        sr: Option<usize>,
    ) -> Option<(isize, Option<i32>)> {
        if let Some(sc) = sc {
            let cur = row_sync_publish_value(c, sc, ns)?;
            if let Some(lim) = sr {
                assert!(r >= 0 && (r as usize) < lim);
            }
            Some((r as isize, Some(cur)))
        } else {
            if !should_wait_above_row(r, c, ns) {
                return None;
            }
            let t = r - 1;
            if let Some(lim) = sr {
                assert!(t >= 0 && (t as usize) < lim);
            }
            Some((t as isize, None))
        }
    }

    #[inline]
    pub(super) fn try_dequeue_job_offset(
        exit: bool,
        dq: &mut i32,
        eq: i32,
        cap: usize,
        esz: usize,
        has_jq: bool,
    ) -> Result<Option<usize>, ()> {
        match try_dequeue_job_index(exit, dq, eq) {
            Some(i) if i < cap && has_jq => Ok(Some(i * esz)),
            Some(_) => Err(()),
            None => Ok(None),
        }
    }

    pub(super) enum PrimFlow {
        Destroy(bool, usize),
        LockBool(Option<bool>),
        Dequeue(usize, usize, bool),
        PlaneSync(i32, i32, Option<i32>),
        CdefRow(bool),
    }

    pub(super) enum Step {
        Lock,
        Unlock,
        Wait,
        Signal,
        Broadcast,
        RdI32(u8),
        WrI32(i32),
        RdBool,
        WrBool(bool),
        Destroy(usize),
        Free,
    }

    pub(super) fn run_prim_flow(
        flow: PrimFlow,
        mut s: impl FnMut(Step) -> i32,
    ) -> Result<Option<usize>, ()> {
        match flow {
            PrimFlow::Destroy(non_null, n) => {
                if non_null {
                    for i in 0..n {
                        s(Step::Destroy(i));
                    }
                    s(Step::Free);
                }
                Ok(None)
            }
            PrimFlow::LockBool(v) => {
                s(Step::Lock);
                let b = match v {
                    Some(b) => {
                        s(Step::WrBool(b));
                        b
                    }
                    None => s(Step::RdBool) != 0,
                };
                s(Step::Unlock);
                Ok(Some(usize::from(b)))
            }
            PrimFlow::Dequeue(cap, esz, has_jq) => {
                s(Step::Lock);
                let ex = s(Step::RdBool) != 0;
                let mut dq = s(Step::RdI32(0));
                let eq = s(Step::RdI32(1));
                let out = try_dequeue_job_offset(ex, &mut dq, eq, cap, esz, has_jq);
                if matches!(out, Ok(Some(_))) {
                    s(Step::WrI32(dq));
                }
                s(Step::Unlock);
                out
            }
            PrimFlow::PlaneSync(c, ns, pv) => {
                s(Step::Lock);
                if let Some(v) = pv {
                    let cur = advance_sb_col(s(Step::RdI32(0)), v);
                    s(Step::WrI32(cur));
                    s(Step::Broadcast);
                } else {
                    while needs_above_row_progress(c, s(Step::RdI32(0)), ns) {
                        s(Step::Wait);
                    }
                }
                s(Step::Unlock);
                Ok(None)
            }
            PrimFlow::CdefRow(wr) => {
                s(Step::Lock);
                if wr {
                    s(Step::WrI32(1));
                    s(Step::Signal);
                } else {
                    while s(Step::RdI32(0)) != 1 {
                        s(Step::Wait);
                    }
                    s(Step::WrI32(0));
                }
                s(Step::Unlock);
                Ok(None)
            }
        }
    }

    #[inline]
    pub(super) fn run_workers_flow(
        n: i32,
        has_cm: bool,
        mut run_one: impl FnMut(usize, bool),
        mut err_at: impl FnMut(usize, bool) -> Option<aom_internal_error_info>,
        mut copy_err: impl FnMut(aom_internal_error_info),
    ) {
        if n <= 0 {
            return;
        }
        for i in (0..n as usize).rev() {
            run_one(i, i == 0);
        }
        if !has_cm {
            return;
        }
        let mut last = err_at(0, true);
        for i in (1..n as usize).rev() {
            if let Some(e) = err_at(i, false) {
                last = Some(e);
            }
        }
        if let Some(e) = last {
            copy_err(e);
        }
    }

    pub(super) fn run_cdef_dequeue_row(
        nvfb: i32,
        mut s: impl FnMut(u8, i32) -> i32,
    ) -> Option<i32> {
        s(0, 0);
        let ex = s(1, 0) != 0;
        let mut eof = s(2, 0);
        let mut r = s(3, 0);
        let n = try_claim_cdef_row(ex, &mut eof, &mut r, nvfb);
        if n.is_some() {
            s(4, eof);
            s(5, r);
        }
        s(6, 0);
        n
    }
}

// ---- Narrow raw-pointer, OS-sync, and worker-dispatch helpers ----

enum MtPrim {
    ReportMem(*mut aom_internal_error_info, core_impl::MemErr),
    DestroySync(*mut c_void, usize, bool),
    LfSync(*mut AV1LfSync, i32, i32, Option<i32>, i32, usize),
    LrSync(*mut c_void, i32, i32, Option<i32>, i32),
    CdefRowSync(*mut AV1CdefRowSync, bool),
    LockBool(*mut pthread_mutex_t, *mut bool, Option<bool>),
    DeqLf(*mut AV1LfSync, usize),
    DeqLr(*mut AV1LrSync, usize),
    DeallocPlanes(
        usize,
        [(*mut c_void, *mut c_void, *mut c_void); 3],
        *mut c_void,
        *mut c_void,
        *mut c_void,
    ),
    RunWorkers(*mut AVxWorker, i32, Option<(*mut AV1_COMMON, usize)>),
    WriteI32(*mut i32, i32),
}

enum PrimOut {
    Unit,
    Bool(bool),
    Slot(Result<Option<*const u8>, ()>),
}

#[inline]
fn destroy_sync_op(p: *mut c_void, i: usize, is_cond: bool) -> SyncOp {
    if is_cond {
        SyncOp::CondDestroy(p.cast::<pthread_cond_t>().wrapping_add(i))
    } else {
        SyncOp::MutexDestroy(p.cast::<pthread_mutex_t>().wrapping_add(i))
    }
}

#[inline]
fn init_sync_op(p: *mut c_void, i: usize, is_cond: bool) -> SyncOp {
    if is_cond {
        SyncOp::CondInit(p.cast::<pthread_cond_t>().wrapping_add(i), np())
    } else {
        SyncOp::MutexInit(p.cast::<pthread_mutex_t>().wrapping_add(i), np())
    }
}

#[inline]
fn to_prim_out(r: Result<Option<usize>, ()>, is_bool: bool, base: *const u8) -> PrimOut {
    if is_bool {
        PrimOut::Bool(matches!(r, Ok(Some(1))))
    } else {
        PrimOut::Slot(r.map(|o| o.map(|off| base.wrapping_add(off))))
    }
}

#[inline]
fn z0(_: ()) -> i32 {
    0
}

// SAFETY: caller guarantees pointers in `op` satisfy the chosen primitive's contract:
// `ReportMem`: valid `error_info` with live `jmp` frame; `DestroySync`/`DeallocPlanes`: null or
// `aom_malloc` arrays of initialized mutexes/condvars/buffers with no concurrent users;
// `LockBool`/`DequeueJob`: valid initialized mutex and synced fields; `PlaneSync`/`LrSync`/
// `CdefRowSync`: live row mutex/cond/progress slot; `RunWorkers`: `n` initialized `AVxWorker`s
// with `data2` containing `aom_internal_error_info` at `err_off` when `scm` is `Some`;
// `WriteI32`: valid writable `i32`.
unsafe fn mt_prim(op: MtPrim) -> PrimOut {
    use core_impl::{self as ci, PrimFlow as F, Step as T};
    use MtPrim as P;
    use SyncOp as S;
    let (mut m, mut cv, mut i0, mut i1, mut bp, mut dp, mut ic) =
        (nm(), nm(), nm(), np(), nm(), nm(), false);
    let flow = match op {
        P::ReportMem(e, err) => {
            let (msg, f, l) = ci::prepare_mem_err((*e).setjmp, err);
            aom_internal_error(e, AOM_CODEC_MEM_ERROR, msg, f, l);
            return PrimOut::Unit;
        }
        P::WriteI32(p, v) => {
            return {
                p.write(v);
                PrimOut::Unit
            }
        }
        P::DeallocPlanes(r, pl, jm, f1, f2) => {
            for (a, b, s) in pl {
                mt_prim(P::DestroySync(a, r, false));
                mt_prim(P::DestroySync(b, r, true));
                aom_free(s);
            }
            mt_prim(P::DestroySync(jm, 1, false));
            (aom_free(f1), aom_free(f2));
            return PrimOut::Unit;
        }
        P::LrSync(ls, r, c, sc, pl) => {
            let (s, u) = (ls.cast::<AV1LrSync>(), pl as usize);
            let ns = (&raw const (*s).sync_range).read();
            let Some((t, pv)) = ci::plane_sync_target(r, c, sc, ns, None) else {
                return PrimOut::Unit;
            };
            (m, cv, i0) = (
                (&raw const (*s).mutex_[u]).read().offset(t),
                (&raw const (*s).cond_[u]).read().offset(t),
                (&raw const (*s).cur_sb_col[u]).read().offset(t),
            );
            (F::PlaneSync(c, ns, pv), false, np())
        }
        P::LfSync(s, r, c, sc, pl, sr) => {
            let (u, ns) = (pl as usize, (&raw const (*s).sync_range).read());
            let Some((t, pv)) = ci::plane_sync_target(r, c, sc, ns, Some(sr)) else {
                return PrimOut::Unit;
            };
            let (ma, ca, sa) = (
                (&raw const (*s).mutex_[u]).read(),
                (&raw const (*s).cond_[u]).read(),
                (&raw const (*s).cur_sb_col[u]).read(),
            );
            assert!(!ma.is_null() && !ca.is_null() && !sa.is_null());
            (m, cv, i0) = (ma.offset(t), ca.offset(t), sa.offset(t));
            (F::PlaneSync(c, ns, pv), false, np())
        }
        P::RunWorkers(wk, n, scm) => {
            let wi = &*aom_get_worker_interface();
            let (ex, ln, sy) = (wi.execute.unwrap(), wi.launch.unwrap(), wi.sync);
            let run = |i, e| {
                let w = wk.add(i);
                (*w).had_error = 0;
                if e {
                    ex(w)
                } else {
                    ln(w)
                }
            };
            let err = |i, z| {
                let w = wk.add(i);
                let bad = if z {
                    (*w).had_error != 0
                } else {
                    sy.unwrap()(w) == 0
                };
                bad.then(|| {
                    (*w).data2
                        .wrapping_byte_add(scm.unwrap().1)
                        .cast::<aom_internal_error_info>()
                        .read()
                })
            };
            let cp = |e| aom_internal_error_copy((*scm.unwrap().0).error, &raw const e);
            ci::run_workers_flow(n, scm.is_some(), run, err, cp);
            return PrimOut::Unit;
        }
        P::DestroySync(p, n, c) => {
            (dp, ic) = (p, c);
            (F::Destroy(!p.is_null(), n), false, np())
        }
        P::LockBool(mx, p, v) => {
            assert!(!mx.is_null());
            (m, bp) = (mx, p);
            (F::LockBool(v), true, np())
        }
        P::DeqLf(s, cap) => {
            (m, bp, i0, i1) = (
                (&raw const (*s).job_mutex).read(),
                (&raw const (*s).lf_mt_exit).cast_mut(),
                &raw mut (*s).jobs_dequeued,
                &raw const (*s).jobs_enqueued,
            );
            let jq = (&raw const (*s).job_queue).read().cast::<u8>();
            assert!(!m.is_null());
            (
                F::Dequeue(cap, size_of::<AV1LfMTInfo>(), !jq.is_null()),
                false,
                jq,
            )
        }
        P::DeqLr(s, cap) => {
            (m, bp, i0, i1) = (
                (&raw const (*s).job_mutex).read(),
                (&raw const (*s).lr_mt_exit).cast_mut(),
                &raw mut (*s).jobs_dequeued,
                &raw const (*s).jobs_enqueued,
            );
            let jq = (&raw const (*s).job_queue).read().cast::<u8>();
            assert!(!m.is_null());
            (
                F::Dequeue(cap, size_of::<AV1LrMTInfo>(), !jq.is_null()),
                false,
                jq,
            )
        }
        P::CdefRowSync(rs, wr) => {
            (m, cv) = (
                (&raw const (*rs).row_mutex_).read(),
                (&raw const (*rs).row_cond_).read(),
            );
            (
                i0 = &raw mut (*rs).is_row_done,
                assert!(!m.is_null() && !cv.is_null()),
            );
            (F::CdefRow(wr), false, np())
        }
    };
    let ret = matches!(flow.0, F::LockBool(_) | F::Dequeue(..));
    let out = ci::run_prim_flow(flow.0, |st| match st {
        T::Lock => sync_op(S::MutexLock(m)),
        T::Unlock => sync_op(S::MutexUnlock(m)),
        T::Wait => sync_op(S::CondWait(cv, m)),
        T::Signal => sync_op(S::CondSignal(cv)),
        T::Broadcast => sync_op(S::CondBroadcast(cv)),
        T::RdI32(0) => i0.read(),
        T::RdI32(_) => i1.read(),
        T::WrI32(v) => z0(i0.write(v)),
        T::RdBool => i32::from(bp.read()),
        T::WrBool(b) => z0(bp.write(b)),
        T::Destroy(i) => sync_op(destroy_sync_op(dp, i, ic)),
        T::Free => z0(aom_free(dp)),
    });
    if ret {
        to_prim_out(out, flow.1, flow.2)
    } else {
        PrimOut::Unit
    }
}

#[cfg(test)]
unsafe fn alloc_mutex_array(count: i32) -> Option<*mut pthread_mutex_t> {
    raw_mt::alloc_mem(raw_mt::AllocReq::Mutex(count)).map(|p| p.cast())
}

#[cfg(test)]
unsafe fn destroy_mutex_array(ptr: *mut pthread_mutex_t, count: usize) {
    mt_prim(MtPrim::DestroySync(ptr.cast(), count, false));
}

#[cfg(test)]
unsafe fn alloc_cond_array(count: i32) -> Option<*mut pthread_cond_t> {
    raw_mt::alloc_mem(raw_mt::AllocReq::Cond(count)).map(|p| p.cast())
}

#[cfg(test)]
unsafe fn destroy_cond_array(ptr: *mut pthread_cond_t, count: usize) {
    mt_prim(MtPrim::DestroySync(ptr.cast(), count, true));
}

#[cfg(test)]
unsafe fn launch_workers(workers: *mut AVxWorker, num_workers: i32) {
    mt_prim(MtPrim::RunWorkers(workers, num_workers, None));
}

#[cfg(test)]
unsafe fn cdef_row_mt_sync_read(cdef_sync: *mut AV1CdefSync, row: i32) {
    raw_mt::CdefMtEnv::new(
        (nm(), nm(), cdef_sync, nm()),
        (nm(), nm(), nm(), nm()),
        0,
        4,
        None,
        false,
    )
    .mt_op(raw_mt::CdefMtOp::RowSync(row, false));
}

#[cfg(test)]
unsafe fn cdef_row_mt_sync_write(cdef_sync: *mut AV1CdefSync, row: i32) {
    raw_mt::CdefMtEnv::new(
        (nm(), nm(), cdef_sync, nm()),
        (nm(), nm(), nm(), nm()),
        0,
        4,
        None,
        false,
    )
    .mt_op(raw_mt::CdefMtOp::RowSync(row, true));
}

#[cfg(test)]
unsafe fn lf_sync_read(lf_sync: *mut AV1LfSync, r: i32, c: i32, plane: i32) {
    let env = raw_mt::LfMtEnv::new(
        (
            core::ptr::null(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        ),
        (
            lf_sync,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        ),
        0,
        false,
    );
    env.mt_op(raw_mt::LfMtOp::Sync(r, c, None, plane));
}

#[cfg(test)]
unsafe fn lf_sync_write(lf_sync: *mut AV1LfSync, r: i32, c: i32, sb_cols: i32, plane: i32) {
    let env = raw_mt::LfMtEnv::new(
        (
            core::ptr::null(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        ),
        (
            lf_sync,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        ),
        0,
        false,
    );
    env.mt_op(raw_mt::LfMtOp::Sync(r, c, Some(sb_cols), plane));
}

#[cfg(test)]
unsafe fn get_lr_job_info(lr_sync: *mut AV1LrSync) -> Option<AV1LrMTInfo> {
    let env = raw_mt::LrMtEnv::new(
        (
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            lr_sync,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        ),
        0,
        false,
    );
    match env.mt_op(raw_mt::LrMtOp::DequeueJob) {
        raw_mt::LrRes::Job(j) => j,
        _ => unreachable!(),
    }
}

#[cfg(test)]
unsafe fn get_cdef_row_next_job(cdef_sync: *mut AV1CdefSync, nvfb: i32) -> Option<i32> {
    let env = raw_mt::CdefMtEnv::new(
        (
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            cdef_sync,
            core::ptr::null_mut(),
        ),
        (
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        ),
        0,
        0,
        None,
        false,
    );
    match env.mt_op(raw_mt::CdefMtOp::DequeueRow(nvfb)) {
        raw_mt::CdefRes::Row(r) => r,
        _ => unreachable!(),
    }
}

mod raw_mt {
    use super::av1_loop_filter_dealloc as lf_de;
    use super::av1_loop_restoration_dealloc as lr_de;
    use super::*;
    use crate::aom_scale::generic::yv12extend::aom_extend_frame_borders_plane_row_c as ext_row;
    use crate::av1::common::av1_loopfilter::{
        av1_filter_block_plane_horz as fb_h, av1_filter_block_plane_horz_opt as fb_ho,
        av1_filter_block_plane_horz_opt_chroma as fb_hoc, av1_filter_block_plane_vert as fb_v,
        av1_filter_block_plane_vert_opt as fb_vo, av1_filter_block_plane_vert_opt_chroma as fb_voc,
        av1_loop_filter_frame_init as lf_fi,
    };
    use crate::av1::common::cdef::{av1_cdef_copy_sb8_16 as cdef_cp, av1_cdef_fb_row as cdef_row};
    use crate::av1::common::reconinter::av1_setup_dst_planes as dst_pl;
    use crate::av1::common::restoration::{
        av1_foreach_rest_unit_in_row as fr, av1_loop_restoration_filter_frame_init as lr_fi,
    };
    use core::cell::Cell;
    use core::marker::PhantomData;
    use core::slice::from_raw_parts_mut as srm;

    macro_rules! opt_slice {
        ($p:expr, $n:expr) => {
            if $n > 0 && !$p.is_null() {
                srm($p.cast(), $n)
            } else {
                &mut []
            }
        };
    }

    macro_rules! rf {
        ($p:expr, $($f:tt)+) => { (&raw const (*$p).$($f)+).read() };
    }

    macro_rules! wf {
        ($p:expr, $f:ident, $v:expr) => {
            (&raw mut (*$p).$f).write($v)
        };
    }

    pub(super) enum AllocReq {
        Mutex(i32),
        Cond(i32),
        Malloc(usize),
        Calloc(usize, usize),
        Aligned(usize, usize),
    }

    pub(super) fn alloc_mem(req: AllocReq) -> Option<*mut c_void> {
        let (is_cond, count, bytes) = match req {
            AllocReq::Mutex(n) => (
                Some(false),
                n,
                core_impl::checked_alloc_bytes::<pthread_mutex_t>(n)?,
            ),
            AllocReq::Cond(n) => (
                Some(true),
                n,
                core_impl::checked_alloc_bytes::<pthread_cond_t>(n)?,
            ),
            AllocReq::Malloc(b) => (None, 0, b),
            AllocReq::Aligned(a, _) => {
                assert!(a.is_power_of_two());
                (None, 0, 0)
            }
            AllocReq::Calloc(_, _) => (None, 0, 0),
        };
        let n = count as usize;
        // SAFETY: allocates fresh memory via libaom allocators and initializes mutexes/condvars in place.
        unsafe {
            let p = match req {
                AllocReq::Calloc(c, s) => aom_calloc(c, s),
                AllocReq::Aligned(a, b) => aom_memalign(a, b),
                _ => aom_malloc(bytes),
            };
            let ok = is_cond.is_none_or(|c| {
                core_impl::init_sync_loop(
                    n,
                    |i| sync_op(init_sync_op(p, i, c)),
                    |i| _ = mt_prim(MtPrim::DestroySync(p, i, c)),
                )
            });
            (!p.is_null() && ok).then_some(p)
        }
    }

    pub(super) type LfA = (
        *const YV12_BUFFER_CONFIG,
        *mut AV1_COMMON,
        *mut macroblockd_plane,
        *mut MACROBLOCKD,
    );
    pub(super) type LfB = (
        *mut AV1LfSync,
        *mut AV1_DEBLOCKING_PARAMETERS,
        *mut TX_SIZE,
        *mut AVxWorker,
        *mut LFWorkerData,
    );
    #[inline]
    pub(super) fn lf_cm(c: *mut AV1_COMMON, ls: *mut AV1LfSync) -> (LfA, LfB) {
        ((np(), c, nm(), nm()), (ls, nm(), nm(), nm(), nm()))
    }
    #[inline]
    pub(super) fn lf_wk(a1: *mut c_void, a2: *mut c_void) -> (LfA, LfB) {
        (
            (np(), nm(), nm(), nm()),
            (a1.cast(), nm(), nm(), nm(), a2.cast()),
        )
    }
    #[inline]
    pub(super) fn lf_mt(
        fr: *mut YV12_BUFFER_CONFIG,
        c: *mut AV1_COMMON,
        xd: *mut MACROBLOCKD,
        ls: *mut AV1LfSync,
        wk: *mut AVxWorker,
    ) -> (LfA, LfB) {
        ((fr, c, nm(), xd), (ls, nm(), nm(), wk, nm()))
    }
    struct LfCaps {
        st_only: bool,
        workers_cap: usize,
        sync_rows: Cell<usize>,
        sync_workers: Cell<usize>,
        sync_q_cap: Cell<usize>,
        deallocated: Cell<bool>,
    }
    pub(super) struct LfMtEnv<'a>(LfA, LfB, LfCaps, PhantomData<&'a mut ()>);

    pub(super) enum LfMtOp<'a> {
        RollbackAndReport(core_impl::MemErr),
        DeallocSync,
        ReadInitMeta(i32),
        ReadFrameMeta(i32, i32),
        PrepareQueue(i32, i32, i32, [i32; core_impl::MAX_PLANES], i32, i32),
        BindWorkers(i32),
        ReadRowMeta,
        ReadMiDims,
        Sync(i32, i32, Option<i32>, i32),
        CheckExit,
        FilterCol(bool, i32, i32, i32, i32, i32, bool, i32, BLOCK_SIZE),
        WorkerJmpTarget,
        WorkerSetJmp(i32),
        WorkerDequeue,
        WorkerRowEnv,
        WorkerAbort,
        FrameInit(i32, i32),
        DispatchMt(i32),
        StRowEnv(
            &'a mut [AV1_DEBLOCKING_PARAMETERS; MAX_MIB_SIZE as usize],
            &'a mut [TX_SIZE; MAX_MIB_SIZE as usize],
        ),
    }

    pub(super) enum LfRes<'a> {
        Unit,
        Bool(bool),
        JmpTarget(*mut c_void),
        Job(Option<AV1LfMTInfo>),
        InitMeta(i32, i32, i32, i32, i32),
        FrameMeta([i32; core_impl::MAX_PLANES], i32),
        RowMeta(i32, BLOCK_SIZE),
        MiDims(i32, i32),
        SubEnv(LfMtEnv<'a>),
    }

    impl LfCaps {
        fn build(st_only: bool, workers_cap: usize, r: i32, nw: i32) -> Self {
            Self {
                st_only,
                workers_cap,
                sync_rows: Cell::new(r.max(0) as usize),
                sync_workers: Cell::new(nw.max(0) as usize),
                sync_q_cap: Cell::new(core_impl::lf_job_queue_capacity(r)),
                deallocated: Cell::new(false),
            }
        }
        fn sub(sync_rows: usize) -> Self {
            Self {
                st_only: false,
                workers_cap: 0,
                sync_rows: Cell::new(sync_rows),
                sync_workers: Cell::new(0),
                sync_q_cap: Cell::new(0),
                deallocated: Cell::new(false),
            }
        }
        fn clear(&self) {
            self.sync_rows.set(0);
            self.sync_workers.set(0);
            self.sync_q_cap.set(0);
            self.deallocated.set(true);
        }
    }

    fn bind_lf_workers(
        ld_s: &mut [LFWorkerData],
        wk_s: &mut [AVxWorker],
        fr: *const YV12_BUFFER_CONFIG,
        cm: *mut AV1_COMMON,
        xd: *mut MACROBLOCKD,
        xdp: &[macroblockd_plane; 3],
        ls: *mut AV1LfSync,
    ) {
        for (ld_i, wk_i) in ld_s.iter_mut().zip(wk_s.iter_mut()).rev() {
            core_impl::reset_lf_worker_data(ld_i, fr as *mut _, cm, xd, xdp);
            wk_i.hook = Some(loop_filter_row_worker);
            wk_i.data1 = ls.cast();
            wk_i.data2 = (ld_i as *mut LFWorkerData).cast();
        }
    }

    impl<'env> LfMtEnv<'env> {
        // SAFETY: caller guarantees any non-null pointers passed in `a` and `b` satisfy the
        // corresponding loop-filter MT entrypoint contract, `workers_cap` does not exceed the
        // initialized length of `b.3` (`workers`), and `st_only` is `true` only when no worker
        // threads concurrently access `a`/`b`.
        #[inline]
        pub(super) unsafe fn new(a: LfA, b: LfB, wcap: usize, st: bool) -> Self {
            let (r, nw) = if b.0.is_null() {
                (0, 0)
            } else {
                (rf!(b.0, rows), rf!(b.0, num_workers))
            };
            Self(a, b, LfCaps::build(st, wcap, r, nw), PhantomData)
        }

        #[inline]
        fn with_st<R>(
            &self,
            nw: usize,
            with_q: bool,
            f: impl FnOnce(
                (
                    Option<&mut AV1LfSync>,
                    Option<&AV1_COMMON>,
                    Option<&MACROBLOCKD>,
                    &mut [LFWorkerData],
                    &mut [AVxWorker],
                    [&mut [core::mem::MaybeUninit<i32>]; 3],
                    &mut [core::mem::MaybeUninit<AV1LfMTInfo>],
                ),
            ) -> R,
        ) -> R {
            assert!(self.2.st_only);
            let ((_, cm, _, xd), (ls, _, _, wk, _)) = (self.0, self.1);
            let (sr, sq) = if with_q && !self.2.deallocated.get() && !ls.is_null() {
                (self.2.sync_rows.get(), self.2.sync_q_cap.get())
            } else {
                (0, 0)
            };
            assert!(nw <= self.2.workers_cap && nw <= self.2.sync_workers.get());
            assert!(nw == 0 || !wk.is_null());
            let (l, c, x) = (!ls.is_null(), !cm.is_null(), !xd.is_null());
            // SAFETY: `st_only` guarantees exclusive single-threaded access; `nw`/`sr`/`sq` are
            // bounded by private capacities and all pointees are disjoint allocations.
            let args = unsafe {
                let (d, q) = (
                    if nw > 0 && l { rf!(ls, lfdata) } else { nm() },
                    if sq > 0 { rf!(ls, job_queue) } else { nm() },
                );
                assert!(nw == 0 || !d.is_null());
                let cs = core::array::from_fn(|p: usize| {
                    opt_slice!(if sr > 0 { rf!(ls, cur_sb_col[p]) } else { nm() }, sr)
                });
                let (lr, cr, xr) = (l.then(|| &mut *ls), c.then(|| &*cm), x.then(|| &*xd));
                let (ds, ws, qs) = (opt_slice!(d, nw), opt_slice!(wk, nw), opt_slice!(q, sq));
                (lr, cr, xr, ds, ws, cs, qs)
            };
            f(args)
        }

        pub(super) fn alloc_sync(
            &mut self,
            rows: i32,
            width: i32,
            num_workers: i32,
        ) -> Result<(), core_impl::MemErr> {
            assert!(self.2.st_only && !self.1 .0.is_null());
            self.2.sync_rows.set(0);
            self.2.sync_workers.set(0);
            self.2.sync_q_cap.set(0);
            self.2.deallocated.set(true);
            self.with_st(0, false, |(s, ..)| s.unwrap().rows = rows);
            let res = core_impl::sequence_lf_alloc(
                |j| {
                    alloc_mem(AllocReq::Mutex(rows)).is_some_and(|p| {
                        self.with_st(0, false, |(s, ..)| s.unwrap().mutex_[j] = p.cast());
                        true
                    })
                },
                |j| {
                    alloc_mem(AllocReq::Cond(rows)).is_some_and(|p| {
                        self.with_st(0, false, |(s, ..)| s.unwrap().cond_[j] = p.cast());
                        true
                    })
                },
                || {
                    alloc_mem(AllocReq::Mutex(1)).is_some_and(|p| {
                        self.with_st(0, false, |(s, ..)| s.unwrap().job_mutex = p.cast());
                        true
                    })
                },
                || {
                    usize::try_from(num_workers)
                        .ok()
                        .and_then(|u| alloc_mem(AllocReq::Calloc(u, size_of::<LFWorkerData>())))
                        .is_some_and(|p| {
                            self.with_st(0, false, |(s, ..)| {
                                let s = s.unwrap();
                                (s.lfdata, s.num_workers) = (p.cast(), num_workers);
                            });
                            true
                        })
                },
                |j| {
                    core_impl::checked_alloc_bytes::<i32>(rows)
                        .and_then(|b| alloc_mem(AllocReq::Malloc(b)))
                        .is_some_and(|p| {
                            self.with_st(0, false, |(s, ..)| s.unwrap().cur_sb_col[j] = p.cast());
                            true
                        })
                },
                || {
                    core_impl::checked_mul3(rows, MAX_MB_PLANE * 2, size_of::<AV1LfMTInfo>())
                        .and_then(|b| alloc_mem(AllocReq::Malloc(b)))
                        .is_some_and(|p| {
                            self.with_st(0, false, |(s, ..)| s.unwrap().job_queue = p.cast());
                            true
                        })
                },
            );
            if res.is_ok() {
                let sr = core_impl::get_sync_range(width);
                self.with_st(0, false, |(s, ..)| s.unwrap().sync_range = sr);
                self.2.sync_rows.set(rows.max(0) as usize);
                self.2.sync_workers.set(num_workers.max(0) as usize);
                self.2
                    .sync_q_cap
                    .set(core_impl::lf_job_queue_capacity(rows));
                self.2.deallocated.set(false);
            }
            res
        }

        pub(super) fn mt_op<'b>(&'b self, op: LfMtOp<'b>) -> LfRes<'b> {
            let ((fr, cm, pl, xd), (ls, pb, tb, wk, ld)) = (self.0, self.1);
            match &op {
                LfMtOp::RollbackAndReport(_) => {
                    assert!(self.2.st_only && !cm.is_null() && !ls.is_null())
                }
                LfMtOp::DeallocSync => assert!(self.2.st_only),
                LfMtOp::ReadInitMeta(_) => {
                    assert!(self.2.st_only && !cm.is_null() && !ls.is_null())
                }
                LfMtOp::ReadFrameMeta(..) => assert!(self.2.st_only && !cm.is_null()),
                LfMtOp::PrepareQueue(..) => {
                    assert!(self.2.st_only && !ls.is_null() && !self.2.deallocated.get())
                }
                LfMtOp::BindWorkers(n) => assert!(
                    self.2.st_only
                        && !fr.is_null()
                        && !cm.is_null()
                        && !xd.is_null()
                        && !ls.is_null()
                        && !wk.is_null()
                        && !self.2.deallocated.get()
                        && *n >= 0
                        && (*n as usize) <= self.2.workers_cap
                        && (*n as usize) <= self.2.sync_workers.get()
                ),
                LfMtOp::ReadRowMeta | LfMtOp::ReadMiDims => assert!(!cm.is_null()),
                LfMtOp::Sync(_, _, _, p) => {
                    assert!((0..core_impl::MAX_PLANES as i32).contains(p));
                    if !ls.is_null() {
                        assert!(!self.2.deallocated.get());
                    }
                }
                LfMtOp::CheckExit => {
                    if !ls.is_null() {
                        assert!(!self.2.deallocated.get());
                    }
                }
                LfMtOp::FilterCol(_, mr, mc, p, n, opt, _, hl, sbs) => {
                    assert!(
                        !fr.is_null()
                            && !cm.is_null()
                            && !pl.is_null()
                            && !xd.is_null()
                            && *mr >= 0
                            && *mc >= 0
                            && (0..core_impl::MAX_PLANES as i32).contains(p)
                            && *n > 0
                            && *p + *n <= core_impl::MAX_PLANES as i32
                            && (0..=MAX_MIB_SIZE_LOG2).contains(hl)
                            && (*sbs as usize) < BLOCK_SIZES_ALL as usize
                            && (*opt == 0 || (!pb.is_null() && !tb.is_null()))
                    );
                }
                LfMtOp::WorkerJmpTarget | LfMtOp::WorkerSetJmp(_) => assert!(!ld.is_null()),
                LfMtOp::WorkerDequeue => assert!(!ls.is_null() && !self.2.deallocated.get()),
                LfMtOp::WorkerRowEnv => assert!(!ld.is_null() && !self.2.deallocated.get()),
                LfMtOp::WorkerAbort => {
                    assert!(!ls.is_null() && !ld.is_null() && !self.2.deallocated.get())
                }
                LfMtOp::FrameInit(..) => assert!(self.2.st_only && !cm.is_null()),
                LfMtOp::DispatchMt(n) => assert!(
                    self.2.st_only
                        && !cm.is_null()
                        && !wk.is_null()
                        && *n >= 0
                        && (*n as usize) <= self.2.workers_cap
                ),
                LfMtOp::StRowEnv(..) => {
                    assert!(!fr.is_null() && !cm.is_null() && !xd.is_null())
                }
            }
            let (sync_rows, sync_q_cap) = (self.2.sync_rows.get(), self.2.sync_q_cap.get());
            match op {
                LfMtOp::ReadInitMeta(hl) => {
                    return self.with_st(0, false, |(s, c, ..)| {
                        let (s, c) = (s.unwrap(), c.unwrap());
                        let sbr = core_impl::ceil_pow2(c.mi_params.mi_rows, hl);
                        LfRes::InitMeta(sbr, c.width, s.sync_range, s.rows, s.num_workers)
                    });
                }
                LfMtOp::ReadFrameMeta(ps, pe) => {
                    return self.with_st(0, false, |(_, c, ..)| {
                        let c = c.unwrap();
                        LfRes::FrameMeta(
                            core_impl::compute_planes_to_loop_filter(&c.lf, ps, pe),
                            c.mi_params.mi_rows,
                        )
                    });
                }
                LfMtOp::PrepareQueue(sbr, sr, er, pln, opt, uh) => {
                    self.with_st(0, true, |(s, _, _, _, _, cols, jq)| {
                        let s = s.unwrap();
                        s.lf_mt_exit = false;
                        if sbr > 0 {
                            for col in cols {
                                core_impl::reset_sb_col_progress(col);
                            }
                        }
                        let enq = core_impl::fill_lf_job_queue(jq, sr, er, &pln, opt, uh);
                        (s.jobs_enqueued, s.jobs_dequeued) = (enq, 0);
                    });
                    return LfRes::Unit;
                }
                LfMtOp::BindWorkers(nw) => {
                    self.with_st(nw as usize, false, |(_, _, x, lds, wks, ..)| {
                        bind_lf_workers(lds, wks, fr, cm, xd, &x.unwrap().plane, ls);
                    });
                    return LfRes::Unit;
                }
                LfMtOp::WorkerJmpTarget => {
                    let off = core::mem::offset_of!(LFWorkerData, error_info)
                        + core::mem::offset_of!(aom_internal_error_info, jmp);
                    return LfRes::JmpTarget(ld.wrapping_byte_add(off).cast());
                }
                LfMtOp::StRowEnv(pbs, tbs) => {
                    let xpl = xd
                        .wrapping_byte_add(core::mem::offset_of!(MACROBLOCKD, plane))
                        .cast();
                    return LfRes::SubEnv(LfMtEnv(
                        (fr, cm, xpl, xd),
                        (nm(), pbs.as_mut_ptr(), tbs.as_mut_ptr(), nm(), nm()),
                        LfCaps::sub(0),
                        PhantomData,
                    ));
                }
                LfMtOp::Sync(..) if ls.is_null() => return LfRes::Unit,
                LfMtOp::CheckExit if ls.is_null() => return LfRes::Bool(false),
                _ => {}
            }
            let clear_caps = matches!(&op, LfMtOp::RollbackAndReport(_) | LfMtOp::DeallocSync);
            fn lf_worker_sub(
                w: &mut LFWorkerData,
                ls: *mut AV1LfSync,
                sr: usize,
            ) -> (LfA, LfB, usize) {
                (
                    (
                        w.frame_buffer.cast_const(),
                        w.cm as *mut _,
                        w.planes.as_mut_ptr(),
                        w.xd,
                    ),
                    (
                        ls,
                        w.params_buf.as_mut_ptr(),
                        w.tx_buf.as_mut_ptr(),
                        nm(),
                        nm(),
                    ),
                    sr,
                )
            }
            fn lf_abort_sub(
                cm: *mut AV1_COMMON,
                ls: *mut AV1LfSync,
                sr: usize,
            ) -> (LfA, LfB, usize) {
                ((np(), cm, nm(), nm()), (ls, nm(), nm(), nm(), nm()), sr)
            }
            let err_off = core::mem::offset_of!(LFWorkerData, error_info);
            let sj_off = err_off + core::mem::offset_of!(aom_internal_error_info, setjmp);
            let ex_p = ls
                .wrapping_byte_add(core::mem::offset_of!(AV1LfSync, lf_mt_exit))
                .cast::<bool>();
            let prim = match op {
                LfMtOp::WorkerSetJmp(f) => {
                    Some(MtPrim::WriteI32(ld.wrapping_byte_add(sj_off).cast(), f))
                }
                LfMtOp::DispatchMt(n) => Some(MtPrim::RunWorkers(wk, n, Some((cm, err_off)))),
                _ => None,
            };
            type LfRawFn = unsafe extern "C-unwind" fn(
                *const AV1_COMMON,
                *const MACROBLOCKD,
                i32,
                *const MACROBLOCKD_PLANE,
                u32,
                u32,
            );
            type LfOptYFn = unsafe extern "C-unwind" fn(
                *const AV1_COMMON,
                *const MACROBLOCKD,
                *const MACROBLOCKD_PLANE,
                u32,
                u32,
                *mut AV1_DEBLOCKING_PARAMETERS,
                *mut TX_SIZE,
                i32,
            );
            type LfOptCFn = unsafe extern "C-unwind" fn(
                *const AV1_COMMON,
                *const MACROBLOCKD,
                *const MACROBLOCKD_PLANE,
                u32,
                u32,
                *mut AV1_DEBLOCKING_PARAMETERS,
                *mut TX_SIZE,
                i32,
                bool,
                i32,
            );
            let (f_raw, f_oy, f_oc): (LfRawFn, LfOptYFn, LfOptCFn) = match op {
                LfMtOp::FilterCol(true, ..) => (fb_v, fb_vo, fb_voc),
                _ => (fb_h, fb_ho, fb_hoc),
            };
            let (mut res, mut sub_ab, mut deq_res) = (LfRes::Unit, None, None);
            use LfMtOp::*;
            use LfRes::*;
            use MtPrim as P;
            // SAFETY: required pointers, single-threaded flags, liveness, plane/unit bounds, and
            // private worker/sync/queue capacities are validated above; all MT paths use field-level
            // raw projections only and worker hook/data bindings stay private to `raw_mt`.
            unsafe {
                if let Some(p) = prim {
                    mt_prim(p);
                } else {
                    match op {
                        RollbackAndReport(e) => {
                            let er = (*cm).error;
                            (lf_de(ls), self.2.clear(), mt_prim(P::ReportMem(er, e)));
                        }
                        DeallocSync => lf_de(ls),
                        ReadRowMeta => {
                            let s = rf!(cm, seq_params);
                            assert!(!s.is_null());
                            res = RowMeta(rf!(cm, mi_params.mi_cols), rf!(s, sb_size));
                        }
                        ReadMiDims => {
                            res = MiDims(rf!(cm, mi_params.mi_cols), rf!(cm, mi_params.mi_rows))
                        }
                        Sync(r, c, sc, p) => {
                            _ = mt_prim(P::LfSync(ls, r, c, sc, p, sync_rows));
                        }
                        CheckExit => {
                            let o = mt_prim(P::LockBool(rf!(ls, job_mutex), ex_p, None));
                            res =
                                Bool(rf!(ls, num_workers) > 1 && matches!(o, PrimOut::Bool(true)));
                        }
                        FilterCol(_, mr, mc, p, n, opt, jnt, hl, sbs) => {
                            let (pp, r, c) = (pl.offset(p as isize), mr as u32, mc as u32);
                            dst_pl(pl, sbs, fr, mr, mc, p, p + n);
                            if opt == 0 {
                                f_raw(cm, xd, p, pp, r, c);
                            } else if p == AOM_PLANE_Y {
                                f_oy(cm, xd, pp, r, c, pb, tb, hl);
                            } else {
                                f_oc(cm, xd, pp, r, c, pb, tb, p, jnt, hl);
                            }
                        }
                        WorkerDequeue => {
                            if let PrimOut::Slot(s) = mt_prim(P::DeqLf(ls, sync_q_cap)) {
                                deq_res =
                                    Some(s.map(|o| o.map(|p| p.cast::<AV1LfMTInfo>().read())));
                            }
                        }
                        WorkerRowEnv => sub_ab = Some(lf_worker_sub(&mut *ld, ls, sync_rows)),
                        WorkerAbort => {
                            mt_prim(P::LockBool(rf!(ls, job_mutex), ex_p, Some(true)));
                            sub_ab = Some(lf_abort_sub((*ld).cm as *mut _, ls, sync_rows));
                        }
                        FrameInit(ps, pe) => lf_fi(cm as *mut _, ps, pe),
                        _ => unreachable!(),
                    }
                }
            }
            if clear_caps {
                self.2.clear();
            }
            if let Some(d) = deq_res {
                return Job(d.expect("LF job queue index out of bounds"));
            }
            if let Some((a, b, sr)) = sub_ab {
                return SubEnv(LfMtEnv(a, b, LfCaps::sub(sr), PhantomData));
            }
            res
        }
    }

    pub(super) type LrP = (
        *mut YV12_BUFFER_CONFIG,
        *mut AV1_COMMON,
        *mut AV1LrSync,
        *mut AV1LrStruct,
        *mut AVxWorker,
        *mut LRWorkerData,
    );
    #[inline]
    pub(super) fn lr_cm(c: *mut AV1_COMMON, ls: *mut AV1LrSync) -> LrP {
        (nm(), c, ls, nm(), nm(), nm())
    }
    #[inline]
    pub(super) fn lr_wk(ls: *mut c_void, lc: *mut c_void, wd: *mut LRWorkerData) -> LrP {
        (nm(), nm(), ls.cast(), lc.cast(), nm(), wd)
    }
    struct LrCaps {
        st_only: bool,
        workers_cap: usize,
        sync_rows: Cell<usize>,
        sync_workers: Cell<usize>,
        sync_planes: Cell<usize>,
        sync_q_cap: Cell<usize>,
        deallocated: Cell<bool>,
    }
    pub(super) struct LrMtEnv(LrP, LrCaps);

    pub(super) enum LrMtOp {
        RollbackAndReport(core_impl::MemErr),
        DeallocSync,
        ReadFrameHead,
        ReadPlanMeta(i32, i32),
        PrepareAndBind(
            i32,
            i32,
            i32,
            i32,
            [core_impl::LrPlanePlan; core_impl::MAX_PLANES],
        ),
        WorkerJmpTarget,
        WorkerSetJmp(i32),
        DequeueJob,
        WorkerRunJob(AV1LrMTInfo),
        AbortMarkAndPlans,
        SyncWrite(i32, i32, i32, i32),
        FrameInit(i32, i32),
        DispatchWorkers(i32),
    }

    pub(super) enum LrRes {
        Unit,
        JmpTarget(*mut c_void),
        Job(Option<AV1LrMTInfo>),
        FrameHead(bool, i32),
        PlanMeta(
            i32,
            i32,
            bool,
            [core_impl::LrPlanePlan; core_impl::MAX_PLANES],
        ),
        AbortPlans([Option<(i32, i32, i32)>; core_impl::MAX_PLANES]),
    }

    impl LrCaps {
        fn build(st_only: bool, workers_cap: usize, r: i32, nw: i32, np_v: i32) -> Self {
            Self {
                st_only,
                workers_cap,
                sync_rows: Cell::new(r.max(0) as usize),
                sync_workers: Cell::new(nw.max(0) as usize),
                sync_planes: Cell::new(np_v.clamp(0, core_impl::MAX_PLANES as i32) as usize),
                sync_q_cap: Cell::new(core_impl::lr_job_queue_capacity(r, np_v)),
                deallocated: Cell::new(false),
            }
        }
        fn clear(&self) {
            self.sync_rows.set(0);
            self.sync_workers.set(0);
            self.sync_planes.set(0);
            self.sync_q_cap.set(0);
            self.deallocated.set(true);
        }
    }

    fn build_lr_plan_meta(
        rst_info: &[RestorationInfo; 3],
        ctxt: &[FilterFrameCtxt; 3],
        ss_y_flag: bool,
        np_v: i32,
        nw: i32,
        sync_meta: (i32, i32, i32, i32, i32),
    ) -> LrRes {
        let (mut nr, mut plans) = (
            0i32,
            [core_impl::LrPlanePlan::INACTIVE; core_impl::MAX_PLANES],
        );
        for p in 0..np_v as usize {
            let rsi = &rst_info[p];
            if rsi.frame_restoration_type == RESTORE_NONE {
                continue;
            }
            let ph = ctxt[p].plane_h;
            nr = nr.max(av1_lr_count_units(rsi.restoration_unit_size, ph));
            plans[p] = core_impl::LrPlanePlan {
                active: true,
                vert_units: rsi.vert_units,
                unit_size: rsi.restoration_unit_size,
                plane_h: ph,
                ss_y: i32::from(p > 0 && ss_y_flag),
            };
        }
        let (sr, rows, old_nw, old_np, width) = sync_meta;
        let needs = core_impl::lr_sync_needs_realloc(sr, rows, old_nw, old_np, nr, nw, np_v);
        LrRes::PlanMeta(nr, width, needs, plans)
    }

    fn bind_lr_workers(
        wd_s: &mut [LRWorkerData],
        wk_s: &mut [AVxWorker],
        lc: *mut AV1LrStruct,
        ls: *mut AV1LrSync,
        ext_bdr: i32,
    ) {
        for (wd_i, wk_i) in wd_s.iter_mut().zip(wk_s.iter_mut()).rev() {
            wd_i.lr_ctxt = lc.cast();
            wd_i.do_extend_border = ext_bdr;
            wk_i.hook = Some(loop_restoration_row_worker);
            wk_i.data1 = ls.cast();
            wk_i.data2 = (wd_i as *mut LRWorkerData).cast();
        }
    }

    fn validate_lr_job(
        rsi: &RestorationInfo,
        dims: ((i32, i32), (i32, i32)),
        plane_wh: (i32, i32),
        jr: i32,
        lim: RestorationTileLimits,
        copy_v: (i32, i32),
    ) -> (i32, i32, i32) {
        let ((dst_dims, f_dims), (pw, ph), (jvs, jve)) = (dims, plane_wh, copy_v);
        assert!(
            jr < rsi.vert_units
                && lim.v_start >= 0
                && lim.v_start <= lim.v_end
                && lim.v_end <= ph
                && jvs >= 0
                && jvs <= jve
                && jve <= ph
                && jve <= dst_dims.1
                && jve <= f_dims.1
                && pw >= 0
                && pw <= dst_dims.0
                && pw <= f_dims.0
        );
        (rsi.restoration_unit_size, rsi.horz_units, rsi.vert_units)
    }

    impl LrMtEnv {
        // SAFETY: caller guarantees any non-null pointers in `p` satisfy the corresponding
        // loop-restoration MT entrypoint contract, `workers_cap` does not exceed `p.4` length,
        // and `st_only` is `true` only when no worker threads concurrently access `p`.
        #[inline]
        pub(super) unsafe fn new(p: LrP, wcap: usize, st: bool) -> Self {
            let (r, nw, np_v) = if p.2.is_null() {
                (0, 0, 0)
            } else {
                (rf!(p.2, rows), rf!(p.2, num_workers), rf!(p.2, num_planes))
            };
            Self(p, LrCaps::build(st, wcap, r, nw, np_v))
        }

        #[inline]
        fn with_st<R>(
            &self,
            nw: usize,
            with_wk: bool,
            with_q: bool,
            f: impl FnOnce(
                (
                    &mut AV1LrSync,
                    Option<(&AV1_COMMON, Option<&SequenceHeader>)>,
                    Option<&AV1LrStruct>,
                    &mut [LRWorkerData],
                    &mut [AVxWorker],
                    [&mut [core::mem::MaybeUninit<i32>]; 3],
                    &mut [core::mem::MaybeUninit<AV1LrMTInfo>],
                ),
            ) -> R,
        ) -> R {
            let (_, cm, ls, lc, wk, _) = self.0;
            assert!(self.1.st_only && !ls.is_null());
            let (sr, sq, sp) = if with_q && !self.1.deallocated.get() {
                (
                    self.1.sync_rows.get(),
                    self.1.sync_q_cap.get(),
                    self.1.sync_planes.get(),
                )
            } else {
                (0, 0, 0)
            };
            let wkn = if with_wk { nw } else { 0 };
            assert!(nw <= self.1.sync_workers.get() && wkn <= self.1.workers_cap);
            assert!(wkn == 0 || !wk.is_null());
            let (c, l) = (!cm.is_null(), !lc.is_null());
            // SAFETY: `st_only` guarantees exclusive single-threaded access; all slice lengths
            // are bounded by private capacities and all pointees are disjoint allocations.
            let args = unsafe {
                let (d, q) = (
                    if nw > 0 { rf!(ls, lrworkerdata) } else { nm() },
                    if sq > 0 { rf!(ls, job_queue) } else { nm() },
                );
                assert!(nw == 0 || !d.is_null());
                let cs = core::array::from_fn(|p: usize| {
                    opt_slice!(
                        if sr > 0 && p < sp {
                            rf!(ls, cur_sb_col[p])
                        } else {
                            nm()
                        },
                        sr
                    )
                });
                let cmr = c.then(|| {
                    (
                        &*cm,
                        (!(*cm).seq_params.is_null()).then(|| &*(*cm).seq_params),
                    )
                });
                let (ds, ws, qs) = (opt_slice!(d, nw), opt_slice!(wk, wkn), opt_slice!(q, sq));
                (&mut *ls, cmr, l.then(|| &*lc), ds, ws, cs, qs)
            };
            f(args)
        }

        pub(super) fn alloc_sync(
            &mut self,
            num_workers: i32,
            num_rows_lr: i32,
            num_planes: i32,
            width: i32,
        ) -> Result<(), core_impl::MemErr> {
            assert!(self.1.st_only && !self.0 .2.is_null());
            self.1.sync_rows.set(0);
            self.1.sync_workers.set(0);
            self.1.sync_planes.set(0);
            self.1.sync_q_cap.set(0);
            self.1.deallocated.set(true);
            self.with_st(0, false, false, |(s, ..)| {
                (s.rows, s.num_planes) = (num_rows_lr, num_planes)
            });
            let res = core_impl::sequence_lr_alloc(
                num_planes,
                num_workers,
                |j| {
                    alloc_mem(AllocReq::Mutex(num_rows_lr)).is_some_and(|p| {
                        self.with_st(0, false, false, |(s, ..)| s.mutex_[j] = p.cast());
                        true
                    })
                },
                |j| {
                    alloc_mem(AllocReq::Cond(num_rows_lr)).is_some_and(|p| {
                        self.with_st(0, false, false, |(s, ..)| s.cond_[j] = p.cast());
                        true
                    })
                },
                || {
                    alloc_mem(AllocReq::Mutex(1)).is_some_and(|p| {
                        self.with_st(0, false, false, |(s, ..)| s.job_mutex = p.cast());
                        true
                    })
                },
                || {
                    usize::try_from(num_workers)
                        .ok()
                        .and_then(|u| alloc_mem(AllocReq::Calloc(u, size_of::<LRWorkerData>())))
                        .is_some_and(|p| {
                            self.with_st(0, false, false, |(s, ..)| {
                                (s.lrworkerdata, s.num_workers) = (p.cast(), num_workers);
                            });
                            self.1.sync_workers.set(num_workers.max(0) as usize);
                            true
                        })
                },
                |_| true,
                |_| true,
                |_| {},
                |_| true,
                || true,
            );
            let out = res.and_then(|()| {
                let sw = self.1.sync_workers.get();
                for idx in 0..num_workers.max(0) as usize {
                    if idx < (num_workers - 1) as usize {
                        let Some(tb) =
                            alloc_mem(AllocReq::Aligned(16, core_impl::RESTORATION_TMPBUF_BYTES))
                        else {
                            return Err(core_impl::ERR_LR_TMPBUF);
                        };
                        let Some(rl) =
                            alloc_mem(AllocReq::Malloc(size_of::<RestorationLineBuffers>()))
                        else {
                            self.with_st(sw, false, false, |(_, _, _, wds, ..)| {
                                (wds[idx].rst_tmpbuf, wds[idx].rlbs) = (tb.cast(), nm());
                            });
                            return Err(core_impl::ERR_LR_RLBS);
                        };
                        self.with_st(sw, false, false, |(_, _, _, wds, ..)| {
                            (wds[idx].rst_tmpbuf, wds[idx].rlbs) = (tb.cast(), rl);
                        });
                    } else {
                        self.with_st(sw, false, false, |(_, c, _, wds, ..)| {
                            let (tb, rl) =
                                c.map_or((nm(), nm()), |(c, _)| (c.rst_tmpbuf, c.rlbs.cast()));
                            (wds[idx].rst_tmpbuf, wds[idx].rlbs) = (tb, rl);
                        });
                    }
                }
                for j in 0..num_planes.clamp(0, core_impl::MAX_PLANES as i32) as usize {
                    let Some(p) = core_impl::checked_alloc_bytes::<i32>(num_rows_lr)
                        .and_then(|b| alloc_mem(AllocReq::Malloc(b)))
                    else {
                        return Err(core_impl::ERR_LR_CUR_SB_COL);
                    };
                    self.with_st(0, false, false, |(s, ..)| s.cur_sb_col[j] = p.cast());
                }
                let Some(q) =
                    core_impl::checked_mul3(num_rows_lr, num_planes, size_of::<AV1LrMTInfo>())
                        .and_then(|b| alloc_mem(AllocReq::Malloc(b)))
                else {
                    return Err(core_impl::ERR_LR_JOB_QUEUE);
                };
                let sr = core_impl::get_lr_sync_range(width);
                self.with_st(0, false, false, |(s, ..)| {
                    (s.job_queue, s.sync_range) = (q.cast(), sr);
                });
                self.1.sync_rows.set(num_rows_lr.max(0) as usize);
                self.1.sync_workers.set(num_workers.max(0) as usize);
                self.1
                    .sync_planes
                    .set(num_planes.clamp(0, core_impl::MAX_PLANES as i32) as usize);
                self.1
                    .sync_q_cap
                    .set(core_impl::lr_job_queue_capacity(num_rows_lr, num_planes));
                self.1.deallocated.set(false);
                Ok(())
            });
            if out.is_err() {
                self.1.sync_workers.set(0);
            }
            out
        }

        pub(super) fn mt_op(&self, op: LrMtOp) -> LrRes {
            let (frm, cm, ls, lc, wk, wd) = self.0;
            match &op {
                LrMtOp::RollbackAndReport(_) => {
                    assert!(self.1.st_only && !cm.is_null() && !ls.is_null())
                }
                LrMtOp::DeallocSync => assert!(self.1.st_only),
                LrMtOp::ReadFrameHead => {
                    assert!(self.1.st_only && !cm.is_null() && !ls.is_null())
                }
                LrMtOp::ReadPlanMeta(np_v, _) => assert!(
                    self.1.st_only
                        && !cm.is_null()
                        && !ls.is_null()
                        && !lc.is_null()
                        && (0..=core_impl::MAX_PLANES as i32).contains(np_v)
                ),
                LrMtOp::PrepareAndBind(_, np_v, nw, _, _) => assert!(
                    self.1.st_only
                        && !ls.is_null()
                        && !lc.is_null()
                        && !self.1.deallocated.get()
                        && *np_v >= 0
                        && (*np_v as usize) <= self.1.sync_planes.get()
                        && *nw >= 0
                        && (*nw as usize) <= self.1.workers_cap
                        && (*nw as usize) <= self.1.sync_workers.get()
                        && (*nw == 0 || !wk.is_null())
                ),
                LrMtOp::WorkerJmpTarget | LrMtOp::WorkerSetJmp(_) => assert!(!wd.is_null()),
                LrMtOp::DequeueJob => assert!(!ls.is_null() && !self.1.deallocated.get()),
                LrMtOp::WorkerRunJob(j) => assert!(
                    !ls.is_null()
                        && !lc.is_null()
                        && !wd.is_null()
                        && !self.1.deallocated.get()
                        && j.plane >= 0
                        && (j.plane as usize) < self.1.sync_planes.get()
                        && j.lr_unit_row >= 0
                        && (j.lr_unit_row as usize) < self.1.sync_rows.get()
                        && (j.sync_mode == 0 || j.sync_mode == 1)
                ),
                LrMtOp::AbortMarkAndPlans => {
                    assert!(!ls.is_null() && !lc.is_null() && !self.1.deallocated.get())
                }
                LrMtOp::SyncWrite(rn, _, _, p) => assert!(
                    !ls.is_null()
                        && !self.1.deallocated.get()
                        && *p >= 0
                        && (*p as usize) < self.1.sync_planes.get()
                        && *rn >= 0
                        && (*rn as usize) < self.1.sync_rows.get()
                ),
                LrMtOp::FrameInit(..) => {
                    assert!(self.1.st_only && !frm.is_null() && !cm.is_null() && !lc.is_null())
                }
                LrMtOp::DispatchWorkers(n) => assert!(
                    self.1.st_only
                        && !cm.is_null()
                        && !wk.is_null()
                        && *n >= 0
                        && (*n as usize) <= self.1.workers_cap
                ),
            }
            static COPY_FUNS: [copy_fun; core_impl::MAX_PLANES] = [
                Some(aom_yv12_partial_coloc_copy_y_c),
                Some(aom_yv12_partial_coloc_copy_u_c),
                Some(aom_yv12_partial_coloc_copy_v_c),
            ];
            let (mut lim, sr, sw, lr_j) = match op {
                LrMtOp::WorkerRunJob(j) => (
                    RestorationTileLimits {
                        h_start: 0,
                        h_end: 0,
                        v_start: j.v_start,
                        v_end: j.v_end,
                    },
                    Some(if j.sync_mode == 1 {
                        lr_sync_read as _
                    } else {
                        av1_lr_sync_read_dummy as _
                    }),
                    Some(if j.sync_mode == 0 {
                        lr_sync_write as _
                    } else {
                        av1_lr_sync_write_dummy as _
                    }),
                    (j.plane, j.lr_unit_row, j.v_copy_start, j.v_copy_end),
                ),
                _ => (
                    RestorationTileLimits {
                        h_start: 0,
                        h_end: 0,
                        v_start: 0,
                        v_end: 0,
                    },
                    None,
                    None,
                    (0, 0, 0, 0),
                ),
            };
            let (jp, jr, jvs, jve) = lr_j;
            let copy_fn = COPY_FUNS[jp.clamp(0, 2) as usize].unwrap();
            let (sync_q_cap, err_off) = (
                self.1.sync_q_cap.get(),
                core::mem::offset_of!(LRWorkerData, error_info),
            );
            match op {
                LrMtOp::ReadFrameHead => {
                    return self.with_st(0, false, false, |(_, c, ..)| {
                        let (c, sq) = c.unwrap();
                        LrRes::FrameHead(c.features.all_lossless, sq.map_or(0, num_planes_from_seq))
                    });
                }
                LrMtOp::ReadPlanMeta(np_v, nw) => {
                    return self.with_st(0, false, false, |(s, c, l, ..)| {
                        let ((c, sq), l) = (c.unwrap(), l.unwrap());
                        let sq = sq.expect("seq_params");
                        let sm = (s.sync_range, s.rows, s.num_workers, s.num_planes, c.width);
                        build_lr_plan_meta(
                            &c.rst_info,
                            &l.ctxt,
                            sq.subsampling_y != 0,
                            np_v,
                            nw,
                            sm,
                        )
                    });
                }
                LrMtOp::PrepareAndBind(nr, np_v, nw, ext_bdr, plans) => {
                    self.with_st(nw as usize, true, true, |(s, _, _, wds, wks, cols, jq)| {
                        s.lr_mt_exit = false;
                        if nr > 0 {
                            for col in cols.into_iter().take(np_v as usize) {
                                core_impl::reset_sb_col_progress(col);
                            }
                        }
                        let enq = core_impl::fill_lr_job_queue(&plans[..np_v as usize], jq);
                        (s.jobs_enqueued, s.jobs_dequeued) = (enq, 0);
                        bind_lr_workers(wds, wks, lc, ls, ext_bdr);
                    });
                    return LrRes::Unit;
                }
                LrMtOp::WorkerJmpTarget => {
                    let off = err_off + core::mem::offset_of!(aom_internal_error_info, jmp);
                    return LrRes::JmpTarget(wd.wrapping_byte_add(off).cast());
                }
                _ => {}
            }
            let sj_off = err_off + core::mem::offset_of!(aom_internal_error_info, setjmp);
            let ex_p = ls
                .wrapping_byte_add(core::mem::offset_of!(AV1LrSync, lr_mt_exit))
                .cast::<bool>();
            let pc_p = lc
                .wrapping_byte_add(core::mem::offset_of!(AV1LrStruct, ctxt))
                .cast::<FilterFrameCtxt>()
                .wrapping_add(jp.clamp(0, 2) as usize);
            let prim = match op {
                LrMtOp::WorkerSetJmp(f) => {
                    Some(MtPrim::WriteI32(wd.wrapping_byte_add(sj_off).cast(), f))
                }
                LrMtOp::DispatchWorkers(n) => Some(MtPrim::RunWorkers(wk, n, Some((cm, err_off)))),
                _ => None,
            };
            fn lr_abort_info(r: &RestorationInfo, ph: i32) -> Option<(i32, i32, i32)> {
                (r.frame_restoration_type != RESTORE_NONE).then_some((
                    r.horz_units,
                    r.restoration_unit_size,
                    ph,
                ))
            }
            let (mut res, mut deq_res) = (LrRes::Unit, None);
            let clear_caps = matches!(&op, LrMtOp::RollbackAndReport(_) | LrMtOp::DeallocSync);
            let (u, jv) = (usize::from(jp > 0), (jvs, jve));
            use LrMtOp::*;
            use LrRes::*;
            use MtPrim as P;
            // SAFETY: required pointers, single-threaded flags, liveness, plane/row bounds, and
            // private worker/sync/queue capacities are validated above; all MT paths use field-level
            // raw projections only and worker hook/data bindings stay private to `raw_mt`.
            unsafe {
                if let Some(p) = prim {
                    mt_prim(p);
                } else {
                    match op {
                        RollbackAndReport(e) => {
                            let er = (*cm).error;
                            (lr_de(ls), self.1.clear(), mt_prim(P::ReportMem(er, e)));
                        }
                        DequeueJob => {
                            if let PrimOut::Slot(s) = mt_prim(P::DeqLr(ls, sync_q_cap)) {
                                deq_res =
                                    Some(s.map(|o| o.map(|p| p.cast::<AV1LrMTInfo>().read())));
                            }
                        }
                        WorkerRunJob(_) => {
                            let (w, pw, ph, rsi, on) = (
                                &mut *wd,
                                rf!(pc_p, plane_w),
                                rf!(pc_p, plane_h),
                                rf!(pc_p, rsi),
                                rf!(lc, on_rest_unit),
                            );
                            let (d, f) = (rf!(lc, dst), rf!(lc, frame));
                            assert!(!rsi.is_null() && on.is_some() && !d.is_null() && !f.is_null());
                            let dims = (
                                (
                                    rf!(d, c2rust_unnamed_1.crop_widths[u]),
                                    rf!(d, c2rust_unnamed_2.crop_heights[u]),
                                ),
                                (
                                    rf!(f, c2rust_unnamed_1.crop_widths[u]),
                                    rf!(f, c2rust_unnamed_2.crop_heights[u]),
                                ),
                            );
                            let (us, hu, vu) = validate_lr_job(&*rsi, dims, (pw, ph), jr, lim, jv);
                            let (lp, q, tb, rl, ei) = (
                                &raw mut lim,
                                pc_p.cast(),
                                w.rst_tmpbuf,
                                w.rlbs.cast(),
                                &raw mut w.error_info,
                            );
                            fr(lp, pw, on, jr, us, hu, vu, jp, q, tb, rl, sr, sw, ls, ei);
                            copy_fn(d, f, 0, pw, jvs, jve);
                            if w.do_extend_border != 0 {
                                ext_row(f, jp, jvs, jve);
                            }
                        }
                        AbortMarkAndPlans => {
                            mt_prim(P::LockBool(rf!(ls, job_mutex), ex_p, Some(true)));
                            let rd = |p: usize| {
                                let pc = &raw const (*lc).ctxt[p];
                                let r = rf!(pc, rsi);
                                (!r.is_null())
                                    .then(|| lr_abort_info(&*r, rf!(pc, plane_h)))
                                    .flatten()
                            };
                            res = AbortPlans(core_impl::collect_lr_abort_plans(
                                rf!(ls, num_planes),
                                rd,
                            ));
                        }
                        SyncWrite(rn, c, hn, p) => {
                            let k = p as usize;
                            assert!(
                                !rf!(ls, mutex_[k]).is_null()
                                    && !rf!(ls, cond_[k]).is_null()
                                    && !rf!(ls, cur_sb_col[k]).is_null()
                            );
                            lr_sync_write(ls.cast(), rn, c, hn, p);
                        }
                        FrameInit(opt, n) => lr_fi(lc, frm, cm, opt, n),
                        DeallocSync => lr_de(ls),
                        _ => unreachable!(),
                    }
                }
            }
            if clear_caps {
                self.1.clear();
            }
            if let Some(d) = deq_res {
                return Job(d.expect("LR job queue index out of bounds"));
            }
            res
        }
    }

    pub(super) type CdefA = (
        *mut AV1_COMMON,
        *mut MACROBLOCKD,
        *mut AV1CdefSync,
        *mut AV1CdefWorkerData,
    );
    pub(super) type CdefB = (*mut AVxWorker, *mut CdefBlockInfo, *mut *mut u16, *mut u16);
    #[inline]
    pub(super) fn cdef_wk(a1: *mut c_void, cw: *mut AV1CdefWorkerData) -> (CdefA, CdefB) {
        ((nm(), nm(), a1.cast(), cw), (nm(), nm(), nm(), nm()))
    }
    #[inline]
    pub(super) fn cdef_mt_ab(
        cm: *mut AV1_COMMON,
        xd: *mut MACROBLOCKD,
        cs: *mut AV1CdefSync,
        cw: *mut AV1CdefWorkerData,
        wk: *mut AVxWorker,
    ) -> (CdefA, CdefB) {
        ((cm, xd, cs, cw), (wk, nm(), nm(), nm()))
    }
    struct CdefCaps {
        st_only: bool,
        workers_cap: usize,
        row_cap: usize,
        linebuf_elems: [usize; core_impl::MAX_PLANES],
        init_fn: cdef_init_fb_row_t,
    }
    pub(super) struct CdefMtEnv(CdefA, CdefB, CdefCaps);

    pub(super) enum CdefMtOp {
        PrepareAndBind(i32, i32),
        WorkerMeta,
        WorkerSetJmp(i32),
        DequeueRow(i32),
        WorkerRunRow(i32),
        WorkerExtendPlane(i32, i32),
        AbortMark,
        RowSync(i32, bool),
        InitFbMeta,
        InitFbWriteInfo(core_impl::CdefRowInitPlan, i32),
        InitFbPlane(usize, core_impl::CdefPlaneLinebufOffsets, bool),
        SetupDstPlanes(i32),
        DispatchWorkers(i32),
    }

    pub(super) enum CdefRes {
        Unit,
        NumPlanes(i32),
        Row(Option<i32>),
        WorkerMeta(i32, i32, bool, *mut c_void),
        InitFbMeta(
            i32,
            i32,
            i32,
            i32,
            aom_bit_depth_t,
            [(i32, i32); core_impl::MAX_PLANES],
        ),
    }

    #[allow(clippy::too_many_arguments)]
    fn bind_cdef_workers(
        cw_s: &mut [AV1CdefWorkerData],
        wk_s: &mut [AVxWorker],
        cm: *mut AV1_COMMON,
        xd: *mut MACROBLOCKD,
        cs: *mut AV1CdefSync,
        ci: &CdefInfo,
        np_c: usize,
        init_fn: cdef_init_fb_row_t,
        ext_bdr: i32,
    ) {
        if cw_s.is_empty() {
            return;
        }
        cw_s[0].srcbuf = ci.srcbuf;
        cw_s[0].colbuf[..np_c].copy_from_slice(&ci.colbuf[..np_c]);
        for (cw_i, wk_i) in cw_s.iter_mut().zip(wk_s.iter_mut()).rev() {
            cw_i.cm = cm;
            cw_i.xd = xd;
            cw_i.cdef_init_fb_row_fn = init_fn;
            cw_i.do_extend_border = ext_bdr;
            cw_i.linebuf[..np_c].copy_from_slice(&ci.linebuf[..np_c]);
            wk_i.hook = Some(cdef_sb_row_worker_hook);
            wk_i.data1 = cs.cast();
            wk_i.data2 = (cw_i as *mut AV1CdefWorkerData).cast();
        }
    }

    impl CdefCaps {
        fn build(
            workers_cap: usize,
            rcap: usize,
            mi_rows: Option<i32>,
            init_fn: cdef_init_fb_row_t,
            st_only: bool,
            lb_bytes: [usize; core_impl::MAX_PLANES],
        ) -> Self {
            let row_cap = if rcap != usize::MAX {
                rcap
            } else {
                mi_rows.map_or(0, |r| core_impl::cdef_nvfb(r).max(0) as usize)
            };
            Self {
                st_only,
                workers_cap,
                row_cap,
                linebuf_elems: lb_bytes.map(|n| n / size_of::<u16>()),
                init_fn,
            }
        }
    }

    impl CdefMtEnv {
        // SAFETY: caller guarantees any non-null pointers in `a` and `b` satisfy the corresponding
        // CDEF MT entrypoint contract, `workers_cap` does not exceed `a.3`/`b.0` length, `row_cap`
        // does not exceed `(*a.2).cdef_row_mt` length when non-null, `init_fn` is a valid CDEF row
        // init callback when `st_only` is `true`, and `st_only` is `true` only with no concurrent workers.
        #[inline]
        pub(super) unsafe fn new(
            a: CdefA,
            b: CdefB,
            wcap: usize,
            rcap: usize,
            init_fn: cdef_init_fb_row_t,
            st: bool,
        ) -> Self {
            let lb = if !a.0.is_null() {
                rf!(a.0, cdef_info.allocated_linebuf_size)
            } else {
                [0; 3]
            };
            let cm = if !a.0.is_null() {
                a.0
            } else if !a.3.is_null() {
                rf!(a.3, cm)
            } else {
                nm()
            };
            let mr = (rcap == usize::MAX && !cm.is_null()).then(|| rf!(cm, mi_params.mi_rows));
            Self(a, b, CdefCaps::build(wcap, rcap, mr, init_fn, st, lb))
        }

        #[inline]
        fn with_st<R>(
            &self,
            nw: usize,
            f: impl FnOnce(
                &AV1_COMMON,
                &SequenceHeader,
                &mut AV1CdefSync,
                &mut [AV1CdefWorkerData],
                &mut [AVxWorker],
            ) -> R,
        ) -> R {
            let ((cm, _, cs, cw), (wk, ..)) = (self.0, self.1);
            assert!(self.2.st_only && !cm.is_null() && !cs.is_null() && nw <= self.2.workers_cap);
            assert!(nw == 0 || (!cw.is_null() && !wk.is_null()));
            // SAFETY: `st_only` guarantees exclusive single-threaded access; `nw <= workers_cap`
            // and all pointees are disjoint allocations.
            let (cmr, sqr, csr, cws, wks) = unsafe {
                assert!(!(*cm).seq_params.is_null());
                let (c, s, d) = (&*cm, &*(*cm).seq_params, &mut *cs);
                (c, s, d, opt_slice!(cw, nw), opt_slice!(wk, nw))
            };
            f(cmr, sqr, csr, cws, wks)
        }

        pub(super) fn mt_op(&self, op: CdefMtOp) -> CdefRes {
            let ((cm, xd, cs, cw), (wk, fi, lb, src)) = (self.0, self.1);
            match &op {
                CdefMtOp::PrepareAndBind(nw, _) => assert!(
                    self.2.st_only
                        && !cm.is_null()
                        && !cs.is_null()
                        && *nw >= 0
                        && (*nw as usize) <= self.2.workers_cap
                        && (*nw == 0 || (!wk.is_null() && !cw.is_null()))
                ),
                CdefMtOp::WorkerMeta | CdefMtOp::WorkerSetJmp(_) => assert!(!cw.is_null()),
                CdefMtOp::DequeueRow(_) | CdefMtOp::AbortMark => assert!(!cs.is_null()),
                CdefMtOp::WorkerRunRow(fbr) => assert!(
                    !cw.is_null() && !cs.is_null() && *fbr >= 0 && (*fbr as usize) < self.2.row_cap
                ),
                CdefMtOp::WorkerExtendPlane(fbr, p) => assert!(
                    !cw.is_null()
                        && *fbr >= 0
                        && (*fbr as usize) < self.2.row_cap
                        && (0..core_impl::MAX_PLANES as i32).contains(p)
                ),
                CdefMtOp::RowSync(r, wr) => {
                    assert!(!cs.is_null());
                    if *wr || *r != 0 {
                        let target = if *wr { *r } else { *r - 1 };
                        assert!(target >= 0 && (target as usize) < self.2.row_cap);
                    }
                }
                CdefMtOp::InitFbMeta => assert!(!cm.is_null() && !xd.is_null()),
                CdefMtOp::InitFbWriteInfo(..) => assert!(!fi.is_null()),
                CdefMtOp::InitFbPlane(p, o, copy) => {
                    assert!(
                        *p < core_impl::MAX_PLANES
                            && !fi.is_null()
                            && !lb.is_null()
                            && (!*copy || (!cm.is_null() && !xd.is_null()))
                            && o.stride >= 0
                    );
                    let row_elems = (CDEF_VBORDER as usize)
                        .checked_mul(o.stride as usize)
                        .expect("cdef linebuf stride overflow");
                    let cap = self.2.linebuf_elems[*p];
                    assert!(
                        o.fb_top_offset
                            .checked_add(row_elems)
                            .is_some_and(|e| e <= cap)
                            && o.fb_bot_offset
                                .checked_add(row_elems)
                                .is_some_and(|e| e <= cap)
                    );
                    if *copy {
                        assert!(
                            o.top_copy_dst_offset
                                .checked_add(row_elems)
                                .is_some_and(|e| e <= cap)
                                && o.bot_copy_dst_offset
                                    .checked_add(row_elems)
                                    .is_some_and(|e| e <= cap)
                        );
                    }
                }
                CdefMtOp::SetupDstPlanes(n) => assert!(
                    self.2.st_only
                        && !cm.is_null()
                        && !xd.is_null()
                        && (0..=core_impl::MAX_PLANES as i32).contains(n)
                ),
                CdefMtOp::DispatchWorkers(n) => assert!(
                    self.2.st_only
                        && !cm.is_null()
                        && !wk.is_null()
                        && *n >= 0
                        && (*n as usize) <= self.2.workers_cap
                ),
            }
            let mut res = CdefRes::Unit;
            let (cp_a, cp_b) = match &op {
                CdefMtOp::InitFbPlane(_, o, _) => (
                    (
                        o.top_copy_dst_offset,
                        o.bot_copy_dst_offset,
                        o.stride,
                        o.src_top_voffset,
                        o.src_bot_voffset,
                    ),
                    (o.fb_top_offset, o.fb_bot_offset),
                ),
                _ => ((0, 0, 0, 0, 0), (0, 0)),
            };
            let rs_off = match &op {
                CdefMtOp::RowSync(r, wr) => (if *wr { *r } else { *r - 1 }) as isize,
                _ => 0,
            };
            if matches!(op, CdefMtOp::RowSync(0, false)) {
                return CdefRes::Unit;
            }
            let init_fn = self.2.init_fn;
            if let CdefMtOp::PrepareAndBind(nw, ext) = op {
                return self.with_st(nw.max(0) as usize, |cmr, sqr, csr, cws, wks| {
                    let np_c = num_planes_from_seq(sqr);
                    core_impl::reset_cdef_sync_scalars(
                        &mut csr.end_of_frame,
                        &mut csr.fbr,
                        &mut csr.fbc,
                        &mut csr.cdef_mt_exit,
                    );
                    bind_cdef_workers(
                        cws,
                        wks,
                        cm,
                        xd,
                        cs,
                        &cmr.cdef_info,
                        np_c as usize,
                        init_fn,
                        ext,
                    );
                    CdefRes::NumPlanes(np_c)
                });
            }
            fn cdef_row_args(
                w: &mut AV1CdefWorkerData,
            ) -> (
                *mut AV1_COMMON,
                *mut MACROBLOCKD,
                *mut *mut u16,
                *mut *mut u16,
                *mut u16,
                cdef_init_fb_row_t,
                *mut aom_internal_error_info,
            ) {
                (
                    w.cm,
                    w.xd,
                    w.linebuf.as_mut_ptr(),
                    w.colbuf.as_mut_ptr(),
                    w.srcbuf,
                    w.cdef_init_fb_row_fn,
                    &raw mut w.error_info,
                )
            }
            let err_off = core::mem::offset_of!(AV1CdefWorkerData, error_info);
            let sj_off = err_off + core::mem::offset_of!(aom_internal_error_info, setjmp);
            let jmp_off = err_off + core::mem::offset_of!(aom_internal_error_info, jmp);
            let ex_p = cs
                .wrapping_byte_add(core::mem::offset_of!(AV1CdefSync, cdef_mt_exit))
                .cast::<bool>();
            let xd_pl = xd
                .wrapping_byte_add(core::mem::offset_of!(MACROBLOCKD, plane))
                .cast::<macroblockd_plane>();
            let prim = match op {
                CdefMtOp::WorkerSetJmp(f) => {
                    Some(MtPrim::WriteI32(cw.wrapping_byte_add(sj_off).cast(), f))
                }
                CdefMtOp::DispatchWorkers(n) => {
                    Some(MtPrim::RunWorkers(wk, n, Some((cm, err_off))))
                }
                _ => None,
            };
            let (td, bd, s, st, sb) = cp_a;
            let (ft, fb) = cp_b;
            let j_ptr = cw.wrapping_byte_add(jmp_off).cast();
            use CdefMtOp::*;
            use CdefRes as R;
            use MtPrim as P;
            // SAFETY: required pointers, single-threaded flags, row/plane/linebuf bounds, and
            // private worker capacities are validated above; all MT paths use field-level raw
            // projections only and worker hook/data bindings stay private to `raw_mt`.
            unsafe {
                if let Some(p) = prim {
                    mt_prim(p);
                } else {
                    match op {
                        WorkerMeta => {
                            let (c, e) = (rf!(cw, cm), rf!(cw, do_extend_border) != 0);
                            assert!(!c.is_null());
                            let (mr, n) = (rf!(c, mi_params.mi_rows), av1_num_planes(c));
                            res = R::WorkerMeta(mr, n, e, j_ptr);
                        }
                        DequeueRow(nvfb) => {
                            let m = rf!(cs, mutex_);
                            assert!(!m.is_null());
                            res = R::Row(core_impl::run_cdef_dequeue_row(nvfb, |k, v| match k {
                                0 => sync_op(SyncOp::MutexLock(m)),
                                1 => i32::from(rf!(cs, cdef_mt_exit)),
                                2 => rf!(cs, end_of_frame),
                                3 => rf!(cs, fbr),
                                4 => z0(wf!(cs, end_of_frame, v)),
                                5 => z0(wf!(cs, fbr, v)),
                                _ => sync_op(SyncOp::MutexUnlock(m)),
                            }));
                        }
                        WorkerRunRow(fbr) => {
                            let (c, x, l, cb, s, f, e) = cdef_row_args(&mut *cw);
                            cdef_row(c, x, l, cb, s, fbr, f, cs, e);
                        }
                        WorkerExtendPlane(fbr, p) => {
                            let (c, x) = (rf!(cw, cm), rf!(cw, xd));
                            assert!(!c.is_null() && !x.is_null());
                            let (ybf, sy) = (
                                &raw const (*rf!(c, cur_frame)).buf,
                                rf!(x, plane[p as usize].subsampling_y),
                            );
                            let ch = rf!(ybf, c2rust_unnamed_2.crop_heights[usize::from(p > 0)]);
                            let (vs, ve) = core_impl::cdef_extend_border_vrange(fbr, sy, ch);
                            ext_row(ybf, p, vs, ve);
                        }
                        AbortMark => {
                            mt_prim(P::LockBool(rf!(cs, mutex_), ex_p, Some(true)));
                        }
                        RowSync(_, wr) => {
                            let base = rf!(cs, cdef_row_mt);
                            assert!(!base.is_null());
                            mt_prim(P::CdefRowSync(base.offset(rs_off), wr));
                        }
                        InitFbMeta => {
                            let (n, sq) = (av1_num_planes(cm), rf!(cm, seq_params));
                            assert!(!sq.is_null());
                            let ss = core_impl::collect_cdef_ss(n, |p| {
                                (
                                    rf!(xd, plane[p].subsampling_x),
                                    rf!(xd, plane[p].subsampling_y),
                                )
                            });
                            let (mr, mc) = (rf!(cm, mi_params.mi_rows), rf!(cm, mi_params.mi_cols));
                            let (dm, b) = (rf!(cm, cdef_info.cdef_damping), rf!(sq, bit_depth));
                            res = R::InitFbMeta(n, mr, mc, dm, b, ss);
                        }
                        InitFbWriteInfo(plan, d) => {
                            core_impl::init_cdef_block_info(&mut *fi, plan, src, d)
                        }
                        InitFbPlane(p, _, copy) => {
                            let plb = lb.add(p).read();
                            assert!(!plb.is_null());
                            if copy {
                                let (db, ds) =
                                    (rf!(xd, plane[p].dst.buf), rf!(xd, plane[p].dst.stride));
                                cdef_cp(cm, plb.add(td), s, db, st, 0, ds, CDEF_VBORDER, s);
                                cdef_cp(cm, plb.add(bd), s, db, sb, 0, ds, CDEF_VBORDER, s);
                            }
                            (&raw mut (*fi).top_linebuf[p]).write(plb.add(ft));
                            (&raw mut (*fi).bot_linebuf[p]).write(plb.add(fb));
                        }
                        SetupDstPlanes(n) => {
                            let (sb, bf) =
                                ((*(*cm).seq_params).sb_size, &raw mut (*(*cm).cur_frame).buf);
                            dst_pl(xd_pl, sb, bf, 0, 0, 0, n);
                        }
                        _ => unreachable!(),
                    }
                }
            }
            res
        }
    }
}

// ---- Safe orchestration helpers ----

fn loop_filter_alloc_safe(env: &mut raw_mt::LfMtEnv<'_>, rows: i32, width: i32, num_workers: i32) {
    if let Err(err) = env.alloc_sync(rows, width, num_workers) {
        env.mt_op(raw_mt::LfMtOp::RollbackAndReport(err));
    }
}

#[allow(clippy::too_many_arguments)]
fn loop_filter_frame_mt_init_safe(
    env: &mut raw_mt::LfMtEnv<'_>,
    start_mi_row: i32,
    end_mi_row: i32,
    planes: [i32; core_impl::MAX_PLANES],
    num_workers: i32,
    lpf_opt_level: i32,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let raw_mt::LfRes::InitMeta(sb_rows, width, sync_range, ls_rows, ls_workers) = env.mt_op(
        raw_mt::LfMtOp::ReadInitMeta(num_mis_in_lpf_unit_height_log2),
    ) else {
        unreachable!()
    };
    if core_impl::lf_sync_needs_realloc(sync_range, ls_rows, ls_workers, sb_rows, num_workers) {
        env.mt_op(raw_mt::LfMtOp::DeallocSync);
        loop_filter_alloc_safe(env, sb_rows, width, num_workers);
    }
    env.mt_op(raw_mt::LfMtOp::PrepareQueue(
        sb_rows,
        start_mi_row,
        end_mi_row,
        planes,
        lpf_opt_level,
        1 << num_mis_in_lpf_unit_height_log2,
    ));
}

#[allow(clippy::too_many_arguments)]
fn thread_loop_filter_rows_safe(
    env: &mut raw_mt::LfMtEnv<'_>,
    mi_row: i32,
    plane: i32,
    dir: i32,
    lpf_opt_level: i32,
    num_mis_in_lpf_unit_height_log2: i32,
) {
    let raw_mt::LfRes::RowMeta(mi_cols, sb_size) = env.mt_op(raw_mt::LfMtOp::ReadRowMeta) else {
        unreachable!()
    };
    let plan = core_impl::plan_lf_row(
        mi_cols,
        mi_row,
        plane,
        lpf_opt_level,
        num_mis_in_lpf_unit_height_log2,
    );
    core_impl::run_lf_row_columns(
        mi_cols,
        dir,
        plan,
        |r, c| {
            env.mt_op(raw_mt::LfMtOp::Sync(r, c, None, plane));
        },
        |r, c, sb_cols| {
            env.mt_op(raw_mt::LfMtOp::Sync(r, c, Some(sb_cols), plane));
        },
        || {
            matches!(
                env.mt_op(raw_mt::LfMtOp::CheckExit),
                raw_mt::LfRes::Bool(true)
            )
        },
        |mi_col| {
            env.mt_op(raw_mt::LfMtOp::FilterCol(
                true,
                mi_row,
                mi_col,
                plane,
                plan.num_planes,
                lpf_opt_level,
                plan.joint_filter_chroma,
                num_mis_in_lpf_unit_height_log2,
                sb_size,
            ));
        },
        |mi_col| {
            env.mt_op(raw_mt::LfMtOp::FilterCol(
                false,
                mi_row,
                mi_col,
                plane,
                plan.num_planes,
                lpf_opt_level,
                plan.joint_filter_chroma,
                num_mis_in_lpf_unit_height_log2,
                sb_size,
            ));
        },
    );
}

fn loop_filter_row_worker_safe(env: &mut raw_mt::LfMtEnv<'_>) -> i32 {
    let raw_mt::LfRes::JmpTarget(jmp) = env.mt_op(raw_mt::LfMtOp::WorkerJmpTarget) else {
        unreachable!()
    };
    let status = crate::jump::scope(jmp, || {
        env.mt_op(raw_mt::LfMtOp::WorkerSetJmp(1));
        let raw_mt::LfRes::SubEnv(mut row_env) = env.mt_op(raw_mt::LfMtOp::WorkerRowEnv) else {
            unreachable!()
        };
        while let raw_mt::LfRes::Job(Some(j)) = env.mt_op(raw_mt::LfMtOp::WorkerDequeue) {
            thread_loop_filter_rows_safe(
                &mut row_env,
                j.mi_row,
                j.plane,
                j.dir,
                j.lpf_opt_level,
                MAX_MIB_SIZE_LOG2,
            );
        }
    });
    let res = if status.is_none() {
        let raw_mt::LfRes::SubEnv(cm_env) = env.mt_op(raw_mt::LfMtOp::WorkerAbort) else {
            unreachable!()
        };
        set_vert_loop_filter_done_safe(&cm_env, MAX_MIB_SIZE_LOG2);
        0
    } else {
        1
    };
    env.mt_op(raw_mt::LfMtOp::WorkerSetJmp(0));
    res
}

fn loop_filter_frame_mt_safe(
    env: &mut raw_mt::LfMtEnv<'_>,
    plane_start: i32,
    plane_end: i32,
    partial_frame: i32,
    num_workers: i32,
    lpf_opt_level: i32,
) {
    let raw_mt::LfRes::FrameMeta(planes, mi_rows) =
        env.mt_op(raw_mt::LfMtOp::ReadFrameMeta(plane_start, plane_end))
    else {
        unreachable!()
    };
    if !core_impl::should_loop_filter_planes(&planes, plane_start, plane_end) {
        return;
    }
    let (start_mi_row, end_mi_row) = core_impl::compute_lf_row_range(mi_rows, partial_frame);
    env.mt_op(raw_mt::LfMtOp::FrameInit(plane_start, plane_end));
    if num_workers > 1 {
        loop_filter_frame_mt_init_safe(
            env,
            start_mi_row,
            end_mi_row,
            planes,
            num_workers,
            lpf_opt_level,
            MAX_MIB_SIZE_LOG2,
        );
        env.mt_op(raw_mt::LfMtOp::BindWorkers(num_workers));
        env.mt_op(raw_mt::LfMtOp::DispatchMt(num_workers));
    } else {
        let mut pbuf = [AV1_DEBLOCKING_PARAMETERS {
            filter_length: 0,
            lfthr: np(),
        }; MAX_MIB_SIZE as usize];
        let mut tbuf = [0 as TX_SIZE; MAX_MIB_SIZE as usize];
        let raw_mt::LfRes::SubEnv(mut row_env) =
            env.mt_op(raw_mt::LfMtOp::StRowEnv(&mut pbuf, &mut tbuf))
        else {
            unreachable!()
        };
        core_impl::for_each_st_lf_job(
            start_mi_row,
            end_mi_row,
            &planes,
            lpf_opt_level,
            |r, p, d| {
                thread_loop_filter_rows_safe(
                    &mut row_env,
                    r,
                    p,
                    d,
                    lpf_opt_level,
                    MAX_MIB_SIZE_LOG2,
                );
            },
        );
    }
}

fn set_vert_loop_filter_done_safe(env: &raw_mt::LfMtEnv<'_>, num_mis_in_lpf_unit_height_log2: i32) {
    let raw_mt::LfRes::MiDims(mi_cols, mi_rows) = env.mt_op(raw_mt::LfMtOp::ReadMiDims) else {
        unreachable!()
    };
    let sb_cols = core_impl::ceil_pow2(mi_cols, num_mis_in_lpf_unit_height_log2);
    let sb_rows = core_impl::ceil_pow2(mi_rows, num_mis_in_lpf_unit_height_log2);
    for sb_row in 0..sb_rows {
        for plane in 0..MAX_MB_PLANE {
            env.mt_op(raw_mt::LfMtOp::Sync(
                sb_row,
                sb_cols - 1,
                Some(sb_cols),
                plane,
            ));
        }
    }
}

fn loop_restoration_alloc_safe(
    env: &mut raw_mt::LrMtEnv,
    num_workers: i32,
    num_rows_lr: i32,
    num_planes: i32,
    width: i32,
) {
    if let Err(err) = env.alloc_sync(num_workers, num_rows_lr, num_planes, width) {
        env.mt_op(raw_mt::LrMtOp::RollbackAndReport(err));
    }
}

fn loop_restoration_row_worker_safe(env: &mut raw_mt::LrMtEnv) -> i32 {
    let raw_mt::LrRes::JmpTarget(jmp) = env.mt_op(raw_mt::LrMtOp::WorkerJmpTarget) else {
        unreachable!()
    };
    let status = crate::jump::scope(jmp, || {
        env.mt_op(raw_mt::LrMtOp::WorkerSetJmp(1));
        while let raw_mt::LrRes::Job(Some(job)) = env.mt_op(raw_mt::LrMtOp::DequeueJob) {
            env.mt_op(raw_mt::LrMtOp::WorkerRunJob(job));
        }
    });
    let res = if status.is_none() {
        let raw_mt::LrRes::AbortPlans(plans) = env.mt_op(raw_mt::LrMtOp::AbortMarkAndPlans) else {
            unreachable!()
        };
        for (p, plan) in plans.into_iter().enumerate() {
            if let Some((hn, us, ph)) = plan {
                let rows = core_impl::count_lr_unit_rows(us, ph);
                for rn in 0..rows {
                    env.mt_op(raw_mt::LrMtOp::SyncWrite(rn, hn - 1, hn, p as i32));
                }
            }
        }
        0
    } else {
        1
    };
    env.mt_op(raw_mt::LrMtOp::WorkerSetJmp(0));
    res
}

fn loop_restoration_filter_frame_mt_safe(
    env: &mut raw_mt::LrMtEnv,
    optimized_lr: i32,
    num_workers: i32,
    do_extend_border: i32,
) {
    let raw_mt::LrRes::FrameHead(all_lossless, num_planes) =
        env.mt_op(raw_mt::LrMtOp::ReadFrameHead)
    else {
        unreachable!()
    };
    c_assert!(
        !all_lossless,
        c"!cm->features.all_lossless",
        c"upstream/aom/av1/common/thread_common.c",
        987,
        c"av1_loop_restoration_filter_frame_mt"
    );
    env.mt_op(raw_mt::LrMtOp::FrameInit(optimized_lr, num_planes));
    let raw_mt::LrRes::PlanMeta(num_rows_lr, width, needs_realloc, plans) =
        env.mt_op(raw_mt::LrMtOp::ReadPlanMeta(num_planes, num_workers))
    else {
        unreachable!()
    };
    if needs_realloc {
        env.mt_op(raw_mt::LrMtOp::DeallocSync);
        loop_restoration_alloc_safe(env, num_workers, num_rows_lr, num_planes, width);
    }
    env.mt_op(raw_mt::LrMtOp::PrepareAndBind(
        num_rows_lr,
        num_planes,
        num_workers,
        do_extend_border,
        plans,
    ));
    if num_workers > 0 {
        env.mt_op(raw_mt::LrMtOp::DispatchWorkers(num_workers));
    }
}

fn cdef_sb_row_worker_safe(env: &mut raw_mt::CdefMtEnv) -> i32 {
    let raw_mt::CdefRes::WorkerMeta(mi_rows, num_planes, extend_border, jmp_target) =
        env.mt_op(raw_mt::CdefMtOp::WorkerMeta)
    else {
        unreachable!()
    };
    let nvfb = core_impl::cdef_nvfb(mi_rows);
    let status = crate::jump::scope(jmp_target, || {
        env.mt_op(raw_mt::CdefMtOp::WorkerSetJmp(1));
        while let raw_mt::CdefRes::Row(Some(fbr)) = env.mt_op(raw_mt::CdefMtOp::DequeueRow(nvfb)) {
            env.mt_op(raw_mt::CdefMtOp::WorkerRunRow(fbr));
            if extend_border {
                for p in 0..num_planes {
                    env.mt_op(raw_mt::CdefMtOp::WorkerExtendPlane(fbr, p));
                }
            }
        }
    });
    let res = if status.is_none() {
        env.mt_op(raw_mt::CdefMtOp::AbortMark);
        for r in 0..nvfb {
            env.mt_op(raw_mt::CdefMtOp::RowSync(r, true));
        }
        0
    } else {
        1
    };
    env.mt_op(raw_mt::CdefMtOp::WorkerSetJmp(0));
    res
}

fn cdef_init_fb_row_mt_safe(env: &mut raw_mt::CdefMtEnv, fbr: i32) {
    let raw_mt::CdefRes::InitFbMeta(num_planes, mi_rows, mi_cols, damping, bit_depth, ss) =
        env.mt_op(raw_mt::CdefMtOp::InitFbMeta)
    else {
        unreachable!()
    };
    let plan = core_impl::plan_cdef_row_init(mi_rows, mi_cols, fbr, bit_depth);
    env.mt_op(raw_mt::CdefMtOp::InitFbWriteInfo(plan, damping));
    for plane in 0..num_planes as usize {
        let (ss_x, ss_y) = ss[plane];
        let offsets = core_impl::plan_cdef_plane_linebuf_offsets(
            plan.nvfb,
            plan.luma_stride,
            fbr,
            ss_x,
            ss_y,
        );
        env.mt_op(raw_mt::CdefMtOp::InitFbPlane(
            plane,
            offsets,
            plan.copy_neighbors,
        ));
    }
    env.mt_op(raw_mt::CdefMtOp::RowSync(fbr, true));
    env.mt_op(raw_mt::CdefMtOp::RowSync(fbr, false));
}

fn cdef_frame_mt_safe(env: &mut raw_mt::CdefMtEnv, num_workers: i32, do_extend_border: i32) {
    let raw_mt::CdefRes::NumPlanes(np) = env.mt_op(raw_mt::CdefMtOp::PrepareAndBind(
        num_workers,
        do_extend_border,
    )) else {
        unreachable!()
    };
    env.mt_op(raw_mt::CdefMtOp::SetupDstPlanes(np));
    if num_workers > 0 {
        env.mt_op(raw_mt::CdefMtOp::DispatchWorkers(num_workers));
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
    let p = core_impl::compute_planes_to_loop_filter(&*lf, plane_start, plane_end);
    planes_to_lf.cast::<[i32; core_impl::MAX_PLANES]>().write(p);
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
    let p = &*(&raw const (*xd).plane);
    core_impl::reset_lf_worker_data(&mut *lf_data, frame_buffer, cm, xd, p);
}

// SAFETY: caller guarantees `lf_sync` points to a live, allocated `AV1LfSync`
// whose `job_mutex` is initialized and whose `job_queue` has at least
// `jobs_enqueued` initialized entries. Uses field-level raw projections only.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_lf_job_info(ls: *mut AV1LfSync) -> *mut AV1LfMTInfo {
    let qcap = core_impl::lf_job_queue_capacity((&raw const (*ls).rows).read());
    let PrimOut::Slot(s) = mt_prim(MtPrim::DeqLf(ls, qcap)) else {
        unreachable!()
    };
    s.expect("LF job queue index out of bounds")
        .map_or(nm(), |p| p.cast_mut().cast())
}

// SAFETY: caller guarantees `lf_sync` is exclusively owned (zeroed or freshly
// deallocated) and `cm` has a valid `(*cm).error` jump target. On any failure,
// partial allocations are rolled back via `av1_loop_filter_dealloc`.
pub unsafe extern "C-unwind" fn av1_loop_filter_alloc(
    ls: *mut AV1LfSync,
    cm: *mut AV1_COMMON,
    r: i32,
    w: i32,
    nw: i32,
) {
    let (a, b) = raw_mt::lf_cm(cm, ls);
    loop_filter_alloc_safe(&mut raw_mt::LfMtEnv::new(a, b, 0, true), r, w, nw);
}

#[inline]
fn lf_dealloc_ptrs(
    s: &AV1LfSync,
) -> (
    usize,
    [(*mut c_void, *mut c_void, *mut c_void); 3],
    *mut c_void,
    *mut c_void,
    *mut c_void,
) {
    let p = core::array::from_fn(|j| {
        (
            s.mutex_[j].cast(),
            s.cond_[j].cast(),
            s.cur_sb_col[j].cast(),
        )
    });
    (
        s.rows.max(0) as usize,
        p,
        s.job_mutex.cast(),
        s.lfdata.cast(),
        s.job_queue.cast(),
    )
}

// SAFETY: caller guarantees `lf_sync` is either null or exclusively owned (no
// worker threads using its mutexes/condvars/buffers) and in a zeroed or
// `av1_loop_filter_alloc`-initialized state. Always leaves `*lf_sync` zeroed.
pub unsafe extern "C-unwind" fn av1_loop_filter_dealloc(ls: *mut AV1LfSync) {
    if !ls.is_null() {
        let (r, pl, jm, ld, jq) = lf_dealloc_ptrs(&*ls);
        mt_prim(MtPrim::DeallocPlanes(r, pl, jm, ld, jq));
        core::ptr::write_bytes(ls, 0, 1);
    }
}

// SAFETY: caller guarantees `cm` and `lf_sync` are valid and exclusively owned
// for initialization, and `planes_to_lf` points to 3 initialized `i32` flags.
#[inline]
pub(crate) unsafe extern "C-unwind" fn loop_filter_frame_mt_init(
    cm: *mut AV1_COMMON,
    s: i32,
    e: i32,
    pl: *const i32,
    nw: i32,
    ls: *mut AV1LfSync,
    opt: i32,
    hl: i32,
) {
    let (p, (a, b)) = (pl.cast::<[i32; 3]>().read(), raw_mt::lf_cm(cm, ls));
    let mut env = raw_mt::LfMtEnv::new(a, b, 0, true);
    loop_filter_frame_mt_init_safe(&mut env, s, e, p, nw, opt, hl);
}

// SAFETY: caller guarantees `frame_buffer`, `cm`, `xd` remain valid for the
// filter pass (concurrent workers operate on synchronized disjoint row/column
// windows without whole-frame borrows), `planes` points to this worker's 3
// `macroblockd_plane` entries, `params_buf`/`tx_buf` are scratch buffers, and
// `lf_sync` (when non-null) is allocated for the frame's SB rows.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_thread_loop_filter_rows(
    fr: *const YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    pl: *mut macroblockd_plane,
    xd: *mut MACROBLOCKD,
    mr: i32,
    p: i32,
    dir: i32,
    opt: i32,
    ls: *mut AV1LfSync,
    _ei: *mut aom_internal_error_info,
    pb: *mut AV1_DEBLOCKING_PARAMETERS,
    tb: *mut TX_SIZE,
    hl: i32,
) {
    let mut env = raw_mt::LfMtEnv::new((fr, cm, pl, xd), (ls, pb, tb, nm(), nm()), 0, false);
    thread_loop_filter_rows_safe(&mut env, mr, p, dir, opt, hl);
}

// SAFETY: caller guarantees `cm` is readable for `mi_params` and `lf_sync` is
// allocated for the frame's SB rows. Only writes per-row sync slots under their
// row mutexes so concurrent workers unblock cleanly on error.
pub unsafe extern "C-unwind" fn av1_set_vert_loop_filter_done(
    cm: *mut AV1_COMMON,
    ls: *mut AV1LfSync,
    hl: i32,
) {
    let (a, b) = raw_mt::lf_cm(cm, ls);
    set_vert_loop_filter_done_safe(&raw_mt::LfMtEnv::new(a, b, 0, false), hl);
}

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to the shared initialized
// `AV1LfSync` and `arg2` pointing to this worker's exclusively owned
// `LFWorkerData`. No `&mut` borrow of shared state is held across `jump::scope`.
unsafe extern "C-unwind" fn loop_filter_row_worker(a1: *mut c_void, a2: *mut c_void) -> i32 {
    let (a, b) = raw_mt::lf_wk(a1, a2);
    loop_filter_row_worker_safe(&mut raw_mt::LfMtEnv::new(a, b, 0, false))
}

// SAFETY: caller guarantees `frame`, `cm`, `xd` are valid for the frame pass;
// when `num_workers > 1`, `workers` points to `num_workers` initialized
// `AVxWorker` records and `lf_sync` is valid for allocation/synchronization.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_loop_filter_frame_mt(
    fr: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    ps: i32,
    pe: i32,
    pf: i32,
    wk: *mut AVxWorker,
    nw: i32,
    ls: *mut AV1LfSync,
    opt: i32,
) {
    let ((a, b), wc) = (
        raw_mt::lf_mt(fr, cm, xd, ls, wk),
        (nw > 1).then_some(nw as usize).unwrap_or(0),
    );
    let mut env = raw_mt::LfMtEnv::new(a, b, wc, true);
    loop_filter_frame_mt_safe(&mut env, ps, pe, pf, nw, opt);
}

// ---- Loop-restoration multi-threading ----

// SAFETY: callback passed to `av1_foreach_rest_unit_in_row`; caller guarantees
// `lr_sync` points to an allocated `AV1LrSync` covering `r - 1` when `r != 0`
// and `0 <= plane < num_planes`. Uses raw per-row element projections only.
#[inline]
unsafe extern "C-unwind" fn lr_sync_read(lr_sync: *mut c_void, r: i32, c: i32, plane: i32) {
    mt_prim(MtPrim::LrSync(lr_sync, r, c, None, plane));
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
    mt_prim(MtPrim::LrSync(lr_sync, r, c, Some(sb_cols), plane));
}

// SAFETY: caller guarantees `lr_sync` is exclusively owned (zeroed or freshly
// deallocated), `cm` has a valid `(*cm).error` jump target and `rst_tmpbuf`/
// `rlbs`, and `0 <= num_planes <= MAX_MB_PLANE`.
pub unsafe extern "C-unwind" fn av1_loop_restoration_alloc(
    ls: *mut AV1LrSync,
    cm: *mut AV1_COMMON,
    nw: i32,
    nr: i32,
    npl: i32,
    w: i32,
) {
    let mut env = raw_mt::LrMtEnv::new(raw_mt::lr_cm(cm, ls), 0, true);
    loop_restoration_alloc_safe(&mut env, nw, nr, npl, w);
}

#[inline]
fn lr_dealloc_ptrs(
    s: &AV1LrSync,
) -> (
    usize,
    [(*mut c_void, *mut c_void, *mut c_void); 3],
    *mut c_void,
    *mut c_void,
    *mut LRWorkerData,
    usize,
) {
    let p = core::array::from_fn(|j| {
        (
            s.mutex_[j].cast(),
            s.cond_[j].cast(),
            s.cur_sb_col[j].cast(),
        )
    });
    let n = if s.lrworkerdata.is_null() {
        0
    } else {
        (s.num_workers - 1).max(0) as usize
    };
    (
        s.rows.max(0) as usize,
        p,
        s.job_mutex.cast(),
        s.job_queue.cast(),
        s.lrworkerdata,
        n,
    )
}

// SAFETY: caller guarantees `lr_sync` is either null or exclusively owned (no
// active worker threads). Only workers `0..num_workers - 1` own `rst_tmpbuf`/`rlbs`;
// the final worker borrows `cm`'s buffers and is not freed here.
pub unsafe extern "C-unwind" fn av1_loop_restoration_dealloc(ls: *mut AV1LrSync) {
    if !ls.is_null() {
        let (r, pl, jm, jq, wd, n) = lr_dealloc_ptrs(&*ls);
        (0..n).for_each(|i| {
            aom_free((*wd.add(i)).rst_tmpbuf.cast());
            aom_free((*wd.add(i)).rlbs);
        });
        mt_prim(MtPrim::DeallocPlanes(r, pl, jm, jq, wd.cast()));
        core::ptr::write_bytes(ls, 0, 1);
    }
}

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to the shared initialized
// `AV1LrSync` and `arg2` pointing to this worker's exclusively owned `LRWorkerData`.
unsafe extern "C-unwind" fn loop_restoration_row_worker(a1: *mut c_void, a2: *mut c_void) -> i32 {
    let wd = a2.cast::<LRWorkerData>();
    loop_restoration_row_worker_safe(&mut raw_mt::LrMtEnv::new(
        raw_mt::lr_wk(a1, (*wd).lr_ctxt, wd),
        0,
        false,
    ))
}

// SAFETY: caller guarantees `frame`, `cm`, `lr_sync`, and `lr_ctxt` are valid
// and exclusively owned by the calling thread prior to worker launch, and
// `workers` points to `num_workers` initialized `AVxWorker` records.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_loop_restoration_filter_frame_mt(
    fr: *mut YV12_BUFFER_CONFIG,
    cm: *mut AV1_COMMON,
    opt: i32,
    wk: *mut AVxWorker,
    nw: i32,
    ls: *mut AV1LrSync,
    lc: *mut c_void,
    ext: i32,
) {
    let mut env = raw_mt::LrMtEnv::new((fr, cm, ls, lc.cast(), wk, nm()), nw.max(0) as usize, true);
    loop_restoration_filter_frame_mt_safe(&mut env, opt, nw, ext);
}

// ---- CDEF multi-threading ----

// SAFETY: caller guarantees `cdef_sync` is exclusively owned (valid pointer)
// and `cm` has a valid `(*cm).error` jump target when `num_workers >= 1`.
pub unsafe extern "C-unwind" fn av1_alloc_cdef_sync(
    cm: *mut AV1_COMMON,
    cs: *mut AV1CdefSync,
    nw: i32,
) {
    if nw >= 1 && (*cs).mutex_.is_null() {
        if let Some(m) = raw_mt::alloc_mem(raw_mt::AllocReq::Mutex(1)) {
            (*cs).mutex_ = m.cast();
        } else {
            mt_prim(MtPrim::ReportMem((*cm).error, core_impl::ERR_CDEF_MUTEX));
        }
    }
}

// SAFETY: caller guarantees `cdef_sync` is either null or exclusively owned
// with no active worker threads. Clears `mutex_` to null so repeated calls are idempotent.
pub unsafe extern "C-unwind" fn av1_free_cdef_sync(cs: *mut AV1CdefSync) {
    if !cs.is_null() {
        let p = core::ptr::replace(&raw mut (*cs).mutex_, nm()).cast();
        mt_prim(MtPrim::DestroySync(p, 1, false));
    }
}

// SAFETY: invoked by `AVxWorker` with `arg1` pointing to the shared initialized
// `AV1CdefSync` and `arg2` pointing to this worker's exclusively owned `AV1CdefWorkerData`.
unsafe extern "C-unwind" fn cdef_sb_row_worker_hook(a1: *mut c_void, a2: *mut c_void) -> i32 {
    let (a, b) = raw_mt::cdef_wk(a1, a2.cast());
    let mut env = raw_mt::CdefMtEnv::new(a, b, 0, usize::MAX, None, false);
    cdef_sb_row_worker_safe(&mut env)
}

// SAFETY: callback passed as `cdef_init_fb_row_t` to `av1_cdef_fb_row`; caller
// guarantees `cm`, `xd`, `fb_info`, `linebuf`, `src`, and `cdef_sync` are valid.
pub unsafe extern "C-unwind" fn av1_cdef_init_fb_row_mt(
    cm: *const AV1_COMMON,
    xd: *const MACROBLOCKD,
    fi: *mut CdefBlockInfo,
    lb: *mut *mut u16,
    src: *mut u16,
    cs: *mut AV1CdefSyncData,
    fbr: i32,
) {
    let (a, b) = ((cm as *mut _, xd as *mut _, cs, nm()), (nm(), fi, lb, src));
    let mut env = raw_mt::CdefMtEnv::new(a, b, 0, usize::MAX, None, false);
    cdef_init_fb_row_mt_safe(&mut env, fbr);
}

// SAFETY: caller guarantees `cm`, `xd`, and `cdef_sync` are valid and
// exclusively owned prior to worker launch; when `num_workers > 0`,
// `cdef_worker` and `workers` each point to `num_workers` initialized records.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_cdef_frame_mt(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    cw: *mut AV1CdefWorkerData,
    wk: *mut AVxWorker,
    cs: *mut AV1CdefSync,
    nw: i32,
    init_fn: cdef_init_fb_row_t,
    ext: i32,
) {
    let (a, b) = raw_mt::cdef_mt_ab(cm, xd, cs, cw, wk);
    let mut env = raw_mt::CdefMtEnv::new(a, b, nw.max(0) as usize, usize::MAX, init_fn, true);
    cdef_frame_mt_safe(&mut env, nw, ext);
}

// ---- IntraBC row-MT delay helper ----

// SAFETY: caller guarantees `cm` and `(*cm).seq_params` point to valid readable
// `AV1_COMMON` and `SequenceHeader` instances.
pub unsafe extern "C-unwind" fn av1_get_intrabc_extra_top_right_sb_delay(
    cm: *const AV1_COMMON,
) -> i32 {
    let allow = av1_allow_intrabc(cm) != 0;
    let sbs = (&raw const (*(&raw const (*cm).seq_params).read()).sb_size).read();
    core_impl::intrabc_extra_top_right_sb_delay(allow, sbs)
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

    #[test]
    #[should_panic]
    fn mt_env_rejects_dispatch_beyond_workers_cap() {
        // SAFETY: zero-capacity test handle; `DispatchMt(1)` must panic before touching pointers.
        let env = unsafe {
            raw_mt::LfMtEnv::new(
                (np(), nm(), nm(), nm()),
                (nm(), nm(), nm(), nm(), nm()),
                0,
                true,
            )
        };
        env.mt_op(raw_mt::LfMtOp::DispatchMt(1));
    }

    #[test]
    fn loop_filter_frame_mt_multi_worker_data2_provenance_under_miri() {
        // Regression test for Stacked Borrows tag preservation on `wk[i].data2`
        // when `av1_loop_filter_frame_mt` runs with `num_workers >= 2`.
        crate::aom_dsp::aom_dsp_rtcd::aom_dsp_rtcd();
        // SAFETY: boxed POD structs stay live across `av1_loop_filter_frame_mt` and cleanup.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            let err_ptr = &raw mut err;
            (*err_ptr).setjmp = 1;

            let mut seq: Box<SequenceHeader> = Box::new(core::mem::zeroed());
            seq.bit_depth = AOM_BITS_8;
            seq.use_highbitdepth = 0;
            seq.sb_size = BLOCK_64X64;

            let mut cm: Box<AV1_COMMON> = Box::new(core::mem::zeroed());
            cm.error = err_ptr;
            cm.seq_params = &raw mut *seq;
            cm.width = 16;
            cm.height = 16;
            cm.lf.filter_level = [20, 20];
            cm.mi_params.mi_rows = 4;
            cm.mi_params.mi_cols = 4;
            cm.mi_params.mi_stride = 4;

            let mut mbmi: MB_MODE_INFO = core::mem::zeroed();
            mbmi.bsize = BLOCK_8X8 as BLOCK_SIZE;
            mbmi.tx_size = TX_8X8 as TX_SIZE;
            mbmi.ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
            let mut grid = [&raw mut mbmi; 16];
            cm.mi_params.mi_grid_base = grid.as_mut_ptr();

            crate::av1::common::av1_loopfilter::av1_loop_filter_init(&raw mut *cm);

            let mut y_buf = [128u8; 16 * 16];
            let y_ptr = y_buf.as_mut_ptr();
            let mut frame: YV12_BUFFER_CONFIG = core::mem::zeroed();
            frame.c2rust_unnamed_1.crop_widths = [16, 8];
            frame.c2rust_unnamed_2.crop_heights = [16, 8];
            frame.c2rust_unnamed_3.strides = [16, 8];
            frame.c2rust_unnamed_4.buffers[0] = y_ptr;

            let mut xd: Box<MACROBLOCKD> = Box::new(core::mem::zeroed());
            xd.plane[0].dst.buf = y_ptr;
            xd.plane[0].dst.width = 16;
            xd.plane[0].dst.height = 16;
            xd.plane[0].dst.stride = 16;

            let mut lf_sync: AV1LfSync = core::mem::zeroed();
            let winterface = &*aom_get_worker_interface();
            let mut workers: [AVxWorker; 2] = core::mem::zeroed();
            for w in &mut workers {
                (winterface.init.unwrap())(w);
            }

            // `workers[1]` has `impl_ == null` (no pthread spawn under Miri), while
            // `av1_loop_filter_frame_mt` populates `data2` for BOTH workers and executes
            // worker 0 synchronously; then we also execute worker 1 to exercise its `data2`
            // write under both Stacked Borrows and Tree Borrows.
            av1_loop_filter_frame_mt(
                &raw mut frame,
                &raw mut *cm,
                &raw mut *xd,
                0,
                1,
                0,
                workers.as_mut_ptr(),
                2,
                &raw mut lf_sync,
                0,
            );
            (winterface.execute.unwrap())(&raw mut workers[1]);
            assert_eq!(workers[0].had_error, 0);
            assert_eq!(workers[1].had_error, 0);

            av1_loop_filter_dealloc(&raw mut lf_sync);
        }
    }

    #[test]
    #[should_panic]
    fn lf_mt_env_rejects_sync_row_oob() {
        // SAFETY: `AV1LfSync` is allocated with 2 rows and torn down via `DeallocSync`.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            err.setjmp = 1;
            let mut cm: AV1_COMMON = core::mem::zeroed();
            cm.error = &raw mut err;
            let mut lf_sync: AV1LfSync = core::mem::zeroed();
            av1_loop_filter_alloc(&raw mut lf_sync, &raw mut cm, 2, 640, 2);
            let env = raw_mt::LfMtEnv::new(
                (np(), &raw mut cm, nm(), nm()),
                (&raw mut lf_sync, nm(), nm(), nm(), nm()),
                0,
                false,
            );
            struct Guard(*mut AV1LfSync);
            impl Drop for Guard {
                fn drop(&mut self) {
                    unsafe { av1_loop_filter_dealloc(self.0) };
                }
            }
            let _guard = Guard(&raw mut lf_sync);
            // Row 2 is out of bounds for 2 allocated rows.
            env.mt_op(raw_mt::LfMtOp::Sync(2, 0, Some(1), 0));
        }
    }

    #[test]
    #[should_panic]
    fn lf_mt_env_rejects_sync_after_dealloc() {
        // SAFETY: `AV1LfSync` is allocated, deallocated via `DeallocSync`, then probed.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            err.setjmp = 1;
            let mut cm: AV1_COMMON = core::mem::zeroed();
            cm.error = &raw mut err;
            let mut lf_sync: AV1LfSync = core::mem::zeroed();
            av1_loop_filter_alloc(&raw mut lf_sync, &raw mut cm, 2, 640, 2);
            let env = raw_mt::LfMtEnv::new(
                (np(), &raw mut cm, nm(), nm()),
                (&raw mut lf_sync, nm(), nm(), nm(), nm()),
                0,
                true,
            );
            env.mt_op(raw_mt::LfMtOp::DeallocSync);
            env.mt_op(raw_mt::LfMtOp::Sync(0, 0, Some(1), 0));
        }
    }

    #[test]
    #[should_panic]
    fn lf_mt_env_rejects_null_cm_in_read_mi_dims() {
        // SAFETY: null-`cm` handle must panic in `ReadMiDims` before dereferencing.
        let env = unsafe {
            raw_mt::LfMtEnv::new(
                (np(), nm(), nm(), nm()),
                (nm(), nm(), nm(), nm(), nm()),
                0,
                false,
            )
        };
        let _ = env.mt_op(raw_mt::LfMtOp::ReadMiDims);
    }

    #[test]
    #[should_panic]
    fn lr_mt_env_rejects_sync_write_after_dealloc() {
        // SAFETY: `AV1LrSync` is allocated, deallocated via `DeallocSync`, then probed.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            err.setjmp = 1;
            let mut cm: AV1_COMMON = core::mem::zeroed();
            cm.error = &raw mut err;
            let mut lr_sync: AV1LrSync = core::mem::zeroed();
            av1_loop_restoration_alloc(&raw mut lr_sync, &raw mut cm, 1, 2, 1, 640);
            let env = raw_mt::LrMtEnv::new(
                (nm(), &raw mut cm, &raw mut lr_sync, nm(), nm(), nm()),
                0,
                true,
            );
            env.mt_op(raw_mt::LrMtOp::DeallocSync);
            env.mt_op(raw_mt::LrMtOp::SyncWrite(0, 0, 1, 0));
        }
    }

    #[test]
    #[should_panic]
    fn cdef_mt_env_rejects_row_sync_oob() {
        // SAFETY: `CdefMtEnv` with `row_cap = 2` must reject `row = 2`.
        unsafe {
            let mut cs: AV1CdefSync = core::mem::zeroed();
            let env = raw_mt::CdefMtEnv::new(
                (nm(), nm(), &raw mut cs, nm()),
                (nm(), nm(), nm(), nm()),
                0,
                2,
                None,
                false,
            );
            env.mt_op(raw_mt::CdefMtOp::RowSync(2, true));
        }
    }

    #[test]
    #[should_panic]
    fn lf_mt_env_rejects_filter_col_unit_height_gt_32() {
        // SAFETY: non-null POD structs; `hl = 6` (`1 << 6 = 64 > 32`) must panic before FFI.
        unsafe {
            let fr: YV12_BUFFER_CONFIG = core::mem::zeroed();
            let mut cm: Box<AV1_COMMON> = Box::new_zeroed().assume_init();
            let mut xd: Box<MACROBLOCKD> = Box::new_zeroed().assume_init();
            let mut pbuf = [AV1_DEBLOCKING_PARAMETERS {
                filter_length: 0,
                lfthr: np(),
            }; MAX_MIB_SIZE as usize];
            let mut tbuf = [0 as TX_SIZE; MAX_MIB_SIZE as usize];
            let env = raw_mt::LfMtEnv::new(
                (
                    &raw const fr,
                    &raw mut *cm,
                    xd.plane.as_mut_ptr(),
                    &raw mut *xd,
                ),
                (nm(), pbuf.as_mut_ptr(), tbuf.as_mut_ptr(), nm(), nm()),
                0,
                false,
            );
            env.mt_op(raw_mt::LfMtOp::FilterCol(
                true,
                0,
                0,
                0,
                1,
                1,
                false,
                MAX_MIB_SIZE_LOG2 + 1,
                BLOCK_64X64,
            ));
        }
    }

    #[test]
    #[should_panic]
    fn lf_mt_env_rejects_sync_after_failed_alloc_sync() {
        // SAFETY: allocate 2 rows, fail reallocation (`rows = -1`), verify cached `sync_rows` is reset.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            err.setjmp = 1;
            let mut cm: Box<AV1_COMMON> = Box::new_zeroed().assume_init();
            cm.error = &raw mut err;
            let mut lf_sync: AV1LfSync = core::mem::zeroed();
            let ls_ptr = &raw mut lf_sync;
            av1_loop_filter_alloc(ls_ptr, &raw mut *cm, 2, 640, 2);
            struct Guard(*mut AV1LfSync);
            impl Drop for Guard {
                fn drop(&mut self) {
                    unsafe { av1_loop_filter_dealloc(self.0) };
                }
            }
            let _guard = Guard(ls_ptr);
            let mut env = raw_mt::LfMtEnv::new(
                (np(), &raw mut *cm, nm(), nm()),
                (ls_ptr, nm(), nm(), nm(), nm()),
                0,
                true,
            );
            env.mt_op(raw_mt::LfMtOp::DeallocSync);
            assert!(env.alloc_sync(-1, 640, 2).is_err());
            // Must panic because `alloc_sync` reset cached capacities and kept `deallocated = true`.
            env.mt_op(raw_mt::LfMtOp::Sync(0, 0, Some(1), 0));
        }
    }

    #[test]
    #[should_panic]
    fn lf_mt_env_rejects_oob_dequeue_beyond_sync_q_cap() {
        // SAFETY: valid `AV1LfSync` with forged `jobs_enqueued > sync_q_cap`; `WorkerDequeue` must panic.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            err.setjmp = 1;
            let mut cm: Box<AV1_COMMON> = Box::new_zeroed().assume_init();
            cm.error = &raw mut err;
            let mut lf_sync: AV1LfSync = core::mem::zeroed();
            av1_loop_filter_alloc(&raw mut lf_sync, &raw mut *cm, 1, 640, 2);
            let qcap = core_impl::lf_job_queue_capacity(1) as i32;
            lf_sync.jobs_enqueued = qcap + 1;
            lf_sync.jobs_dequeued = qcap;
            let ls_ptr = &raw mut lf_sync;
            struct Guard(*mut AV1LfSync);
            impl Drop for Guard {
                fn drop(&mut self) {
                    unsafe { av1_loop_filter_dealloc(self.0) };
                }
            }
            let _guard = Guard(ls_ptr);
            let env = raw_mt::LfMtEnv::new(
                (np(), &raw mut *cm, nm(), nm()),
                (ls_ptr, nm(), nm(), nm(), nm()),
                0,
                false,
            );
            let _ = env.mt_op(raw_mt::LfMtOp::WorkerDequeue);
        }
    }

    #[test]
    #[should_panic]
    fn lr_mt_env_rejects_oob_dequeue_beyond_sync_q_cap() {
        // SAFETY: valid `AV1LrSync` with forged `jobs_enqueued > sync_q_cap`; `DequeueJob` must panic.
        unsafe {
            let mut err: aom_internal_error_info = core::mem::zeroed();
            err.setjmp = 1;
            let mut cm: Box<AV1_COMMON> = Box::new_zeroed().assume_init();
            cm.error = &raw mut err;
            let mut lr_sync: AV1LrSync = core::mem::zeroed();
            av1_loop_restoration_alloc(&raw mut lr_sync, &raw mut *cm, 1, 1, 1, 640);
            let qcap = core_impl::lr_job_queue_capacity(1, 1) as i32;
            lr_sync.jobs_enqueued = qcap + 1;
            lr_sync.jobs_dequeued = qcap;
            let ls_ptr = &raw mut lr_sync;
            struct Guard(*mut AV1LrSync);
            impl Drop for Guard {
                fn drop(&mut self) {
                    unsafe { av1_loop_restoration_dealloc(self.0) };
                }
            }
            let _guard = Guard(ls_ptr);
            let env =
                raw_mt::LrMtEnv::new((nm(), &raw mut *cm, ls_ptr, nm(), nm(), nm()), 0, false);
            let _ = env.mt_op(raw_mt::LrMtOp::DequeueJob);
        }
    }

    #[test]
    #[should_panic]
    fn cdef_mt_env_rejects_init_fb_plane_oob_linebuf_offset() {
        // SAFETY: POD `AV1_COMMON` with small `allocated_linebuf_size`; OOB offset must panic.
        unsafe {
            let mut cm: Box<AV1_COMMON> = Box::new_zeroed().assume_init();
            cm.cdef_info.allocated_linebuf_size[0] = 16 * size_of::<u16>();
            let mut fi: CdefBlockInfo = core::mem::zeroed();
            let mut lb_buf = [0u16; 16];
            let mut lb_ptrs = [lb_buf.as_mut_ptr(), nm(), nm()];
            let env = raw_mt::CdefMtEnv::new(
                (&raw mut *cm, nm(), nm(), nm()),
                (nm(), &raw mut fi, lb_ptrs.as_mut_ptr(), nm()),
                0,
                1,
                None,
                false,
            );
            let bad = core_impl::CdefPlaneLinebufOffsets {
                stride: 8,
                top_copy_dst_offset: 0,
                bot_copy_dst_offset: 0,
                src_top_voffset: 0,
                src_bot_voffset: 0,
                fb_top_offset: 100,
                fb_bot_offset: 100,
            };
            env.mt_op(raw_mt::CdefMtOp::InitFbPlane(0, bad, false));
        }
    }

    #[test]
    #[should_panic]
    fn cdef_mt_env_rejects_oob_worker_extend_plane_row() {
        // SAFETY: `CdefMtEnv` with `row_cap = 2` must reject `fbr = 2` in `WorkerExtendPlane`.
        unsafe {
            let mut cw: AV1CdefWorkerData = core::mem::zeroed();
            let env = raw_mt::CdefMtEnv::new(
                (nm(), nm(), nm(), &raw mut cw),
                (nm(), nm(), nm(), nm()),
                0,
                2,
                None,
                false,
            );
            env.mt_op(raw_mt::CdefMtOp::WorkerExtendPlane(2, 0));
        }
    }
}
