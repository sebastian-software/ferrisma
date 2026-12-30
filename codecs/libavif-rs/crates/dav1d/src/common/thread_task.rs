/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// Ported from upstream/dav1d/src/thread_task.c (single-frame intra-frame worker
// scheduling; multi-frame pipelining removed).

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::mem;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::b16::fg_apply_tmpl::{dav1d_apply_grain_row_16bpc, dav1d_prep_grain_16bpc};
use crate::b8::fg_apply_tmpl::{dav1d_apply_grain_row_8bpc, dav1d_prep_grain_8bpc};
use crate::common::cdf::dav1d_cdf_thread_update;
use crate::common::decode::{dav1d_decode_frame_exit, dav1d_decode_tile_sbrow};
use crate::platform::fault_fails;
use crate::types::*;

const DAV1D_TASK_TYPE_LOOP_RESTORATION: TaskType = 9;

#[inline]
fn ctz(mask: u32) -> i32 {
    mask.trailing_zeros() as i32
}

#[inline]
fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}

#[inline]
fn wait_unpoisoned<'a, T>(cond: &Condvar, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
    cond.wait(guard).unwrap_or_else(|err| err.into_inner())
}

#[inline]
fn frame_error_code(error: i32) -> i32 {
    if error == 1 {
        -libc::EINVAL
    } else if error != 0 {
        -libc::ENOMEM
    } else {
        0
    }
}

#[inline]
fn select_initial_filter_task_type(
    has_deblock: bool,
    has_cdef: bool,
    has_resize: bool,
    has_lr: bool,
) -> TaskType {
    if has_deblock {
        DAV1D_TASK_TYPE_DEBLOCK_COLS
    } else if has_cdef || has_lr {
        DAV1D_TASK_TYPE_DEBLOCK_ROWS
    } else if has_resize {
        DAV1D_TASK_TYPE_SUPER_RESOLUTION
    } else {
        DAV1D_TASK_TYPE_RECONSTRUCTION_PROGRESS
    }
}

/// Ensures `vec` has capacity for at least `min_cap` elements without aborting on OOM.
fn try_reserve_capacity<T>(vec: &mut Vec<T>, min_cap: usize) -> Result<(), i32> {
    if vec.capacity() >= min_cap {
        return Ok(());
    }
    if fault_fails() {
        return Err(-libc::ENOMEM);
    }
    let additional = min_cap - vec.len();
    vec.try_reserve_exact(additional).map_err(|_| -libc::ENOMEM)
}

/// Resizes and zeroes a `Vec<AtomicU32>` to `len` entries fallibly.
fn try_reset_atomic_u32_vec(vec: &mut Vec<AtomicU32>, len: usize) -> Result<(), i32> {
    try_reserve_capacity(vec, len)?;
    if vec.len() < len {
        vec.resize_with(len, || AtomicU32::new(0));
    } else {
        vec.truncate(len);
    }
    for word in vec.iter_mut() {
        *word.get_mut() = 0;
    }
    Ok(())
}

impl SchedulerState {
    /// Resets the worker scan cursor back to the head of `ready` under `ttd.state`
    /// when `force` is set or an asynchronous progress update set `needs_rescan`.
    /// Returns `true` if there are queued tasks ready to be rescanned.
    #[inline]
    pub(crate) fn reset_task_cur(&mut self, needs_rescan: &AtomicBool, force: bool) -> bool {
        let requested = needs_rescan.swap(false, Ordering::SeqCst);
        if !force && !requested {
            return false;
        }
        if self.scan_cursor == 0 && !self.ready.is_empty() {
            return false;
        }
        self.scan_cursor = 0;
        !self.ready.is_empty()
    }

    /// Inserts `task` into `ready` preserving `(sby, type_0, tile_idx)` ordering
    /// and resets the scan cursor. No-op when `flushed` is true.
    pub(crate) fn insert_task(
        &mut self,
        task: Dav1dTask,
        needs_rescan: &AtomicBool,
        flushed: bool,
    ) {
        if flushed {
            return;
        }
        let mut pos = self.ready.len();
        for (idx, existing) in self.ready.iter().enumerate() {
            if task.sby < existing.sby {
                pos = idx;
                break;
            }
            if task.sby == existing.sby {
                if task.type_0 < existing.type_0 {
                    pos = idx;
                    break;
                }
                if task.type_0 == existing.type_0 {
                    debug_assert_eq!(
                        task.type_0, DAV1D_TASK_TYPE_TILE_RECONSTRUCTION,
                        "duplicate non-tile task at sby={} type={}",
                        task.sby, task.type_0
                    );
                    debug_assert_ne!(
                        task.tile_idx, existing.tile_idx,
                        "duplicate tile task tile_idx={}",
                        task.tile_idx
                    );
                    if task.tile_idx < existing.tile_idx {
                        pos = idx;
                        break;
                    }
                }
            }
        }
        self.ready.insert(pos, task);
        self.reset_task_cur(needs_rescan, true);
    }
}

/// Requests a worker rescan without holding `ttd.state` after advancing tile,
/// deblock, or CDEF progress.
#[inline]
fn reset_task_cur_async(ttd: &TaskThreadData) {
    ttd.needs_rescan.store(true, Ordering::SeqCst);
}

#[inline]
fn add_pending(f_tt: &Dav1dFrameContextTaskThread, task: Dav1dTask) {
    let mut pending = lock_unpoisoned(&f_tt.pending_tasks);
    pending.push(task);
    f_tt.pending_merge.store(true, Ordering::SeqCst);
}

#[inline]
fn merge_pending_frame(
    f_tt: &Dav1dFrameContextTaskThread,
    state: &mut SchedulerState,
    needs_rescan: &AtomicBool,
    flush: &AtomicBool,
) -> bool {
    if !f_tt.pending_merge.load(Ordering::SeqCst) {
        return false;
    }
    {
        let mut pending = lock_unpoisoned(&f_tt.pending_tasks);
        debug_assert!(state.drain_scratch.is_empty());
        mem::swap(&mut *pending, &mut state.drain_scratch);
        f_tt.pending_merge.store(false, Ordering::SeqCst);
    }
    let flushed = flush.load(Ordering::SeqCst);
    let count = state.drain_scratch.len();
    for i in 0..count {
        let task = state.drain_scratch[i];
        state.insert_task(task, needs_rescan, flushed);
    }
    state.drain_scratch.clear();
    true
}

