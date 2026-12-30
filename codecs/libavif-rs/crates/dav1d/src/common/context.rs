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

// Ported from upstream/dav1d/src/lib.c.

#![warn(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]

use core::ffi::c_void;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicBool, Ordering};
use core::{mem, ptr, slice};
use std::sync::Once;
use std::thread::JoinHandle;

use libc::free;

use crate::b16::fg_apply_tmpl::dav1d_apply_grain_16bpc;
use crate::b8::fg_apply_tmpl::dav1d_apply_grain_8bpc;
use crate::common::cdf::{dav1d_cdf_thread_unref, CdfPool};
use crate::common::cpu::{dav1d_init_cpu, dav1d_num_logical_processors};
use crate::common::data::{dav1d_data_ref, dav1d_data_unref};
use crate::common::decode::dav1d_submit_frame;
use crate::common::mem::{HeaderPool, MemPool};
use crate::common::obu::{dav1d_parse_obus, ObuContext, ObuOutcome};
use crate::common::picture::{
    dav1d_picture_alloc_copy, dav1d_picture_move_ref, dav1d_picture_unref,
    dav1d_thread_picture_move_ref, dav1d_thread_picture_unref, PictureAllocator,
};
use crate::common::thread_task::{dav1d_task_delayed_fg, dav1d_task_stop, dav1d_worker_task};
use crate::common::wedge::dav1d_init_ii_wedge_masks;
use crate::decoder::{Logger, Settings};
use crate::platform::{alloc_aligned, fault_fails, free_aligned};
use crate::types::*;

/// The error without memory, and without a thread or a lock.
const OUT_OF_MEMORY: i32 = -libc::ENOMEM;

/// The context needs more data, or somebody has to get a picture first.
pub(crate) const AGAIN: i32 = -libc::EAGAIN;

/// Worker thread stack size matching upstream dav1d (`1 MiB`).
const WORKER_STACK_SIZE: usize = 1024 * 1024;

/// Wrapper transferring a raw pointer across a thread spawn boundary while
/// preserving strict pointer provenance under Miri.
#[repr(transparent)]
struct SendPtr<T>(*mut T);

// SAFETY: `SendPtr<T>` only transports a pointer whose synchronization and
// lifetime invariants are upheld by the caller (`join_threads` joins every
// worker before the pointee is freed).
unsafe impl<T> Send for SendPtr<T> {}

fn init_cpu() {
    dav1d_init_cpu();
}

/// Computes the number of worker threads to use.
fn thread_count(logger: Option<&Logger>, threads: u32) -> u32 {
    match threads {
        0 => dav1d_num_logical_processors(logger).clamp(1, DAV1D_MAX_THREADS) as u32,
        threads => threads,
    }
}

/// Whether `picture` carries active film grain synthesis parameters.
fn has_grain(picture: &Dav1dPicture) -> bool {
    let data = &picture
        .frame_hdr_ref
        .as_ref()
        .expect("output picture has frame header")
        .as_frame_hdr()
        .film_grain
        .data;
    data.num_y_points != 0
        || data.num_uv_points != [0; 2]
        || data.clip_to_restricted_range != 0 && data.chroma_scaling_from_luma != 0
}

/// Whether only the highest spatial layer is emitted as an output picture.
fn is_one_layer(all_layers: i32, max_spatial_id: i32) -> bool {
    all_layers == 0 && max_spatial_id != 0
}

/// Allocates `count` zero-initialized elements of `T` aligned to `align`.
///
/// # Safety
/// Caller must ensure `align` is a valid alignment for [`alloc_aligned`] and
/// must pair the returned allocation with [`free_aligned`].
unsafe fn alloc_zeroed<T>(count: usize, align: usize) -> Result<NonNull<T>, i32> {
    let bytes = count.checked_mul(size_of::<T>()).ok_or(OUT_OF_MEMORY)?;
    // SAFETY: `align` is forwarded to `alloc_aligned`; null is checked immediately.
    let memory = unsafe { alloc_aligned(bytes, align) }.cast::<T>();
    let ptr = NonNull::new(memory).ok_or(OUT_OF_MEMORY)?;
    // SAFETY: `ptr` is non-null, aligned, and exclusively owned for `count` `T`s.
    unsafe { ptr.as_ptr().write_bytes(0, count) };
    Ok(ptr)
}

/// Initializes all Rust-owned fields of a freshly zero-allocated [`Dav1dContext`]
/// before any fallible step runs, so [`free_context`] can always drop them safely.
///
/// # Safety
/// `c` must point to freshly zero-allocated, 64-byte-aligned memory for one [`Dav1dContext`].
unsafe fn init_context_owned_fields(c: *mut Dav1dContext, logger: Option<Logger>) {
    // SAFETY: `c` is uniquely owned and zero-initialized; writing each Rust-owned
    // field in place establishes valid values before any reads or drops occur.
    unsafe {
        (&raw mut (*c).logger).write(logger);
        (&raw mut (*c).tile).write(None);
        (&raw mut (*c).seq_hdr_pool).write(None);
        (&raw mut (*c).frame_hdr_pool).write(None);
        (&raw mut (*c).segmap_pool).write(None);
        (&raw mut (*c).refmvs_pool).write(None);
        (&raw mut (*c).cdf_pool).write(None);
        (&raw mut (*c).picture_pool).write(None);
        (&raw mut (*c).seq_hdr_ref).write(None);
        (&raw mut (*c).frame_hdr_ref).write(None);
        (&raw mut (*c).content_light_ref).write(None);
        (&raw mut (*c).mastering_display_ref).write(None);
        (&raw mut (*c).itut_t35_ref).write(None);
        (&raw mut (*c).in_0).write(Dav1dData::EMPTY);
        (&raw mut (*c).out).write(Dav1dThreadPicture::EMPTY);
        (&raw mut (*c).cache).write(Dav1dThreadPicture::EMPTY);
        (&raw mut (*c).flush).write(AtomicBool::new(false));
        TaskThreadData::init_in_place(&raw mut (*c).task_thread);
        (&raw mut (*c).workers).write(Vec::new());
        for i in 0..8 {
            (&raw mut (*c).refs[i].p).write(Dav1dThreadPicture::EMPTY);
            (&raw mut (*c).refs[i].segmap).write(None);
            (&raw mut (*c).refs[i].refmvs).write(None);
            (&raw mut (*c).cdf[i]).write(CdfThreadContext::EMPTY);
        }
    }
}

/// Drops all Rust-owned fields of a [`Dav1dContext`] before its raw allocation is freed.
///
/// # Safety
/// `c` must have been initialized by [`init_context_owned_fields`], all worker
/// threads must already have been joined, and `c` must not be accessed after return.
unsafe fn drop_context_owned_fields(c: *mut Dav1dContext) {
    // SAFETY: `c` is exclusively owned after workers have joined; each field was
    // initialized by `init_context_owned_fields` and is dropped exactly once.
    unsafe {
        (&raw mut (*c).in_0).drop_in_place();
        (&raw mut (*c).out).drop_in_place();
        (&raw mut (*c).cache).drop_in_place();
        for i in 0..8 {
            (&raw mut (*c).refs[i].p).drop_in_place();
            (&raw mut (*c).refs[i].segmap).drop_in_place();
            (&raw mut (*c).refs[i].refmvs).drop_in_place();
            (&raw mut (*c).cdf[i]).drop_in_place();
        }
        (&raw mut (*c).seq_hdr_ref).drop_in_place();
        (&raw mut (*c).frame_hdr_ref).drop_in_place();
        (&raw mut (*c).content_light_ref).drop_in_place();
        (&raw mut (*c).mastering_display_ref).drop_in_place();
        (&raw mut (*c).itut_t35_ref).drop_in_place();
        (&raw mut (*c).seq_hdr_pool).drop_in_place();
        (&raw mut (*c).frame_hdr_pool).drop_in_place();
        (&raw mut (*c).segmap_pool).drop_in_place();
        (&raw mut (*c).refmvs_pool).drop_in_place();
        (&raw mut (*c).cdf_pool).drop_in_place();
        (&raw mut (*c).picture_pool).drop_in_place();
        (&raw mut (*c).tile).drop_in_place();
        (&raw mut (*c).workers).drop_in_place();
        (&raw mut (*c).task_thread).drop_in_place();
        (&raw mut (*c).flush).drop_in_place();
        (&raw mut (*c).logger).drop_in_place();
    }
}

