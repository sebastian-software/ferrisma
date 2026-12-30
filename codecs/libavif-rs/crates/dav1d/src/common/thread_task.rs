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

use core::ptr;
use core::sync::atomic::Ordering;

use crate::b16::fg_apply_tmpl::{dav1d_apply_grain_row_16bpc, dav1d_prep_grain_16bpc};
use crate::b8::fg_apply_tmpl::{dav1d_apply_grain_row_8bpc, dav1d_prep_grain_8bpc};
use crate::common::cdf::dav1d_cdf_thread_update;
use crate::common::decode::{dav1d_decode_frame_exit, dav1d_decode_tile_sbrow};
use crate::platform::{
    pthread_cond_signal, pthread_cond_wait, pthread_mutex_lock, pthread_mutex_unlock, realloc,
};
use crate::types::*;
use libc::{abort, memset};

#[inline]
fn ctz(mask: u32) -> i32 {
    mask.trailing_zeros() as i32
}

#[inline]
unsafe fn dav1d_set_thread_name(name: *const core::ffi::c_char) {
    crate::platform::set_thread_name(name);
}

/// Resets the worker scan cursor back to `f.task_thread.task_head` under `ttd.lock`
/// when `force` is set or an asynchronous progress update set `needs_rescan`.
/// Returns `true` if there are queued tasks ready to be rescanned.
#[inline]
unsafe fn reset_task_cur(c: *const Dav1dContext, ttd: *mut TaskThreadData, force: bool) -> bool {
    let requested = (*ttd).needs_rescan.swap(false, Ordering::SeqCst);
    if !force && !requested {
        return false;
    }
    let f = (*c).fc;
    if !(*ttd).scan_exhausted && (*f).task_thread.task_cur_prev.is_null() {
        return false;
    }
    (*f).task_thread.task_cur_prev = ptr::null_mut();
    (*ttd).scan_exhausted = (*f).task_thread.task_head.is_null();
    !(*ttd).scan_exhausted
}

/// Requests a worker rescan without holding `ttd.lock` after advancing tile,
/// deblock, or CDEF progress.
#[inline]
unsafe fn reset_task_cur_async(ttd: *mut TaskThreadData) {
    (*ttd).needs_rescan.store(true, Ordering::SeqCst);
}

unsafe fn insert_tasks_between(
    f: *mut Dav1dFrameContext,
    first: *mut Dav1dTask,
    last: *mut Dav1dTask,
    a: *mut Dav1dTask,
    b: *mut Dav1dTask,
) {
    let ttd: *mut TaskThreadData = (*f).task_thread.ttd;
    if crate::platform::atomic_load_seqcst((*(*f).c).flush) != 0 {
        return;
    }
    if !(a.is_null() || (*a).next == b) {
        crate::platform::assertion(
            c"insert_tasks_between".as_ptr(),
            c"thread_task.c".as_ptr(),
            105,
            c"!a || a->next == b".as_ptr(),
        );
    }
    if a.is_null() {
        (*f).task_thread.task_head = first;
    } else {
        (*a).next = first;
    }
    if b.is_null() {
        (*f).task_thread.task_tail = last;
    }
    (*last).next = b;
    reset_task_cur((*f).c, ttd, true);
}

unsafe fn insert_tasks(f: *mut Dav1dFrameContext, first: *mut Dav1dTask, last: *mut Dav1dTask) {
    let mut t_ptr = (*f).task_thread.task_head;
    let mut prev_t: *mut Dav1dTask = ptr::null_mut();
    while !t_ptr.is_null() {
        if (*first).sby < (*t_ptr).sby {
            insert_tasks_between(f, first, last, prev_t, t_ptr);
            return;
        }
        if (*first).sby == (*t_ptr).sby {
            if (*first).type_0 < (*t_ptr).type_0 {
                insert_tasks_between(f, first, last, prev_t, t_ptr);
                return;
            }
            if (*first).type_0 == (*t_ptr).type_0 {
                if (*first).type_0 != DAV1D_TASK_TYPE_TILE_RECONSTRUCTION {
                    crate::platform::assertion(
                        c"insert_tasks".as_ptr(),
                        c"thread_task.c".as_ptr(),
                        155,
                        c"first->type == DAV1D_TASK_TYPE_TILE_RECONSTRUCTION".as_ptr(),
                    );
                }
                let t_tile_idx = first.offset_from((*f).task_thread.tile_tasks) as i32;
                let p_tile_idx = t_ptr.offset_from((*f).task_thread.tile_tasks) as i32;
                if t_tile_idx == p_tile_idx {
                    crate::platform::assertion(
                        c"insert_tasks".as_ptr(),
                        c"thread_task.c".as_ptr(),
                        161,
                        c"t_tile_idx != p_tile_idx".as_ptr(),
                    );
                }
                if t_tile_idx < p_tile_idx {
                    insert_tasks_between(f, first, last, prev_t, t_ptr);
                    return;
                }
            }
        }
        prev_t = t_ptr;
        t_ptr = (*t_ptr).next;
    }
    insert_tasks_between(f, first, last, prev_t, ptr::null_mut());
}

