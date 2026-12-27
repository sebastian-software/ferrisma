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

use core::ffi::c_void;
use core::{mem, ptr};
use std::sync::Once;

use libc::free;

use crate::b16::fg_apply_tmpl::dav1d_apply_grain_16bpc;
use crate::b8::fg_apply_tmpl::dav1d_apply_grain_8bpc;
use crate::common::cdf::dav1d_cdf_thread_unref;
use crate::common::cpu::{dav1d_init_cpu, dav1d_num_logical_processors};
use crate::common::data::{dav1d_data_ref, dav1d_data_unref};
use crate::common::decode::dav1d_decode_frame_exit;
use crate::common::intra_edge::dav1d_init_intra_edge_tree;
use crate::common::mem::{dav1d_mem_pool_end, dav1d_mem_pool_new};
use crate::common::obu::dav1d_parse_obus;
use crate::common::pal::dav1d_pal_dsp_init;
use crate::common::picture::{
    dav1d_picture_alloc_copy, dav1d_picture_get_event_flags, dav1d_picture_move_ref,
    dav1d_thread_picture_move_ref, dav1d_thread_picture_ref, dav1d_thread_picture_unref,
};
use crate::common::qm::dav1d_init_qm_tables;
use crate::common::r#ref::dav1d_ref_dec;
use crate::common::refmvs::dav1d_refmvs_dsp_init;
use crate::common::thread_task::{dav1d_task_delayed_fg, dav1d_worker_task};
use crate::common::wedge::dav1d_init_ii_wedge_masks;
use crate::decoder::Settings;
use crate::platform::{
    alloc_aligned, atomic_cxchg_seqcst_seqcst, atomic_load_relaxed, atomic_load_seqcst,
    atomic_store_seqcst, atomic_xadd_seqcst, free_aligned, glibc_extra_stack_size, malloc,
    pthread_attr_destroy, pthread_attr_init, pthread_attr_setstacksize, pthread_cond_broadcast,
    pthread_cond_destroy, pthread_cond_init, pthread_cond_wait, pthread_create, pthread_join,
    pthread_mutex_destroy, pthread_mutex_init, pthread_mutex_lock, pthread_mutex_unlock,
};
use crate::types::*;

/// The error without memory, and without a thread or a lock
const OUT_OF_MEMORY: i32 = -libc::ENOMEM;

/// The context needs more data, or somebody has to get a picture first.
pub(crate) const AGAIN: i32 = -libc::EAGAIN;

unsafe fn init_tables() {
    dav1d_init_cpu();
    dav1d_init_ii_wedge_masks();
    dav1d_init_intra_edge_tree();
    dav1d_init_qm_tables();
}

/// The number of threads, and of frames at once
unsafe fn thread_counts(c: *mut Dav1dContext, threads: u32, delay: u32) -> (u32, u32) {
    let threads = match threads {
        0 => dav1d_num_logical_processors(c).clamp(1, DAV1D_MAX_THREADS) as u32,
        threads => threads,
    };
    let frames = match delay {
        // The square root of the number of threads, rounded up
        0 => (1..8)
            .find(|frames| frames * frames >= threads)
            .unwrap_or(8),
        delay => delay.min(threads),
    };
    (threads, frames)
}

/// Memory with zeros for some values
unsafe fn alloc_zeroed<T>(count: usize, align: usize) -> Result<*mut T, i32> {
    let memory = alloc_aligned(count * size_of::<T>(), align).cast::<T>();
    if memory.is_null() {
        return Err(OUT_OF_MEMORY);
    }
    memory.write_bytes(0, count);
    Ok(memory)
}

unsafe fn init_lock(lock: *mut pthread_mutex_t) -> Result<(), i32> {
    match pthread_mutex_init(lock, ptr::null()) {
        0 => Ok(()),
        _ => Err(OUT_OF_MEMORY),
    }
}

unsafe fn init_condition(condition: *mut pthread_cond_t) -> Result<(), i32> {
    match pthread_cond_init(condition, ptr::null()) {
        0 => Ok(()),
        _ => Err(OUT_OF_MEMORY),
    }
}