/// Initializes all Rust-owned fields of a freshly zero-allocated [`Dav1dFrameContext`].
///
/// # Safety
/// `f` must point to freshly zero-allocated, 32-byte-aligned memory for one [`Dav1dFrameContext`].
unsafe fn init_frame_owned_fields(f: *mut Dav1dFrameContext) {
    // SAFETY: `f` is uniquely owned and zero-initialized; writing each Rust-owned
    // field in place establishes valid values before any reads or drops occur.
    unsafe {
        (&raw mut (*f).seq_hdr_ref).write(None);
        (&raw mut (*f).frame_hdr_ref).write(None);
        for i in 0..7 {
            (&raw mut (*f).refp[i]).write(Dav1dThreadPicture::EMPTY);
            (&raw mut (*f).ref_mvs_ref[i]).write(None);
        }
        (&raw mut (*f).cur).write(Dav1dPicture::EMPTY);
        (&raw mut (*f).sr_cur).write(Dav1dThreadPicture::EMPTY);
        (&raw mut (*f).mvs_ref).write(None);
        (&raw mut (*f).cur_segmap_ref).write(None);
        (&raw mut (*f).prev_segmap_ref).write(None);
        (&raw mut (*f).in_cdf).write(CdfThreadContext::EMPTY);
        (&raw mut (*f).out_cdf).write(CdfThreadContext::EMPTY);
        (&raw mut (*f).rf).write(RefMvsFrame::new());
        (&raw mut (*f).qm).write([[None; 3]; 19]);
        (&raw mut (*f).frame_thread).write(Dav1dFrameContextFrameThread::new());
        (&raw mut (*f).task_thread).write(Dav1dFrameContextTaskThread::new());
    }
}

/// Drops all Rust-owned fields of a [`Dav1dFrameContext`] before its raw allocation is freed.
///
/// # Safety
/// `f` must have been initialized by [`init_frame_owned_fields`], all worker
/// threads must already have been joined, and `f` must not be accessed after return.
unsafe fn drop_frame_owned_fields(f: *mut Dav1dFrameContext) {
    // SAFETY: `f` is exclusively owned after workers have joined; each field is dropped once.
    unsafe {
        (&raw mut (*f).seq_hdr_ref).drop_in_place();
        (&raw mut (*f).frame_hdr_ref).drop_in_place();
        for i in 0..7 {
            (&raw mut (*f).refp[i]).drop_in_place();
            (&raw mut (*f).ref_mvs_ref[i]).drop_in_place();
        }
        (&raw mut (*f).cur).drop_in_place();
        (&raw mut (*f).sr_cur).drop_in_place();
        (&raw mut (*f).mvs_ref).drop_in_place();
        (&raw mut (*f).cur_segmap_ref).drop_in_place();
        (&raw mut (*f).prev_segmap_ref).drop_in_place();
        (&raw mut (*f).in_cdf).drop_in_place();
        (&raw mut (*f).out_cdf).drop_in_place();
        (&raw mut (*f).rf).drop_in_place();
        (&raw mut (*f).frame_thread).drop_in_place();
        (&raw mut (*f).task_thread).drop_in_place();
    }
}

/// Projects narrow, non-scheduler fields of `c` into an [`ObuContext`] without
/// forming `&Dav1dContext` or `&mut Dav1dContext` across `c.task_thread` or `c.flush`.
///
/// # Safety
/// - `c` must point to a live, initialized [`Dav1dContext`].
/// - The caller must hold exclusive access to all stream/OBU fields of `c`
///   (everything except `c.task_thread`, `c.flush`, and `c.fc`) for `'a`.
unsafe fn project_obu_context<'a>(c: *mut Dav1dContext) -> ObuContext<'a> {
    // SAFETY: every projected field is disjoint from `c.task_thread`, `c.flush`,
    // and `c.fc`, so concurrent worker accesses to scheduler state never alias.
    unsafe {
        ObuContext {
            strict_std_compliance: *(&raw const (*c).strict_std_compliance) != 0,
            operating_point: *(&raw const (*c).operating_point),
            frame_size_limit: *(&raw const (*c).frame_size_limit),
            decode_frame_type: *(&raw const (*c).decode_frame_type),
            logger: (&*(&raw const (*c).logger)).as_ref(),
            operating_point_idc: &mut *(&raw mut (*c).operating_point_idc),
            max_spatial_id: &mut *(&raw mut (*c).max_spatial_id),
            seq_hdr_pool: (&*(&raw const (*c).seq_hdr_pool)).as_ref(),
            seq_hdr_ref: &mut *(&raw mut (*c).seq_hdr_ref),
            seq_hdr: &mut *(&raw mut (*c).seq_hdr),
            frame_hdr_pool: (&*(&raw const (*c).frame_hdr_pool)).as_ref(),
            frame_hdr_ref: &mut *(&raw mut (*c).frame_hdr_ref),
            frame_hdr: &mut *(&raw mut (*c).frame_hdr),
            content_light_ref: &mut *(&raw mut (*c).content_light_ref),
            content_light: &mut *(&raw mut (*c).content_light),
            mastering_display_ref: &mut *(&raw mut (*c).mastering_display_ref),
            mastering_display: &mut *(&raw mut (*c).mastering_display),
            itut_t35_ref: &mut *(&raw mut (*c).itut_t35_ref),
            tile: &mut *(&raw mut (*c).tile),
            n_tiles: &mut *(&raw mut (*c).n_tiles),
            refs: &mut *(&raw mut (*c).refs),
            cdf: &mut *(&raw mut (*c).cdf),
            out: &mut *(&raw mut (*c).out),
            frame_flags: &mut *(&raw mut (*c).frame_flags),
            event_flags: &mut *(&raw mut (*c).event_flags),
            cached_error_timestamp: &mut *(&raw mut (*c).cached_error_timestamp),
        }
    }
}

/// Zero-allocation worker thread entry payload carrying a worker's exclusively
/// owned [`Dav1dTaskContext`] pointer with strict provenance.
struct WorkerEntry(SendPtr<Dav1dTaskContext>);

impl WorkerEntry {
    fn run(self) {
        let tc_ptr = self.0;
        // SAFETY: `tc_ptr.0` points to this worker's exclusively owned `Dav1dTaskContext`
        // slot, and `join_threads` joins this handle before freeing `tc`/`fc`/`c`.
        unsafe { dav1d_worker_task(tc_ptr.0) };
    }
}

/// Spawns one worker thread for `tc` via the provided spawner closure, updating
/// `live_workers` atomically under `ttd.state` so rollback and shutdown stay exact.
///
/// # Safety
/// `c` and `tc` must remain valid until the returned [`JoinHandle`] is joined.
unsafe fn start_worker_with<F>(
    c: *mut Dav1dContext,
    tc: *mut Dav1dTaskContext,
    spawn: F,
) -> Result<JoinHandle<()>, i32>
where
    F: FnOnce(String, usize, WorkerEntry) -> std::io::Result<JoinHandle<()>>,
{
    if fault_fails() {
        return Err(OUT_OF_MEMORY);
    }
    let mut name = String::new();
    name.try_reserve_exact("dav1d-worker".len())
        .map_err(|_| OUT_OF_MEMORY)?;
    name.push_str("dav1d-worker");

    // SAFETY: `c.task_thread` is initialized before workers are spawned.
    let ttd = unsafe { &*(&raw const (*c).task_thread) };
    {
        let mut state = ttd.state.lock().unwrap_or_else(|err| err.into_inner());
        state.live_workers += 1;
    }

    let entry = WorkerEntry(SendPtr(tc));
    match spawn(name, WORKER_STACK_SIZE, entry) {
        Ok(handle) => Ok(handle),
        Err(_) => {
            let mut state = ttd.state.lock().unwrap_or_else(|err| err.into_inner());
            state.live_workers = state.live_workers.saturating_sub(1);
            ttd.flushed_cond.notify_all();
            Err(OUT_OF_MEMORY)
        }
    }
}