#[inline]
unsafe fn insert_task(f: *mut Dav1dFrameContext, t: *mut Dav1dTask) {
    insert_tasks(f, t, t);
}

#[inline]
unsafe fn add_pending(f: *mut Dav1dFrameContext, t: *mut Dav1dTask) {
    pthread_mutex_lock(&raw mut (*f).task_thread.pending_tasks.lock);
    (*t).next = ptr::null_mut();
    if (*f).task_thread.pending_tasks.head.is_null() {
        (*f).task_thread.pending_tasks.head = t;
    } else {
        (*(*f).task_thread.pending_tasks.tail).next = t;
    }
    (*f).task_thread.pending_tasks.tail = t;
    crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.pending_tasks.merge, 1);
    pthread_mutex_unlock(&raw mut (*f).task_thread.pending_tasks.lock);
}

#[inline]
unsafe fn merge_pending_frame(f: *mut Dav1dFrameContext) -> i32 {
    let merge: i32 =
        crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.pending_tasks.merge);
    if merge != 0 {
        pthread_mutex_lock(&raw mut (*f).task_thread.pending_tasks.lock);
        let mut t = (*f).task_thread.pending_tasks.head;
        (*f).task_thread.pending_tasks.head = ptr::null_mut();
        (*f).task_thread.pending_tasks.tail = ptr::null_mut();
        crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.pending_tasks.merge, 0);
        pthread_mutex_unlock(&raw mut (*f).task_thread.pending_tasks.lock);
        while !t.is_null() {
            let tmp = (*t).next;
            insert_task(f, t);
            t = tmp;
        }
    }
    merge
}

unsafe fn create_filter_sbrow(f: *mut Dav1dFrameContext, res_t: *mut *mut Dav1dTask) -> i32 {
    let has_deblock = (*(*f).frame_hdr).loopfilter.level_y[0] != 0
        || (*(*f).frame_hdr).loopfilter.level_y[1] != 0;
    let has_cdef = (*(*f).seq_hdr).cdef != 0;
    let has_resize = (*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1];
    let has_lr = (*f).lf.restore_planes != 0;
    let mut tasks = (*f).task_thread.tasks;
    let num_tasks = (*f).sbh;
    if num_tasks > (*f).task_thread.num_tasks {
        let size = core::mem::size_of::<Dav1dTask>().wrapping_mul(num_tasks as usize);
        tasks = realloc((*f).task_thread.tasks.cast(), size).cast::<Dav1dTask>();
        if tasks.is_null() {
            return -1;
        }
        memset(tasks.cast(), 0, size);
        (*f).task_thread.tasks = tasks;
        (*f).task_thread.num_tasks = num_tasks;
    }
    let prog_sz = ((*f).sbh + 31 & !31) >> 5;
    if prog_sz > (*f).frame_thread.prog_sz {
        let prog = realloc(
            (*f).frame_thread.frame_progress.cast(),
            ((2 * prog_sz) as usize).wrapping_mul(core::mem::size_of::<atomic_uint>()),
        )
        .cast::<atomic_uint>();
        if prog.is_null() {
            return -1;
        }
        (*f).frame_thread.frame_progress = prog;
        (*f).frame_thread.copy_lpf_progress = prog.offset(prog_sz as isize);
    }
    (*f).frame_thread.prog_sz = prog_sz;
    memset(
        (*f).frame_thread.frame_progress.cast(),
        0,
        (prog_sz as usize).wrapping_mul(core::mem::size_of::<atomic_uint>()),
    );
    memset(
        (*f).frame_thread.copy_lpf_progress.cast(),
        0,
        (prog_sz as usize).wrapping_mul(core::mem::size_of::<atomic_uint>()),
    );
    crate::platform::atomic_store_seqcst(&raw mut (*f).frame_thread.deblock_progress, 0);
    (*f).frame_thread.next_tile_row = 0;

    let t = tasks;
    (*t).sby = 0;
    (*t).recon_progress = 1;
    (*t).deblock_progress = 0;
    (*t).type_0 = if has_deblock {
        DAV1D_TASK_TYPE_DEBLOCK_COLS
    } else if has_cdef || has_lr {
        DAV1D_TASK_TYPE_DEBLOCK_ROWS
    } else if has_resize {
        DAV1D_TASK_TYPE_SUPER_RESOLUTION
    } else {
        DAV1D_TASK_TYPE_RECONSTRUCTION_PROGRESS
    };
    *res_t = t;
    0
}