/// The settings must be valid. [`close`] is for the result.
#[cold]
pub(crate) unsafe fn open(settings: Settings) -> Result<*mut Dav1dContext, i32> {
    static TABLES: Once = Once::new();
    // SAFETY: nobody else writes to the tables.
    TABLES.call_once(|| unsafe { init_tables() });

    let mut attributes: pthread_attr_t = mem::zeroed();
    if pthread_attr_init(&raw mut attributes) != 0 {
        return Err(OUT_OF_MEMORY);
    }
    let stack_size = 1024 * 1024 + glibc_extra_stack_size(&raw const attributes);
    pthread_attr_setstacksize(&raw mut attributes, stack_size);
    let context = match alloc_zeroed::<Dav1dContext>(1, 64) {
        Ok(c) => match init(c, settings, &raw const attributes) {
            Ok(()) => Ok(c),
            Err(error) => {
                free_context(c);
                Err(error)
            }
        },
        Err(error) => Err(error),
    };
    pthread_attr_destroy(&raw mut attributes);
    context
}

/// Fills a context of zeros. After an error, [`free_context`] can free the first part of it.
unsafe fn init(
    c: *mut Dav1dContext,
    settings: Settings,
    attributes: *const pthread_attr_t,
) -> Result<(), i32> {
    (*c).apply_grain = settings.apply_grain.into();
    (*c).operating_point = settings.operating_point.into();
    (*c).all_layers = settings.all_layers.into();
    (*c).frame_size_limit = settings.frame_size_limit;
    (*c).strict_std_compliance = settings.strict.into();
    (*c).output_invisible_frames = settings.output_invisible_frames.into();
    (*c).inloop_filters = settings.inloop_filters.flags();
    (*c).decode_frame_type = settings.frame_types as Dav1dDecodeFrameType;
    (*c).cached_error_timestamp = NO_TIMESTAMP;
    (*c).flush = &raw mut (*c).flush_mem;
    (&raw mut (*c).logger).write(settings.logger);

    for pool in [
        &raw mut (*c).seq_hdr_pool,
        &raw mut (*c).frame_hdr_pool,
        &raw mut (*c).segmap_pool,
        &raw mut (*c).refmvs_pool,
        &raw mut (*c).pic_ctx_pool,
        &raw mut (*c).cdf_pool,
        &raw mut (*c).picture_pool,
    ] {
        *pool = dav1d_mem_pool_new().ok_or(OUT_OF_MEMORY)?;
    }

    let (threads, frames) = thread_counts(c, settings.threads, settings.max_frame_delay);
    (*c).n_tc = threads;
    (*c).n_fc = frames;
    (*c).fc = alloc_zeroed(frames as usize, 32)?;
    (*c).tc = alloc_zeroed(threads as usize, 64)?;
    if threads > 1 {
        let shared = &raw mut (*c).task_thread;
        init_lock(&raw mut (*shared).lock)?;
        if let Err(error) = init_condition(&raw mut (*shared).cond) {
            pthread_mutex_destroy(&raw mut (*shared).lock);
            return Err(error);
        }
        if let Err(error) = init_condition(&raw mut (*shared).delayed_fg.cond) {
            pthread_cond_destroy(&raw mut (*shared).cond);
            pthread_mutex_destroy(&raw mut (*shared).lock);
            return Err(error);
        }
        (*shared).cur = frames;
        (*shared).reset_task_cur = u32::MAX;
        (*shared).inited = 1;
    }
    if frames > 1 {
        let size = frames as usize * size_of::<Dav1dThreadPicture>();
        let delayed = malloc(size).cast::<Dav1dThreadPicture>();
        if delayed.is_null() {
            return Err(OUT_OF_MEMORY);
        }
        delayed.write_bytes(0, frames as usize);
        (*c).frame_thread.out_delayed = delayed;
    }
    for index in 0..frames as usize {
        let f = (*c).fc.add(index);
        if threads > 1 {
            let sync = &raw mut (*f).task_thread;
            init_lock(&raw mut (*sync).lock)?;
            if let Err(error) = init_condition(&raw mut (*sync).cond) {
                pthread_mutex_destroy(&raw mut (*sync).lock);
                return Err(error);
            }
            if let Err(error) = init_lock(&raw mut (*sync).pending_tasks.lock) {
                pthread_cond_destroy(&raw mut (*sync).cond);
                pthread_mutex_destroy(&raw mut (*sync).lock);
                return Err(error);
            }
        }
        (*f).c = c;
        (*f).task_thread.ttd = &raw mut (*c).task_thread;
        (*f).lf.last_sharpness = -1;
    }
    for index in 0..threads as usize {
        let t = (*c).tc.add(index);
        (*t).f = (*c).fc;
        (*t).task_thread.ttd = &raw mut (*c).task_thread;
        (*t).c = c;
        if threads > 1 {
            start_thread(t, attributes)?;
        }
    }
    dav1d_pal_dsp_init(&raw mut (*c).pal_dsp);
    dav1d_refmvs_dsp_init(&raw mut (*c).refmvs_dsp);
    Ok(())
}