/// Initializes a freshly zero-allocated [`Dav1dContext`]. On error, [`free_context`]
/// safely tears down any partially initialized pools, buffers, or worker threads.
///
/// # Safety
/// `c` must point to freshly zero-allocated, 64-byte-aligned memory for one [`Dav1dContext`].
unsafe fn init_context_with<F>(
    c: *mut Dav1dContext,
    settings: Settings,
    mut spawn: F,
) -> Result<(), i32>
where
    F: FnMut(String, usize, WorkerEntry) -> std::io::Result<JoinHandle<()>>,
{
    // SAFETY: `c` is uniquely owned during initialization; every step before worker
    // spawning has exclusive access, and any partial state is cleaned up by `free_context`.
    unsafe {
        init_context_owned_fields(c, settings.logger);
        *(&raw mut (*c).apply_grain) = settings.apply_grain.into();
        *(&raw mut (*c).operating_point) = settings.operating_point.into();
        *(&raw mut (*c).all_layers) = settings.all_layers.into();
        *(&raw mut (*c).frame_size_limit) = settings.frame_size_limit;
        *(&raw mut (*c).strict_std_compliance) = settings.strict.into();
        *(&raw mut (*c).output_invisible_frames) = settings.output_invisible_frames.into();
        *(&raw mut (*c).inloop_filters) = settings.inloop_filters.flags();
        *(&raw mut (*c).decode_frame_type) = settings.frame_types as Dav1dDecodeFrameType;
        *(&raw mut (*c).cached_error_timestamp) = NO_TIMESTAMP;

        *(&raw mut (*c).seq_hdr_pool) = Some(HeaderPool::new().ok_or(OUT_OF_MEMORY)?);
        *(&raw mut (*c).frame_hdr_pool) = Some(HeaderPool::new().ok_or(OUT_OF_MEMORY)?);
        for pool in [
            &raw mut (*c).segmap_pool,
            &raw mut (*c).refmvs_pool,
            &raw mut (*c).picture_pool,
        ] {
            *pool = Some(MemPool::new().ok_or(OUT_OF_MEMORY)?);
        }
        *(&raw mut (*c).cdf_pool) = Some(CdfPool::new().ok_or(OUT_OF_MEMORY)?);

        let threads = thread_count((&*(&raw const (*c).logger)).as_ref(), settings.threads);
        *(&raw mut (*c).n_tc) = threads;

        let f = alloc_zeroed::<Dav1dFrameContext>(1, 32)?.as_ptr();
        *(&raw mut (*c).fc) = f;
        init_frame_owned_fields(f);

        let tc = alloc_zeroed::<Dav1dTaskContext>(threads as usize, 64)?.as_ptr();
        *(&raw mut (*c).tc) = tc;

        *(&raw mut (*f).c) = c;
        *(&raw mut (*f).task_thread.ttd) = &raw const (*c).task_thread;
        *(&raw mut (*f).lf.last_sharpness) = -1;

        for index in 0..threads as usize {
            let t = tc.add(index);
            (&raw mut (*t).rt).write(RefMvsTile::EMPTY);
            *(&raw mut (*t).f) = f;
            *(&raw mut (*t).c) = c;
        }

        if threads > 1 {
            if fault_fails() {
                return Err(OUT_OF_MEMORY);
            }
            (&mut *(&raw mut (*c).workers))
                .try_reserve_exact(threads as usize)
                .map_err(|_| OUT_OF_MEMORY)?;

            // Warm std `Mutex` and `Condvar` lazy OS allocations (macOS `OnceBox`)
            // during `open` so `send`, `picture`, `flush`, and `drop` allocate zero bytes.
            {
                let ttd = &*(&raw const (*c).task_thread);
                let _state = ttd.state.lock().unwrap_or_else(|err| err.into_inner());
                ttd.cond.notify_all();
                ttd.flushed_cond.notify_all();
                ttd.delayed_fg_cond.notify_all();
                let f_tt = &*(&raw const (*f).task_thread);
                f_tt.cond.notify_all();
                let _pending = f_tt
                    .pending_tasks
                    .lock()
                    .unwrap_or_else(|err| err.into_inner());
            }

            for index in 0..threads as usize {
                let handle = start_worker_with(c, tc.add(index), &mut spawn)?;
                (&mut *(&raw mut (*c).workers)).push(handle);
            }

            // Wait until every spawned worker has completed `libstd` thread startup
            // (including TLS / stack-overflow handler setup) and entered the idle loop
            // before returning, so no deferred thread-boot allocations happen during
            // subsequent `send`, `picture`, `flush`, or `drop`.
            {
                let ttd = &*(&raw const (*c).task_thread);
                let mut state = ttd.state.lock().unwrap_or_else(|err| err.into_inner());
                while !state.worker_panicked && state.flushed_workers < state.live_workers {
                    state = ttd
                        .flushed_cond
                        .wait(state)
                        .unwrap_or_else(|err| err.into_inner());
                }
            }
        }
        Ok(())
    }
}

/// Releases the 8 reference frame slots and their CDFs.
///
/// # Safety
/// `c` must point to an initialized [`Dav1dContext`] with no active worker tasks
/// reading `c.refs` or `c.cdf`.
unsafe fn free_references(c: *mut Dav1dContext) {
    // SAFETY: projects only `c.refs` and `c.cdf` without aliasing `c.task_thread`.
    unsafe {
        for index in 0..8usize {
            let reference = &mut *(&raw mut (*c).refs[index]);
            if !reference.p.p.frame_hdr.is_null() {
                dav1d_thread_picture_unref(&mut reference.p);
            }
            reference.segmap = None;
            reference.refmvs = None;
            dav1d_cdf_thread_unref(&mut *(&raw mut (*c).cdf[index]));
        }
    }
}

/// Signals all spawned worker threads to exit and joins them, dropping any
/// worker panic payload without re-panicking (fail-stop panics are raised on
/// decoding calls, never inside `Drop`).
///
/// # Safety
/// `c` must point to an initialized [`Dav1dContext`].
unsafe fn join_threads(c: *mut Dav1dContext) {
    // SAFETY: `c.workers` is owned exclusively by the main thread; `c.task_thread`
    // stays live until every `JoinHandle` has been joined.
    unsafe {
        let workers = mem::take(&mut *(&raw mut (*c).workers));
        if workers.is_empty() {
            return;
        }
        {
            let ttd = &*(&raw const (*c).task_thread);
            let mut state = ttd.state.lock().unwrap_or_else(|err| err.into_inner());
            state.die = true;
            ttd.cond.notify_all();
        }
        for handle in workers {
            let _ = handle.join();
        }
    }
}

/// Frees the C-allocated buffers of `f` and drops its Rust-owned fields.
///
/// # Safety
/// `f` must point to an initialized [`Dav1dFrameContext`] after all workers have joined.
unsafe fn free_frame(f: *mut Dav1dFrameContext) {
    // SAFETY: all workers have exited and been joined; every pointer was allocated
    // by `malloc`/`alloc_aligned` or is null, and each is freed exactly once.
    unsafe {
        free_aligned((*(&raw const (*f).ts)).cast());
        free_aligned((*(&raw const (*f).ipred_edge[0])).cast::<c_void>());
        free((*(&raw const (*f).a)).cast());
        let n_tile_data = *(&raw const (*f).n_tile_data);
        let tile_ptr = *(&raw const (*f).tile);
        for index in 0..n_tile_data as usize {
            dav1d_data_unref(&mut *(&raw mut (*tile_ptr.add(index)).data));
        }
        free(tile_ptr.cast());
        free((*(&raw const (*f).lf.mask)).cast());
        free((*(&raw const (*f).lf.level)).cast());
        free((*(&raw const (*f).lf.lr_mask)).cast());
        free((*(&raw const (*f).lf.tx_lpf_right_edge[0])).cast());
        free((*(&raw const (*f).lf.start_of_tile_row)).cast());
        free_aligned((*(&raw const (*f).lf.cdef_line_buf)).cast());
        free_aligned((*(&raw const (*f).lf.lr_line_buf)).cast());
        drop_frame_owned_fields(f);
    }
}