pub unsafe fn dav1d_task_create_tile_sbrow(f: *mut Dav1dFrameContext) -> i32 {
    let mut tasks = (*f).task_thread.tile_tasks;
    let n_tasks = (*(*f).frame_hdr).tiling.cols as i32 * (*(*f).frame_hdr).tiling.rows as i32;
    if n_tasks > (*f).task_thread.num_tile_tasks {
        let size = core::mem::size_of::<Dav1dTask>().wrapping_mul(n_tasks as usize);
        tasks = realloc((*f).task_thread.tile_tasks.cast(), size).cast::<Dav1dTask>();
        if tasks.is_null() {
            return -libc::ENOMEM;
        }
        memset(tasks.cast(), 0, size);
        (*f).task_thread.tile_tasks = tasks;
        (*f).task_thread.num_tile_tasks = n_tasks;
    }
    let mut pf_t: *mut Dav1dTask = ptr::null_mut();
    if create_filter_sbrow(f, &raw mut pf_t) != 0 {
        return -libc::ENOMEM;
    }
    let mut prev_t: *mut Dav1dTask = ptr::null_mut();
    for tile_idx in 0..n_tasks {
        let ts = (*f).ts.offset(tile_idx as isize);
        let t = tasks.offset(tile_idx as isize);
        (*t).sby = (*ts).tiling.row_start >> (*f).sb_shift;
        if !pf_t.is_null() && (*t).sby != 0 {
            (*prev_t).next = pf_t;
            prev_t = pf_t;
            pf_t = ptr::null_mut();
        }
        (*t).recon_progress = 0;
        (*t).deblock_progress = 0;
        (*t).type_0 = DAV1D_TASK_TYPE_TILE_RECONSTRUCTION;
        if !prev_t.is_null() {
            (*prev_t).next = t;
        }
        prev_t = t;
    }
    if !pf_t.is_null() {
        (*prev_t).next = pf_t;
        prev_t = pf_t;
    }
    (*prev_t).next = ptr::null_mut();
    crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.done, 0);
    pthread_mutex_lock(&raw mut (*f).task_thread.pending_tasks.lock);
    if !(*f).task_thread.pending_tasks.head.is_null() {
        crate::platform::assertion(
            c"dav1d_task_create_tile_sbrow".as_ptr(),
            c"thread_task.c".as_ptr(),
            332,
            c"f->task_thread.pending_tasks.head == NULL".as_ptr(),
        );
    }
    (*f).task_thread.pending_tasks.head = (*f).task_thread.tile_tasks;
    (*f).task_thread.pending_tasks.tail = prev_t;
    crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.pending_tasks.merge, 1);
    pthread_mutex_unlock(&raw mut (*f).task_thread.pending_tasks.lock);
    0
}

pub unsafe fn dav1d_task_delayed_fg(
    c: *mut Dav1dContext,
    out: *mut Dav1dPicture,
    in_0: *const Dav1dPicture,
) {
    let ttd: *mut TaskThreadData = &raw mut (*c).task_thread;
    (*ttd).delayed_fg.in_0 = in_0;
    (*ttd).delayed_fg.out = out;
    (*ttd).delayed_fg.type_0 = DAV1D_TASK_TYPE_FG_PREP;
    (*ttd).delayed_fg.progress[0] = 0;
    (*ttd).delayed_fg.progress[1] = 0;
    pthread_mutex_lock(&raw mut (*ttd).lock);
    (*ttd).delayed_fg.exec = 1;
    (*ttd).delayed_fg.finished = 0;
    pthread_cond_signal(&raw mut (*ttd).cond);
    while (*ttd).delayed_fg.finished == 0 {
        pthread_cond_wait(&raw mut (*ttd).delayed_fg.cond, &raw mut (*ttd).lock);
    }
    pthread_mutex_unlock(&raw mut (*ttd).lock);
}

