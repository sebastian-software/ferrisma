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
use core::sync::atomic::Ordering;
use core::{mem, ptr};
use std::sync::Once;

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
    dav1d_picture_alloc_copy, dav1d_picture_move_ref, dav1d_thread_picture_move_ref,
    dav1d_thread_picture_unref, PictureAllocator,
};
use crate::common::thread_task::{dav1d_task_delayed_fg, dav1d_worker_task};
use crate::common::wedge::dav1d_init_ii_wedge_masks;
use crate::decoder::Settings;
use crate::platform::{
    alloc_aligned, atomic_store_seqcst, free_aligned, glibc_extra_stack_size, pthread_attr_destroy,
    pthread_attr_init, pthread_attr_setstacksize, pthread_cond_broadcast, pthread_cond_destroy,
    pthread_cond_init, pthread_cond_wait, pthread_create, pthread_join, pthread_mutex_destroy,
    pthread_mutex_init, pthread_mutex_lock, pthread_mutex_unlock,
};
use crate::types::*;

/// The error without memory, and without a thread or a lock
const OUT_OF_MEMORY: i32 = -libc::ENOMEM;

/// The context needs more data, or somebody has to get a picture first.
pub(crate) const AGAIN: i32 = -libc::EAGAIN;

fn init_cpu() {
    dav1d_init_cpu();
}

/// The number of worker threads
unsafe fn thread_count(c: *mut Dav1dContext, threads: u32) -> u32 {
    match threads {
        0 => dav1d_num_logical_processors((*c).logger.as_ref()).clamp(1, DAV1D_MAX_THREADS) as u32,
        threads => threads,
    }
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
    static CPU_INIT: Once = Once::new();
    // SAFETY: nobody else writes to the CPU feature flags.
    CPU_INIT.call_once(init_cpu);
    if !dav1d_init_ii_wedge_masks() {
        return Err(OUT_OF_MEMORY);
    }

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

/// Initializes all Rust-owned fields of a freshly zero-allocated [`Dav1dContext`]
/// before any fallible step runs, so [`free_context`] can always drop them safely.
unsafe fn init_context_owned_fields(c: *mut Dav1dContext, logger: Option<crate::decoder::Logger>) {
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
    for i in 0..8 {
        (&raw mut (*c).refs[i].p).write(Dav1dThreadPicture::EMPTY);
        (&raw mut (*c).refs[i].segmap).write(None);
        (&raw mut (*c).refs[i].refmvs).write(None);
        (&raw mut (*c).cdf[i]).write(CdfThreadContext::EMPTY);
    }
}

/// Drops all Rust-owned fields of a [`Dav1dContext`] before its raw allocation is freed.
unsafe fn drop_context_owned_fields(c: *mut Dav1dContext) {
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
    (&raw mut (*c).logger).drop_in_place();
}

/// Initializes all Rust-owned fields of a freshly zero-allocated [`Dav1dFrameContext`].
unsafe fn init_frame_owned_fields(f: *mut Dav1dFrameContext) {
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
}

/// Drops all Rust-owned fields of a [`Dav1dFrameContext`] before its raw allocation is freed.
unsafe fn drop_frame_owned_fields(f: *mut Dav1dFrameContext) {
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
}

/// Fills a context of zeros. After an error, [`free_context`] can free the first part of it.
unsafe fn init(
    c: *mut Dav1dContext,
    settings: Settings,
    attributes: *const pthread_attr_t,
) -> Result<(), i32> {
    init_context_owned_fields(c, settings.logger);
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

    (*c).seq_hdr_pool = Some(HeaderPool::new().ok_or(OUT_OF_MEMORY)?);
    (*c).frame_hdr_pool = Some(HeaderPool::new().ok_or(OUT_OF_MEMORY)?);
    for pool in [
        &mut (*c).segmap_pool,
        &mut (*c).refmvs_pool,
        &mut (*c).picture_pool,
    ] {
        *pool = Some(MemPool::new().ok_or(OUT_OF_MEMORY)?);
    }
    (*c).cdf_pool = Some(CdfPool::new().ok_or(OUT_OF_MEMORY)?);

    let threads = thread_count(c, settings.threads);
    (*c).n_tc = threads;
    (*c).fc = alloc_zeroed(1, 32)?;
    init_frame_owned_fields((*c).fc);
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
        (*shared).scan_exhausted = true;
        (*shared).needs_rescan.store(false, Ordering::SeqCst);
        (*shared).inited = 1;
    }
    let f = (*c).fc;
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
    for index in 0..threads as usize {
        let t = (*c).tc.add(index);
        (&raw mut (*t).rt).write(RefMvsTile::EMPTY);
        (*t).f = (*c).fc;
        (*t).task_thread.ttd = &raw mut (*c).task_thread;
        (*t).c = c;
        if threads > 1 {
            start_thread(t, attributes)?;
        }
    }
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
        dav1d_picture_move_ref(&mut *out, &mut (*next).p);
    }
    dav1d_thread_picture_unref(&mut *next);
    if is_one_layer(c) && !(*c).out.p.data[0].is_null() {
        dav1d_thread_picture_move_ref(&mut (*c).cache, &mut (*c).out);
    }
    result
}