unsafe fn start_thread(
    t: *mut Dav1dTaskContext,
    attributes: *const pthread_attr_t,
) -> Result<(), i32> {
    let td = &raw mut (*t).task_thread.td;
    init_lock(&raw mut (*td).lock)?;
    if let Err(error) = init_condition(&raw mut (*td).cond) {
        pthread_mutex_destroy(&raw mut (*td).lock);
        return Err(error);
    }
    let thread = &raw mut (*td).thread;
    if pthread_create(thread, attributes, Some(dav1d_worker_task), t.cast()) != 0 {
        pthread_cond_destroy(&raw mut (*td).cond);
        pthread_mutex_destroy(&raw mut (*td).lock);
        return Err(OUT_OF_MEMORY);
    }
    (*td).inited = 1;
    Ok(())
}

unsafe fn has_grain(picture: *const Dav1dPicture) -> bool {
    let data = &(*(*picture).frame_hdr).film_grain.data;
    data.num_y_points != 0
        || data.num_uv_points != [0; 2]
        || data.clip_to_restricted_range != 0 && data.chroma_scaling_from_luma != 0
}

/// Whether only the highest spatial layer is a result.
unsafe fn is_one_layer(c: *const Dav1dContext) -> bool {
    (*c).all_layers == 0 && (*c).max_spatial_id != 0
}

/// Moves the next picture to `out`.
unsafe fn output_image(c: *mut Dav1dContext, out: *mut Dav1dPicture) -> i32 {
    let next = match is_one_layer(c) {
        true => &raw mut (*c).cache,
        false => &raw mut (*c).out,
    };
    let mut result = 0;
    if (*c).apply_grain != 0 && has_grain(&raw const (*next).p) {
        result = apply_grain(c, out, &raw const (*next).p);
    } else {
        dav1d_picture_move_ref(out, &raw mut (*next).p);
    }
    dav1d_thread_picture_unref(next);
    if is_one_layer(c) && !(*c).out.p.data[0].is_null() {
        dav1d_thread_picture_move_ref(next, &raw mut (*c).out);
    }
    result
}

/// Whether there is a picture or an error for the caller. `drain` is for the end of the data,
/// after which no higher layer can come.
unsafe fn output_picture_ready(c: *mut Dav1dContext, drain: bool) -> bool {
    if (*c).cached_error != 0 {
        return true;
    }
    let out = &raw mut (*c).out;
    let has_out = !(*out).p.data[0].is_null();
    if !is_one_layer(c) {
        return has_out;
    }
    let cache = &raw mut (*c).cache;
    if (*cache).p.data[0].is_null() {
        if has_out {
            dav1d_thread_picture_move_ref(cache, out);
        }
        return false;
    }
    if !has_out {
        return drain;
    }
    if (*c).max_spatial_id == i32::from((*(*cache).p.frame_hdr).spatial_id)
        || (*out).flags & PICTURE_FLAG_NEW_TEMPORAL_UNIT != 0
    {
        return true;
    }
    dav1d_thread_picture_unref(cache);
    dav1d_thread_picture_move_ref(cache, out);
    false
}