/// Tears down a partially or fully initialized [`Dav1dContext`] and frees its
/// allocation.
///
/// # Safety
/// `c` must have been allocated by [`alloc_zeroed`] and initialized by
/// [`init_context_owned_fields`], and must not be used after this call.
#[cold]
unsafe fn free_context(c: *mut Dav1dContext) {
    // SAFETY: joins all workers before freeing `tc`, `fc`, pools, and `c`.
    unsafe {
        join_threads(c);
        let tc = *(&raw const (*c).tc);
        if !tc.is_null() {
            free_aligned(tc.cast());
        }
        let fc = *(&raw const (*c).fc);
        if !fc.is_null() {
            free_frame(fc);
            free_aligned(fc.cast());
        }
        *(&raw mut (*c).tile) = None;
        free_references(c);
        *(&raw mut (*c).seq_hdr_ref) = None;
        *(&raw mut (*c).frame_hdr_ref) = None;
        *(&raw mut (*c).mastering_display_ref) = None;
        *(&raw mut (*c).content_light_ref) = None;
        *(&raw mut (*c).itut_t35_ref) = None;
        if let Some(pool) = (&mut *(&raw mut (*c).seq_hdr_pool)).take() {
            pool.end();
        }
        if let Some(pool) = (&mut *(&raw mut (*c).frame_hdr_pool)).take() {
            pool.end();
        }
        for pool in [
            &raw mut (*c).segmap_pool,
            &raw mut (*c).refmvs_pool,
            &raw mut (*c).picture_pool,
        ] {
            if let Some(pool) = (*pool).take() {
                pool.end();
            }
        }
        if let Some(pool) = (&mut *(&raw mut (*c).cdf_pool)).take() {
            pool.end();
        }
        drop_context_owned_fields(c);
        free_aligned(c.cast());
    }
}

/// Safe owned handle to a decoded [`Dav1dPicture`].
pub(crate) struct OwnedPicture(Dav1dPicture);

// SAFETY: nobody writes to a finished picture after it is returned from the decoder,
// and all backing buffers use atomic reference counting.
unsafe impl Send for OwnedPicture {}
// SAFETY: as above.
unsafe impl Sync for OwnedPicture {}

impl OwnedPicture {
    #[inline]
    pub(crate) fn inner(&self) -> &Dav1dPicture {
        &self.0
    }

    /// Returns `(data, stride, width, height)` for plane `index` (`0` = luma,
    /// `1`/`2` = chroma), or `None` if the picture does not contain that plane.
    ///
    /// # Panics
    /// Panics if `index >= 3`.
    pub(crate) fn plane_geometry(
        &self,
        index: usize,
    ) -> Option<(NonNull<u8>, usize, usize, usize)> {
        let data = NonNull::new(self.0.data[index].cast())?;
        let width = self.0.p.w as usize;
        let height = self.0.p.h as usize;
        let (width, height) = match self.0.p.layout {
            _ if index == 0 => (width, height),
            DAV1D_PIXEL_LAYOUT_I420 => (width.div_ceil(2), height.div_ceil(2)),
            DAV1D_PIXEL_LAYOUT_I422 => (width.div_ceil(2), height),
            _ => (width, height),
        };
        let stride = usize::try_from(self.0.stride[usize::from(index > 0)])
            .expect("output picture stride is non-negative");
        Some((data, stride, width, height))
    }

    /// Borrows the decoded sample bytes of `row` in `plane`, or `None` if the
    /// picture has no such chroma plane.
    ///
    /// # Panics
    /// Panics if `plane >= 3` or `row >= plane_height`.
    pub(crate) fn row_bytes(&self, plane: usize, row: usize) -> Option<&[u8]> {
        let (data, stride, width, height) = self.plane_geometry(plane)?;
        assert!(row < height);
        let bytes = width * if self.0.p.bpc > 8 { 2 } else { 1 };
        debug_assert!(bytes <= stride);
        // SAFETY: `data` came from `self.0.data[plane]` (backed by `self.0.ref_0`),
        // all worker writes synchronized before `OwnedPicture` was created, `row < height`,
        // and `row * stride + bytes` lies within the allocated plane.
        Some(unsafe { slice::from_raw_parts(data.as_ptr().add(row * stride), bytes) })
    }
}

impl Drop for OwnedPicture {
    fn drop(&mut self) {
        dav1d_picture_unref(&mut self.0);
    }
}

/// Safe owned handle to a live [`Dav1dContext`] and its worker pool.
///
/// The context is stored behind a pinned raw pointer (`NonNull<Dav1dContext>`)
/// rather than `Box<Dav1dContext>` so that field-level projections on the main
/// thread never create whole-struct `&mut Dav1dContext` borrows that would alias
/// concurrent worker accesses to `task_thread` and `flush` under Miri.
pub(crate) struct OwnedContext {
    ptr: NonNull<Dav1dContext>,
}

// SAFETY: `OwnedContext` is not tied to any OS thread, its worker threads
// synchronize through `task_thread`, and its `Logger` is `Send + Sync`.
unsafe impl Send for OwnedContext {}

impl OwnedContext {
    /// Opens a new decoder context with validated `settings`.
    #[cold]
    pub(crate) fn open(settings: Settings) -> Result<Self, i32> {
        Self::open_with_spawner(settings, |name, stack_size, entry| {
            std::thread::Builder::new()
                .name(name)
                .stack_size(stack_size)
                .spawn(move || entry.run())
        })
    }

    #[cold]
    fn open_with_spawner<F>(settings: Settings, spawn: F) -> Result<Self, i32>
    where
        F: FnMut(String, usize, WorkerEntry) -> std::io::Result<JoinHandle<()>>,
    {
        static CPU_INIT: Once = Once::new();
        CPU_INIT.call_once(init_cpu);
        if !dav1d_init_ii_wedge_masks() {
            return Err(OUT_OF_MEMORY);
        }

        // SAFETY: `alloc_zeroed` allocates a 64-byte-aligned `Dav1dContext` which
        // is either returned inside `Self` or torn down completely via `free_context`.
        let ptr = unsafe { alloc_zeroed::<Dav1dContext>(1, 64)? };
        // SAFETY: `ptr` is freshly zero-allocated and uniquely owned.
        match unsafe { init_context_with(ptr.as_ptr(), settings, spawn) } {
            Ok(()) => Ok(Self { ptr }),
            Err(error) => {
                // SAFETY: `init_context_with` initialized owned fields first, so
                // `free_context` safely joins any spawned workers and frees everything.
                unsafe { free_context(ptr.as_ptr()) };
                Err(error)
            }
        }
    }

    /// Fails stop cleanly if a worker thread has panicked (ADR-0042), waiting for
    /// all remaining workers to exit before panicking.
    fn assert_workers_healthy(&self) {
        let c = self.ptr.as_ptr();
        // SAFETY: `c.n_tc` is immutable after `open`; `c.task_thread` is live.
        unsafe {
            if *(&raw const (*c).n_tc) <= 1 {
                return;
            }
            let ttd = &*(&raw const (*c).task_thread);
            let mut state = ttd.state.lock().unwrap_or_else(|err| err.into_inner());
            if state.worker_panicked {
                while state.live_workers > 0 {
                    state = ttd
                        .flushed_cond
                        .wait(state)
                        .unwrap_or_else(|err| err.into_inner());
                }
                drop(state);
                panic!("dav1d worker thread panicked");
            }
        }
    }

    /// Whether [`Self::send`] can accept another input packet.
    pub(crate) fn can_take_data(&self) -> bool {
        self.assert_workers_healthy();
        let c = self.ptr.as_ptr();
        // SAFETY: projects only `c.in_0.data` (main-thread-owned, disjoint from `task_thread`).
        unsafe { (*(&raw const (*c).in_0.data)).is_null() }
    }

    /// Submits `data` to the decoder and advances decoding up to the next output picture.
    pub(crate) fn send(&mut self, mut data: Dav1dData) -> i32 {
        self.assert_workers_healthy();
        let c = self.ptr.as_ptr();
        debug_assert!(self.can_take_data() && data.sz > 0);
        // SAFETY: `c.in_0` is exclusively owned by the main thread.
        unsafe { dav1d_data_ref(&mut *(&raw mut (*c).in_0), &data) };
        let result = self.gen_picture();
        dav1d_data_unref(&mut data);
        result
    }