#[inline]
fn ensure_progress(
    f_tt: &Dav1dFrameContextTaskThread,
    task: &mut Dav1dTask,
    next_type: TaskType,
    state: &AtomicI32,
) -> bool {
    let p1 = state.load(Ordering::SeqCst);
    if p1 < task.sby {
        task.type_0 = next_type;
        task.deblock_progress = task.sby;
        task.recon_progress = 0;
        add_pending(f_tt, *task);
        return true;
    }
    false
}

#[inline]
fn get_frame_progress(frame_progress: &[AtomicU32]) -> i32 {
    let mut idx = 0usize;
    let mut prog = 0i32;
    while idx < frame_progress.len() {
        let val = !frame_progress[idx].load(Ordering::SeqCst);
        if val != 0 {
            prog = ctz(val);
            break;
        }
        idx += 1;
    }
    (((idx as i32) << 5) | prog) - 1
}

/// Waits until all still-live worker threads have exited after a worker panic,
/// ensuring no sibling thread touches frame/context state while unwinding.
fn wait_all_workers_exited(ttd: &TaskThreadData, mut state: MutexGuard<'_, SchedulerState>) {
    while state.live_workers > 0 {
        state = wait_unpoisoned(&ttd.flushed_cond, state);
    }
}

/// Creates the initial tile-reconstruction and filter tasks for a multi-threaded
/// frame and publishes them into `f.task_thread.pending_tasks`.
///
/// # Safety
/// `f` must point to a valid [`Dav1dFrameContext`] prepared by `dav1d_decode_frame_init_cdf`
/// while all worker threads are parked (no active tasks referencing `f`).
pub(crate) unsafe fn dav1d_task_create_tile_sbrow(f: *mut Dav1dFrameContext) -> i32 {
    // SAFETY: runs single-threaded on the decoder owner thread while workers sleep on `ttd.cond`.
    // Projects individual fields via `&raw const`/`&raw mut` to avoid whole-struct aliasing.
    unsafe {
        let fh = &*(*(&raw const (*f).frame_hdr));
        let sh = &*(*(&raw const (*f).seq_hdr));
        let sbh = *(&raw const (*f).sbh);
        let sb_shift = *(&raw const (*f).sb_shift);
        let restore_planes = *(&raw const (*f).lf.restore_planes);
        let n_tasks = usize::from(fh.tiling.cols) * usize::from(fh.tiling.rows);
        let max_tasks = match n_tasks.checked_add(sbh.max(0) as usize) {
            Some(cap) => cap,
            None => return -libc::ENOMEM,
        };

        let prog_sz = (((sbh + 31) & !31) >> 5) as usize;
        if let Err(err) =
            try_reset_atomic_u32_vec(&mut *(&raw mut (*f).frame_thread.frame_progress), prog_sz)
        {
            return err;
        }
        if let Err(err) = try_reset_atomic_u32_vec(
            &mut *(&raw mut (*f).frame_thread.copy_lpf_progress),
            prog_sz,
        ) {
            return err;
        }

        let ttd = &*(*(&raw const (*f).task_thread.ttd));
        {
            let mut state = lock_unpoisoned(&ttd.state);
            if state.worker_panicked {
                wait_all_workers_exited(ttd, state);
                panic!("dav1d worker thread panicked");
            }
            if let Err(err) = try_reserve_capacity(&mut state.ready, max_tasks) {
                return err;
            }
            if let Err(err) = try_reserve_capacity(&mut state.drain_scratch, max_tasks) {
                return err;
            }
        }

        let f_tt = &*(&raw const (*f).task_thread);
        let mut pending = lock_unpoisoned(&f_tt.pending_tasks);
        debug_assert!(
            pending.is_empty(),
            "f->task_thread.pending_tasks must be empty before submitting a frame"
        );
        if let Err(err) = try_reserve_capacity(&mut pending, max_tasks) {
            return err;
        }

        (*(&raw const (*f).frame_thread.deblock_progress)).store(0, Ordering::SeqCst);
        *(&raw mut (*f).frame_thread.next_tile_row) = 0;

        let has_deblock = fh.loopfilter.level_y[0] != 0 || fh.loopfilter.level_y[1] != 0;
        let has_cdef = sh.cdef != 0;
        let has_resize = fh.width[0] != fh.width[1];
        let has_lr = restore_planes != 0;
        let mut pf_task = Some(Dav1dTask {
            type_0: select_initial_filter_task_type(has_deblock, has_cdef, has_resize, has_lr),
            sby: 0,
            recon_progress: 1,
            deblock_progress: 0,
            tile_idx: 0,
        });

        let ts_base = *(&raw const (*f).ts);
        for tile_idx in 0..n_tasks {
            let row_start = *(&raw const (*ts_base.add(tile_idx)).tiling.row_start);
            let sby = row_start >> sb_shift;
            if sby != 0 {
                if let Some(pf) = pf_task.take() {
                    pending.push(pf);
                }
            }
            pending.push(Dav1dTask {
                type_0: DAV1D_TASK_TYPE_TILE_RECONSTRUCTION,
                sby,
                recon_progress: 0,
                deblock_progress: 0,
                tile_idx: tile_idx as u32,
            });
        }
        if let Some(pf) = pf_task.take() {
            pending.push(pf);
        }

        f_tt.done.store(false, Ordering::SeqCst);
        f_tt.pending_merge.store(true, Ordering::SeqCst);
        0
    }
}