#[inline]
unsafe fn ensure_progress(
    ttd: *mut TaskThreadData,
    f: *mut Dav1dFrameContext,
    t: *mut Dav1dTask,
    type_0: TaskType,
    state: *mut atomic_int,
    target: *mut i32,
) -> bool {
    let p1 = crate::platform::atomic_load_seqcst(state);
    if p1 < (*t).sby {
        (*t).type_0 = type_0;
        (*t).deblock_progress = 0;
        (*t).recon_progress = 0;
        *target = (*t).sby;
        add_pending(f, t);
        pthread_mutex_lock(&raw mut (*ttd).lock);
        return true;
    }
    false
}

#[inline]
unsafe fn check_tile(t: *mut Dav1dTask, f: *mut Dav1dFrameContext) -> bool {
    let tile_idx = t.offset_from((*f).task_thread.tile_tasks) as i32;
    let ts = (*f).ts.offset(tile_idx as isize);
    let p1 = crate::platform::atomic_load_seqcst(&raw mut (*ts).progress);
    if p1 < (*t).sby {
        return true;
    }
    let error = i32::from(p1 == TILE_ERROR);
    crate::platform::atomic_or_seqcst(&raw mut (*f).task_thread.error, error);
    false
}

#[inline]
unsafe fn get_frame_progress(f: *const Dav1dFrameContext) -> i32 {
    let mut idx = 0i32;
    let mut prog;
    loop {
        let state = (*f).frame_thread.frame_progress.offset(idx as isize);
        let val = !crate::platform::atomic_load_seqcst(state);
        prog = if val != 0 { ctz(val) } else { 32 };
        if prog != 32 {
            break;
        }
        prog = 0;
        idx += 1;
        if idx >= (*f).frame_thread.prog_sz {
            break;
        }
    }
    ((idx << 5) | prog) - 1
}

#[inline]
unsafe fn delayed_fg_task(c: *const Dav1dContext, ttd: *mut TaskThreadData) {
    let in_0: *const Dav1dPicture = (*ttd).delayed_fg.in_0;
    let out: *mut Dav1dPicture = (*ttd).delayed_fg.out;
    let off = if (*out).p.bpc != 8 {
        ((*out).p.bpc >> 1) - 4
    } else {
        0
    };
    match (*ttd).delayed_fg.type_0 {
        DAV1D_TASK_TYPE_FG_PREP => {
            (*ttd).delayed_fg.exec = 0;
            if crate::platform::atomic_load_seqcst(&raw mut (*ttd).cond_signaled) != 0 {
                pthread_cond_signal(&raw mut (*ttd).cond);
            }
            pthread_mutex_unlock(&raw mut (*ttd).lock);
            match (*out).p.bpc {
                8 => {
                    dav1d_prep_grain_8bpc(
                        &(*((*c).dsp).as_ptr().offset(0)).b8.fg,
                        out,
                        in_0,
                        ((*ttd).delayed_fg.c2rust_unnamed.c2rust_unnamed.scaling_8bpc).as_mut_ptr(),
                        ((*ttd)
                            .delayed_fg
                            .c2rust_unnamed
                            .c2rust_unnamed
                            .grain_lut_8bpc)
                            .as_mut_ptr(),
                    );
                }
                10 | 12 => {
                    dav1d_prep_grain_16bpc(
                        &(*((*c).dsp).as_ptr().offset(off as isize)).b16.fg,
                        out,
                        in_0,
                        ((*ttd)
                            .delayed_fg
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .scaling_16bpc)
                            .as_mut_ptr(),
                        ((*ttd)
                            .delayed_fg
                            .c2rust_unnamed
                            .c2rust_unnamed_0
                            .grain_lut_16bpc)
                            .as_mut_ptr(),
                    );
                }
                _ => abort(),
            }
            (*ttd).delayed_fg.type_0 = DAV1D_TASK_TYPE_FG_APPLY;
            pthread_mutex_lock(&raw mut (*ttd).lock);
            (*ttd).delayed_fg.exec = 1;
        }
        DAV1D_TASK_TYPE_FG_APPLY => {}
        _ => abort(),
    }
    let mut row = crate::platform::atomic_xadd_seqcst(&raw mut (*ttd).delayed_fg.progress[0], 1);
    pthread_mutex_unlock(&raw mut (*ttd).lock);
    let mut progmax = ((*out).p.h + FG_BLOCK_SIZE - 1) / FG_BLOCK_SIZE;
    while row < progmax {
        if row + 1 < progmax {
            pthread_cond_signal(&raw mut (*ttd).cond);
        } else {
            pthread_mutex_lock(&raw mut (*ttd).lock);
            (*ttd).delayed_fg.exec = 0;
            pthread_mutex_unlock(&raw mut (*ttd).lock);
        }
        match (*out).p.bpc {
            8 => {
                dav1d_apply_grain_row_8bpc(
                    &(*((*c).dsp).as_ptr().offset(0)).b8.fg,
                    out,
                    in_0,
                    ((*ttd).delayed_fg.c2rust_unnamed.c2rust_unnamed.scaling_8bpc).as_mut_ptr(),
                    ((*ttd)
                        .delayed_fg
                        .c2rust_unnamed
                        .c2rust_unnamed
                        .grain_lut_8bpc)
                        .as_mut_ptr(),
                    row,
                );
            }
            10 | 12 => {
                dav1d_apply_grain_row_16bpc(
                    &(*((*c).dsp).as_ptr().offset(off as isize)).b16.fg,
                    out,
                    in_0,
                    ((*ttd)
                        .delayed_fg
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .scaling_16bpc)
                        .as_mut_ptr(),
                    ((*ttd)
                        .delayed_fg
                        .c2rust_unnamed
                        .c2rust_unnamed_0
                        .grain_lut_16bpc)
                        .as_mut_ptr(),
                    row,
                );
            }
            _ => abort(),
        }
        row = crate::platform::atomic_xadd_seqcst(&raw mut (*ttd).delayed_fg.progress[0], 1);
        crate::platform::atomic_xadd_seqcst(&raw mut (*ttd).delayed_fg.progress[1], 1);
    }
    pthread_mutex_lock(&raw mut (*ttd).lock);
    (*ttd).delayed_fg.exec = 0;
    let done = crate::platform::atomic_xadd_seqcst(&raw mut (*ttd).delayed_fg.progress[1], 1) + 1;
    progmax = crate::platform::atomic_load_seqcst(&raw mut (*ttd).delayed_fg.progress[0]);
    if done >= progmax {
        (*ttd).delayed_fg.finished = 1;
        pthread_cond_signal(&raw mut (*ttd).delayed_fg.cond);
    }
}