    /// Returns the next decoded picture, `Err(AGAIN)` if more input is needed, or
    /// a negative errno on error.
    pub(crate) fn get_picture(&mut self) -> Result<OwnedPicture, i32> {
        self.assert_workers_healthy();
        let result = self.gen_picture();
        if result < 0 {
            return Err(result);
        }
        let c = self.ptr.as_ptr();
        // SAFETY: `c.cached_error` is exclusively owned by the main thread.
        let error = unsafe { mem::take(&mut *(&raw mut (*c).cached_error)) };
        if error != 0 {
            return Err(error);
        }
        if self.output_picture_ready(true) {
            let mut picture = Dav1dPicture::EMPTY;
            let res = self.output_image(&mut picture);
            if res < 0 {
                dav1d_picture_unref(&mut picture);
                return Err(res);
            }
            return Ok(OwnedPicture(picture));
        }
        Err(AGAIN)
    }

    /// Forgets all buffered stream state, reference frames, and pending worker tasks.
    pub(crate) fn flush(&mut self) {
        let c = self.ptr.as_ptr();
        // SAFETY: `c` is open; projects only main-thread-owned stream/ref fields before
        // signaling `c.flush` and stopping workers via `dav1d_task_stop`.
        unsafe {
            dav1d_data_unref(&mut *(&raw mut (*c).in_0));
            for picture in [&raw mut (*c).out, &raw mut (*c).cache] {
                if !(*(&raw const (*picture).p.frame_hdr)).is_null() {
                    dav1d_thread_picture_unref(&mut *picture);
                }
            }
            *(&raw mut (*c).cached_error) = 0;
            free_references(c);
            *(&raw mut (*c).frame_hdr) = ptr::null_mut();
            *(&raw mut (*c).seq_hdr) = ptr::null_mut();
            *(&raw mut (*c).mastering_display) = ptr::null_mut();
            *(&raw mut (*c).content_light) = ptr::null_mut();
            *(&raw mut (*c).seq_hdr_ref) = None;
            *(&raw mut (*c).mastering_display_ref) = None;
            *(&raw mut (*c).content_light_ref) = None;
            *(&raw mut (*c).itut_t35_ref) = None;
            *(&raw mut (*c).cached_error_timestamp) = NO_TIMESTAMP;
            if *(&raw const (*c).n_tc) == 1 {
                return;
            }
            (*(&raw const (*c).flush)).store(true, Ordering::SeqCst);
            dav1d_task_stop(c);
            let panicked = (*(&raw const (*c).task_thread.state))
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .worker_panicked;
            if !panicked {
                (*(&raw const (*c).flush)).store(false, Ordering::SeqCst);
            }
        }
    }

    /// Takes and clears accumulated stream event flags.
    pub(crate) fn take_events(&mut self) -> Dav1dEventFlags {
        let c = self.ptr.as_ptr();
        // SAFETY: `c.event_flags` is exclusively owned by the main thread.
        unsafe { mem::take(&mut *(&raw mut (*c).event_flags)) }
    }

    /// Takes and clears the cached error timestamp (`NO_TIMESTAMP` if none).
    pub(crate) fn take_error_timestamp(&mut self) -> i64 {
        let c = self.ptr.as_ptr();
        // SAFETY: `c.cached_error_timestamp` is exclusively owned by the main thread.
        unsafe { mem::replace(&mut *(&raw mut (*c).cached_error_timestamp), NO_TIMESTAMP) }
    }

    /// Whether only the highest spatial layer is emitted.
    fn is_one_layer(&self) -> bool {
        let c = self.ptr.as_ptr();
        // SAFETY: `all_layers` and `max_spatial_id` are main-thread-owned fields.
        unsafe {
            is_one_layer(
                *(&raw const (*c).all_layers),
                *(&raw const (*c).max_spatial_id),
            )
        }
    }

    /// Whether there is a ready picture or cached error for the caller.
    fn output_picture_ready(&mut self, drain: bool) -> bool {
        let c = self.ptr.as_ptr();
        // SAFETY: `cached_error`, `out`, `cache`, and `max_spatial_id` are main-thread-owned.
        unsafe {
            if *(&raw const (*c).cached_error) != 0 {
                return true;
            }
            let has_out = !(*(&raw const (*c).out.p.data[0])).is_null();
            if !self.is_one_layer() {
                return has_out;
            }
            if (*(&raw const (*c).cache.p.data[0])).is_null() {
                if has_out {
                    dav1d_thread_picture_move_ref(
                        &mut *(&raw mut (*c).cache),
                        &mut *(&raw mut (*c).out),
                    );
                }
                return false;
            }
            if !has_out {
                return drain;
            }
            let cache_spatial_id = (&*(&raw const (*c).cache.p.frame_hdr_ref))
                .as_ref()
                .expect("cached picture has frame header")
                .as_frame_hdr()
                .spatial_id;
            if *(&raw const (*c).max_spatial_id) == i32::from(cache_spatial_id)
                || *(&raw const (*c).out.flags) & PICTURE_FLAG_NEW_TEMPORAL_UNIT != 0
            {
                return true;
            }
            dav1d_thread_picture_unref(&mut *(&raw mut (*c).cache));
            dav1d_thread_picture_move_ref(&mut *(&raw mut (*c).cache), &mut *(&raw mut (*c).out));
            false
        }
    }

    /// Moves the next output picture into `out`, applying film grain if enabled.
    fn output_image(&mut self, out: &mut Dav1dPicture) -> i32 {
        let c = self.ptr.as_ptr();
        let one_layer = self.is_one_layer();
        // SAFETY: `out`, `cache`, and `apply_grain` are main-thread-owned; `apply_grain`
        // runs either single-threaded or synchronized via `dav1d_task_delayed_fg`.
        unsafe {
            let next = if one_layer {
                &raw mut (*c).cache
            } else {
                &raw mut (*c).out
            };
            let mut result = 0;
            if *(&raw const (*c).apply_grain) != 0 && has_grain(&*(&raw const (*next).p)) {
                result = self.apply_grain(out, &*(&raw const (*next).p));
            } else {
                dav1d_picture_move_ref(out, &mut *(&raw mut (*next).p));
            }
            dav1d_thread_picture_unref(&mut *next);
            if one_layer && !(*(&raw const (*c).out.p.data[0])).is_null() {
                dav1d_thread_picture_move_ref(
                    &mut *(&raw mut (*c).cache),
                    &mut *(&raw mut (*c).out),
                );
            }
            result
        }
    }

    /// Allocates `out` and applies film grain from `picture` (multi-threaded when `n_tc > 1`).
    fn apply_grain(&mut self, out: &mut Dav1dPicture, picture: &Dav1dPicture) -> i32 {
        let c = self.ptr.as_ptr();
        // SAFETY: projects only `picture_pool` and `logger` (disjoint from `task_thread`).
        let result = unsafe {
            let alloc = PictureAllocator {
                pool: &*(&raw const (*c).picture_pool),
                logger: &*(&raw const (*c).logger),
            };
            dav1d_picture_alloc_copy(alloc, out, picture.p.w, picture)
        };
        if result < 0 {
            return result;
        }
        // SAFETY: `n_tc` is immutable after `open`; `dsp` was initialized during frame decode.
        unsafe {
            if *(&raw const (*c).n_tc) > 1 {
                dav1d_task_delayed_fg(c, out, picture);
                return 0;
            }
            let dsp = &raw const (*c).dsp;
            match out.p.bpc {
                8 => dav1d_apply_grain_8bpc(&raw const (*dsp)[0].b8.fg, out, picture),
                bits @ (10 | 12) => {
                    let dsp = &raw const (*dsp)[(bits as usize >> 1) - 4];
                    dav1d_apply_grain_16bpc(&raw const (*dsp).b16.fg, out, picture);
                }
                _ => unreachable!("unexpected bit depth {}", out.p.bpc),
            }
        }
        0
    }