/// Dispatches a multi-threaded frame to the worker pool and blocks until all
/// tasks complete (or fails stop cleanly if a worker thread panicked).
///
/// # Safety
/// `f` must point to a valid [`Dav1dFrameContext`] ready for multi-threaded
/// decoding (`(*(*f).c).n_tc > 1`).
pub(crate) unsafe fn dav1d_task_run_frame(f: *mut Dav1dFrameContext) -> i32 {
    // SAFETY: `f` is valid and owned by the caller thread while workers are parked.
    let mut res = unsafe { dav1d_task_create_tile_sbrow(f) };
    // SAFETY: `f.task_thread.ttd`, `f.task_thread.cond`, `done`, `task_counter`,
    // and `retval` remain valid for the duration of the wait.
    unsafe {
        let ttd = &*(*(&raw const (*f).task_thread.ttd));
        let f_tt = &*(&raw const (*f).task_thread);
        let mut state = lock_unpoisoned(&ttd.state);
        if state.worker_panicked {
            wait_all_workers_exited(ttd, state);
            panic!("dav1d worker thread panicked");
        }
        ttd.cond.notify_one();
        if res == 0 {
            while !state.worker_panicked
                && (!f_tt.done.load(Ordering::SeqCst)
                    || f_tt.task_counter.load(Ordering::SeqCst) > 0)
            {
                state = wait_unpoisoned(&f_tt.cond, state);
            }
            if state.worker_panicked {
                wait_all_workers_exited(ttd, state);
                panic!("dav1d worker thread panicked during frame decode");
            }
            // C forgets the error of `dav1d_task_create_tile_sbrow`, and returns a
            // picture that nobody has decoded; we only read `retval` when `res == 0`.
            res = f_tt.retval.load(Ordering::SeqCst);
        }
    }
    res
}

/// Runs film grain synthesis across the worker pool for `out` from `in_0` and
/// blocks until all grain row strips have completed.
///
/// # Safety
/// `c` must point to an open multi-threaded [`Dav1dContext`]; `out` and `in_0`
/// must point to valid, disjoint [`Dav1dPicture`]s that outlive this call.
pub(crate) unsafe fn dav1d_task_delayed_fg(
    c: *mut Dav1dContext,
    out: *mut Dav1dPicture,
    in_0: *const Dav1dPicture,
) {
    // SAFETY: `c.task_thread` is initialized and synchronized via `state` lock.
    unsafe {
        let ttd = &*(&raw const (*c).task_thread);
        let mut state = lock_unpoisoned(&ttd.state);
        if state.worker_panicked {
            wait_all_workers_exited(ttd, state);
            panic!("dav1d worker thread panicked");
        }
        ttd.delayed_fg_progress[0].store(0, Ordering::SeqCst);
        ttd.delayed_fg_progress[1].store(0, Ordering::SeqCst);
        state.delayed_fg_in = in_0;
        state.delayed_fg_out = out;
        state.delayed_fg_stage = DelayedFgStage::Prep;
        state.delayed_fg_exec = true;
        state.delayed_fg_finished = false;
        ttd.cond.notify_one();
        while !state.worker_panicked && !state.delayed_fg_finished {
            state = wait_unpoisoned(&ttd.delayed_fg_cond, state);
        }
        if state.worker_panicked {
            wait_all_workers_exited(ttd, state);
            panic!("dav1d worker thread panicked during film grain synthesis");
        }
    }
}

/// Waits until every live worker thread has parked in the flushed/idle state and
/// clears all queued and pending tasks. `c.flush` must already be set to `true`.
///
/// # Safety
/// `c` must point to an open [`Dav1dContext`] with initialized `task_thread` and `fc`.
pub(crate) unsafe fn dav1d_task_stop(c: *mut Dav1dContext) {
    // SAFETY: projects `c.task_thread` and `c.fc` without forming whole-struct borrows.
    unsafe {
        let ttd = &*(&raw const (*c).task_thread);
        let f = *(&raw const (*c).fc);
        let mut state = lock_unpoisoned(&ttd.state);
        while state.flushed_workers < state.live_workers {
            state = wait_unpoisoned(&ttd.flushed_cond, state);
        }
        state.ready.clear();
        state.drain_scratch.clear();
        state.scan_cursor = 0;
        if !f.is_null() {
            let f_tt = &*(&raw const (*f).task_thread);
            let mut pending = lock_unpoisoned(&f_tt.pending_tasks);
            pending.clear();
            f_tt.pending_merge.store(false, Ordering::SeqCst);
        }
        ttd.needs_rescan.store(false, Ordering::SeqCst);
        ttd.cond_signaled.store(false, Ordering::SeqCst);
    }
}

/// Checks whether the tile reconstruction task `task` is still blocked on prior
/// superblock rows in the same tile (`true` = blocked, `false` = ready).
///
/// # Safety
/// `f` must have a valid `ts` array with `task.tile_idx` in bounds.
#[inline]
unsafe fn check_tile(task: &Dav1dTask, f: *const Dav1dFrameContext) -> bool {
    // SAFETY: projects only `ts[tile_idx].progress` and `f.task_thread.error` atomics.
    unsafe {
        let ts = (*(&raw const (*f).ts)).add(task.tile_idx as usize);
        let p1 = (*(&raw const (*ts).progress)).load(Ordering::SeqCst);
        if p1 < task.sby {
            return true;
        }
        let error = i32::from(p1 == TILE_ERROR);
        (*(&raw const (*f).task_thread.error)).fetch_or(error, Ordering::SeqCst);
        false
    }
}