/// Waits for the frames that the threads still decode, until one is a result.
unsafe fn drain_picture(c: *mut Dav1dContext, out: *mut Dav1dPicture) -> i32 {
    let shared = &raw mut (*c).task_thread;
    let mut has_drained = false;
    for _ in 0..(*c).n_fc {
        let next = (*c).frame_thread.next;
        let f = (*c).fc.add(next as usize);
        pthread_mutex_lock(&raw mut (*shared).lock);
        while (*f).n_tile_data > 0 {
            pthread_cond_wait(
                &raw mut (*f).task_thread.cond,
                &raw mut (*(*f).task_thread.ttd).lock,
            );
        }
        let delayed = (*c).frame_thread.out_delayed.add(next as usize);
        if !(*delayed).p.data[0].is_null()
            || atomic_load_seqcst(&raw mut (*f).task_thread.error) != 0
        {
            let first = atomic_load_seqcst(&raw mut (*shared).first);
            if first + 1 < (*c).n_fc {
                atomic_xadd_seqcst(&raw mut (*shared).first, 1);
            } else {
                atomic_store_seqcst(&raw mut (*shared).first, 0);
            }
            atomic_cxchg_seqcst_seqcst(&raw mut (*shared).reset_task_cur, first, u32::MAX);
            if (*shared).cur != 0 && (*shared).cur < (*c).n_fc {
                (*shared).cur -= 1;
            }
            has_drained = true;
        } else if has_drained {
            pthread_mutex_unlock(&raw mut (*shared).lock);
            break;
        }
        (*c).frame_thread.next = (next + 1) % (*c).n_fc;
        pthread_mutex_unlock(&raw mut (*shared).lock);
        let error = mem::take(&mut (*f).task_thread.retval);
        if error != 0 {
            (*c).cached_error_timestamp = (*delayed).p.timestamp;
            dav1d_thread_picture_unref(delayed);
            return error;
        }
        if !(*delayed).p.data[0].is_null() {
            let progress = atomic_load_relaxed((*delayed).progress.add(1));
            if ((*delayed).visible != 0 || (*c).output_invisible_frames != 0)
                && progress != FRAME_ERROR
            {
                dav1d_thread_picture_ref(&raw mut (*c).out, delayed);
                (*c).event_flags |= dav1d_picture_get_event_flags(delayed);
            }
            dav1d_thread_picture_unref(delayed);
            if output_picture_ready(c, false) {
                return output_image(c, out);
            }
        }
    }
    if output_picture_ready(c, true) {
        return output_image(c, out);
    }
    AGAIN
}

/// Decodes the data of the context until there is a picture.
unsafe fn gen_picture(c: *mut Dav1dContext) -> i32 {
    let data = &raw mut (*c).in_0;
    if output_picture_ready(c, false) {
        return 0;
    }
    while (*data).sz > 0 {
        let result = dav1d_parse_obus(c, data);
        if result < 0 {
            dav1d_data_unref(data);
        } else {
            let size = result as usize;
            debug_assert!(size <= (*data).sz);
            (*data).sz -= size;
            (*data).data = (*data).data.add(size);
            if (*data).sz == 0 {
                dav1d_data_unref(data);
            }
        }
        if output_picture_ready(c, false) {
            break;
        }
        if result < 0 {
            return result as i32;
        }
    }
    0
}

/// Whether [`send`] can take data.
pub(crate) unsafe fn can_take_data(c: *const Dav1dContext) -> bool {
    (*c).in_0.data.is_null()
}

/// Whether [`get_picture`] waits for the frames of the threads next. It does so if there was no
/// data since the last time.
pub(crate) unsafe fn set_drain(c: *mut Dav1dContext, drain: bool) {
    (*c).drain = drain.into();
}

/// Decodes the data, and keeps what is left after the next picture. Only after
/// [`can_take_data`].
pub(crate) unsafe fn send(c: *mut Dav1dContext, mut data: Dav1dData) -> i32 {
    debug_assert!((*c).in_0.data.is_null() && data.sz > 0);
    dav1d_data_ref(&raw mut (*c).in_0, &raw const data);
    let result = gen_picture(c);
    dav1d_data_unref(&raw mut data);
    result
}

/// [`AGAIN`] without a picture. `out` must be empty.
pub(crate) unsafe fn get_picture(c: *mut Dav1dContext, out: *mut Dav1dPicture) -> i32 {
    let drain = mem::replace(&mut (*c).drain, 1);
    let result = gen_picture(c);
    if result < 0 {
        return result;
    }
    let error = mem::take(&mut (*c).cached_error);
    if error != 0 {
        return error;
    }
    if output_picture_ready(c, (*c).n_fc == 1) {
        return output_image(c, out);
    }
    if (*c).n_fc > 1 && drain != 0 {
        return drain_picture(c, out);
    }
    AGAIN
}

/// The picture must have film grain.
unsafe fn apply_grain(
    c: *mut Dav1dContext,
    out: *mut Dav1dPicture,
    picture: *const Dav1dPicture,
) -> i32 {
    let result = dav1d_picture_alloc_copy(c, out, (*picture).p.w, picture);
    if result < 0 {
        return result;
    }
    if (*c).n_tc > 1 {
        dav1d_task_delayed_fg(c, out, picture);
        return 0;
    }
    let dsp = &raw const (*c).dsp;
    match (*out).p.bpc {
        8 => dav1d_apply_grain_8bpc(&raw const (*dsp)[0].b8.fg, out, picture),
        bits @ (10 | 12) => {
            let dsp = &raw const (*dsp)[(bits as usize >> 1) - 4];
            dav1d_apply_grain_16bpc(&raw const (*dsp).b16.fg, out, picture);
        }
        _ => unreachable!(),
    }
    0
}