    /// Parses OBUs from `c.in_0` and submits frames until an output picture is ready
    /// or `c.in_0` is exhausted.
    fn gen_picture(&mut self) -> i32 {
        let c = self.ptr.as_ptr();
        if self.output_picture_ready(false) {
            return 0;
        }
        // SAFETY: `c.in_0` and OBU parser fields are exclusively owned by the main thread;
        // `project_obu_context` never borrows `c.task_thread` or `c.flush`.
        unsafe {
            let data = &raw mut (*c).in_0;
            while *(&raw const (*data).sz) > 0 {
                let outcome = {
                    let in_bytes =
                        slice::from_raw_parts(*(&raw const (*data).data), *(&raw const (*data).sz));
                    // SAFETY: projects only non-scheduler stream fields of `c` for the
                    // duration of `dav1d_parse_obus` while workers remain idle on `task_thread`.
                    let obu_ctx = project_obu_context(c);
                    dav1d_parse_obus(obu_ctx, &*data, in_bytes)
                };
                let result = match outcome {
                    Ok(ObuOutcome::Consumed(consumed)) => consumed as isize,
                    Ok(ObuOutcome::SubmitFrame(consumed)) => {
                        // Drop `c.in_0` if `dav1d_submit_frame` unwinds (e.g. worker panic)
                        // so a caller that catches the unwind does not leave a stale packet.
                        struct UnwindDataGuard(*mut Dav1dData, bool);
                        impl Drop for UnwindDataGuard {
                            fn drop(&mut self) {
                                if self.1 {
                                    // SAFETY: `self.0` points to main-thread-owned `c.in_0`.
                                    unsafe { dav1d_data_unref(&mut *self.0) };
                                }
                            }
                        }
                        let mut data_guard = UnwindDataGuard(data, true);
                        let res = dav1d_submit_frame(c);
                        data_guard.1 = false;
                        if res < 0 {
                            res as isize
                        } else {
                            debug_assert!((&*(&raw const (*c).tile))
                                .as_ref()
                                .is_none_or(Vec::is_empty));
                            *(&raw mut (*c).frame_hdr) = ptr::null_mut();
                            *(&raw mut (*c).n_tiles) = 0;
                            consumed as isize
                        }
                    }
                    Err(err) => err as isize,
                };
                if result < 0 {
                    dav1d_data_unref(&mut *data);
                } else {
                    let size = result as usize;
                    debug_assert!(size <= *(&raw const (*data).sz));
                    *(&raw mut (*data).sz) -= size;
                    *(&raw mut (*data).data) = (*(&raw const (*data).data)).add(size);
                    if *(&raw const (*data).sz) == 0 {
                        dav1d_data_unref(&mut *data);
                    }
                }
                if self.output_picture_ready(false) {
                    break;
                }
                if result < 0 {
                    return result as i32;
                }
            }
        }
        0
    }
}

impl Drop for OwnedContext {
    fn drop(&mut self) {
        self.flush();
        // SAFETY: `self.ptr` is live and uniquely owned in `Drop`, and never used again.
        // Worker panic payloads are intentionally dropped rather than re-raised in `Drop`
        // so callers catching an unwind from `send`/`picture` never hit a second panic.
        unsafe { free_context(self.ptr.as_ptr()) };
    }
}

#[cfg(test)]
pub(crate) fn new_test_context() -> Box<Dav1dContext> {
    let mut storage = Box::new(mem::MaybeUninit::<Dav1dContext>::zeroed());
    // SAFETY: `storage` is zero-allocated and uniquely owned; `init_context_owned_fields`
    // initializes every non-zeroable Rust-owned field before `assume_init`.
    unsafe {
        init_context_owned_fields(storage.as_mut_ptr(), None);
        storage.assume_init()
    }
}