/// Executes delayed film grain preparation and/or row application strips.
/// Takes `state` locked and returns it locked.
///
/// # Safety
/// `c` and `ttd` must point to the live context and its `task_thread`, with
/// `state.delayed_fg_in` and `state.delayed_fg_out` valid for this call.
unsafe fn delayed_fg_task<'a>(
    c: *const Dav1dContext,
    ttd: &'a TaskThreadData,
    mut state: MutexGuard<'a, SchedulerState>,
) -> MutexGuard<'a, SchedulerState> {
    let in_0 = state.delayed_fg_in;
    let out = state.delayed_fg_out;
    // SAFETY: `out` is valid for the duration of `dav1d_task_delayed_fg`; read only
    // immutable picture parameters without forming `&mut Dav1dPicture`.
    let (out_bpc, out_h) = unsafe { (*(&raw const (*out).p.bpc), *(&raw const (*out).p.h)) };
    let off = if out_bpc != 8 {
        ((out_bpc >> 1) - 4) as usize
    } else {
        0
    };
    let tables = ttd.delayed_fg_tables.get();

    if state.delayed_fg_stage == DelayedFgStage::Prep {
        state.delayed_fg_exec = false;
        if ttd.cond_signaled.load(Ordering::SeqCst) {
            ttd.cond.notify_one();
        }
        drop(state);

        // SAFETY: while `delayed_fg_exec == false` during `Prep`, this worker has
        // exclusive mutable access to `delayed_fg_tables`; `c.dsp[off]` was initialized
        // before `dav1d_task_delayed_fg`.
        unsafe {
            match out_bpc {
                8 => {
                    let dsp = &*(&raw const (*c).dsp[0].b8.fg);
                    let t8 = &raw mut (*tables).c2rust_unnamed;
                    dav1d_prep_grain_8bpc(
                        dsp,
                        out,
                        in_0,
                        (*t8).scaling_8bpc.as_mut_ptr(),
                        (*t8).grain_lut_8bpc.as_mut_ptr(),
                    );
                }
                10 | 12 => {
                    let dsp = &*(&raw const (*c).dsp[off].b16.fg);
                    let t16 = &raw mut (*tables).c2rust_unnamed_0;
                    dav1d_prep_grain_16bpc(
                        dsp,
                        out,
                        in_0,
                        (*t16).scaling_16bpc.as_mut_ptr(),
                        (*t16).grain_lut_16bpc.as_mut_ptr(),
                    );
                }
                _ => unreachable!("unexpected film grain bit depth {out_bpc}"),
            }
        }

        state = lock_unpoisoned(&ttd.state);
        state.delayed_fg_stage = DelayedFgStage::Apply;
        state.delayed_fg_exec = true;
    }

    let mut row = ttd.delayed_fg_progress[0].fetch_add(1, Ordering::SeqCst);
    drop(state);

    let mut progmax = (out_h + FG_BLOCK_SIZE - 1) / FG_BLOCK_SIZE;
    while row < progmax {
        if row + 1 < progmax {
            ttd.cond.notify_one();
        } else {
            let mut st = lock_unpoisoned(&ttd.state);
            st.delayed_fg_exec = false;
        }
        // SAFETY: `delayed_fg_tables` was published before `state` unlock after `Prep`
        // and is read-only during `Apply`; distinct `row` indices write disjoint strips.
        unsafe {
            match out_bpc {
                8 => {
                    let dsp = &*(&raw const (*c).dsp[0].b8.fg);
                    let t8 = &raw const (*tables).c2rust_unnamed;
                    dav1d_apply_grain_row_8bpc(
                        dsp,
                        out,
                        in_0,
                        (*t8).scaling_8bpc.as_ptr(),
                        (*t8).grain_lut_8bpc.as_ptr(),
                        row,
                    );
                }
                10 | 12 => {
                    let dsp = &*(&raw const (*c).dsp[off].b16.fg);
                    let t16 = &raw const (*tables).c2rust_unnamed_0;
                    dav1d_apply_grain_row_16bpc(
                        dsp,
                        out,
                        in_0,
                        (*t16).scaling_16bpc.as_ptr(),
                        (*t16).grain_lut_16bpc.as_ptr(),
                        row,
                    );
                }
                _ => unreachable!("unexpected film grain bit depth {out_bpc}"),
            }
        }
        row = ttd.delayed_fg_progress[0].fetch_add(1, Ordering::SeqCst);
        ttd.delayed_fg_progress[1].fetch_add(1, Ordering::SeqCst);
    }

    state = lock_unpoisoned(&ttd.state);
    state.delayed_fg_exec = false;
    let done = ttd.delayed_fg_progress[1].fetch_add(1, Ordering::SeqCst) + 1;
    progmax = ttd.delayed_fg_progress[0].load(Ordering::SeqCst);
    if done >= progmax {
        state.delayed_fg_finished = true;
        ttd.delayed_fg_cond.notify_one();
    }
    state
}

/// RAII fail-stop guard for a worker thread (ADR-0042).
///
/// Always decrements `live_workers` and notifies `flushed_cond`. If the worker
/// unwinds due to a panic (`!normal_exit`), marks `worker_panicked = true` and
/// `die = true`, flags `c.flush` and `f.task_thread.error`, and wakes all waiters
/// so the decoder fails stop cleanly without deadlocking or returning corrupt output.
struct WorkerExitGuard<'a> {
    c: *const Dav1dContext,
    ttd: &'a TaskThreadData,
    normal_exit: bool,
}

impl Drop for WorkerExitGuard<'_> {
    fn drop(&mut self) {
        let mut state = lock_unpoisoned(&self.ttd.state);
        if !self.normal_exit {
            state.worker_panicked = true;
            state.die = true;
            // SAFETY: `c.flush` and `c.fc` remain live until all workers exit and are joined.
            unsafe {
                (*(&raw const (*self.c).flush)).store(true, Ordering::SeqCst);
                let f = *(&raw const (*self.c).fc);
                if !f.is_null() {
                    (*(&raw const (*f).task_thread.error)).fetch_or(1, Ordering::SeqCst);
                }
            }
        }
        state.live_workers = state.live_workers.saturating_sub(1);
        self.ttd.cond.notify_all();
        self.ttd.flushed_cond.notify_all();
        self.ttd.delayed_fg_cond.notify_all();
        // SAFETY: `c.fc` remains live until all workers exit and are joined.
        unsafe {
            let f = *(&raw const (*self.c).fc);
            if !f.is_null() {
                (*(&raw const (*f).task_thread.cond)).notify_all();
            }
        }
    }
}