/// Whether there is a picture or an error for the caller. `drain` is for the end of the data,
/// after which no higher layer can come.
unsafe fn output_picture_ready(c: *mut Dav1dContext, drain: bool) -> bool {
    if (*c).cached_error != 0 {
        return true;
    }
    let has_out = !(*c).out.p.data[0].is_null();
    if !is_one_layer(c) {
        return has_out;
    }
    if (*c).cache.p.data[0].is_null() {
        if has_out {
            dav1d_thread_picture_move_ref(&mut (*c).cache, &mut (*c).out);
        }
        return false;
    }
    if !has_out {
        return drain;
    }
    if (*c).max_spatial_id == i32::from((*(*c).cache.p.frame_hdr).spatial_id)
        || (*c).out.flags & PICTURE_FLAG_NEW_TEMPORAL_UNIT != 0
    {
        return true;
    }
    dav1d_thread_picture_unref(&mut (*c).cache);
    dav1d_thread_picture_move_ref(&mut (*c).cache, &mut (*c).out);
    false
}

/// Decodes the data of the context until there is a picture.
unsafe fn gen_picture(c: *mut Dav1dContext) -> i32 {
    let data = &raw mut (*c).in_0;
    if output_picture_ready(c, false) {
        return 0;
    }
    while (*data).sz > 0 {
        let outcome = {
            let in_bytes = core::slice::from_raw_parts((*data).data, (*data).sz);
            let obu_ctx = ObuContext {
                strict_std_compliance: (*c).strict_std_compliance != 0,
                operating_point: (*c).operating_point,
                frame_size_limit: (*c).frame_size_limit,
                decode_frame_type: (*c).decode_frame_type,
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
            };
            dav1d_parse_obus(obu_ctx, &*data, in_bytes)
        };
        let result = match outcome {
            Ok(ObuOutcome::Consumed(consumed)) => consumed as isize,
            Ok(ObuOutcome::SubmitFrame(consumed)) => {
                let res = dav1d_submit_frame(c);
                if res < 0 {
                    res as isize
                } else {
                    debug_assert!((*c).tile.as_ref().is_none_or(Vec::is_empty));
                    (*c).frame_hdr = ptr::null_mut();
                    (*c).n_tiles = 0;
                    consumed as isize
                }
            }
            Err(err) => err as isize,
        };
        if result < 0 {
            dav1d_data_unref(&mut *data);
        } else {
            let size = result as usize;
            debug_assert!(size <= (*data).sz);
            (*data).sz -= size;
            (*data).data = (*data).data.add(size);
            if (*data).sz == 0 {
                dav1d_data_unref(&mut *data);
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

/// Decodes the data, and keeps what is left after the next picture. Only after
/// [`can_take_data`].
pub(crate) unsafe fn send(c: *mut Dav1dContext, mut data: Dav1dData) -> i32 {
    debug_assert!((*c).in_0.data.is_null() && data.sz > 0);
    dav1d_data_ref(&mut (*c).in_0, &data);
    let result = gen_picture(c);
    dav1d_data_unref(&mut data);
    result
}

/// [`AGAIN`] without a picture. `out` must be empty.
pub(crate) unsafe fn get_picture(c: *mut Dav1dContext, out: *mut Dav1dPicture) -> i32 {
    let result = gen_picture(c);
    if result < 0 {
        return result;
    }
    let error = mem::take(&mut (*c).cached_error);
    if error != 0 {
        return error;
    }
    if output_picture_ready(c, true) {
        return output_image(c, out);
    }
    AGAIN
}

/// The picture must have film grain.
unsafe fn apply_grain(
    c: *mut Dav1dContext,
    out: *mut Dav1dPicture,
    picture: *const Dav1dPicture,
) -> i32 {
    let alloc = PictureAllocator {
        pool: &*(&raw const (*c).picture_pool),
        logger: &*(&raw const (*c).logger),
    };
    let result = dav1d_picture_alloc_copy(alloc, &mut *out, (*picture).p.w, &*picture);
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
    dav1d_data_unref(&mut (*c).in_0);
    for picture in [&mut (*c).out, &mut (*c).cache] {
        if !picture.p.frame_hdr.is_null() {
            dav1d_thread_picture_unref(picture);
        }
    }
    (*c).cached_error = 0;
    free_references(c);
    (*c).frame_hdr = ptr::null_mut();
    (*c).seq_hdr = ptr::null_mut();
    (*c).mastering_display = ptr::null_mut();
    (*c).content_light = ptr::null_mut();
    (*c).seq_hdr_ref = None;
    (*c).mastering_display_ref = None;
    (*c).content_light_ref = None;
    (*c).itut_t35_ref = None;
    (*c).cached_error_timestamp = NO_TIMESTAMP;
    if (*c).n_tc == 1 {
        return;
    }
    atomic_store_seqcst((*c).flush, 1);
    stop_tasks(c);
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
    let tasks = &raw mut (*(*c).fc).task_thread;
    (*tasks).task_head = ptr::null_mut();
    (*tasks).task_tail = ptr::null_mut();
    (*tasks).task_cur_prev = ptr::null_mut();
    (*tasks).pending_tasks.head = ptr::null_mut();
    (*tasks).pending_tasks.tail = ptr::null_mut();
    (*tasks).pending_tasks.merge = 0;
    (*shared).scan_exhausted = true;
    (*shared).needs_rescan.store(false, Ordering::SeqCst);
    atomic_store_seqcst(&raw mut (*shared).cond_signaled, 0);
    pthread_mutex_unlock(&raw mut (*shared).lock);
}

/// Releases the reference frames.
unsafe fn free_references(c: *mut Dav1dContext) {
    for index in 0..8 {
        let reference = &mut (*c).refs[index];
        if !reference.p.p.frame_hdr.is_null() {
            dav1d_thread_picture_unref(&mut reference.p);
        }
        reference.segmap = None;
        reference.refmvs = None;
        dav1d_cdf_thread_unref(&mut (*c).cdf[index]);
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
        free_frame(c, (*c).fc);
        free_aligned((*c).fc.cast());
    }
    (*c).tile = None;
    free_references(c);
    (*c).seq_hdr_ref = None;
    (*c).frame_hdr_ref = None;
    (*c).mastering_display_ref = None;
    (*c).content_light_ref = None;
    (*c).itut_t35_ref = None;
    if let Some(pool) = (*c).seq_hdr_pool.take() {
        pool.end();
    }
    if let Some(pool) = (*c).frame_hdr_pool.take() {
        pool.end();
    }
    for pool in [
        &mut (*c).segmap_pool,
        &mut (*c).refmvs_pool,
        &mut (*c).picture_pool,
    ] {
        if let Some(pool) = pool.take() {
            pool.end();
        }
    }
    if let Some(pool) = (*c).cdf_pool.take() {
        pool.end();
    }
    drop_context_owned_fields(c);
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
    // `init` sets this after the locks.
    if (*c).n_tc > 1 && !(*f).task_thread.ttd.is_null() {
        let sync = &raw mut (*f).task_thread;
        pthread_mutex_destroy(&raw mut (*sync).pending_tasks.lock);
        pthread_cond_destroy(&raw mut (*sync).cond);
        pthread_mutex_destroy(&raw mut (*sync).lock);
    }
    free((*f).frame_thread.frame_progress.cast());
    free((*f).task_thread.tasks.cast());
    free((*f).task_thread.tile_tasks.cast());
    free_aligned((*f).ts.cast());
    free_aligned((*f).ipred_edge[0].cast::<c_void>());
    free((*f).a.cast());
    for index in 0..(*f).n_tile_data as usize {
        dav1d_data_unref(&mut (*(*f).tile.add(index)).data);
    }
    free((*f).tile.cast());
    free((*f).lf.mask.cast());
    free((*f).lf.level.cast());
    free((*f).lf.lr_mask.cast());
    free((*f).lf.tx_lpf_right_edge[0].cast());
    free((*f).lf.start_of_tile_row.cast());
    free_aligned((*f).lf.cdef_line_buf.cast());
    free_aligned((*f).lf.lr_line_buf.cast());
    drop_frame_owned_fields(f);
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

    /// Regression test for Miri Stacked/Tree Borrows: picture allocation and metadata
    /// helpers must never form `&Dav1dContext`/`&mut Dav1dContext` or `&mut Dav1dFrameContext`
    /// while a worker thread concurrently mutates scheduler fields in `task_thread`.
    #[test]
    fn picture_alloc_does_not_alias_concurrent_scheduler_writes() {
        // SAFETY: allocates and cleans up a minimal `Dav1dContext` + `Dav1dFrameContext`
        // with initialized owned fields and a `task_thread.lock` shared with one worker.
        unsafe {
            let c = alloc_zeroed::<Dav1dContext>(1, 64).unwrap();
            init_context_owned_fields(c, None);
            (*c).picture_pool = Some(MemPool::new().unwrap());
            (*c).seq_hdr_pool = Some(HeaderPool::new().unwrap());
            (*c).frame_hdr_pool = Some(HeaderPool::new().unwrap());
            assert_eq!(
                pthread_mutex_init(&raw mut (*c).task_thread.lock, ptr::null()),
                0
            );

            let f = alloc_zeroed::<Dav1dFrameContext>(1, 32).unwrap();
            init_frame_owned_fields(f);
            (*c).fc = f;

            let mut seq_ref =
                Dav1dRef::create_seq_hdr((*c).seq_hdr_pool.as_ref().unwrap()).unwrap();
            seq_ref.as_seq_hdr_mut().unwrap().layout = DAV1D_PIXEL_LAYOUT_I420;
            (*f).seq_hdr = seq_ref.as_seq_hdr_ptr();
            (*f).seq_hdr_ref = Some(seq_ref);

            let mut frame_ref =
                Dav1dRef::create_frame_hdr((*c).frame_hdr_pool.as_ref().unwrap()).unwrap();
            {
                let frame_hdr = frame_ref.as_frame_hdr_mut().unwrap();
                frame_hdr.width = [64, 64];
                frame_hdr.height = 64;
                frame_hdr.show_frame = 1;
            }
            (*f).frame_hdr = frame_ref.as_frame_hdr_ptr();
            (*f).frame_hdr_ref = Some(frame_ref);

            let stop = std::sync::Arc::new(core::sync::atomic::AtomicBool::new(false));
            let worker_stop = std::sync::Arc::clone(&stop);
            let c_addr = c as usize;
            let f_addr = f as usize;

            let worker = std::thread::spawn(move || {
                let c_ptr = c_addr as *mut Dav1dContext;
                let f_ptr = f_addr as *mut Dav1dFrameContext;
                while !worker_stop.load(Ordering::Relaxed) {
                    pthread_mutex_lock(&raw mut (*c_ptr).task_thread.lock);
                    (*c_ptr).task_thread.scan_exhausted = !(*c_ptr).task_thread.scan_exhausted;
                    (*f_ptr).task_thread.error = 0;
                    pthread_mutex_unlock(&raw mut (*c_ptr).task_thread.lock);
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
                        content_light: (*c).content_light,
                        content_light_ref: &*(&raw const (*c).content_light_ref),
                        mastering_display: (*c).mastering_display,
                        mastering_display_ref: &*(&raw const (*c).mastering_display_ref),
                        itut_t35_ref: &mut *(&raw mut (*c).itut_t35_ref),
                    },
                    ThreadPictureFrame {
                        sr_cur: &mut *(&raw mut (*f).sr_cur),
                        seq_hdr: (*f).seq_hdr,
                        seq_hdr_ref: &*(&raw const (*f).seq_hdr_ref),
                        frame_hdr: (*f).frame_hdr,
                        frame_hdr_ref: &*(&raw const (*f).frame_hdr_ref),
                    },
                    &*(*f).frame_hdr,
                    (*(*f).seq_hdr).layout,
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
                    (*c).content_light,
                    &*(&raw const (*c).content_light_ref),
                    (*c).mastering_display,
                    &*(&raw const (*c).mastering_display_ref),
                    &*(&raw const (*c).itut_t35_ref),
                );
                dav1d_picture_copy_props(&mut copy, metadata, iter);
                dav1d_picture_unref(&mut copy);
                dav1d_thread_picture_unref(&mut *(&raw mut (*f).sr_cur));
            }

            stop.store(true, Ordering::Relaxed);
            worker.join().unwrap();

            pthread_mutex_destroy(&raw mut (*c).task_thread.lock);
            drop_frame_owned_fields(f);
            free_aligned(f.cast());
            (*c).fc = ptr::null_mut();
            if let Some(pool) = (*c).seq_hdr_pool.take() {
                pool.end();
            }
            if let Some(pool) = (*c).frame_hdr_pool.take() {
                pool.end();
            }
            if let Some(pool) = (*c).picture_pool.take() {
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
        // SAFETY: allocates and cleans up a minimal `Dav1dContext` with `task_thread.lock`
        // shared with one worker thread while the caller parses TD OBUs via `ObuContext`.
        unsafe {
            let c = alloc_zeroed::<Dav1dContext>(1, 64).unwrap();
            init_context_owned_fields(c, None);
            (*c).seq_hdr_pool = Some(HeaderPool::new().unwrap());
            (*c).frame_hdr_pool = Some(HeaderPool::new().unwrap());
            assert_eq!(
                pthread_mutex_init(&raw mut (*c).task_thread.lock, ptr::null()),
                0
            );

            let stop = std::sync::Arc::new(core::sync::atomic::AtomicBool::new(false));
            let worker_stop = std::sync::Arc::clone(&stop);
            let c_addr = c as usize;

            let worker = std::thread::spawn(move || {
                let c_ptr = c_addr as *mut Dav1dContext;
                while !worker_stop.load(Ordering::Relaxed) {
                    pthread_mutex_lock(&raw mut (*c_ptr).task_thread.lock);
                    (*c_ptr).task_thread.scan_exhausted = !(*c_ptr).task_thread.scan_exhausted;
                    pthread_mutex_unlock(&raw mut (*c_ptr).task_thread.lock);
                    std::thread::yield_now();
                }
            });

            // Temporal delimiter OBU: header 0x12, size 0x00.
            let td_bytes = [0x12u8, 0x00];
            let td_data = Dav1dData::copy(&td_bytes, 7).unwrap();
            for _ in 0..8 {
                let obu_ctx = ObuContext {
                    strict_std_compliance: false,
                    operating_point: 0,
                    frame_size_limit: 0,
                    decode_frame_type: DAV1D_DECODEFRAMETYPE_ALL,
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
                };
                assert_eq!(
                    dav1d_parse_obus(obu_ctx, &td_data, &td_bytes),
                    Ok(ObuOutcome::Consumed(2))
                );
                assert_ne!((*c).frame_flags & PICTURE_FLAG_NEW_TEMPORAL_UNIT, 0);
            }
            drop(td_data);

            stop.store(true, Ordering::Relaxed);
            worker.join().unwrap();

            pthread_mutex_destroy(&raw mut (*c).task_thread.lock);
            if let Some(pool) = (*c).seq_hdr_pool.take() {
                pool.end();
            }
            if let Some(pool) = (*c).frame_hdr_pool.take() {
                pool.end();
            }
            drop_context_owned_fields(c);
            free_aligned(c.cast());
        }
    }
}
