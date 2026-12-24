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

// Mechanically translated from upstream/dav1d/src/thread_task.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::b16::fg_apply_tmpl::{dav1d_apply_grain_row_16bpc, dav1d_prep_grain_16bpc};
use crate::b8::fg_apply_tmpl::{dav1d_apply_grain_row_8bpc, dav1d_prep_grain_8bpc};
use crate::common::cdf::dav1d_cdf_thread_update;
use crate::common::decode::{
    dav1d_decode_frame_exit, dav1d_decode_frame_init, dav1d_decode_frame_init_cdf,
    dav1d_decode_tile_sbrow,
};
use crate::types::*;
use libc::{abort, memset, realloc};

use crate::platform::{
    pthread_cond_signal, pthread_cond_wait, pthread_mutex_lock, pthread_mutex_unlock,
};
#[inline]
unsafe extern "C" fn ctz(mask: u32) -> i32 {
    return mask.trailing_zeros() as i32;
}
#[inline]
unsafe extern "C" fn dav1d_set_thread_name(name: *const core::ffi::c_char) {
    crate::platform::set_thread_name(name);
}
#[inline]
unsafe extern "C" fn imax(a: i32, b: i32) -> i32 {
    return if a > b { a } else { b };
}
#[inline]
unsafe extern "C" fn umin(a: u32, b: u32) -> u32 {
    return if a < b { a } else { b };
}
#[inline]
unsafe extern "C" fn iclip(v: i32, min: i32, max: i32) -> i32 {
    return if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    };
}
#[inline]
unsafe extern "C" fn reset_task_cur(
    c: *const Dav1dContext,
    ttd: *mut TaskThreadData,
    mut frame_idx: u32,
) -> i32 {
    let mut min_frame_idx: u32 = 0;
    let mut cur_frame_idx: u32 = 0;
    let mut current_block: u64;
    let first: u32 = crate::platform::atomic_load_seqcst(&raw mut (*ttd).first);
    let mut reset_frame_idx: u32 = crate::platform::atomic_xchg_seqcst(
        &raw mut (*ttd).reset_task_cur,
        (2147483647 as u32)
            .wrapping_mul(2 as u32)
            .wrapping_add(1 as u32),
    );
    if reset_frame_idx < first {
        if frame_idx == UINT_MAX {
            return 0;
        }
        reset_frame_idx = UINT_MAX;
    }
    if (*ttd).cur == 0
        && ((*((*c).fc).offset(first as isize))
            .task_thread
            .task_cur_prev)
            .is_null()
    {
        return 0;
    }
    if reset_frame_idx != UINT_MAX {
        if frame_idx == UINT_MAX {
            if reset_frame_idx > first.wrapping_add((*ttd).cur) {
                return 0;
            }
            (*ttd).cur = reset_frame_idx.wrapping_sub(first);
            current_block = 0;
        } else {
            current_block = 1;
        }
    } else {
        if frame_idx == UINT_MAX {
            return 0;
        }
        current_block = 1;
    }
    match current_block {
        1 => {
            if frame_idx < first {
                frame_idx = frame_idx.wrapping_add((*c).n_fc);
            }
            min_frame_idx = umin(reset_frame_idx, frame_idx) as u32;
            cur_frame_idx = first.wrapping_add((*ttd).cur);
            if (*ttd).cur < (*c).n_fc && cur_frame_idx < min_frame_idx {
                return 0;
            }
            (*ttd).cur = min_frame_idx.wrapping_sub(first);
            while (*ttd).cur < (*c).n_fc {
                if !((*((*c).fc)
                    .offset(first.wrapping_add((*ttd).cur).wrapping_rem((*c).n_fc) as isize))
                .task_thread
                .task_head)
                    .is_null()
                {
                    break;
                }
                (*ttd).cur = ((*ttd).cur).wrapping_add(1);
            }
        }
        _ => {}
    }
    let mut i: u32 = (*ttd).cur;
    while i < (*c).n_fc {
        let fresh0 = &raw mut (*((*c).fc)
            .offset(first.wrapping_add(i).wrapping_rem((*c).n_fc) as isize))
        .task_thread
        .task_cur_prev;
        *fresh0 = 0 as *mut Dav1dTask;
        i = i.wrapping_add(1);
    }
    return 1;
}
#[inline]
unsafe extern "C" fn reset_task_cur_async(
    ttd: *mut TaskThreadData,
    mut frame_idx: u32,
    mut n_frames: u32,
) {
    let first: u32 = crate::platform::atomic_load_seqcst(&raw mut (*ttd).first);
    if frame_idx < first {
        frame_idx = frame_idx.wrapping_add(n_frames);
    }
    let mut last_idx: u32 = frame_idx;
    loop {
        frame_idx = last_idx;
        last_idx = crate::platform::atomic_xchg_seqcst(&raw mut (*ttd).reset_task_cur, frame_idx);
        if !(last_idx < frame_idx) {
            break;
        }
    }
    if frame_idx == first
        && crate::platform::atomic_load_seqcst(&raw mut (*ttd).first as *mut atomic_uint) != first
    {
        let mut expected: u32 = frame_idx;
        let fresh1 = crate::platform::atomic_cxchg_seqcst_seqcst(
            &raw mut (*ttd).reset_task_cur,
            *&raw mut expected,
            (2147483647 as u32)
                .wrapping_mul(2 as u32)
                .wrapping_add(1 as u32),
        );
        *&raw mut expected = fresh1.0;
        fresh1.1;
    }
}
unsafe extern "C" fn insert_tasks_between(
    f: *mut Dav1dFrameContext,
    first: *mut Dav1dTask,
    last: *mut Dav1dTask,
    a: *mut Dav1dTask,
    b: *mut Dav1dTask,
    cond_signal: i32,
) {
    let ttd: *mut TaskThreadData = (*f).task_thread.ttd;
    if crate::platform::atomic_load_seqcst((*(*f).c).flush) != 0 {
        return;
    }
    if !(a.is_null() || (*a).next == b) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"insert_tasks_between\0",
            ))
            .as_ptr(),
            b"thread_task.c\0" as *const u8 as *const core::ffi::c_char,
            105,
            b"!a || a->next == b\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if a.is_null() {
        (*f).task_thread.task_head = first as *mut Dav1dTask;
    } else {
        (*a).next = first as *mut Dav1dTask;
    }
    if b.is_null() {
        (*f).task_thread.task_tail = last as *mut Dav1dTask;
    }
    (*last).next = b as *mut Dav1dTask;
    reset_task_cur((*f).c, ttd, (*first).frame_idx);
    if cond_signal != 0
        && crate::platform::atomic_or_seqcst(&raw mut (*ttd).cond_signaled as *mut atomic_int, 1)
            == 0
    {
        pthread_cond_signal(&raw mut (*ttd).cond);
    }
}
unsafe extern "C" fn insert_tasks(
    f: *mut Dav1dFrameContext,
    first: *mut Dav1dTask,
    last: *mut Dav1dTask,
    cond_signal: i32,
) {
    let mut t_ptr: *mut Dav1dTask = 0 as *mut Dav1dTask;
    let mut prev_t: *mut Dav1dTask = 0 as *mut Dav1dTask;
    let mut current_block_22: u64;
    t_ptr = (*f).task_thread.task_head as *mut Dav1dTask;
    while !t_ptr.is_null() {
        if (*t_ptr).type_0 as u32 == DAV1D_TASK_TYPE_TILE_ENTROPY as i32 as u32 {
            if (*first).type_0 as u32 > DAV1D_TASK_TYPE_TILE_ENTROPY as i32 as u32 {
                current_block_22 = 2;
            } else if (*first).sby > (*t_ptr).sby {
                current_block_22 = 2;
            } else {
                if (*first).sby < (*t_ptr).sby {
                    insert_tasks_between(f, first, last, prev_t, t_ptr, cond_signal);
                    return;
                }
                current_block_22 = 3;
            }
        } else {
            if (*first).type_0 as u32 == DAV1D_TASK_TYPE_TILE_ENTROPY as i32 as u32 {
                insert_tasks_between(f, first, last, prev_t, t_ptr, cond_signal);
                return;
            }
            if (*first).sby > (*t_ptr).sby {
                current_block_22 = 2;
            } else {
                if (*first).sby < (*t_ptr).sby {
                    insert_tasks_between(f, first, last, prev_t, t_ptr, cond_signal);
                    return;
                }
                if (*first).type_0 as u32 > (*t_ptr).type_0 as u32 {
                    current_block_22 = 2;
                } else {
                    if ((*first).type_0 as u32) < (*t_ptr).type_0 as u32 {
                        insert_tasks_between(f, first, last, prev_t, t_ptr, cond_signal);
                        return;
                    }
                    current_block_22 = 3;
                }
            }
        }
        match current_block_22 {
            3 => {
                if !((*first).type_0 as u32 == DAV1D_TASK_TYPE_TILE_RECONSTRUCTION as i32 as u32
                    || (*first).type_0 as u32 == DAV1D_TASK_TYPE_TILE_ENTROPY as i32 as u32)
                    as i32 as core::ffi::c_long
                    != 0
                {
                    crate::platform::assertion(
                        (::core::mem::transmute::<
                            [u8; 13],
                            [core::ffi::c_char; 13],
                        >(*b"insert_tasks\0"))
                            .as_ptr(),
                        b"thread_task.c\0" as *const u8 as *const core::ffi::c_char,
                        155,
                        b"first->type == DAV1D_TASK_TYPE_TILE_RECONSTRUCTION || first->type == DAV1D_TASK_TYPE_TILE_ENTROPY\0"
                            as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                if !((*first).type_0 as u32 == (*t_ptr).type_0 as u32) as i32 as core::ffi::c_long
                    != 0
                {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                            *b"insert_tasks\0",
                        ))
                        .as_ptr(),
                        b"thread_task.c\0" as *const u8 as *const core::ffi::c_char,
                        156,
                        b"first->type == t_ptr->type\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                if !((*t_ptr).sby == (*first).sby) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                            *b"insert_tasks\0",
                        ))
                        .as_ptr(),
                        b"thread_task.c\0" as *const u8 as *const core::ffi::c_char,
                        157,
                        b"t_ptr->sby == first->sby\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                let p: i32 =
                    ((*first).type_0 as u32 == DAV1D_TASK_TYPE_TILE_ENTROPY as i32 as u32) as i32;
                let t_tile_idx: i32 = first.offset_from((*f).task_thread.tile_tasks[p as usize])
                    as core::ffi::c_long as i32;
                let p_tile_idx: i32 = t_ptr.offset_from((*f).task_thread.tile_tasks[p as usize])
                    as core::ffi::c_long as i32;
                if !(t_tile_idx != p_tile_idx) as i32 as core::ffi::c_long != 0 {
                    crate::platform::assertion(
                        (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                            *b"insert_tasks\0",
                        ))
                        .as_ptr(),
                        b"thread_task.c\0" as *const u8 as *const core::ffi::c_char,
                        161,
                        b"t_tile_idx != p_tile_idx\0" as *const u8 as *const core::ffi::c_char,
                    );
                } else {
                };
                if !(t_tile_idx > p_tile_idx) {
                    insert_tasks_between(f, first, last, prev_t, t_ptr, cond_signal);
                    return;
                }
            }
            _ => {}
        }
        prev_t = t_ptr;
        t_ptr = (*t_ptr).next as *mut Dav1dTask;
    }
    insert_tasks_between(f, first, last, prev_t, 0 as *mut Dav1dTask, cond_signal);
}
#[inline]
unsafe extern "C" fn insert_task(f: *mut Dav1dFrameContext, t: *mut Dav1dTask, cond_signal: i32) {
    insert_tasks(f, t, t, cond_signal);
}
#[inline]
unsafe extern "C" fn add_pending(f: *mut Dav1dFrameContext, t: *mut Dav1dTask) {
    pthread_mutex_lock(&raw mut (*f).task_thread.pending_tasks.lock);
    (*t).next = 0 as *mut Dav1dTask;
    if ((*f).task_thread.pending_tasks.head).is_null() {
        (*f).task_thread.pending_tasks.head = t;
    } else {
        (*(*f).task_thread.pending_tasks.tail).next = t as *mut Dav1dTask;
    }
    (*f).task_thread.pending_tasks.tail = t;
    crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.pending_tasks.merge, 1);
    pthread_mutex_unlock(&raw mut (*f).task_thread.pending_tasks.lock);
}
#[inline]
unsafe extern "C" fn merge_pending_frame(f: *mut Dav1dFrameContext) -> i32 {
    let merge: i32 =
        crate::platform::atomic_load_seqcst(&raw mut (*f).task_thread.pending_tasks.merge);
    if merge != 0 {
        pthread_mutex_lock(&raw mut (*f).task_thread.pending_tasks.lock);
        let mut t: *mut Dav1dTask = (*f).task_thread.pending_tasks.head;
        (*f).task_thread.pending_tasks.head = 0 as *mut Dav1dTask;
        (*f).task_thread.pending_tasks.tail = 0 as *mut Dav1dTask;
        crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.pending_tasks.merge, 0);
        pthread_mutex_unlock(&raw mut (*f).task_thread.pending_tasks.lock);
        while !t.is_null() {
            let tmp: *mut Dav1dTask = (*t).next as *mut Dav1dTask;
            insert_task(f, t, 0);
            t = tmp;
        }
    }
    return merge;
}
#[inline]
unsafe extern "C" fn merge_pending(c: *const Dav1dContext) -> i32 {
    let mut res: i32 = 0;
    let mut i: u32 = 0 as u32;
    while i < (*c).n_fc {
        res |= merge_pending_frame(&raw mut *((*c).fc).offset(i as isize));
        i = i.wrapping_add(1);
    }
    return res;
}
unsafe extern "C" fn create_filter_sbrow(
    f: *mut Dav1dFrameContext,
    pass: i32,
    mut res_t: *mut *mut Dav1dTask,
) -> i32 {
    let has_deblock: i32 = ((*(*f).frame_hdr).loopfilter.level_y[0] as i32 != 0
        || (*(*f).frame_hdr).loopfilter.level_y[1] as i32 != 0) as i32;
    let has_cdef: i32 = (*(*f).seq_hdr).cdef as i32;
    let has_resize: i32 = ((*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1]) as i32;
    let has_lr: i32 = (*f).lf.restore_planes;
    let mut tasks: *mut Dav1dTask = (*f).task_thread.tasks as *mut Dav1dTask;
    let uses_2pass: i32 = ((*(*f).c).n_fc > 1 as u32) as i32;
    let mut num_tasks: i32 = (*f).sbh * (1 + uses_2pass);
    if num_tasks > (*f).task_thread.num_tasks {
        let size: usize =
            (::core::mem::size_of::<Dav1dTask>() as usize).wrapping_mul(num_tasks as usize);
        tasks = realloc((*f).task_thread.tasks as *mut core::ffi::c_void, size) as *mut Dav1dTask;
        if tasks.is_null() {
            return -1;
        }
        memset(tasks as *mut core::ffi::c_void, 0, size);
        (*f).task_thread.tasks = tasks as *mut Dav1dTask;
        (*f).task_thread.num_tasks = num_tasks;
    }
    tasks = tasks.offset(((*f).sbh * (pass & 1)) as isize);
    if pass & 1 != 0 {
        (*f).frame_thread.entropy_progress = 0;
    } else {
        let prog_sz: i32 = ((*f).sbh + 31 & !(31)) >> 5;
        if prog_sz > (*f).frame_thread.prog_sz {
            let prog: *mut atomic_uint = realloc(
                (*f).frame_thread.frame_progress as *mut core::ffi::c_void,
                ((2 * prog_sz) as usize)
                    .wrapping_mul(::core::mem::size_of::<atomic_uint>() as usize),
            ) as *mut atomic_uint;
            if prog.is_null() {
                return -1;
            }
            (*f).frame_thread.frame_progress = prog;
            (*f).frame_thread.copy_lpf_progress = prog.offset(prog_sz as isize);
        }
        (*f).frame_thread.prog_sz = prog_sz;
        memset(
            (*f).frame_thread.frame_progress as *mut core::ffi::c_void,
            0,
            (prog_sz as usize).wrapping_mul(::core::mem::size_of::<atomic_uint>() as usize),
        );
        memset(
            (*f).frame_thread.copy_lpf_progress as *mut core::ffi::c_void,
            0,
            (prog_sz as usize).wrapping_mul(::core::mem::size_of::<atomic_uint>() as usize),
        );
        crate::platform::atomic_store_seqcst(&raw mut (*f).frame_thread.deblock_progress, 0);
    }
    (*f).frame_thread.next_tile_row[(pass & 1) as usize] = 0;
    let mut t: *mut Dav1dTask = &raw mut *tasks.offset(0) as *mut Dav1dTask;
    (*t).sby = 0;
    (*t).recon_progress = 1;
    (*t).deblock_progress = 0;
    (*t).type_0 = (if pass == 1 {
        DAV1D_TASK_TYPE_ENTROPY_PROGRESS as i32
    } else if has_deblock != 0 {
        DAV1D_TASK_TYPE_DEBLOCK_COLS as i32
    } else if has_cdef != 0 || has_lr != 0 {
        DAV1D_TASK_TYPE_DEBLOCK_ROWS as i32
    } else if has_resize != 0 {
        DAV1D_TASK_TYPE_SUPER_RESOLUTION as i32
    } else {
        DAV1D_TASK_TYPE_RECONSTRUCTION_PROGRESS as i32
    }) as TaskType;
    (*t).frame_idx = f.offset_from((*(*f).c).fc) as core::ffi::c_long as i32 as u32;
    *res_t = t;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_task_create_tile_sbrow"
)]
pub unsafe extern "C" fn dav1d_task_create_tile_sbrow(
    f: *mut Dav1dFrameContext,
    pass: i32,
    cond_signal: i32,
) -> i32 {
    let mut tasks: *mut Dav1dTask = (*f).task_thread.tile_tasks[0];
    let uses_2pass: i32 = ((*(*f).c).n_fc > 1 as u32) as i32;
    let n_tasks_per_pass: i32 =
        (*(*f).frame_hdr).tiling.cols as i32 * (*(*f).frame_hdr).tiling.rows as i32;
    let n_tasks: i32 = n_tasks_per_pass * (1 + uses_2pass);
    if pass < 2 {
        if n_tasks > (*f).task_thread.num_tile_tasks {
            let size: usize =
                (::core::mem::size_of::<Dav1dTask>() as usize).wrapping_mul(n_tasks as usize);
            tasks = realloc(
                (*f).task_thread.tile_tasks[0] as *mut core::ffi::c_void,
                size,
            ) as *mut Dav1dTask;
            if tasks.is_null() {
                return -1;
            }
            memset(tasks as *mut core::ffi::c_void, 0, size);
            (*f).task_thread.tile_tasks[0] = tasks as *mut Dav1dTask;
            (*f).task_thread.num_tile_tasks = n_tasks;
        }
        (*f).task_thread.tile_tasks[1] = tasks.offset(n_tasks_per_pass as isize) as *mut Dav1dTask;
    }
    if !(n_tasks <= (*f).task_thread.num_tile_tasks) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"dav1d_task_create_tile_sbrow\0",
            ))
            .as_ptr(),
            b"thread_task.c\0" as *const u8 as *const core::ffi::c_char,
            286,
            b"n_tasks <= f->task_thread.num_tile_tasks\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let mut pf_t: *mut Dav1dTask = 0 as *mut Dav1dTask;
    if create_filter_sbrow(f, pass, &raw mut pf_t) != 0 {
        return -1;
    }
    let p1_tasks: *mut Dav1dTask = (*f).task_thread.tile_tasks[1];
    let mut prev_t: *mut Dav1dTask = 0 as *mut Dav1dTask;
    if pass == 2 {
        prev_t = &raw mut *p1_tasks.offset((n_tasks_per_pass - 1) as isize) as *mut Dav1dTask;
        if (*(*f).frame_hdr).tiling.rows as i32 == 1 {
            prev_t = (*prev_t).next as *mut Dav1dTask;
        }
    }
    tasks = tasks.offset(((pass & 1) * n_tasks_per_pass) as isize);
    let mut tile_idx: i32 = 0;
    while tile_idx < n_tasks_per_pass {
        let ts: *mut Dav1dTileState =
            &raw mut *((*f).ts).offset(tile_idx as isize) as *mut Dav1dTileState;
        let mut t: *mut Dav1dTask = &raw mut *tasks.offset(tile_idx as isize) as *mut Dav1dTask;
        (*t).sby = (*ts).tiling.row_start >> (*f).sb_shift;
        if !pf_t.is_null() && (*t).sby != 0 {
            (*prev_t).next = pf_t as *mut Dav1dTask;
            prev_t = pf_t;
            pf_t = 0 as *mut Dav1dTask;
        }
        (*t).recon_progress = 0;
        (*t).deblock_progress = 0;
        (*t).deps_skip = 0;
        (*t).type_0 = (if pass != 1 {
            DAV1D_TASK_TYPE_TILE_RECONSTRUCTION as i32
        } else {
            DAV1D_TASK_TYPE_TILE_ENTROPY as i32
        }) as TaskType;
        (*t).frame_idx = f.offset_from((*(*f).c).fc) as core::ffi::c_long as i32 as u32;
        if !prev_t.is_null() {
            (*prev_t).next = t as *mut Dav1dTask;
        }
        prev_t = t;
        tile_idx += 1;
    }
    if !pf_t.is_null() {
        (*prev_t).next = pf_t as *mut Dav1dTask;
        prev_t = pf_t;
    }
    (*prev_t).next = 0 as *mut Dav1dTask;
    crate::platform::atomic_store_seqcst(
        &raw mut *((*f).task_thread.done)
            .as_mut_ptr()
            .offset((pass & 1) as isize) as *mut atomic_int,
        0,
    );
    if pass & 1 == 0 {
        pthread_mutex_lock(&raw mut (*f).task_thread.pending_tasks.lock);
        if !((*f).task_thread.pending_tasks.head).is_null() as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                    *b"dav1d_task_create_tile_sbrow\0",
                ))
                .as_ptr(),
                b"thread_task.c\0" as *const u8 as *const core::ffi::c_char,
                332,
                b"f->task_thread.pending_tasks.head == NULL\0" as *const u8
                    as *const core::ffi::c_char,
            );
        } else {
        };
        (*f).task_thread.pending_tasks.head =
            (*f).task_thread.tile_tasks[(pass == 2) as i32 as usize] as *mut Dav1dTask;
        (*f).task_thread.pending_tasks.tail = prev_t;
        crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.pending_tasks.merge, 1);
        crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.init_done, 1);
        pthread_mutex_unlock(&raw mut (*f).task_thread.pending_tasks.lock);
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_task_frame_init")]
pub unsafe extern "C" fn dav1d_task_frame_init(f: *mut Dav1dFrameContext) {
    let c: *const Dav1dContext = (*f).c;
    crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.init_done, 0);
    let t: *mut Dav1dTask = &raw mut (*f).task_thread.init_task;
    (*t).type_0 = DAV1D_TASK_TYPE_INIT;
    (*t).frame_idx = f.offset_from((*c).fc) as core::ffi::c_long as i32 as u32;
    (*t).sby = 0;
    (*t).deblock_progress = 0;
    (*t).recon_progress = (*t).deblock_progress;
    insert_task(f, t, 1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_task_delayed_fg")]
pub unsafe extern "C" fn dav1d_task_delayed_fg(
    c: *mut Dav1dContext,
    out: *mut Dav1dPicture,
    in_0: *const Dav1dPicture,
) {
    let ttd: *mut TaskThreadData = &raw mut (*c).task_thread;
    (*ttd).delayed_fg.in_0 = in_0;
    (*ttd).delayed_fg.out = out;
    (*ttd).delayed_fg.type_0 = DAV1D_TASK_TYPE_FG_PREP;
    *(&raw mut *((*ttd).delayed_fg.progress).as_mut_ptr().offset(0) as *mut atomic_int) = 0;
    *(&raw mut *((*ttd).delayed_fg.progress).as_mut_ptr().offset(1) as *mut atomic_int) = 0;
    pthread_mutex_lock(&raw mut (*ttd).lock);
    (*ttd).delayed_fg.exec = 1;
    (*ttd).delayed_fg.finished = 0;
    pthread_cond_signal(&raw mut (*ttd).cond);
    loop {
        pthread_cond_wait(&raw mut (*ttd).delayed_fg.cond, &raw mut (*ttd).lock);
        if !((*ttd).delayed_fg.finished == 0) {
            break;
        }
    }
    pthread_mutex_unlock(&raw mut (*ttd).lock);
}
#[inline]
unsafe extern "C" fn ensure_progress(
    ttd: *mut TaskThreadData,
    f: *mut Dav1dFrameContext,
    t: *mut Dav1dTask,
    type_0: TaskType,
    state: *mut atomic_int,
    target: *mut i32,
) -> i32 {
    let mut p1: i32 = crate::platform::atomic_load_seqcst(state);
    if p1 < (*t).sby {
        (*t).type_0 = type_0;
        (*t).deblock_progress = 0;
        (*t).recon_progress = (*t).deblock_progress;
        *target = (*t).sby;
        add_pending(f, t);
        pthread_mutex_lock(&raw mut (*ttd).lock);
        return 1;
    }
    return 0;
}
#[inline]
unsafe extern "C" fn check_tile(
    t: *mut Dav1dTask,
    f: *mut Dav1dFrameContext,
    frame_mt: i32,
) -> i32 {
    let tp: i32 = ((*t).type_0 as u32 == DAV1D_TASK_TYPE_TILE_ENTROPY as i32 as u32) as i32;
    let tile_idx: i32 =
        t.offset_from((*f).task_thread.tile_tasks[tp as usize]) as core::ffi::c_long as i32;
    let ts: *mut Dav1dTileState =
        &raw mut *((*f).ts).offset(tile_idx as isize) as *mut Dav1dTileState;
    let p1: i32 = crate::platform::atomic_load_seqcst(
        &raw mut *((*ts).progress).as_mut_ptr().offset(tp as isize) as *mut atomic_int,
    );
    if p1 < (*t).sby {
        return 1;
    }
    let mut error: i32 = (p1 == TILE_ERROR) as i32;
    error |= crate::platform::atomic_or_seqcst(&raw mut (*f).task_thread.error, error);
    if error == 0 && frame_mt != 0 && tp == 0 {
        let p2: i32 = crate::platform::atomic_load_seqcst(
            &raw mut *((*ts).progress).as_mut_ptr().offset(1) as *mut atomic_int,
        );
        if p2 <= (*t).sby {
            return 1;
        }
        error = (p2 == TILE_ERROR) as i32;
        error |= crate::platform::atomic_or_seqcst(&raw mut (*f).task_thread.error, error);
    }
    if error == 0 && frame_mt != 0 && (*(*f).frame_hdr).frame_type as u32 & 1 as u32 != 0 {
        let mut p: *const Dav1dThreadPicture = &raw mut (*f).sr_cur;
        let ss_ver: i32 = ((*p).p.p.layout as u32 == DAV1D_PIXEL_LAYOUT_I420 as i32 as u32) as i32;
        let p_b: u32 = (((*t).sby + 1) << (*f).sb_shift + 2) as u32;
        let tile_sby: i32 = (*t).sby - ((*ts).tiling.row_start >> (*f).sb_shift);
        let lowest_px: *const [i32; 2] =
            (*((*ts).lowest_pixel).offset(tile_sby as isize)).as_mut_ptr() as *const [i32; 2];
        let mut current_block_14: u64;
        let mut n: i32 = (*t).deps_skip;
        while n < 7 {
            let mut lowest: u32 = 0;
            if tp != 0 {
                lowest = p_b;
                current_block_14 = 4;
            } else {
                let y: i32 = if (*lowest_px.offset(n as isize))[0] == i32::MIN {
                    i32::MIN
                } else {
                    (*lowest_px.offset(n as isize))[0] + 8
                };
                let uv: i32 = if (*lowest_px.offset(n as isize))[1] == i32::MIN {
                    i32::MIN
                } else {
                    (*lowest_px.offset(n as isize))[1] * (1 << ss_ver) + 8
                };
                let max: i32 = imax(y, uv) as i32;
                if max == i32::MIN {
                    current_block_14 = 5;
                } else {
                    lowest = iclip(max, 1, (*f).refp[n as usize].p.p.h) as u32;
                    current_block_14 = 4;
                }
            }
            match current_block_14 {
                4 => {
                    let p3: u32 = crate::platform::atomic_load_seqcst(
                        &raw mut *((*((*f).refp).as_mut_ptr().offset(n as isize)).progress)
                            .offset((tp == 0) as i32 as isize)
                            as *mut atomic_uint,
                    );
                    if p3 < lowest {
                        return 1;
                    }
                    crate::platform::atomic_or_seqcst(
                        &raw mut (*f).task_thread.error,
                        (p3 == (2147483647 as u32)
                            .wrapping_mul(2 as u32)
                            .wrapping_add(1 as u32)
                            .wrapping_sub(1 as u32)) as i32,
                    );
                }
                _ => {}
            }
            n += 1;
            (*t).deps_skip += 1;
        }
    }
    return 0;
}
#[inline]
unsafe extern "C" fn get_frame_progress(
    c: *const Dav1dContext,
    f: *const Dav1dFrameContext,
) -> i32 {
    let mut frame_prog: u32 = if (*c).n_fc > 1 as u32 {
        crate::platform::atomic_load_seqcst(
            &raw mut *((*f).sr_cur.progress).offset(1) as *mut atomic_uint
        )
    } else {
        0 as u32
    };
    if frame_prog >= FRAME_ERROR {
        return (*f).sbh - 1;
    }
    let mut idx: i32 = (frame_prog >> (*f).sb_shift + 7) as i32;
    let mut prog: i32 = 0;
    loop {
        let mut state: *mut atomic_uint =
            &raw mut *((*f).frame_thread.frame_progress).offset(idx as isize) as *mut atomic_uint;
        let val: u32 = !crate::platform::atomic_load_seqcst(state);
        prog = if val != 0 { ctz(val) } else { 32 };
        if prog != 32 {
            break;
        }
        prog = 0;
        idx += 1;
        if !(idx < (*f).frame_thread.prog_sz) {
            break;
        }
    }
    return (idx << 5 | prog) - 1;
}
#[inline]
unsafe extern "C" fn abort_frame(f: *mut Dav1dFrameContext, error: i32) {
    crate::platform::atomic_store_seqcst(
        &raw mut (*f).task_thread.error,
        if error == -22 { 1 } else { -1 },
    );
    crate::platform::atomic_store_seqcst(&raw mut (*f).task_thread.task_counter, 0);
    crate::platform::atomic_store_seqcst(
        &raw mut *((*f).task_thread.done).as_mut_ptr().offset(0) as *mut atomic_int,
        1,
    );
    crate::platform::atomic_store_seqcst(
        &raw mut *((*f).task_thread.done).as_mut_ptr().offset(1) as *mut atomic_int,
        1,
    );
    crate::platform::atomic_store_seqcst(
        &raw mut *((*f).sr_cur.progress).offset(0) as *mut atomic_uint,
        (2147483647 as u32)
            .wrapping_mul(2 as u32)
            .wrapping_add(1 as u32)
            .wrapping_sub(1 as u32),
    );
    crate::platform::atomic_store_seqcst(
        &raw mut *((*f).sr_cur.progress).offset(1) as *mut atomic_uint,
        (2147483647 as u32)
            .wrapping_mul(2 as u32)
            .wrapping_add(1 as u32)
            .wrapping_sub(1 as u32),
    );
    dav1d_decode_frame_exit(f, error);
    (*f).n_tile_data = 0;
    pthread_cond_signal(&raw mut (*f).task_thread.cond);
}
#[inline]
unsafe extern "C" fn delayed_fg_task(c: *const Dav1dContext, ttd: *mut TaskThreadData) {
    let in_0: *const Dav1dPicture = (*ttd).delayed_fg.in_0;
    let out: *mut Dav1dPicture = (*ttd).delayed_fg.out;
    let mut off: i32 = 0;
    if (*out).p.bpc != 8 {
        off = ((*out).p.bpc >> 1) - 4;
    }
    let mut row: i32 = 0;
    let mut progmax: i32 = 0;
    let mut done: i32 = 0;
    match (*ttd).delayed_fg.type_0 as u32 {
        11 => {
            (*ttd).delayed_fg.exec = 0;
            if crate::platform::atomic_load_seqcst(&raw mut (*ttd).cond_signaled as *mut atomic_int)
                != 0
            {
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
                _ => {
                    abort();
                }
            }
            (*ttd).delayed_fg.type_0 = DAV1D_TASK_TYPE_FG_APPLY;
            pthread_mutex_lock(&raw mut (*ttd).lock);
            (*ttd).delayed_fg.exec = 1;
        }
        12 => {}
        _ => {
            abort();
        }
    }
    row = crate::platform::atomic_xadd_seqcst(
        &raw mut *((*ttd).delayed_fg.progress).as_mut_ptr().offset(0) as *mut atomic_int,
        1,
    );
    pthread_mutex_unlock(&raw mut (*ttd).lock);
    progmax = ((*out).p.h + FG_BLOCK_SIZE - 1) / FG_BLOCK_SIZE;
    while row < progmax {
        if (row + 1) < progmax {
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
            _ => {
                abort();
            }
        }
        row = crate::platform::atomic_xadd_seqcst(
            &raw mut *((*ttd).delayed_fg.progress).as_mut_ptr().offset(0) as *mut atomic_int,
            1,
        );
        crate::platform::atomic_xadd_seqcst(
            &raw mut *((*ttd).delayed_fg.progress).as_mut_ptr().offset(1) as *mut atomic_int,
            1,
        );
    }
    pthread_mutex_lock(&raw mut (*ttd).lock);
    (*ttd).delayed_fg.exec = 0;
    done = crate::platform::atomic_xadd_seqcst(
        &raw mut *((*ttd).delayed_fg.progress).as_mut_ptr().offset(1) as *mut atomic_int,
        1,
    ) + 1;
    progmax = crate::platform::atomic_load_seqcst(
        &raw mut *((*ttd).delayed_fg.progress).as_mut_ptr().offset(0) as *mut atomic_int,
    );
    if done >= progmax {
        (*ttd).delayed_fg.finished = 1;
        pthread_cond_signal(&raw mut (*ttd).delayed_fg.cond);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_worker_task")]
pub unsafe extern "C" fn dav1d_worker_task(
    mut data: *mut core::ffi::c_void,
) -> *mut core::ffi::c_void {
    let mut flush: i32 = 0;
    let mut error_0: i32 = 0;
    let mut sby: i32 = 0;
    let mut f: *mut Dav1dFrameContext = 0 as *mut Dav1dFrameContext;
    let mut t: *mut Dav1dTask = 0 as *mut Dav1dTask;
    let mut prev_t: *mut Dav1dTask = 0 as *mut Dav1dTask;
    let mut current_block: u64;
    let tc: *mut Dav1dTaskContext = data as *mut Dav1dTaskContext;
    let c: *const Dav1dContext = (*tc).c;
    let ttd: *mut TaskThreadData = (*tc).task_thread.ttd;
    dav1d_set_thread_name(b"dav1d-worker\0" as *const u8 as *const core::ffi::c_char);
    pthread_mutex_lock(&raw mut (*ttd).lock);
    's_18: while !((*tc).task_thread.die != 0) {
        if !(crate::platform::atomic_load_seqcst((*c).flush) != 0) {
            merge_pending(c);
            if (*ttd).delayed_fg.exec != 0 {
                delayed_fg_task(c, ttd);
                continue;
            } else {
                f = 0 as *mut Dav1dFrameContext;
                t = 0 as *mut Dav1dTask;
                prev_t = 0 as *mut Dav1dTask;
                if (*c).n_fc > 1 as u32 {
                    let mut i: u32 = 0 as u32;
                    loop {
                        if !(i < (*c).n_fc) {
                            current_block = 6;
                            break;
                        }
                        let first: u32 = crate::platform::atomic_load_seqcst(&raw mut (*ttd).first);
                        f = &raw mut *((*c).fc)
                            .offset(first.wrapping_add(i).wrapping_rem((*c).n_fc) as isize)
                            as *mut Dav1dFrameContext;
                        if !(crate::platform::atomic_load_seqcst(
                            &raw mut (*f).task_thread.init_done as *mut atomic_int,
                        ) != 0)
                        {
                            t = (*f).task_thread.task_head as *mut Dav1dTask;
                            if !t.is_null() {
                                if (*t).type_0 as u32 == DAV1D_TASK_TYPE_INIT as i32 as u32 {
                                    current_block = 7;
                                    break;
                                }
                                if (*t).type_0 as u32 == DAV1D_TASK_TYPE_INIT_CDF as i32 as u32 {
                                    let p1: i32 = (if !((*f).in_cdf.progress).is_null() {
                                        crate::platform::atomic_load_seqcst((*f).in_cdf.progress)
                                    } else {
                                        1 as u32
                                    }) as i32;
                                    if p1 != 0 {
                                        crate::platform::atomic_or_seqcst(
                                            &raw mut (*f).task_thread.error,
                                            (p1 == 2147483647 - 1) as i32,
                                        );
                                        current_block = 7;
                                        break;
                                    }
                                }
                            }
                        }
                        i = i.wrapping_add(1);
                    }
                } else {
                    current_block = 6;
                }
                's_107: loop {
                    match current_block {
                        6 => {
                            if (*ttd).cur < (*c).n_fc {
                                let first_0: u32 =
                                    crate::platform::atomic_load_seqcst(&raw mut (*ttd).first);
                                f = &raw mut *((*c).fc).offset(
                                    first_0.wrapping_add((*ttd).cur).wrapping_rem((*c).n_fc)
                                        as isize,
                                ) as *mut Dav1dFrameContext;
                                merge_pending_frame(f);
                                prev_t = (*f).task_thread.task_cur_prev as *mut Dav1dTask;
                                t = (if !prev_t.is_null() {
                                    (*prev_t).next
                                } else {
                                    (*f).task_thread.task_head
                                }) as *mut Dav1dTask;
                                while !t.is_null() {
                                    if !((*t).type_0 as u32
                                        == DAV1D_TASK_TYPE_INIT_CDF as i32 as u32)
                                    {
                                        if (*t).type_0 as u32
                                            == DAV1D_TASK_TYPE_TILE_ENTROPY as i32 as u32
                                            || (*t).type_0 as u32
                                                == DAV1D_TASK_TYPE_TILE_RECONSTRUCTION as i32 as u32
                                        {
                                            if check_tile(t, f, ((*c).n_fc > 1 as u32) as i32) == 0
                                            {
                                                current_block = 7;
                                                continue 's_107;
                                            }
                                        } else if (*t).recon_progress != 0 {
                                            let p: i32 = ((*t).type_0 as u32
                                                == DAV1D_TASK_TYPE_ENTROPY_PROGRESS as i32 as u32)
                                                as i32;
                                            let mut error: i32 =
                                                crate::platform::atomic_load_seqcst(
                                                    &raw mut (*f).task_thread.error,
                                                );
                                            if !(crate::platform::atomic_load_seqcst(
                                                &raw mut *((*f).task_thread.done)
                                                    .as_mut_ptr()
                                                    .offset(p as isize)
                                                    as *mut atomic_int,
                                            ) == 0
                                                || error != 0)
                                                as i32
                                                as core::ffi::c_long
                                                != 0
                                            {
                                                crate::platform::assertion(
                                                    (::core::mem::transmute::<
                                                        [u8; 18],
                                                        [core::ffi::c_char; 18],
                                                    >(*b"dav1d_worker_task\0"))
                                                        .as_ptr(),
                                                    b"thread_task.c\0" as *const u8 as *const core::ffi::c_char,
                                                    618,
                                                    b"!atomic_load(&f->task_thread.done[p]) || error\0"
                                                        as *const u8 as *const core::ffi::c_char,
                                                );
                                            } else {
                                            };
                                            let tile_row_base: i32 = (*(*f).frame_hdr).tiling.cols
                                                as i32
                                                * (*f).frame_thread.next_tile_row[p as usize];
                                            if p != 0 {
                                                let prog: *mut atomic_int =
                                                    &raw mut (*f).frame_thread.entropy_progress;
                                                let p1_0: i32 =
                                                    crate::platform::atomic_load_seqcst(prog);
                                                if p1_0 < (*t).sby {
                                                    current_block = 8;
                                                } else {
                                                    crate::platform::atomic_or_seqcst(
                                                        &raw mut (*f).task_thread.error,
                                                        (p1_0 == 2147483647 - 1) as i32,
                                                    );
                                                    current_block = 9;
                                                }
                                            } else {
                                                current_block = 9;
                                            }
                                            match current_block {
                                                8 => {}
                                                _ => {
                                                    let mut tc_0: i32 = 0;
                                                    loop {
                                                        if !(tc_0
                                                            < (*(*f).frame_hdr).tiling.cols as i32)
                                                        {
                                                            current_block = 10;
                                                            break;
                                                        }
                                                        let ts: *mut Dav1dTileState =
                                                            &raw mut *((*f).ts).offset(
                                                                (tile_row_base + tc_0) as isize,
                                                            )
                                                                as *mut Dav1dTileState;
                                                        let p2: i32 =
                                                            crate::platform::atomic_load_seqcst(
                                                                &raw mut *((*ts).progress)
                                                                    .as_mut_ptr()
                                                                    .offset(p as isize)
                                                                    as *mut atomic_int,
                                                            );
                                                        if p2 < (*t).recon_progress {
                                                            current_block = 8;
                                                            break;
                                                        }
                                                        crate::platform::atomic_or_seqcst(
                                                            &raw mut (*f).task_thread.error,
                                                            (p2 == 2147483647 - 1) as i32,
                                                        );
                                                        tc_0 += 1;
                                                    }
                                                    match current_block {
                                                        8 => {}
                                                        _ => {
                                                            if ((*t).sby + 1) < (*f).sbh {
                                                                let mut next_t: *mut Dav1dTask =
                                                                    &raw mut *t.offset(1)
                                                                        as *mut Dav1dTask;
                                                                *next_t = *t;
                                                                (*next_t).sby += 1;
                                                                let ntr: i32 =
                                                                    (*f).frame_thread.next_tile_row
                                                                        [p as usize]
                                                                        + 1;
                                                                let start: i32 = (*(*f).frame_hdr)
                                                                    .tiling
                                                                    .row_start_sb
                                                                    [ntr as usize]
                                                                    as i32;
                                                                if (*next_t).sby == start {
                                                                    (*f).frame_thread
                                                                        .next_tile_row
                                                                        [p as usize] = ntr;
                                                                }
                                                                (*next_t).recon_progress =
                                                                    (*next_t).sby + 1;
                                                                insert_task(f, next_t, 0);
                                                            }
                                                            current_block = 7;
                                                            continue 's_107;
                                                        }
                                                    }
                                                }
                                            }
                                        } else if (*t).type_0 as u32
                                            == DAV1D_TASK_TYPE_CDEF as i32 as u32
                                        {
                                            let mut prog_0: *mut atomic_uint =
                                                (*f).frame_thread.copy_lpf_progress;
                                            let p1_1: i32 = crate::platform::atomic_load_seqcst(
                                                &raw mut *prog_0
                                                    .offset(((*t).sby - 1 >> 5) as isize)
                                                    as *mut atomic_uint,
                                            )
                                                as i32;
                                            if p1_1 as u32 & (1 as u32) << ((*t).sby - 1 & 31) != 0
                                            {
                                                current_block = 7;
                                                continue 's_107;
                                            }
                                        } else {
                                            if ((*t).deblock_progress == 0) as i32
                                                as core::ffi::c_long
                                                != 0
                                            {
                                                crate::platform::assertion(
                                                    (::core::mem::transmute::<
                                                        [u8; 18],
                                                        [core::ffi::c_char; 18],
                                                    >(
                                                        *b"dav1d_worker_task\0"
                                                    ))
                                                    .as_ptr(),
                                                    b"thread_task.c\0" as *const u8
                                                        as *const core::ffi::c_char,
                                                    652,
                                                    b"t->deblock_progress\0" as *const u8
                                                        as *const core::ffi::c_char,
                                                );
                                            } else {
                                            };
                                            let p1_2: i32 = crate::platform::atomic_load_seqcst(
                                                &raw mut (*f).frame_thread.deblock_progress,
                                            );
                                            if p1_2 >= (*t).deblock_progress {
                                                crate::platform::atomic_or_seqcst(
                                                    &raw mut (*f).task_thread.error,
                                                    (p1_2 == 2147483647 - 1) as i32,
                                                );
                                                current_block = 7;
                                                continue 's_107;
                                            }
                                        }
                                    }
                                    prev_t = t;
                                    t = (*t).next as *mut Dav1dTask;
                                    (*f).task_thread.task_cur_prev = prev_t as *mut Dav1dTask;
                                }
                                (*ttd).cur = ((*ttd).cur).wrapping_add(1);
                                current_block = 6;
                            } else {
                                if reset_task_cur(c, ttd, UINT_MAX) != 0 {
                                    continue 's_18;
                                }
                                if merge_pending(c) != 0 {
                                    continue 's_18;
                                } else {
                                    current_block = 11;
                                    break;
                                }
                            }
                        }
                        _ => {
                            if !prev_t.is_null() {
                                (*prev_t).next = (*t).next;
                            } else {
                                (*f).task_thread.task_head = (*t).next;
                            }
                            if ((*t).next).is_null() {
                                (*f).task_thread.task_tail = prev_t as *mut Dav1dTask;
                            }
                            if (*t).type_0 as u32 > DAV1D_TASK_TYPE_INIT_CDF as i32 as u32
                                && ((*f).task_thread.task_head).is_null()
                            {
                                (*ttd).cur = ((*ttd).cur).wrapping_add(1);
                            }
                            (*t).next = 0 as *mut Dav1dTask;
                            crate::platform::atomic_store_seqcst(&raw mut (*ttd).cond_signaled, 1);
                            pthread_cond_signal(&raw mut (*ttd).cond);
                            pthread_mutex_unlock(&raw mut (*ttd).lock);
                            current_block = 12;
                            break;
                        }
                    }
                }
                match current_block {
                    11 => {}
                    _ => {
                        loop {
                            flush = crate::platform::atomic_load_seqcst((*c).flush);
                            error_0 = crate::platform::atomic_or_seqcst(
                                &raw mut (*f).task_thread.error,
                                flush,
                            ) | flush;
                            (*tc).f = f;
                            sby = (*t).sby;
                            match (*t).type_0 as u32 {
                                0 => {
                                    if !((*c).n_fc > 1 as u32) as i32 as core::ffi::c_long != 0 {
                                        crate::platform::assertion(
                                            (::core::mem::transmute::<
                                                [u8; 18],
                                                [core::ffi::c_char; 18],
                                            >(
                                                *b"dav1d_worker_task\0"
                                            ))
                                            .as_ptr(),
                                            b"thread_task.c\0" as *const u8
                                                as *const core::ffi::c_char,
                                            701,
                                            b"c->n_fc > 1\0" as *const u8
                                                as *const core::ffi::c_char,
                                        );
                                    } else {
                                    };
                                    let mut res: i32 = dav1d_decode_frame_init(f);
                                    let mut p1_3: i32 = (if !((*f).in_cdf.progress).is_null() {
                                        crate::platform::atomic_load_seqcst((*f).in_cdf.progress)
                                    } else {
                                        1 as u32
                                    })
                                        as i32;
                                    if res != 0 || p1_3 == TILE_ERROR {
                                        pthread_mutex_lock(&raw mut (*ttd).lock);
                                        abort_frame(f, if res != 0 { res } else { -22 });
                                        reset_task_cur(c, ttd, (*t).frame_idx);
                                        continue 's_18;
                                    } else {
                                        (*t).type_0 = DAV1D_TASK_TYPE_INIT_CDF;
                                        if p1_3 != 0 {
                                            continue;
                                        }
                                        add_pending(f, t);
                                        pthread_mutex_lock(&raw mut (*ttd).lock);
                                        continue 's_18;
                                    }
                                }
                                1 => {
                                    if !((*c).n_fc > 1 as u32) as i32 as core::ffi::c_long != 0 {
                                        crate::platform::assertion(
                                            (::core::mem::transmute::<
                                                [u8; 18],
                                                [core::ffi::c_char; 18],
                                            >(
                                                *b"dav1d_worker_task\0"
                                            ))
                                            .as_ptr(),
                                            b"thread_task.c\0" as *const u8
                                                as *const core::ffi::c_char,
                                            717,
                                            b"c->n_fc > 1\0" as *const u8
                                                as *const core::ffi::c_char,
                                        );
                                    } else {
                                    };
                                    let mut res_0: i32 = -22;
                                    if crate::platform::atomic_load_seqcst(
                                        &raw mut (*f).task_thread.error as *mut atomic_int,
                                    ) == 0
                                    {
                                        res_0 = dav1d_decode_frame_init_cdf(f);
                                    }
                                    if (*(*f).frame_hdr).refresh_context as i32 != 0
                                        && (*f).task_thread.update_set == 0
                                    {
                                        crate::platform::atomic_store_seqcst(
                                            (*f).out_cdf.progress,
                                            (if res_0 < 0 { 2147483647 - 1 } else { 1 }) as u32,
                                        );
                                    }
                                    let mut p_0: i32 = 1;
                                    while p_0 <= 2 && res_0 == 0 {
                                        res_0 = dav1d_task_create_tile_sbrow(f, p_0, 0);
                                        p_0 += 1;
                                    }
                                    pthread_mutex_lock(&raw mut (*ttd).lock);
                                    if res_0 != 0 {
                                        abort_frame(f, -12);
                                        reset_task_cur(c, ttd, (*t).frame_idx);
                                        crate::platform::atomic_store_seqcst(
                                            &raw mut (*f).task_thread.init_done,
                                            1,
                                        );
                                    }
                                    continue 's_18;
                                }
                                2 | 4 => {
                                    let p_1: i32 = ((*t).type_0 as u32
                                        == DAV1D_TASK_TYPE_TILE_ENTROPY as i32 as u32)
                                        as i32;
                                    let tile_idx: i32 = t
                                        .offset_from((*f).task_thread.tile_tasks[p_1 as usize])
                                        as core::ffi::c_long
                                        as i32;
                                    let ts_0: *mut Dav1dTileState = &raw mut *((*f).ts)
                                        .offset(tile_idx as isize)
                                        as *mut Dav1dTileState;
                                    (*tc).ts = ts_0;
                                    (*tc).by = sby << (*f).sb_shift;
                                    let uses_2pass: i32 = ((*c).n_fc > 1 as u32) as i32;
                                    (*tc).frame_thread.pass = if uses_2pass == 0 {
                                        0
                                    } else {
                                        1 + ((*t).type_0 as u32
                                            == DAV1D_TASK_TYPE_TILE_RECONSTRUCTION as i32 as u32)
                                            as i32
                                    };
                                    if error_0 == 0 {
                                        error_0 = dav1d_decode_tile_sbrow(tc);
                                    }
                                    let progress: i32 =
                                        if error_0 != 0 { TILE_ERROR } else { 1 + sby };
                                    crate::platform::atomic_or_seqcst(
                                        &raw mut (*f).task_thread.error,
                                        error_0,
                                    );
                                    if (sby + 1) << (*f).sb_shift < (*ts_0).tiling.row_end {
                                        (*t).sby += 1;
                                        (*t).deps_skip = 0;
                                        if check_tile(t, f, uses_2pass) == 0 {
                                            crate::platform::atomic_store_seqcst(
                                                &raw mut *((*ts_0).progress)
                                                    .as_mut_ptr()
                                                    .offset(p_1 as isize)
                                                    as *mut atomic_int,
                                                progress,
                                            );
                                            reset_task_cur_async(ttd, (*t).frame_idx, (*c).n_fc);
                                            if crate::platform::atomic_or_seqcst(
                                                &raw mut (*ttd).cond_signaled as *mut atomic_int,
                                                1,
                                            ) == 0
                                            {
                                                pthread_cond_signal(&raw mut (*ttd).cond);
                                            }
                                        } else {
                                            crate::platform::atomic_store_seqcst(
                                                &raw mut *((*ts_0).progress)
                                                    .as_mut_ptr()
                                                    .offset(p_1 as isize)
                                                    as *mut atomic_int,
                                                progress,
                                            );
                                            add_pending(f, t);
                                            pthread_mutex_lock(&raw mut (*ttd).lock);
                                            continue 's_18;
                                        }
                                    } else {
                                        pthread_mutex_lock(&raw mut (*ttd).lock);
                                        crate::platform::atomic_store_seqcst(
                                            &raw mut *((*ts_0).progress)
                                                .as_mut_ptr()
                                                .offset(p_1 as isize)
                                                as *mut atomic_int,
                                            progress,
                                        );
                                        reset_task_cur(c, ttd, (*t).frame_idx);
                                        error_0 = crate::platform::atomic_load_seqcst(
                                            &raw mut (*f).task_thread.error,
                                        );
                                        if (*(*f).frame_hdr).refresh_context as i32 != 0
                                            && (*tc).frame_thread.pass <= 1
                                            && (*f).task_thread.update_set != 0
                                            && (*(*f).frame_hdr).tiling.update as i32 == tile_idx
                                        {
                                            if error_0 == 0 {
                                                dav1d_cdf_thread_update(
                                                    (*f).frame_hdr,
                                                    (*f).out_cdf.data.cdf,
                                                    &raw mut (*((*f).ts).offset(
                                                        (*(*f).frame_hdr).tiling.update as isize,
                                                    ))
                                                    .cdf,
                                                );
                                            }
                                            if (*c).n_fc > 1 as u32 {
                                                crate::platform::atomic_store_seqcst(
                                                    (*f).out_cdf.progress,
                                                    (if error_0 != 0 { 2147483647 - 1 } else { 1 })
                                                        as u32,
                                                );
                                            }
                                        }
                                        if crate::platform::atomic_xsub_seqcst(
                                            &raw mut (*f).task_thread.task_counter
                                                as *mut atomic_int,
                                            1,
                                        ) - 1
                                            == 0
                                            && crate::platform::atomic_load_seqcst(
                                                &raw mut *((*f).task_thread.done)
                                                    .as_mut_ptr()
                                                    .offset(0)
                                                    as *mut atomic_int,
                                            ) != 0
                                            && (uses_2pass == 0
                                                || crate::platform::atomic_load_seqcst(
                                                    &raw mut *((*f).task_thread.done)
                                                        .as_mut_ptr()
                                                        .offset(1)
                                                        as *mut atomic_int,
                                                ) != 0)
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
                                        if !(crate::platform::atomic_load_seqcst(
                                            &raw mut (*f).task_thread.task_counter
                                                as *mut atomic_int,
                                        ) >= 0) as i32
                                            as core::ffi::c_long
                                            != 0
                                        {
                                            crate::platform::assertion(
                                                (::core::mem::transmute::<
                                                    [u8; 18],
                                                    [core::ffi::c_char; 18],
                                                >(
                                                    *b"dav1d_worker_task\0"
                                                ))
                                                .as_ptr(),
                                                b"thread_task.c\0" as *const u8
                                                    as *const core::ffi::c_char,
                                                787,
                                                b"atomic_load(&f->task_thread.task_counter) >= 0\0"
                                                    as *const u8
                                                    as *const core::ffi::c_char,
                                            );
                                        } else {
                                        };
                                        if crate::platform::atomic_or_seqcst(
                                            &raw mut (*ttd).cond_signaled as *mut atomic_int,
                                            1,
                                        ) == 0
                                        {
                                            pthread_cond_signal(&raw mut (*ttd).cond);
                                        }
                                        continue 's_18;
                                    }
                                }
                                5 => {
                                    if crate::platform::atomic_load_seqcst(
                                        &raw mut (*f).task_thread.error as *mut atomic_int,
                                    ) == 0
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
                                    ) != 0
                                    {
                                        continue 's_18;
                                    } else {
                                        current_block = 13;
                                        break;
                                    }
                                }
                                6 => {
                                    current_block = 13;
                                    break;
                                }
                                7 => {
                                    current_block = 14;
                                    break;
                                }
                                8 => {
                                    current_block = 15;
                                    break;
                                }
                                9 => {
                                    current_block = 16;
                                    break;
                                }
                                10 => {
                                    current_block = 17;
                                    break;
                                }
                                3 => {
                                    current_block = 18;
                                    break;
                                }
                                _ => {
                                    abort();
                                }
                            }
                        }
                        match current_block {
                            13 => {
                                if crate::platform::atomic_load_seqcst(
                                    &raw mut (*f).task_thread.error as *mut atomic_int,
                                ) == 0
                                {
                                    ((*f).bd_fn.filter_sbrow_deblock_rows)
                                        .expect("non-null function pointer")(
                                        f, sby
                                    );
                                }
                                if (*(*f).frame_hdr).loopfilter.level_y[0] as i32 != 0
                                    || (*(*f).frame_hdr).loopfilter.level_y[1] as i32 != 0
                                {
                                    error_0 = crate::platform::atomic_load_seqcst(
                                        &raw mut (*f).task_thread.error,
                                    );
                                    crate::platform::atomic_store_seqcst(
                                        &raw mut (*f).frame_thread.deblock_progress,
                                        if error_0 != 0 {
                                            2147483647 - 1
                                        } else {
                                            sby + 1
                                        },
                                    );
                                    reset_task_cur_async(ttd, (*t).frame_idx, (*c).n_fc);
                                    if crate::platform::atomic_or_seqcst(
                                        &raw mut (*ttd).cond_signaled as *mut atomic_int,
                                        1,
                                    ) == 0
                                    {
                                        pthread_cond_signal(&raw mut (*ttd).cond);
                                    }
                                } else if (*(*f).seq_hdr).cdef as i32 != 0
                                    || (*f).lf.restore_planes != 0
                                {
                                    crate::platform::atomic_or_seqcst(
                                        &raw mut *((*f).frame_thread.copy_lpf_progress)
                                            .offset((sby >> 5) as isize)
                                            as *mut atomic_uint,
                                        (1 as u32) << (sby & 31),
                                    );
                                    if sby != 0 {
                                        let mut prog_1: i32 = crate::platform::atomic_load_seqcst(
                                            &raw mut *((*f).frame_thread.copy_lpf_progress)
                                                .offset((sby - 1 >> 5) as isize)
                                                as *mut atomic_uint,
                                        )
                                            as i32;
                                        if !prog_1 as u32 & (1 as u32) << (sby - 1 & 31) != 0 {
                                            (*t).type_0 = DAV1D_TASK_TYPE_CDEF;
                                            (*t).deblock_progress = 0;
                                            (*t).recon_progress = (*t).deblock_progress;
                                            add_pending(f, t);
                                            pthread_mutex_lock(&raw mut (*ttd).lock);
                                            continue;
                                        }
                                    }
                                }
                                current_block = 14;
                            }
                            _ => {}
                        }
                        match current_block {
                            14 => {
                                if (*(*f).seq_hdr).cdef != 0 {
                                    if crate::platform::atomic_load_seqcst(
                                        &raw mut (*f).task_thread.error as *mut atomic_int,
                                    ) == 0
                                    {
                                        ((*f).bd_fn.filter_sbrow_cdef)
                                            .expect("non-null function pointer")(
                                            tc, sby
                                        );
                                    }
                                    reset_task_cur_async(ttd, (*t).frame_idx, (*c).n_fc);
                                    if crate::platform::atomic_or_seqcst(
                                        &raw mut (*ttd).cond_signaled as *mut atomic_int,
                                        1,
                                    ) == 0
                                    {
                                        pthread_cond_signal(&raw mut (*ttd).cond);
                                    }
                                }
                                current_block = 15;
                            }
                            _ => {}
                        }
                        match current_block {
                            15 => {
                                if (*(*f).frame_hdr).width[0] != (*(*f).frame_hdr).width[1] {
                                    if crate::platform::atomic_load_seqcst(
                                        &raw mut (*f).task_thread.error as *mut atomic_int,
                                    ) == 0
                                    {
                                        ((*f).bd_fn.filter_sbrow_resize)
                                            .expect("non-null function pointer")(
                                            f, sby
                                        );
                                    }
                                }
                                current_block = 16;
                            }
                            _ => {}
                        }
                        match current_block {
                            16 => {
                                if crate::platform::atomic_load_seqcst(
                                    &raw mut (*f).task_thread.error as *mut atomic_int,
                                ) == 0
                                    && (*f).lf.restore_planes != 0
                                {
                                    ((*f).bd_fn.filter_sbrow_lr)
                                        .expect("non-null function pointer")(
                                        f, sby
                                    );
                                }
                                current_block = 17;
                            }
                            _ => {}
                        }
                        match current_block {
                            17 => {}
                            _ => {}
                        }
                        let uses_2pass_0: i32 = ((*c).n_fc > 1 as u32) as i32;
                        let sbh: i32 = (*f).sbh;
                        let sbsz: i32 = (*f).sb_step * 4;
                        if (*t).type_0 as u32 == DAV1D_TASK_TYPE_ENTROPY_PROGRESS as i32 as u32 {
                            error_0 = crate::platform::atomic_load_seqcst(
                                &raw mut (*f).task_thread.error,
                            );
                            let y: u32 = if sby + 1 == sbh {
                                UINT_MAX
                            } else {
                                ((sby + 1) as u32).wrapping_mul(sbsz as u32)
                            };
                            if !((*c).n_fc > 1 as u32) as i32 as core::ffi::c_long != 0 {
                                crate::platform::assertion(
                                    (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                                        *b"dav1d_worker_task\0",
                                    ))
                                    .as_ptr(),
                                    b"thread_task.c\0" as *const u8 as *const core::ffi::c_char,
                                    862,
                                    b"c->n_fc > 1\0" as *const u8 as *const core::ffi::c_char,
                                );
                            } else {
                            };
                            if !((*f).sr_cur.p.data[0]).is_null() {
                                crate::platform::atomic_store_seqcst(
                                    &raw mut *((*f).sr_cur.progress).offset(0) as *mut atomic_uint,
                                    if error_0 != 0 {
                                        (2147483647 as u32)
                                            .wrapping_mul(2 as u32)
                                            .wrapping_add(1 as u32)
                                            .wrapping_sub(1 as u32)
                                    } else {
                                        y
                                    },
                                );
                            }
                            crate::platform::atomic_store_seqcst(
                                &raw mut (*f).frame_thread.entropy_progress,
                                if error_0 != 0 {
                                    2147483647 - 1
                                } else {
                                    sby + 1
                                },
                            );
                            if sby + 1 == sbh {
                                crate::platform::atomic_store_seqcst(
                                    &raw mut *((*f).task_thread.done).as_mut_ptr().offset(1)
                                        as *mut atomic_int,
                                    1,
                                );
                            }
                            pthread_mutex_lock(&raw mut (*ttd).lock);
                            let num_tasks: i32 = crate::platform::atomic_xsub_seqcst(
                                &raw mut (*f).task_thread.task_counter,
                                1,
                            ) - 1;
                            if (sby + 1) < sbh && num_tasks != 0 {
                                reset_task_cur(c, ttd, (*t).frame_idx);
                                continue;
                            } else {
                                if num_tasks == 0
                                    && crate::platform::atomic_load_seqcst(
                                        &raw mut *((*f).task_thread.done).as_mut_ptr().offset(0)
                                            as *mut atomic_int,
                                    ) != 0
                                    && crate::platform::atomic_load_seqcst(
                                        &raw mut *((*f).task_thread.done).as_mut_ptr().offset(1)
                                            as *mut atomic_int,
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
                                reset_task_cur(c, ttd, (*t).frame_idx);
                                continue;
                            }
                        } else {
                            crate::platform::atomic_or_seqcst(
                                &raw mut *((*f).frame_thread.frame_progress)
                                    .offset((sby >> 5) as isize)
                                    as *mut atomic_uint,
                                (1 as u32) << (sby & 31),
                            );
                            pthread_mutex_lock(&raw mut (*f).task_thread.lock);
                            sby = get_frame_progress(c, f);
                            error_0 = crate::platform::atomic_load_seqcst(
                                &raw mut (*f).task_thread.error,
                            );
                            let y_0: u32 = if sby + 1 == sbh {
                                UINT_MAX
                            } else {
                                ((sby + 1) as u32).wrapping_mul(sbsz as u32)
                            };
                            if (*c).n_fc > 1 as u32 && !((*f).sr_cur.p.data[0]).is_null() {
                                crate::platform::atomic_store_seqcst(
                                    &raw mut *((*f).sr_cur.progress).offset(1) as *mut atomic_uint,
                                    if error_0 != 0 {
                                        (2147483647 as u32)
                                            .wrapping_mul(2 as u32)
                                            .wrapping_add(1 as u32)
                                            .wrapping_sub(1 as u32)
                                    } else {
                                        y_0
                                    },
                                );
                            }
                            pthread_mutex_unlock(&raw mut (*f).task_thread.lock);
                            if sby + 1 == sbh {
                                crate::platform::atomic_store_seqcst(
                                    &raw mut *((*f).task_thread.done).as_mut_ptr().offset(0)
                                        as *mut atomic_int,
                                    1,
                                );
                            }
                            pthread_mutex_lock(&raw mut (*ttd).lock);
                            let num_tasks_0: i32 = crate::platform::atomic_xsub_seqcst(
                                &raw mut (*f).task_thread.task_counter,
                                1,
                            ) - 1;
                            if (sby + 1) < sbh && num_tasks_0 != 0 {
                                reset_task_cur(c, ttd, (*t).frame_idx);
                                continue;
                            } else {
                                if num_tasks_0 == 0
                                    && crate::platform::atomic_load_seqcst(
                                        &raw mut *((*f).task_thread.done).as_mut_ptr().offset(0)
                                            as *mut atomic_int,
                                    ) != 0
                                    && (uses_2pass_0 == 0
                                        || crate::platform::atomic_load_seqcst(
                                            &raw mut *((*f).task_thread.done).as_mut_ptr().offset(1)
                                                as *mut atomic_int,
                                        ) != 0)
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
                                reset_task_cur(c, ttd, (*t).frame_idx);
                                continue;
                            }
                        }
                    }
                }
            }
        }
        (*tc).task_thread.flushed = 1;
        pthread_cond_signal(&raw mut (*tc).task_thread.td.cond);
        crate::platform::atomic_store_seqcst(&raw mut (*ttd).cond_signaled, 0);
        pthread_cond_wait(&raw mut (*ttd).cond, &raw mut (*ttd).lock);
        (*tc).task_thread.flushed = 0;
        reset_task_cur(c, ttd, UINT_MAX);
    }
    pthread_mutex_unlock(&raw mut (*ttd).lock);
    return core::ptr::null_mut::<core::ffi::c_void>();
}