/// Runs the worker loop for one [`Dav1dTaskContext`] until shutdown (`state.die`).
///
/// # Safety
/// - `tc` must point to an exclusively owned [`Dav1dTaskContext`] entry in `c.tc`.
/// - `(*tc).c` and `(*(*tc).c).fc` must stay valid until this function returns
///   (enforced by `join_threads` in `context.rs` before freeing `tc`/`fc`/`c`).
/// - Caller must have incremented `ttd.state.live_workers` for this thread.
pub(crate) unsafe fn dav1d_worker_task(tc: *mut Dav1dTaskContext) {
    // SAFETY: `(*tc).c`, `c.flush`, and `c.task_thread` remain live and immutable
    // in address until this worker exits and is joined.
    let (c, flush, ttd) = unsafe {
        let c = *(&raw const (*tc).c);
        let flush = &*(&raw const (*c).flush);
        let ttd = &*(&raw const (*c).task_thread);
        (c, flush, ttd)
    };

    let mut exit_guard = WorkerExitGuard {
        c,
        ttd,
        normal_exit: false,
    };

    let mut state = lock_unpoisoned(&ttd.state);
    'worker: while !state.die {
        if !flush.load(Ordering::SeqCst) {
            // SAFETY: `c.fc` is initialized before workers start and stays live until join.
            let (f, f_tt) = unsafe {
                let f = *(&raw const (*c).fc);
                (f, &*(&raw const (*f).task_thread))
            };
            merge_pending_frame(f_tt, &mut state, &ttd.needs_rescan, flush);
            if state.delayed_fg_exec {
                // SAFETY: `delayed_fg_exec` guarantees `delayed_fg_{in,out}` are valid.
                state = unsafe { delayed_fg_task(c, ttd, state) };
                continue 'worker;
            }

            let mut popped: Option<Dav1dTask> = None;
            let mut idx = state.scan_cursor;
            while idx < state.ready.len() {
                let cur = state.ready[idx];
                if cur.type_0 == DAV1D_TASK_TYPE_TILE_RECONSTRUCTION {
                    // SAFETY: `cur.tile_idx` is in bounds of `f.ts`.
                    if !unsafe { check_tile(&cur, f) } {
                        popped = Some(state.ready.remove(idx));
                        break;
                    }
                } else if cur.recon_progress != 0 {
                    let error = f_tt.error.load(Ordering::SeqCst);
                    debug_assert!(
                        !f_tt.done.load(Ordering::SeqCst) || error != 0,
                        "!atomic_load(&f->task_thread.done) || error"
                    );
                    // SAFETY: `f.frame_hdr`, `f.ts`, and `f.frame_thread.next_tile_row`
                    // are live; `next_tile_row` is accessed exclusively under `ttd.state`.
                    let (ready, next_task) = unsafe {
                        let fh = &*(*(&raw const (*f).frame_hdr));
                        let cols = i32::from(fh.tiling.cols);
                        let next_tile_row = *(&raw const (*f).frame_thread.next_tile_row);
                        let tile_row_base = cols * next_tile_row;
                        let ts_base = *(&raw const (*f).ts);
                        let mut all_ready = true;
                        for tc_0 in 0..cols {
                            let ts = ts_base.add((tile_row_base + tc_0) as usize);
                            let p2 = (*(&raw const (*ts).progress)).load(Ordering::SeqCst);
                            if p2 < cur.recon_progress {
                                all_ready = false;
                                break;
                            }
                            f_tt.error
                                .fetch_or(i32::from(p2 == TILE_ERROR), Ordering::SeqCst);
                        }
                        let next = if all_ready && cur.sby + 1 < *(&raw const (*f).sbh) {
                            let mut next_t = cur;
                            next_t.sby += 1;
                            let ntr = next_tile_row + 1;
                            let start = i32::from(fh.tiling.row_start_sb[ntr as usize]);
                            if next_t.sby == start {
                                *(&raw mut (*f).frame_thread.next_tile_row) = ntr;
                            }
                            next_t.recon_progress = next_t.sby + 1;
                            Some(next_t)
                        } else {
                            None
                        };
                        (all_ready, next)
                    };
                    if ready {
                        popped = Some(state.ready.remove(idx));
                        if let Some(next_t) = next_task {
                            state.insert_task(
                                next_t,
                                &ttd.needs_rescan,
                                flush.load(Ordering::SeqCst),
                            );
                        }
                        break;
                    }
                } else if cur.type_0 == DAV1D_TASK_TYPE_CDEF {
                    // SAFETY: `copy_lpf_progress` is immutable in length during frame decode.
                    let p1 = unsafe {
                        let prog = &*(&raw const (*f).frame_thread.copy_lpf_progress);
                        prog[((cur.sby - 1) >> 5) as usize].load(Ordering::SeqCst)
                    };
                    if p1 & (1u32 << ((cur.sby - 1) & 31)) != 0 {
                        popped = Some(state.ready.remove(idx));
                        break;
                    }
                } else {
                    debug_assert!(cur.deblock_progress != 0, "t->deblock_progress");
                    // SAFETY: `deblock_progress` is an `AtomicI32` on live `f`.
                    let p1 = unsafe {
                        (*(&raw const (*f).frame_thread.deblock_progress)).load(Ordering::SeqCst)
                    };
                    if p1 >= cur.deblock_progress {
                        f_tt.error
                            .fetch_or(i32::from(p1 == TILE_ERROR), Ordering::SeqCst);
                        popped = Some(state.ready.remove(idx));
                        break;
                    }
                }
                idx += 1;
                state.scan_cursor = idx;
            }

            let Some(mut task) = popped else {
                if state.reset_task_cur(&ttd.needs_rescan, false) {
                    continue 'worker;
                }
                if merge_pending_frame(f_tt, &mut state, &ttd.needs_rescan, flush) {
                    continue 'worker;
                }
                ttd.cond_signaled.store(false, Ordering::SeqCst);
                if !flush.load(Ordering::SeqCst) && !state.die {
                    if state.reset_task_cur(&ttd.needs_rescan, false)
                        || merge_pending_frame(f_tt, &mut state, &ttd.needs_rescan, flush)
                        || state.delayed_fg_exec
                    {
                        continue 'worker;
                    }
                }
                state.flushed_workers += 1;
                ttd.flushed_cond.notify_all();
                state = wait_unpoisoned(&ttd.cond, state);
                state.flushed_workers -= 1;
                state.reset_task_cur(&ttd.needs_rescan, false);
                continue 'worker;
            };

            #[cfg(test)]
            let inject_panic = mem::replace(&mut state.test_panic_on_task, false);
            ttd.cond_signaled.store(true, Ordering::SeqCst);
            ttd.cond.notify_one();
            drop(state);

            #[cfg(test)]
            if inject_panic {
                panic!("injected mid-frame worker panic");
            }

            let mut sby;
            let stage: TaskType;
            loop {
                let flushed = i32::from(flush.load(Ordering::SeqCst));
                let mut error_0 = f_tt.error.fetch_or(flushed, Ordering::SeqCst) | flushed;
                // SAFETY: `tc` is exclusively owned by this worker thread.
                unsafe {
                    *(&raw mut (*tc).f) = f;
                }
                sby = task.sby;
                match task.type_0 {
                    DAV1D_TASK_TYPE_TILE_RECONSTRUCTION => {
                        let tile_idx = task.tile_idx as i32;
                        // SAFETY: `ts_0` belongs exclusively to this tile task while decoding;
                        // `f.sb_shift` and `ts_0.tiling.row_end` are immutable during decode.
                        let (ts_0, sb_shift, row_end) = unsafe {
                            let ts_0 = (*(&raw const (*f).ts)).add(task.tile_idx as usize);
                            *(&raw mut (*tc).ts) = ts_0;
                            let sb_shift = *(&raw const (*f).sb_shift);
                            *(&raw mut (*tc).by) = sby << sb_shift;
                            let row_end = *(&raw const (*ts_0).tiling.row_end);
                            (ts_0, sb_shift, row_end)
                        };
                        if error_0 == 0 {
                            // SAFETY: `tc` has initialized `f`, `ts`, and `by` for this sbrow.
                            error_0 = unsafe { dav1d_decode_tile_sbrow(tc) };
                        }
                        let progress = if error_0 != 0 { TILE_ERROR } else { 1 + sby };
                        f_tt.error.fetch_or(error_0, Ordering::SeqCst);
                        if ((sby + 1) << sb_shift) < row_end {
                            task.sby += 1;
                            // SAFETY: `task.tile_idx` is in bounds of `f.ts`.
                            let blocked = unsafe { check_tile(&task, f) };
                            // SAFETY: `ts_0.progress` is an `AtomicI32`.
                            unsafe {
                                (*(&raw const (*ts_0).progress)).store(progress, Ordering::SeqCst);
                            }
                            if !blocked {
                                reset_task_cur_async(ttd);
                                if !ttd.cond_signaled.swap(true, Ordering::SeqCst) {
                                    ttd.cond.notify_one();
                                }
                                continue;
                            } else {
                                add_pending(f_tt, task);
                                state = lock_unpoisoned(&ttd.state);
                                continue 'worker;
                            }
                        } else {
                            state = lock_unpoisoned(&ttd.state);
                            // SAFETY: `ts_0.progress` is an `AtomicI32`.
                            unsafe {
                                (*(&raw const (*ts_0).progress)).store(progress, Ordering::SeqCst);
                            }
                            state.reset_task_cur(&ttd.needs_rescan, true);
                            error_0 = f_tt.error.load(Ordering::SeqCst);
                            // SAFETY: `f.frame_hdr`, `f.out_cdf`, and `f.ts[update].cdf`
                            // are live and uniquely accessed here upon completing `update` tile.
                            unsafe {
                                let fh = &*(*(&raw const (*f).frame_hdr));
                                if fh.refresh_context != 0
                                    && f_tt.update_set.load(Ordering::Acquire)
                                    && i32::from(fh.tiling.update) == tile_idx
                                    && error_0 == 0
                                {
                                    let out_cdf = (*(&raw mut (*f).out_cdf))
                                        .as_cdf_mut()
                                        .expect("out_cdf is uniquely owned during frame decode");
                                    let update_ts =
                                        (*(&raw const (*f).ts)).add(usize::from(fh.tiling.update));
                                    dav1d_cdf_thread_update(
                                        fh,
                                        out_cdf,
                                        &*(&raw const (*update_ts).cdf),
                                    );
                                }
                            }
                            if f_tt.task_counter.fetch_sub(1, Ordering::SeqCst) - 1 == 0
                                && f_tt.done.load(Ordering::SeqCst)
                            {
                                error_0 = f_tt.error.load(Ordering::SeqCst);
                                // SAFETY: this is the final task of the frame and `ttd.state`
                                // is held, serializing `dav1d_decode_frame_exit` and `retval`.
                                unsafe {
                                    dav1d_decode_frame_exit(f, frame_error_code(error_0));
                                    *(&raw mut (*f).n_tile_data) = 0;
                                }
                                f_tt.cond.notify_one();
                            }
                            debug_assert!(
                                f_tt.task_counter.load(Ordering::SeqCst) >= 0,
                                "atomic_load(&f->task_thread.task_counter) >= 0"
                            );
                            if !ttd.cond_signaled.swap(true, Ordering::SeqCst) {
                                ttd.cond.notify_one();
                            }
                            continue 'worker;
                        }
                    }
                    DAV1D_TASK_TYPE_DEBLOCK_COLS => {
                        if f_tt.error.load(Ordering::SeqCst) == 0 {
                            // SAFETY: `filter_sbrow_deblock_cols` was initialized in `submit_frame`
                            // and operates on sbrow `sby` after its tiles completed.
                            unsafe {
                                (*(&raw const (*f).bd_fn.filter_sbrow_deblock_cols))
                                    .expect("non-null filter_sbrow_deblock_cols")(
                                    f, sby
                                );
                            }
                        }
                        // SAFETY: `f.frame_thread.deblock_progress` is an `AtomicI32`.
                        let blocked = unsafe {
                            ensure_progress(
                                f_tt,
                                &mut task,
                                DAV1D_TASK_TYPE_DEBLOCK_ROWS,
                                &*(&raw const (*f).frame_thread.deblock_progress),
                            )
                        };
                        if blocked {
                            state = lock_unpoisoned(&ttd.state);
                            continue 'worker;
                        }
                        stage = DAV1D_TASK_TYPE_DEBLOCK_ROWS;
                        break;
                    }
                    DAV1D_TASK_TYPE_DEBLOCK_ROWS
                    | DAV1D_TASK_TYPE_CDEF
                    | DAV1D_TASK_TYPE_SUPER_RESOLUTION
                    | DAV1D_TASK_TYPE_LOOP_RESTORATION
                    | DAV1D_TASK_TYPE_RECONSTRUCTION_PROGRESS => {
                        stage = task.type_0;
                        break;
                    }
                    other => unreachable!("unexpected dav1d task type {other}"),
                }
            }

            // SAFETY: `f.frame_hdr`, `f.seq_hdr`, `f.lf.restore_planes`, and `f.sbh` are
            // immutable during frame decode.
            let (has_deblock, has_cdef, has_resize, has_lr, sbh) = unsafe {
                let fh = &*(*(&raw const (*f).frame_hdr));
                let sh = &*(*(&raw const (*f).seq_hdr));
                (
                    fh.loopfilter.level_y[0] != 0 || fh.loopfilter.level_y[1] != 0,
                    sh.cdef != 0,
                    fh.width[0] != fh.width[1],
                    *(&raw const (*f).lf.restore_planes) != 0,
                    *(&raw const (*f).sbh),
                )
            };

            if stage <= DAV1D_TASK_TYPE_DEBLOCK_ROWS {
                if f_tt.error.load(Ordering::SeqCst) == 0 {
                    // SAFETY: `filter_sbrow_deblock_rows` operates on sbrow `sby`.
                    unsafe {
                        (*(&raw const (*f).bd_fn.filter_sbrow_deblock_rows))
                            .expect("non-null filter_sbrow_deblock_rows")(
                            f, sby
                        );
                    }
                }
                if has_deblock {
                    let error_0 = f_tt.error.load(Ordering::SeqCst);
                    // SAFETY: `deblock_progress` is an `AtomicI32`.
                    unsafe {
                        (*(&raw const (*f).frame_thread.deblock_progress)).store(
                            if error_0 != 0 { TILE_ERROR } else { sby + 1 },
                            Ordering::SeqCst,
                        );
                    }
                    reset_task_cur_async(ttd);
                    if !ttd.cond_signaled.swap(true, Ordering::SeqCst) {
                        ttd.cond.notify_one();
                    }
                } else if has_cdef || has_lr {
                    // SAFETY: `copy_lpf_progress` is immutable in length during frame decode.
                    let prev_ready = unsafe {
                        let prog = &*(&raw const (*f).frame_thread.copy_lpf_progress);
                        prog[(sby >> 5) as usize].fetch_or(1u32 << (sby & 31), Ordering::SeqCst);
                        if sby != 0 {
                            let prev = prog[((sby - 1) >> 5) as usize].load(Ordering::SeqCst);
                            (prev & (1u32 << ((sby - 1) & 31))) != 0
                        } else {
                            true
                        }
                    };
                    if !prev_ready {
                        task.type_0 = DAV1D_TASK_TYPE_CDEF;
                        task.deblock_progress = 0;
                        task.recon_progress = 0;
                        add_pending(f_tt, task);
                        state = lock_unpoisoned(&ttd.state);
                        continue 'worker;
                    }
                }
            }
            if stage <= DAV1D_TASK_TYPE_CDEF && has_cdef {
                if f_tt.error.load(Ordering::SeqCst) == 0 {
                    // SAFETY: `filter_sbrow_cdef` operates on sbrow `sby` with this worker's `tc`.
                    unsafe {
                        (*(&raw const (*f).bd_fn.filter_sbrow_cdef))
                            .expect("non-null filter_sbrow_cdef")(tc, sby);
                    }
                }
                reset_task_cur_async(ttd);
                if !ttd.cond_signaled.swap(true, Ordering::SeqCst) {
                    ttd.cond.notify_one();
                }
            }
            if stage <= DAV1D_TASK_TYPE_SUPER_RESOLUTION
                && has_resize
                && f_tt.error.load(Ordering::SeqCst) == 0
            {
                // SAFETY: `filter_sbrow_resize` operates on sbrow `sby`.
                unsafe {
                    (*(&raw const (*f).bd_fn.filter_sbrow_resize))
                        .expect("non-null filter_sbrow_resize")(f, sby);
                }
            }
            if stage <= DAV1D_TASK_TYPE_LOOP_RESTORATION
                && f_tt.error.load(Ordering::SeqCst) == 0
                && has_lr
            {
                // SAFETY: `filter_sbrow_lr` operates on sbrow `sby`.
                unsafe {
                    (*(&raw const (*f).bd_fn.filter_sbrow_lr)).expect("non-null filter_sbrow_lr")(
                        f, sby,
                    );
                }
            }

            // SAFETY: `frame_progress` is immutable in length during frame decode.
            let completed_sby = unsafe {
                let prog = &*(&raw const (*f).frame_thread.frame_progress);
                prog[(sby >> 5) as usize].fetch_or(1u32 << (sby & 31), Ordering::SeqCst);
                get_frame_progress(prog)
            };
            if completed_sby + 1 == sbh {
                f_tt.done.store(true, Ordering::SeqCst);
            }

            state = lock_unpoisoned(&ttd.state);
            let num_tasks = f_tt.task_counter.fetch_sub(1, Ordering::SeqCst) - 1;
            if num_tasks == 0 && f_tt.done.load(Ordering::SeqCst) {
                let error_0 = f_tt.error.load(Ordering::SeqCst);
                // SAFETY: this is the final task of the frame and `ttd.state` is held.
                unsafe {
                    dav1d_decode_frame_exit(f, frame_error_code(error_0));
                    *(&raw mut (*f).n_tile_data) = 0;
                }
                f_tt.cond.notify_one();
            }
            state.reset_task_cur(&ttd.needs_rescan, true);
            continue 'worker;
        }

        ttd.cond_signaled.store(false, Ordering::SeqCst);
        state.flushed_workers += 1;
        ttd.flushed_cond.notify_all();
        state = wait_unpoisoned(&ttd.cond, state);
        state.flushed_workers -= 1;
        state.reset_task_cur(&ttd.needs_rescan, false);
    }

    exit_guard.normal_exit = true;
    drop(state);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn scheduler_insert_orders_by_sby_type_and_tile_idx() {
        let mut state = SchedulerState::new();
        let needs_rescan = AtomicBool::new(false);
        let mk = |sby, type_0, tile_idx| Dav1dTask {
            type_0,
            sby,
            recon_progress: 0,
            deblock_progress: 0,
            tile_idx,
        };

        state.insert_task(
            mk(2, DAV1D_TASK_TYPE_TILE_RECONSTRUCTION, 3),
            &needs_rescan,
            false,
        );
        state.insert_task(mk(0, DAV1D_TASK_TYPE_DEBLOCK_COLS, 0), &needs_rescan, false);
        state.insert_task(
            mk(0, DAV1D_TASK_TYPE_TILE_RECONSTRUCTION, 2),
            &needs_rescan,
            false,
        );
        state.insert_task(
            mk(0, DAV1D_TASK_TYPE_TILE_RECONSTRUCTION, 0),
            &needs_rescan,
            false,
        );
        state.insert_task(
            mk(0, DAV1D_TASK_TYPE_TILE_RECONSTRUCTION, 1),
            &needs_rescan,
            false,
        );
        state.insert_task(mk(1, DAV1D_TASK_TYPE_CDEF, 0), &needs_rescan, false);

        let ordered: Vec<(i32, TaskType, u32)> = state
            .ready
            .iter()
            .map(|t| (t.sby, t.type_0, t.tile_idx))
            .collect();
        assert_eq!(
            ordered,
            vec![
                (0, DAV1D_TASK_TYPE_TILE_RECONSTRUCTION, 0),
                (0, DAV1D_TASK_TYPE_TILE_RECONSTRUCTION, 1),
                (0, DAV1D_TASK_TYPE_TILE_RECONSTRUCTION, 2),
                (0, DAV1D_TASK_TYPE_DEBLOCK_COLS, 0),
                (1, DAV1D_TASK_TYPE_CDEF, 0),
                (2, DAV1D_TASK_TYPE_TILE_RECONSTRUCTION, 3),
            ]
        );
        assert_eq!(state.scan_cursor, 0);

        // When flushed, inserts are ignored without modifying the queue.
        state.insert_task(
            mk(0, DAV1D_TASK_TYPE_TILE_RECONSTRUCTION, 9),
            &needs_rescan,
            true,
        );
        assert_eq!(state.ready.len(), 6);
    }

    #[test]
    fn needs_rescan_wakeup_resets_exhausted_cursor_under_contention() {
        let ttd = Arc::new(TaskThreadData {
            state: Mutex::new(SchedulerState::new()),
            cond: Condvar::new(),
            flushed_cond: Condvar::new(),
            delayed_fg_cond: Condvar::new(),
            needs_rescan: AtomicBool::new(false),
            cond_signaled: AtomicBool::new(false),
            delayed_fg_progress: [AtomicI32::new(0), AtomicI32::new(0)],
            // SAFETY: zero-initialized plain POD union.
            delayed_fg_tables: core::cell::UnsafeCell::new(unsafe { mem::zeroed() }),
        });

        let ready_flag = Arc::new(AtomicBool::new(false));
        let completed = Arc::new(AtomicBool::new(false));

        {
            let mut st = lock_unpoisoned(&ttd.state);
            st.ready.push(Dav1dTask {
                type_0: DAV1D_TASK_TYPE_DEBLOCK_COLS,
                sby: 0,
                recon_progress: 1,
                deblock_progress: 0,
                tile_idx: 0,
            });
            // Simulate a worker that scanned the queue before dependencies were ready.
            st.scan_cursor = st.ready.len();
        }

        let ttd_w = Arc::clone(&ttd);
        let ready_w = Arc::clone(&ready_flag);
        let completed_w = Arc::clone(&completed);
        let waiter = std::thread::spawn(move || {
            let mut st = lock_unpoisoned(&ttd_w.state);
            loop {
                while st.scan_cursor < st.ready.len() {
                    if ready_w.load(Ordering::SeqCst) {
                        let idx = st.scan_cursor;
                        let _ = st.ready.remove(idx);
                        completed_w.store(true, Ordering::SeqCst);
                        return;
                    }
                    st.scan_cursor += 1;
                }
                if st.reset_task_cur(&ttd_w.needs_rescan, false) {
                    continue;
                }
                ttd_w.cond_signaled.store(false, Ordering::SeqCst);
                if st.reset_task_cur(&ttd_w.needs_rescan, false) {
                    continue;
                }
                st = wait_unpoisoned(&ttd_w.cond, st);
                st.reset_task_cur(&ttd_w.needs_rescan, false);
            }
        });

        // Yield so the waiter reaches the exhausted sleep path, then publish progress
        // asynchronously via `reset_task_cur_async` + `cond_signaled`.
        for _ in 0..4 {
            std::thread::yield_now();
        }
        ready_flag.store(true, Ordering::SeqCst);
        reset_task_cur_async(&ttd);
        // Acquire lock before final notify to guarantee the waiter observes the signal
        // even if it was right between `cond_signaled = false` and `cond.wait`.
        {
            let _st = lock_unpoisoned(&ttd.state);
            ttd.cond.notify_one();
        }

        waiter.join().unwrap();
        assert!(completed.load(Ordering::SeqCst));
        assert!(lock_unpoisoned(&ttd.state).ready.is_empty());
    }

    #[test]
    fn get_frame_progress_counts_contiguous_completed_superblock_rows() {
        let words = [
            AtomicU32::new(u32::MAX),
            AtomicU32::new(0b0001_0111),
            AtomicU32::new(0),
        ];
        // Word 0 has bits 0..32 set; word 1 has bits 0, 1, 2 set (bit 3 clear) => sby 34.
        assert_eq!(get_frame_progress(&words), 34);

        let empty = [AtomicU32::new(0)];
        assert_eq!(get_frame_progress(&empty), -1);

        let full = [AtomicU32::new(u32::MAX)];
        assert_eq!(get_frame_progress(&full), 31);
    }
}