/// Forgets everything about the stream.
pub(crate) unsafe fn flush(c: *mut Dav1dContext) {
    dav1d_data_unref(&raw mut (*c).in_0);
    for picture in [&raw mut (*c).out, &raw mut (*c).cache] {
        if !(*picture).p.frame_hdr.is_null() {
            dav1d_thread_picture_unref(picture);
        }
    }
    (*c).drain = 0;
    (*c).cached_error = 0;
    free_references(c);
    (*c).frame_hdr = ptr::null_mut();
    (*c).seq_hdr = ptr::null_mut();
    (*c).mastering_display = ptr::null_mut();
    (*c).content_light = ptr::null_mut();
    (*c).itut_t35 = ptr::null_mut();
    (*c).n_itut_t35 = 0;
    dav1d_ref_dec(&raw mut (*c).seq_hdr_ref);
    dav1d_ref_dec(&raw mut (*c).mastering_display_ref);
    dav1d_ref_dec(&raw mut (*c).content_light_ref);
    dav1d_ref_dec(&raw mut (*c).itut_t35_ref);
    (*c).cached_error_timestamp = NO_TIMESTAMP;
    if (*c).n_fc == 1 && (*c).n_tc == 1 {
        return;
    }
    atomic_store_seqcst((*c).flush, 1);
    if (*c).n_tc > 1 {
        stop_tasks(c);
    }
    if (*c).n_fc > 1 {
        for offset in 0..(*c).n_fc {
            let index = (((*c).frame_thread.next + offset) % (*c).n_fc) as usize;
            let f = (*c).fc.add(index);
            dav1d_decode_frame_exit(f, -1);
            (*f).n_tile_data = 0;
            (*f).task_thread.retval = 0;
            (*f).task_thread.error = 0;
            let delayed = (*c).frame_thread.out_delayed.add(index);
            if !(*delayed).p.frame_hdr.is_null() {
                dav1d_thread_picture_unref(delayed);
            }
        }
        (*c).frame_thread.next = 0;
    }
    atomic_store_seqcst((*c).flush, 0);
}

/// Waits until no thread has a task, and removes all tasks. `flush` must be set.
unsafe fn stop_tasks(c: *mut Dav1dContext) {
    let shared = &raw mut (*c).task_thread;
    pthread_mutex_lock(&raw mut (*shared).lock);
    for index in 0..(*c).n_tc as usize {
        let t = (*c).tc.add(index);
        while (*t).task_thread.flushed == 0 {
            pthread_cond_wait(&raw mut (*t).task_thread.td.cond, &raw mut (*shared).lock);
        }
    }
    for index in 0..(*c).n_fc as usize {
        let tasks = &raw mut (*(*c).fc.add(index)).task_thread;
        (*tasks).task_head = ptr::null_mut();
        (*tasks).task_tail = ptr::null_mut();
        (*tasks).task_cur_prev = ptr::null_mut();
        (*tasks).pending_tasks.head = ptr::null_mut();
        (*tasks).pending_tasks.tail = ptr::null_mut();
        (*tasks).pending_tasks.merge = 0;
    }
    (*shared).first = 0;
    (*shared).cur = (*c).n_fc;
    atomic_store_seqcst(&raw mut (*shared).reset_task_cur, u32::MAX);
    atomic_store_seqcst(&raw mut (*shared).cond_signaled, 0);
    pthread_mutex_unlock(&raw mut (*shared).lock);
}

/// Releases the reference frames.
unsafe fn free_references(c: *mut Dav1dContext) {
    for index in 0..8 {
        let reference = &raw mut (*c).refs[index];
        if !(*reference).p.p.frame_hdr.is_null() {
            dav1d_thread_picture_unref(&raw mut (*reference).p);
        }
        dav1d_ref_dec(&raw mut (*reference).segmap);
        dav1d_ref_dec(&raw mut (*reference).refmvs);
        dav1d_cdf_thread_unref(&raw mut (*c).cdf[index]);
    }
}

/// Frees an open context. Its pictures stay valid.
#[cold]
pub(crate) unsafe fn close(c: *mut Dav1dContext) {
    flush(c);
    free_context(c);
}