#[cfg(test)]
pub(crate) fn new_test_frame_context() -> Box<Dav1dFrameContext> {
    let mut storage = Box::new(mem::MaybeUninit::<Dav1dFrameContext>::zeroed());
    // SAFETY: `storage` is zero-allocated and uniquely owned; `init_frame_owned_fields`
    // initializes every non-zeroable Rust-owned field before `assume_init`.
    unsafe {
        init_frame_owned_fields(storage.as_mut_ptr());
        storage.assume_init()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::picture::{
        dav1d_picture_alloc_copy, dav1d_picture_copy_props, dav1d_picture_unref,
        dav1d_thread_picture_alloc, dav1d_thread_picture_unref, Metadata, PictureAllocator,
        ThreadPictureFrame, ThreadPictureStream,
    };
    use crate::common::r#ref::Dav1dRef;
    use crate::decoder::{Decoder, Error};
    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;

    /// 188-byte AV1 OBU sequence+frame extracted from `tests/fixtures/orientation/avif-1.avif`.
    const AV1_OBU_FIXTURE: &[u8] = &[
        0x12, 0x00, 0x0a, 0x09, 0x18, 0x10, 0xef, 0xec, 0x10, 0x10, 0xd0, 0x68, 0x40, 0x32, 0xac,
        0x01, 0x10, 0x00, 0x00, 0xf1, 0xfd, 0x9f, 0xe9, 0x16, 0x69, 0x42, 0xb8, 0x29, 0xde, 0x44,
        0xdd, 0x91, 0x10, 0x63, 0xd4, 0x9f, 0x87, 0xff, 0xaf, 0xad, 0xbb, 0x1e, 0x4d, 0x14, 0xd0,
        0x2a, 0x79, 0x83, 0x3f, 0x3d, 0xaf, 0xa6, 0x15, 0xa5, 0x38, 0x95, 0xb8, 0x36, 0xc9, 0x55,
        0x26, 0x9f, 0xda, 0x6e, 0xeb, 0xba, 0xe8, 0xbe, 0xbf, 0xef, 0x26, 0xc6, 0x92, 0xe6, 0xaa,
        0x42, 0x67, 0x4a, 0xe3, 0xa4, 0xcd, 0x13, 0xf2, 0xf9, 0x39, 0x58, 0x15, 0xb7, 0xde, 0xe9,
        0x44, 0x25, 0xda, 0x12, 0x42, 0x52, 0x27, 0xda, 0xb2, 0x3e, 0x3d, 0x9b, 0x0a, 0xbd, 0xfd,
        0x65, 0xca, 0xad, 0x90, 0xf9, 0x1e, 0xc0, 0x6b, 0x30, 0x7f, 0xb5, 0x38, 0xfd, 0x0c, 0x92,
        0x7f, 0x8a, 0x58, 0xa6, 0xef, 0xf0, 0x3a, 0x45, 0xa5, 0x22, 0x0b, 0xcf, 0x22, 0x97, 0xaa,
        0xfa, 0x13, 0x7e, 0x2b, 0x3a, 0x71, 0xc6, 0x58, 0xcc, 0xd1, 0x7e, 0x47, 0x92, 0x14, 0x11,
        0x4f, 0x96, 0x00, 0xa2, 0xdd, 0xbf, 0xf1, 0xee, 0x4d, 0x97, 0xf1, 0xa8, 0x6e, 0x70, 0xfd,
        0x0f, 0x05, 0x5e, 0xd6, 0x64, 0x54, 0x1a, 0x92, 0x30, 0xc9, 0xa8, 0x04, 0x5b, 0xfb, 0x0c,
        0x94, 0x1d, 0x58, 0x82, 0xec, 0xa8, 0xaa, 0x40,
    ];

    /// Regression test for Miri Stacked/Tree Borrows: picture allocation and metadata
    /// helpers must never form `&Dav1dContext`/`&mut Dav1dContext` or `&mut Dav1dFrameContext`
    /// while a worker thread concurrently mutates scheduler fields in `task_thread`.
    #[test]
    fn picture_alloc_does_not_alias_concurrent_scheduler_writes() {
        // SAFETY: allocates and cleans up a minimal `Dav1dContext` + `Dav1dFrameContext`
        // with initialized owned fields and `task_thread.state` shared with one worker.
        unsafe {
            let c = alloc_zeroed::<Dav1dContext>(1, 64).unwrap().as_ptr();
            init_context_owned_fields(c, None);
            *(&raw mut (*c).picture_pool) = Some(MemPool::new().unwrap());
            *(&raw mut (*c).seq_hdr_pool) = Some(HeaderPool::new().unwrap());
            *(&raw mut (*c).frame_hdr_pool) = Some(HeaderPool::new().unwrap());

            let f = alloc_zeroed::<Dav1dFrameContext>(1, 32).unwrap().as_ptr();
            init_frame_owned_fields(f);
            *(&raw mut (*c).fc) = f;

            let mut seq_ref =
                Dav1dRef::create_seq_hdr((&*(&raw const (*c).seq_hdr_pool)).as_ref().unwrap())
                    .unwrap();
            seq_ref.as_seq_hdr_mut().unwrap().layout = DAV1D_PIXEL_LAYOUT_I420;
            *(&raw mut (*f).seq_hdr) = seq_ref.as_seq_hdr_ptr();
            *(&raw mut (*f).seq_hdr_ref) = Some(seq_ref);

            let mut frame_ref =
                Dav1dRef::create_frame_hdr((&*(&raw const (*c).frame_hdr_pool)).as_ref().unwrap())
                    .unwrap();
            {
                let frame_hdr = frame_ref.as_frame_hdr_mut().unwrap();
                frame_hdr.width = [64, 64];
                frame_hdr.height = 64;
                frame_hdr.show_frame = 1;
            }
            *(&raw mut (*f).frame_hdr) = frame_ref.as_frame_hdr_ptr();
            *(&raw mut (*f).frame_hdr_ref) = Some(frame_ref);

            let stop = Arc::new(AtomicBool::new(false));
            let worker_stop = Arc::clone(&stop);
            let c_send = SendPtr(c);
            let f_send = SendPtr(f);

            let worker = std::thread::spawn(move || {
                let c_ptr = c_send;
                let f_ptr = f_send;
                while !worker_stop.load(Ordering::Relaxed) {
                    let ttd = &*(&raw const (*c_ptr.0).task_thread);
                    let mut st = ttd.state.lock().unwrap();
                    st.scan_cursor = usize::from(st.scan_cursor == 0);
                    (*(&raw const (*f_ptr.0).task_thread.error)).store(0, Ordering::SeqCst);
                    drop(st);
                    std::thread::yield_now();
                }
            });

            for iter in 0..8 {
                let res = dav1d_thread_picture_alloc(
                    ThreadPictureStream {
                        alloc: PictureAllocator {
                            pool: &*(&raw const (*c).picture_pool),
                            logger: &*(&raw const (*c).logger),
                        },
                        output_invisible_frames: 0,
                        max_spatial_id: 0,
                        frame_flags: &mut *(&raw mut (*c).frame_flags),
                        content_light: *(&raw const (*c).content_light),
                        content_light_ref: &*(&raw const (*c).content_light_ref),
                        mastering_display: *(&raw const (*c).mastering_display),
                        mastering_display_ref: &*(&raw const (*c).mastering_display_ref),
                        itut_t35_ref: &mut *(&raw mut (*c).itut_t35_ref),
                    },
                    ThreadPictureFrame {
                        sr_cur: &mut *(&raw mut (*f).sr_cur),
                        seq_hdr: *(&raw const (*f).seq_hdr),
                        seq_hdr_ref: &*(&raw const (*f).seq_hdr_ref),
                        frame_hdr: *(&raw const (*f).frame_hdr),
                        frame_hdr_ref: &*(&raw const (*f).frame_hdr_ref),
                    },
                    &*(*(&raw const (*f).frame_hdr)),
                    *(&raw const (*(*(&raw const (*f).seq_hdr))).layout),
                    iter,
                    8,
                );
                assert_eq!(res, 0);

                let mut copy = Dav1dPicture::EMPTY;
                let res = dav1d_picture_alloc_copy(
                    PictureAllocator {
                        pool: &*(&raw const (*c).picture_pool),
                        logger: &*(&raw const (*c).logger),
                    },
                    &mut copy,
                    64,
                    &*(&raw const (*f).sr_cur.p),
                );
                assert_eq!(res, 0);

                let metadata = Metadata::from_stream_fields(
                    *(&raw const (*c).content_light),
                    &*(&raw const (*c).content_light_ref),
                    *(&raw const (*c).mastering_display),
                    &*(&raw const (*c).mastering_display_ref),
                    &*(&raw const (*c).itut_t35_ref),
                );
                dav1d_picture_copy_props(&mut copy, metadata, iter);
                dav1d_picture_unref(&mut copy);
                dav1d_thread_picture_unref(&mut *(&raw mut (*f).sr_cur));
            }

            stop.store(true, Ordering::Relaxed);
            worker.join().unwrap();

            drop_frame_owned_fields(f);
            free_aligned(f.cast());
            *(&raw mut (*c).fc) = ptr::null_mut();
            if let Some(pool) = (&mut *(&raw mut (*c).seq_hdr_pool)).take() {
                pool.end();
            }
            if let Some(pool) = (&mut *(&raw mut (*c).frame_hdr_pool)).take() {
                pool.end();
            }
            if let Some(pool) = (&mut *(&raw mut (*c).picture_pool)).take() {
                pool.end();
            }
            drop_context_owned_fields(c);
            free_aligned(c.cast());
        }
    }

    /// Regression test for Miri Stacked/Tree Borrows: `dav1d_parse_obus` must project
    /// narrow non-scheduler fields without forming `&Dav1dContext` / `&mut Dav1dContext`
    /// while a worker thread concurrently mutates `task_thread`.
    #[test]
    fn obu_parse_does_not_alias_concurrent_scheduler_writes() {
        // SAFETY: allocates and cleans up a minimal `Dav1dContext` with `task_thread.state`
        // shared with one worker thread while the caller parses TD OBUs via `project_obu_context`.
        unsafe {
            let c = alloc_zeroed::<Dav1dContext>(1, 64).unwrap().as_ptr();
            init_context_owned_fields(c, None);
            *(&raw mut (*c).seq_hdr_pool) = Some(HeaderPool::new().unwrap());
            *(&raw mut (*c).frame_hdr_pool) = Some(HeaderPool::new().unwrap());

            let stop = Arc::new(AtomicBool::new(false));
            let worker_stop = Arc::clone(&stop);
            let c_send = SendPtr(c);

            let worker = std::thread::spawn(move || {
                let c_ptr = c_send;
                while !worker_stop.load(Ordering::Relaxed) {
                    let ttd = &*(&raw const (*c_ptr.0).task_thread);
                    let mut st = ttd.state.lock().unwrap();
                    st.scan_cursor = usize::from(st.scan_cursor == 0);
                    drop(st);
                    std::thread::yield_now();
                }
            });

            // Temporal delimiter OBU: header 0x12, size 0x00.
            let td_bytes = [0x12u8, 0x00];
            let td_data = Dav1dData::copy(&td_bytes, 7).unwrap();
            for _ in 0..8 {
                let obu_ctx = project_obu_context(c);
                assert_eq!(
                    dav1d_parse_obus(obu_ctx, &td_data, &td_bytes),
                    Ok(ObuOutcome::Consumed(2))
                );
                assert_ne!(
                    *(&raw const (*c).frame_flags) & PICTURE_FLAG_NEW_TEMPORAL_UNIT,
                    0
                );
            }
            drop(td_data);

            stop.store(true, Ordering::Relaxed);
            worker.join().unwrap();

            if let Some(pool) = (&mut *(&raw mut (*c).seq_hdr_pool)).take() {
                pool.end();
            }
            if let Some(pool) = (&mut *(&raw mut (*c).frame_hdr_pool)).take() {
                pool.end();
            }
            drop_context_owned_fields(c);
            free_aligned(c.cast());
        }
    }

    /// Verifies worker-pool startup, repeated flushes, and clean shutdown across thread counts.
    #[test]
    fn worker_pool_startup_flush_and_shutdown() {
        for threads in [1, 2, 4] {
            let mut decoder = Decoder::open(Settings {
                threads,
                ..Settings::default()
            })
            .unwrap();
            // Flush immediately after open (before any frame is submitted).
            decoder.flush();
            assert_eq!(decoder.send(AV1_OBU_FIXTURE, 11), Ok(true));
            let pic = decoder.picture().unwrap().expect("decoded picture");
            assert_eq!(pic.timestamp(), 11);
            assert_eq!((pic.width(), pic.height(), pic.bit_depth()), (24, 16, 8));
            drop(pic);
            // Flush after decode and decode again to verify workers wake cleanly.
            decoder.flush();
            assert_eq!(decoder.send(AV1_OBU_FIXTURE, 22), Ok(true));
            let pic2 = decoder.picture().unwrap().expect("second decoded picture");
            assert_eq!(pic2.timestamp(), 22);
            drop(pic2);
            drop(decoder);
        }
    }

    /// Verifies multi-threaded decode errors propagate cleanly without deadlocking
    /// and leave the decoder usable after `flush`.
    #[test]
    fn multithreaded_error_propagates_without_deadlock() {
        // Corrupt the tile payload bytes of `AV1_OBU_FIXTURE` while keeping sequence/frame headers valid.
        let mut corrupt = AV1_OBU_FIXTURE.to_vec();
        corrupt.truncate(corrupt.len() - 32);

        for threads in [2, 4] {
            let mut decoder = Decoder::open(Settings {
                threads,
                strict: true,
                ..Settings::default()
            })
            .unwrap();
            let err = decoder.send(&corrupt, 99);
            assert_eq!(err, Err(Error::Invalid));
            assert_eq!(decoder.take_error_timestamp(), Some(99));
            assert!(decoder.picture().unwrap().is_none());

            // Flushing restores clean decoding of valid data.
            decoder.flush();
            assert_eq!(decoder.send(AV1_OBU_FIXTURE, 100), Ok(true));
            let pic = decoder.picture().unwrap().expect("recovered picture");
            assert_eq!(pic.timestamp(), 100);
        }
    }

    /// Verifies partial worker-pool initialization rollback when spawning worker #k fails:
    /// already-started workers are joined cleanly and all context memory is freed without leaks.
    #[test]
    fn partial_worker_spawn_failure_rolls_back_cleanly() {
        let spawned = Arc::new(AtomicUsize::new(0));
        let spawned_cb = Arc::clone(&spawned);
        let result = OwnedContext::open_with_spawner(
            Settings {
                threads: 4,
                ..Settings::default()
            },
            move |name, stack_size, entry| {
                let idx = spawned_cb.fetch_add(1, Ordering::SeqCst);
                if idx == 2 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::WouldBlock,
                        "simulated thread spawn failure",
                    ));
                }
                std::thread::Builder::new()
                    .name(name)
                    .stack_size(stack_size)
                    .spawn(move || entry.run())
            },
        );
        assert!(matches!(result, Err(OUT_OF_MEMORY)));
        assert_eq!(spawned.load(Ordering::SeqCst), 3);
    }

    /// Verifies ADR-0042 fail-stop on worker panics: if a worker unwinds through
    /// `WorkerExitGuard`, waiting main-thread operations wake immediately, subsequent
    /// `send`/`get_picture` calls fail stop instead of deadlocking or returning a
    /// corrupt picture, and `Drop` cleans up without leaking or re-panicking.
    #[test]
    fn worker_unwind_during_frame_wakes_waiter_and_fails_stop() {
        let mut ctx = OwnedContext::open(Settings {
            threads: 2,
            ..Settings::default()
        })
        .unwrap();

        let c = ctx.ptr.as_ptr();
        let wait_outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // SAFETY: injects one invalid task type (`999`) so a real worker panics
            // inside `dav1d_worker_task` and unwinds through `WorkerExitGuard` while
            // the main thread waits on `f.task_thread.cond`.
            unsafe {
                let f = *(&raw const (*c).fc);
                let ttd = &*(&raw const (*c).task_thread);
                let f_tt = &*(&raw const (*f).task_thread);
                f_tt.done.store(false, Ordering::SeqCst);
                f_tt.task_counter.store(1, Ordering::SeqCst);
                let mut st = ttd.state.lock().unwrap();
                st.ready.push(Dav1dTask {
                    type_0: 999,
                    sby: 0,
                    recon_progress: 0,
                    deblock_progress: 1,
                    tile_idx: 0,
                });
                st.scan_cursor = 0;
                (*(&raw const (*f).frame_thread.deblock_progress)).store(1, Ordering::SeqCst);
                ttd.cond.notify_one();
                while !st.worker_panicked
                    && (!f_tt.done.load(Ordering::SeqCst)
                        || f_tt.task_counter.load(Ordering::SeqCst) > 0)
                {
                    st = f_tt.cond.wait(st).unwrap();
                }
                assert!(st.worker_panicked);
                while st.live_workers > 0 {
                    st = ttd.flushed_cond.wait(st).unwrap();
                }
                panic!("worker panic detected");
            }
        }));
        assert!(wait_outcome.is_err());

        // Subsequent `send` and `get_picture` on the panicked worker pool must fail stop cleanly.
        let send_outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let data = Dav1dData::copy(AV1_OBU_FIXTURE, 1).unwrap();
            let _ = ctx.send(data);
        }));
        assert!(
            send_outcome.is_err(),
            "expected fail-stop panic on panicked pool"
        );
        let pic_outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = ctx.get_picture();
        }));
        assert!(
            pic_outcome.is_err(),
            "expected fail-stop panic from get_picture on panicked pool"
        );

        // Dropping `ctx` must clean up all allocations without hanging, leaking, or re-panicking.
        drop(ctx);
    }

    /// Regression test (ADR-0042 / B1): when a worker panics mid-frame inside a real
    /// `send()` after `submit_frame_inner` has already published `c.out`, `c.refs`,
    /// `f.sr_cur`, and `f.tile`:
    /// 1. `SubmitFrameRollbackGuard` rolls back `c.out`, `c.refs`, `f.sr_cur`, `f.cur`,
    ///    and `f.tile` on unwind.
    /// 2. Catching the unwind and calling `get_picture()` fails stop cleanly and NEVER
    ///    returns `Ok(Some(..))` with an uninitialized/corrupt picture.
    /// 3. Calling `flush()` and then `send()` fails stop cleanly (NEVER misreports
    ///    `Error::Invalid` / "Picture already allocated" and NEVER leaks packets under Miri).
    /// 4. Dropping the context completes cleanly with zero leaks and no double-panic.
    #[test]
    fn mid_frame_worker_panic_rolls_back_and_blocks_picture_and_resend() {
        for threads in [2, 4] {
            let mut ctx = OwnedContext::open(Settings {
                threads,
                ..Settings::default()
            })
            .unwrap();

            // Arm the worker-side mid-frame panic hook so the first worker to pop a
            // real tile task panics inside `dav1d_worker_task`.
            let c = ctx.ptr.as_ptr();
            // SAFETY: `c.task_thread.state` is live while `ctx` is open.
            unsafe {
                (*(&raw const (*c).task_thread.state))
                    .lock()
                    .unwrap()
                    .test_panic_on_task = true;
            }

            let send_unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let data = Dav1dData::copy(AV1_OBU_FIXTURE, 7).unwrap();
                let _ = ctx.send(data);
            }));
            assert!(
                send_unwind.is_err(),
                "expected mid-frame worker panic to unwind send() (threads={threads})"
            );

            // Verify `SubmitFrameRollbackGuard` cleared `c.out`, `f.sr_cur`, `f.n_tile_data`,
            // and `c.in_0` during the unwind.
            // SAFETY: all workers have exited before `dav1d_task_run_frame` panicked.
            unsafe {
                let f = *(&raw const (*c).fc);
                assert!((*(&raw const (*c).out.p.data[0])).is_null());
                assert!((*(&raw const (*f).sr_cur.p.data[0])).is_null());
                assert_eq!(*(&raw const (*f).n_tile_data), 0);
                assert!((*(&raw const (*c).in_0.data)).is_null());
            }

            // 1) `get_picture()` after catching the unwind must fail stop, never return a corrupt picture.
            let pic_outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = ctx.get_picture();
            }));
            assert!(
                pic_outcome.is_err(),
                "get_picture() must fail stop after mid-frame worker panic (threads={threads})"
            );

            // 2) `flush()` must succeed without hanging or panicking, and subsequent `send()`
            // must fail stop (never return `Error::Invalid` or leak the input packet).
            ctx.flush();
            let resend_outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let data = Dav1dData::copy(AV1_OBU_FIXTURE, 8).unwrap();
                let _ = ctx.send(data);
            }));
            assert!(
                resend_outcome.is_err(),
                "send() after flush on panicked pool must fail stop (threads={threads})"
            );

            // 3) `Drop` must free everything cleanly without re-panicking or leaking.
            drop(ctx);
        }
    }
}