pub unsafe extern "C" fn dav1d_worker_task(data: *mut core::ffi::c_void) -> *mut core::ffi::c_void {
    let tc = data as *mut Dav1dTaskContext;
    let c: *const Dav1dContext = (*tc).c;
    let ttd: *mut TaskThreadData = (*tc).task_thread.ttd;
    dav1d_set_thread_name(c"dav1d-worker".as_ptr());
    pthread_mutex_lock(&raw mut (*ttd).lock);
    'worker: while (*tc).task_thread.die == 0 {
        if crate::platform::atomic_load_seqcst((*c).flush) == 0 {
            let f = (*c).fc;
            merge_pending_frame(f);
            if (*ttd).delayed_fg.exec != 0 {
                delayed_fg_task(c, ttd);
                continue 'worker;
            }

            let mut t: *mut Dav1dTask = ptr::null_mut();
            let mut prev_t: *mut Dav1dTask = ptr::null_mut();
            if !(*ttd).scan_exhausted {
                prev_t = (*f).task_thread.task_cur_prev;
                let mut cur = if !prev_t.is_null() {
                    (*prev_t).next
                } else {
                    (*f).task_thread.task_head
                };
                while !cur.is_null() {
                    if (*cur).type_0 == DAV1D_TASK_TYPE_TILE_RECONSTRUCTION {
                        if !check_tile(cur, f) {
                            t = cur;
                            break;
                        }
                    } else if (*cur).recon_progress != 0 {
                        let error =
                            crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.error);
                        if !(crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.done)
                            == 0
                            || error != 0)
                        {
                            crate::platform::assertion(
                                c"dav1d_worker_task".as_ptr(),
                                c"thread_task.c".as_ptr(),
                                618,
                                c"!atomic_load(&f->task_thread.done) || error".as_ptr(),
                            );
                        }
                        let cols = (*(*f).frame_hdr).tiling.cols as i32;
                        let tile_row_base = cols * (*f).frame_thread.next_tile_row;
                        let mut ready = true;
                        for tc_0 in 0..cols {
                            let ts = (*f).ts.offset((tile_row_base + tc_0) as isize);
                            let p2 = crate::platform::atomic_load_seqcst(&raw mut (*ts).progress);
                            if p2 < (*cur).recon_progress {
                                ready = false;
                                break;
                            }
                            crate::platform::atomic_or_seqcst(
                                &raw mut (*f).task_thread.error,
                                i32::from(p2 == TILE_ERROR),
                            );
                        }
                        if ready {
                            if (*cur).sby + 1 < (*f).sbh {
                                let next_t = cur.offset(1);
                                *next_t = *cur;
                                (*next_t).sby += 1;
                                let ntr = (*f).frame_thread.next_tile_row + 1;
                                let start =
                                    (*(*f).frame_hdr).tiling.row_start_sb[ntr as usize] as i32;
                                if (*next_t).sby == start {
                                    (*f).frame_thread.next_tile_row = ntr;
                                }
                                (*next_t).recon_progress = (*next_t).sby + 1;
                                insert_task(f, next_t);
                            }
                            t = cur;
                            break;
                        }
                    } else if (*cur).type_0 == DAV1D_TASK_TYPE_CDEF {
                        let prog = (*f).frame_thread.copy_lpf_progress;
                        let p1 = crate::platform::atomic_load_seqcst(
                            prog.offset((((*cur).sby - 1) >> 5) as isize),
                        );
                        if p1 & (1u32 << (((*cur).sby - 1) & 31)) != 0 {
                            t = cur;
                            break;
                        }
                    } else {
                        if (*cur).deblock_progress == 0 {
                            crate::platform::assertion(
                                c"dav1d_worker_task".as_ptr(),
                                c"thread_task.c".as_ptr(),
                                652,
                                c"t->deblock_progress".as_ptr(),
                            );
                        }
                        let p1 = crate::platform::atomic_load_seqcst(
                            &raw mut (*f).frame_thread.deblock_progress,
                        );
                        if p1 >= (*cur).deblock_progress {
                            crate::platform::atomic_or_seqcst(
                                &raw mut (*f).task_thread.error,
                                i32::from(p1 == TILE_ERROR),
                            );
                            t = cur;
                            break;
                        }
                    }
                    prev_t = cur;
                    cur = (*cur).next;
                    (*f).task_thread.task_cur_prev = prev_t;
                }
                if t.is_null() {
                    (*ttd).scan_exhausted = true;
                }
            }

            if t.is_null() {
                if reset_task_cur(c, ttd, false) {
                    continue 'worker;
                }
                if merge_pending_frame(f) != 0 {
                    continue 'worker;
                }
            } else {
                if !prev_t.is_null() {
                    (*prev_t).next = (*t).next;
                } else {
                    (*f).task_thread.task_head = (*t).next;
                }
                if (*t).next.is_null() {
                    (*f).task_thread.task_tail = prev_t;
                }
                if (*f).task_thread.task_head.is_null() {
                    (*ttd).scan_exhausted = true;
                }
                (*t).next = ptr::null_mut();
                crate::platform::atomic_store_seqcst(&raw mut (*ttd).cond_signaled, 1);
                pthread_cond_signal(&raw mut (*ttd).cond);
                pthread_mutex_unlock(&raw mut (*ttd).lock);

                let mut sby;
                let stage: u32;
                loop {
                    let flush = crate::platform::atomic_load_seqcst((*c).flush);
                    let mut error_0 =
                        crate::platform::atomic_or_seqcst(&raw mut (*f).task_thread.error, flush)
                            | flush;
                    (*tc).f = f;
                    sby = (*t).sby;
                    match (*t).type_0 {
                        DAV1D_TASK_TYPE_TILE_RECONSTRUCTION => {
                            let tile_idx = t.offset_from((*f).task_thread.tile_tasks) as i32;
                            let ts_0 = (*f).ts.offset(tile_idx as isize);
                            (*tc).ts = ts_0;
                            (*tc).by = sby << (*f).sb_shift;
                            if error_0 == 0 {
                                error_0 = dav1d_decode_tile_sbrow(tc);
                            }
                            let progress = if error_0 != 0 { TILE_ERROR } else { 1 + sby };
                            crate::platform::atomic_or_seqcst(
                                &raw mut (*f).task_thread.error,
                                error_0,
                            );
                            if ((sby + 1) << (*f).sb_shift) < (*ts_0).tiling.row_end {
                                (*t).sby += 1;
                                if !check_tile(t, f) {
                                    crate::platform::atomic_store_seqcst(
                                        &raw mut (*ts_0).progress,
                                        progress,
                                    );
                                    reset_task_cur_async(ttd);
                                    if crate::platform::atomic_or_seqcst(
                                        &raw mut (*ttd).cond_signaled,
                                        1,
                                    ) == 0
                                    {
                                        pthread_cond_signal(&raw mut (*ttd).cond);
                                    }
                                    continue;
                                } else {
                                    crate::platform::atomic_store_seqcst(
                                        &raw mut (*ts_0).progress,
                                        progress,
                                    );
                                    add_pending(f, t);
                                    pthread_mutex_lock(&raw mut (*ttd).lock);
                                    continue 'worker;
                                }
                            } else {
                                pthread_mutex_lock(&raw mut (*ttd).lock);
                                crate::platform::atomic_store_seqcst(
                                    &raw mut (*ts_0).progress,
                                    progress,
                                );
                                reset_task_cur(c, ttd, true);
                                error_0 = crate::platform::atomic_load_seqcst(
                                    &raw mut (*f).task_thread.error,
                                );
                                if (*(*f).frame_hdr).refresh_context != 0
                                    && (*f).task_thread.update_set != 0
                                    && (*(*f).frame_hdr).tiling.update as i32 == tile_idx
                                    && error_0 == 0
                                {
                                    let out_cdf = (*f)
                                        .out_cdf
                                        .as_cdf_mut()
                                        .expect("out_cdf is uniquely owned during frame decode");
                                    dav1d_cdf_thread_update(
                                        &*(*f).frame_hdr,
                                        out_cdf,
                                        &(*(*f)
                                            .ts
                                            .offset((*(*f).frame_hdr).tiling.update as isize))
                                        .cdf,
                                    );
                                }
                                if crate::platform::atomic_xsub_seqcst(
                                    &raw mut (*f).task_thread.task_counter,
                                    1,
                                ) - 1
                                    == 0
                                    && crate::platform::atomic_load_seqcst(
                                        &raw mut (*f).task_thread.done,
                                    ) != 0
                                {
                                    error_0 = crate::platform::atomic_load_seqcst(
                                        &raw mut (*f).task_thread.error,
                                    );
                                    dav1d_decode_frame_exit(
                                        f,
                                        if error_0 == 1 {
                                            -22
                                        } else if error_0 != 0 {
                                            -12
                                        } else {
                                            0
                                        },
                                    );
                                    (*f).n_tile_data = 0;
                                    pthread_cond_signal(&raw mut (*f).task_thread.cond);
                                }
                                if crate::platform::atomic_load_seqcst(
                                    &raw mut (*f).task_thread.task_counter,
                                ) < 0
                                {
                                    crate::platform::assertion(
                                        c"dav1d_worker_task".as_ptr(),
                                        c"thread_task.c".as_ptr(),
                                        787,
                                        c"atomic_load(&f->task_thread.task_counter) >= 0".as_ptr(),
                                    );
                                }
                                if crate::platform::atomic_or_seqcst(
                                    &raw mut (*ttd).cond_signaled,
                                    1,
                                ) == 0
                                {
                                    pthread_cond_signal(&raw mut (*ttd).cond);
                                }
                                continue 'worker;
                            }
                        }
                        DAV1D_TASK_TYPE_DEBLOCK_COLS => {
                            if crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.error)
                                == 0
                            {
                                ((*f).bd_fn.filter_sbrow_deblock_cols)
                                    .expect("non-null function pointer")(
                                    f, sby
                                );
                            }
                            if ensure_progress(
                                ttd,
                                f,
                                t,
                                DAV1D_TASK_TYPE_DEBLOCK_ROWS,
                                &raw mut (*f).frame_thread.deblock_progress,
                                &raw mut (*t).deblock_progress,
                            ) {
                                continue 'worker;
                            }
                            stage = DAV1D_TASK_TYPE_DEBLOCK_ROWS;
                            break;
                        }
                        DAV1D_TASK_TYPE_DEBLOCK_ROWS
                        | DAV1D_TASK_TYPE_CDEF
                        | DAV1D_TASK_TYPE_SUPER_RESOLUTION
                        | 9
                        | DAV1D_TASK_TYPE_RECONSTRUCTION_PROGRESS => {
                            stage = (*t).type_0;
                            break;
                        }
                        _ => abort(),
                    }
                }

                if stage <= DAV1D_TASK_TYPE_DEBLOCK_ROWS {
                    if crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.error) == 0 {
                        ((*f).bd_fn.filter_sbrow_deblock_rows).expect("non-null function pointer")(
                            f, sby,
                        );
                    }
                    if (*(*f).frame_hdr).loopfilter.level_y[0] != 0
                        || (*(*f).frame_hdr).loopfilter.level_y[1] != 0
                    {
                        let error_0 =
                            crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.error);
                        crate::platform::atomic_store_seqcst(
                            &raw mut (*f).frame_thread.deblock_progress,
                            if error_0 != 0 { TILE_ERROR } else { sby + 1 },
                        );
                        reset_task_cur_async(ttd);
                        if crate::platform::atomic_or_seqcst(&raw mut (*ttd).cond_signaled, 1) == 0
                        {
                            pthread_cond_signal(&raw mut (*ttd).cond);
                        }
                    } else if (*(*f).seq_hdr).cdef != 0 || (*f).lf.restore_planes != 0 {
                        crate::platform::atomic_or_seqcst(
                            (*f).frame_thread
                                .copy_lpf_progress
                                .offset((sby >> 5) as isize),
                            1u32 << (sby & 31),
                        );
                        if sby != 0 {
                            let prog_1 = crate::platform::atomic_load_seqcst(
                                (*f).frame_thread
                                    .copy_lpf_progress
                                    .offset(((sby - 1) >> 5) as isize),
                            );
                            if !prog_1 & (1u32 << ((sby - 1) & 31)) != 0 {
                                (*t).type_0 = DAV1D_TASK_TYPE_CDEF;
                                (*t).deblock_progress = 0;
                                (*t).recon_progress = 0;
                                add_pending(f, t);
                                pthread_mutex_lock(&raw mut (*ttd).lock);
                                continue 'worker;
                            }
                        }
                    }
                }
                if stage <= DAV1D_TASK_TYPE_CDEF && (*(*f).seq_hdr).cdef != 0 {
                    if crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.error) == 0 {
                        ((*f).bd_fn.filter_sbrow_cdef).expect("non-null function pointer")(tc, sby);
                    }
                    reset_task_cur_async(ttd);
                    if crate::platform::atomic_or_seqcst(&raw mut (*ttd).cond_signaled, 1) == 0 {
                        pthread_cond_signal(&raw mut (*ttd).cond);
                    }
                }
                if stage <= DAV1D_TASK_TYPE_SUPER_RESOLUTION
                    && (*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1]
                    && crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.error) == 0
                {
                    ((*f).bd_fn.filter_sbrow_resize).expect("non-null function pointer")(f, sby);
                }
                if stage <= 9
                    && crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.error) == 0
                    && (*f).lf.restore_planes != 0
                {
                    ((*f).bd_fn.filter_sbrow_lr).expect("non-null function pointer")(f, sby);
                }

                let sbh = (*f).sbh;
                crate::platform::atomic_or_seqcst(
                    (*f).frame_thread.frame_progress.offset((sby >> 5) as isize),
                    1u32 << (sby & 31),
                );
                pthread_mutex_lock(&raw mut (*f).task_thread.lock);
                let completed_sby = get_frame_progress(f);
                pthread_mutex_unlock(&raw mut (*f).task_thread.lock);
                if completed_sby + 1 == sbh {
                    crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.done, 1);
                }
                pthread_mutex_lock(&raw mut (*ttd).lock);
                let num_tasks =
                    crate::platform::atomic_xsub_seqcst(&raw mut (*f).task_thread.task_counter, 1)
                        - 1;
                if num_tasks == 0
                    && crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.done) != 0
                {
                    let error_0 =
                        crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.error);
                    dav1d_decode_frame_exit(
                        f,
                        if error_0 == 1 {
                            -22
                        } else if error_0 != 0 {
                            -12
                        } else {
                            0
                        },
                    );
                    (*f).n_tile_data = 0;
                    pthread_cond_signal(&raw mut (*f).task_thread.cond);
                }
                reset_task_cur(c, ttd, true);
                continue 'worker;
            }
        }
        (*tc).task_thread.flushed = 1;
        pthread_cond_signal(&raw mut (*tc).task_thread.td.cond);
        crate::platform::atomic_store_seqcst(&raw mut (*ttd).cond_signaled, 0);
        pthread_cond_wait(&raw mut (*ttd).cond, &raw mut (*ttd).lock);
        (*tc).task_thread.flushed = 0;
        reset_task_cur(c, ttd, false);
    }
    pthread_mutex_unlock(&raw mut (*ttd).lock);
    ptr::null_mut()
}