/// Frees what is there of a context.
#[cold]
unsafe fn free_context(c: *mut Dav1dContext) {
    if !(*c).tc.is_null() {
        if (*c).task_thread.inited != 0 {
            join_threads(c);
        }
        free_aligned((*c).tc.cast());
    }
    if !(*c).fc.is_null() {
        for index in 0..(*c).n_fc as usize {
            free_frame(c, (*c).fc.add(index));
        }
        free_aligned((*c).fc.cast());
    }
    let delayed = (*c).frame_thread.out_delayed;
    if !delayed.is_null() {
        for index in 0..(*c).n_fc as usize {
            if !(*delayed.add(index)).p.frame_hdr.is_null() {
                dav1d_thread_picture_unref(delayed.add(index));
            }
        }
        free(delayed.cast());
    }
    for index in 0..(*c).n_tile_data as usize {
        dav1d_data_unref(&raw mut (*(*c).tile.add(index)).data);
    }
    free((*c).tile.cast());
    free_references(c);
    dav1d_ref_dec(&raw mut (*c).seq_hdr_ref);
    dav1d_ref_dec(&raw mut (*c).frame_hdr_ref);
    dav1d_ref_dec(&raw mut (*c).mastering_display_ref);
    dav1d_ref_dec(&raw mut (*c).content_light_ref);
    dav1d_ref_dec(&raw mut (*c).itut_t35_ref);
    dav1d_mem_pool_end((*c).seq_hdr_pool);
    dav1d_mem_pool_end((*c).frame_hdr_pool);
    dav1d_mem_pool_end((*c).segmap_pool);
    dav1d_mem_pool_end((*c).refmvs_pool);
    dav1d_mem_pool_end((*c).cdf_pool);
    dav1d_mem_pool_end((*c).picture_pool);
    dav1d_mem_pool_end((*c).pic_ctx_pool);
    (&raw mut (*c).logger).drop_in_place();
    free_aligned(c.cast());
}

/// Stops the threads and destroys their locks.
unsafe fn join_threads(c: *mut Dav1dContext) {
    let shared = &raw mut (*c).task_thread;
    let threads = (0..(*c).n_tc as usize)
        .map(|index| &raw mut (*(*c).tc.add(index)).task_thread)
        .take_while(|thread| (**thread).td.inited != 0);
    pthread_mutex_lock(&raw mut (*shared).lock);
    for thread in threads.clone() {
        (*thread).die = 1;
    }
    pthread_cond_broadcast(&raw mut (*shared).cond);
    pthread_mutex_unlock(&raw mut (*shared).lock);
    for thread in threads {
        let td = &raw mut (*thread).td;
        pthread_join((*td).thread, ptr::null_mut());
        pthread_cond_destroy(&raw mut (*td).cond);
        pthread_mutex_destroy(&raw mut (*td).lock);
    }
    pthread_cond_destroy(&raw mut (*shared).delayed_fg.cond);
    pthread_cond_destroy(&raw mut (*shared).cond);
    pthread_mutex_destroy(&raw mut (*shared).lock);
}

/// Frees the buffers of a frame.
unsafe fn free_frame(c: *const Dav1dContext, f: *mut Dav1dFrameContext) {
    if (*c).n_fc > 1 {
        free((*f).tile_thread.lowest_pixel_mem.cast());
        free((*f).frame_thread.b.cast());
        free_aligned((*f).frame_thread.cbi.cast());
        free_aligned((*f).frame_thread.pal_idx.cast());
        free_aligned((*f).frame_thread.cf.cast::<c_void>());
        free((*f).frame_thread.tile_start_off.cast());
        free_aligned((*f).frame_thread.pal.cast::<c_void>());
    }
    // `init` sets this after the locks.
    if (*c).n_tc > 1 && !(*f).task_thread.ttd.is_null() {
        let sync = &raw mut (*f).task_thread;
        pthread_mutex_destroy(&raw mut (*sync).pending_tasks.lock);
        pthread_cond_destroy(&raw mut (*sync).cond);
        pthread_mutex_destroy(&raw mut (*sync).lock);
    }
    free((*f).frame_thread.frame_progress.cast());
    free((*f).task_thread.tasks.cast());
    free((*f).task_thread.tile_tasks[0].cast());
    free_aligned((*f).ts.cast());
    free_aligned((*f).ipred_edge[0].cast::<c_void>());
    free((*f).a.cast());
    free((*f).tile.cast());
    free((*f).lf.mask.cast());
    free((*f).lf.level.cast());
    free((*f).lf.lr_mask.cast());
    free((*f).lf.tx_lpf_right_edge[0].cast());
    free((*f).lf.start_of_tile_row.cast());
    free_aligned((*f).rf.r.cast());
    free_aligned((*f).lf.cdef_line_buf.cast());
    free_aligned((*f).lf.lr_line_buf.cast());
}
