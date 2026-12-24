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

// Mechanically translated from upstream/dav1d/src/lib.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::b16::fg_apply_tmpl::dav1d_apply_grain_16bpc;
use crate::b8::fg_apply_tmpl::dav1d_apply_grain_8bpc;
use crate::common::cdf::dav1d_cdf_thread_unref;
use crate::common::cpu::{dav1d_init_cpu, dav1d_num_logical_processors};
use crate::common::data::{
    dav1d_data_create_internal, dav1d_data_props_copy, dav1d_data_props_set_defaults,
    dav1d_data_props_unref_internal, dav1d_data_ref, dav1d_data_unref_internal,
    dav1d_data_wrap_internal, dav1d_data_wrap_user_data_internal,
};
use crate::common::decode::dav1d_decode_frame_exit;
use crate::common::intra_edge::dav1d_init_intra_edge_tree;
use crate::common::log::{dav1d_log, dav1d_log_default_callback};
use crate::common::mem::{dav1d_mem_pool_end, dav1d_mem_pool_init};
use crate::common::obu::dav1d_parse_obus;
use crate::common::pal::dav1d_pal_dsp_init;
use crate::common::picture::{
    dav1d_default_picture_alloc, dav1d_default_picture_release, dav1d_picture_alloc_copy,
    dav1d_picture_get_event_flags, dav1d_picture_move_ref, dav1d_picture_ref,
    dav1d_picture_unref_internal, dav1d_thread_picture_move_ref, dav1d_thread_picture_ref,
    dav1d_thread_picture_unref,
};
use crate::common::qm::dav1d_init_qm_tables;
use crate::common::r#ref::dav1d_ref_dec;
use crate::common::refmvs::dav1d_refmvs_dsp_init;
use crate::common::thread_task::{dav1d_task_delayed_fg, dav1d_worker_task};
use crate::common::wedge::dav1d_init_ii_wedge_masks;
use crate::platform::{pthread_condattr_t, pthread_mutexattr_t};
use crate::types::*;
use libc::{abort, free, malloc, memset};

use crate::platform::{
    pthread_attr_destroy, pthread_attr_init, pthread_attr_setstacksize, pthread_cond_broadcast,
    pthread_cond_destroy, pthread_cond_init, pthread_cond_wait, pthread_create, pthread_join,
    pthread_mutex_destroy, pthread_mutex_init, pthread_mutex_lock, pthread_mutex_unlock,
};
extern "C" {
    fn fprintf(_: *mut FILE, _: *const core::ffi::c_char, ...) -> i32;
}
pub const DAV1D_VERSION: [core::ffi::c_char; 6] =
    unsafe { ::core::mem::transmute::<[u8; 6], [core::ffi::c_char; 6]>(*b"1.5.4\0") };
pub const _PTHREAD_ONCE_SIG_init: i32 = 0x30b1bcba;
#[inline]
unsafe extern "C" fn dav1d_alloc_aligned_internal(
    sz: usize,
    align: usize,
) -> *mut core::ffi::c_void {
    if (align & align.wrapping_sub(1 as usize) != 0) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"dav1d_alloc_aligned_internal\0",
            ))
            .as_ptr(),
            b"mem.h\0" as *const u8 as *const core::ffi::c_char,
            90,
            b"!(align & (align - 1))\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    return crate::platform::alloc_aligned(sz, align);
}
#[inline]
unsafe extern "C" fn dav1d_free_aligned_internal(mut ptr: *mut core::ffi::c_void) {
    crate::platform::free_aligned(ptr);
}
#[inline]
unsafe extern "C" fn dav1d_freep_aligned(mut ptr: *mut core::ffi::c_void) {
    let mut mem: *mut *mut core::ffi::c_void = ptr as *mut *mut core::ffi::c_void;
    if !(*mem).is_null() {
        dav1d_free_aligned_internal(*mem);
        *mem = core::ptr::null_mut::<core::ffi::c_void>();
    }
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
#[cold]
unsafe extern "C" fn init_internal() {
    dav1d_init_cpu();
    dav1d_init_ii_wedge_masks();
    dav1d_init_intra_edge_tree();
    dav1d_init_qm_tables();
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_version")]
#[cold]
pub unsafe extern "C" fn dav1d_version() -> *const core::ffi::c_char {
    return DAV1D_VERSION.as_ptr();
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_version_api")]
#[cold]
pub unsafe extern "C" fn dav1d_version_api() -> u32 {
    return (DAV1D_API_VERSION_MAJOR << 16
        | DAV1D_API_VERSION_MINOR << 8
        | DAV1D_API_VERSION_PATCH << 0) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_default_settings"
)]
#[cold]
pub unsafe extern "C" fn dav1d_default_settings(s: *mut Dav1dSettings) {
    (*s).n_threads = 0;
    (*s).max_frame_delay = 0;
    (*s).apply_grain = 1;
    (*s).allocator.cookie = core::ptr::null_mut::<core::ffi::c_void>();
    (*s).allocator.alloc_picture_callback = Some(dav1d_default_picture_alloc);
    (*s).allocator.release_picture_callback = Some(dav1d_default_picture_release);
    (*s).logger.cookie = core::ptr::null_mut::<core::ffi::c_void>();
    (*s).logger.callback = Some(dav1d_log_default_callback);
    (*s).operating_point = 0;
    (*s).all_layers = 1;
    (*s).frame_size_limit = 0 as u32;
    (*s).strict_std_compliance = 0;
    (*s).output_invisible_frames = 0;
    (*s).inloop_filters = DAV1D_INLOOPFILTER_ALL;
    (*s).decode_frame_type = DAV1D_DECODEFRAMETYPE_ALL;
}
#[cold]
unsafe extern "C" fn get_num_threads(
    c: *mut Dav1dContext,
    s: *const Dav1dSettings,
    mut n_tc: *mut u32,
    mut n_fc: *mut u32,
) {
    static fc_lut: [u8; 49] = [
        1, 2, 2, 2, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6,
        6, 6, 6, 6, 6, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
    ];
    *n_tc = (if (*s).n_threads != 0 {
        (*s).n_threads
    } else {
        iclip(dav1d_num_logical_processors(c), 1, DAV1D_MAX_THREADS)
    }) as u32;
    *n_fc = if (*s).max_frame_delay != 0 {
        umin((*s).max_frame_delay as u32, *n_tc)
    } else {
        (if *n_tc < 50 as u32 {
            fc_lut[(*n_tc).wrapping_sub(1 as u32) as usize] as i32
        } else {
            8
        }) as u32
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_get_frame_delay")]
#[cold]
pub unsafe extern "C" fn dav1d_get_frame_delay(s: *const Dav1dSettings) -> i32 {
    let mut n_tc: u32 = 0;
    let mut n_fc: u32 = 0;
    if s.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"s != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_get_frame_delay\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if !((*s).n_threads >= 0 && (*s).n_threads <= 256) {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"s->n_threads >= 0 && s->n_threads <= DAV1D_MAX_THREADS\0" as *const u8
                as *const core::ffi::c_char,
            b"dav1d_get_frame_delay\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if !((*s).max_frame_delay >= 0 && (*s).max_frame_delay <= 256) {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"s->max_frame_delay >= 0 && s->max_frame_delay <= DAV1D_MAX_FRAME_DELAY\0" as *const u8
                as *const core::ffi::c_char,
            b"dav1d_get_frame_delay\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    get_num_threads(0 as *mut Dav1dContext, s, &raw mut n_tc, &raw mut n_fc);
    return n_fc as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_open")]
#[cold]
pub unsafe extern "C" fn dav1d_open(c_out: *mut *mut Dav1dContext, s: *const Dav1dSettings) -> i32 {
    let mut current_block: u64;
    static INITTED: std::sync::Once = std::sync::Once::new();
    crate::platform::run_once(&INITTED, init_internal);
    if c_out.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"c_out != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_open\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if s.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"s != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_open\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if !((*s).n_threads >= 0 && (*s).n_threads <= 256) {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"s->n_threads >= 0 && s->n_threads <= DAV1D_MAX_THREADS\0" as *const u8
                as *const core::ffi::c_char,
            b"dav1d_open\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if !((*s).max_frame_delay >= 0 && (*s).max_frame_delay <= 256) {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"s->max_frame_delay >= 0 && s->max_frame_delay <= DAV1D_MAX_FRAME_DELAY\0" as *const u8
                as *const core::ffi::c_char,
            b"dav1d_open\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if ((*s).allocator.alloc_picture_callback).is_none() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"s->allocator.alloc_picture_callback != NULL\0" as *const u8
                as *const core::ffi::c_char,
            b"dav1d_open\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if ((*s).allocator.release_picture_callback).is_none() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"s->allocator.release_picture_callback != NULL\0" as *const u8
                as *const core::ffi::c_char,
            b"dav1d_open\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if !((*s).operating_point >= 0 && (*s).operating_point <= 31) {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"s->operating_point >= 0 && s->operating_point <= 31\0" as *const u8
                as *const core::ffi::c_char,
            b"dav1d_open\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if !((*s).decode_frame_type as u32 >= DAV1D_DECODEFRAMETYPE_ALL as i32 as u32
        && (*s).decode_frame_type as u32 <= DAV1D_DECODEFRAMETYPE_KEY as i32 as u32)
    {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"s->decode_frame_type >= DAV1D_DECODEFRAMETYPE_ALL && s->decode_frame_type <= DAV1D_DECODEFRAMETYPE_KEY\0"
                as *const u8 as *const core::ffi::c_char,
            b"dav1d_open\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    let mut thread_attr: pthread_attr_t = core::mem::zeroed();
    if pthread_attr_init(&raw mut thread_attr) != 0 {
        return -12;
    }
    let mut stack_size: usize = ((1024 * 1024) as usize).wrapping_add(
        crate::platform::glibc_extra_stack_size(&raw mut thread_attr),
    );
    pthread_attr_setstacksize(&raw mut thread_attr, stack_size);
    *c_out =
        dav1d_alloc_aligned_internal(::core::mem::size_of::<Dav1dContext>() as usize, 64 as usize)
            as *mut Dav1dContext;
    let c: *mut Dav1dContext = *c_out;
    if !c.is_null() {
        memset(
            c as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<Dav1dContext>() as usize,
        );
        (*c).allocator = (*s).allocator;
        (*c).logger = (*s).logger;
        (*c).apply_grain = (*s).apply_grain;
        (*c).operating_point = (*s).operating_point;
        (*c).all_layers = (*s).all_layers;
        (*c).frame_size_limit = (*s).frame_size_limit;
        (*c).strict_std_compliance = (*s).strict_std_compliance;
        (*c).output_invisible_frames = (*s).output_invisible_frames;
        (*c).inloop_filters = (*s).inloop_filters;
        (*c).decode_frame_type = (*s).decode_frame_type;
        dav1d_data_props_set_defaults(&raw mut (*c).cached_error_props);
        if !(dav1d_mem_pool_init(&raw mut (*c).seq_hdr_pool) != 0
            || dav1d_mem_pool_init(&raw mut (*c).frame_hdr_pool) != 0
            || dav1d_mem_pool_init(&raw mut (*c).segmap_pool) != 0
            || dav1d_mem_pool_init(&raw mut (*c).refmvs_pool) != 0
            || dav1d_mem_pool_init(&raw mut (*c).pic_ctx_pool) != 0
            || dav1d_mem_pool_init(&raw mut (*c).cdf_pool) != 0)
        {
            if (*c).allocator.alloc_picture_callback == Some(dav1d_default_picture_alloc)
                && (*c).allocator.release_picture_callback == Some(dav1d_default_picture_release)
            {
                if !((*c).allocator.cookie).is_null() {
                    current_block = 0;
                } else if dav1d_mem_pool_init(&raw mut (*c).picture_pool) != 0 {
                    current_block = 0;
                } else {
                    (*c).allocator.cookie = (*c).picture_pool as *mut core::ffi::c_void;
                    current_block = 1;
                }
            } else if (*c).allocator.alloc_picture_callback == Some(dav1d_default_picture_alloc)
                || (*c).allocator.release_picture_callback == Some(dav1d_default_picture_release)
            {
                current_block = 0;
            } else {
                current_block = 1;
            }
            match current_block {
                0 => {}
                _ => {
                    if (::core::mem::size_of::<usize>() as usize) < 8 as usize
                        && ((*s).frame_size_limit).wrapping_sub(1 as u32) >= (8192 * 8192) as u32
                    {
                        (*c).frame_size_limit = (8192 * 8192) as u32;
                        if (*s).frame_size_limit != 0 {
                            dav1d_log(
                                c,
                                b"Frame size limit reduced from %u to %u.\n\0" as *const u8
                                    as *const core::ffi::c_char,
                                (*s).frame_size_limit,
                                (*c).frame_size_limit,
                            );
                        }
                    }
                    (*c).flush = &raw mut (*c).flush_mem;
                    *(*c).flush = 0;
                    get_num_threads(c, s, &raw mut (*c).n_tc, &raw mut (*c).n_fc);
                    (*c).fc = dav1d_alloc_aligned_internal(
                        (::core::mem::size_of::<Dav1dFrameContext>() as usize)
                            .wrapping_mul((*c).n_fc as usize),
                        32 as usize,
                    ) as *mut Dav1dFrameContext;
                    if !((*c).fc).is_null() {
                        memset(
                            (*c).fc as *mut core::ffi::c_void,
                            0,
                            (::core::mem::size_of::<Dav1dFrameContext>() as usize)
                                .wrapping_mul((*c).n_fc as usize),
                        );
                        (*c).tc = dav1d_alloc_aligned_internal(
                            (::core::mem::size_of::<Dav1dTaskContext>() as usize)
                                .wrapping_mul((*c).n_tc as usize),
                            64 as usize,
                        ) as *mut Dav1dTaskContext;
                        if !((*c).tc).is_null() {
                            memset(
                                (*c).tc as *mut core::ffi::c_void,
                                0,
                                (::core::mem::size_of::<Dav1dTaskContext>() as usize)
                                    .wrapping_mul((*c).n_tc as usize),
                            );
                            if (*c).n_tc > 1 as u32 {
                                if pthread_mutex_init(
                                    &raw mut (*c).task_thread.lock,
                                    0 as *const pthread_mutexattr_t,
                                ) != 0
                                {
                                    current_block = 0;
                                } else if pthread_cond_init(
                                    &raw mut (*c).task_thread.cond,
                                    0 as *const pthread_condattr_t,
                                ) != 0
                                {
                                    pthread_mutex_destroy(&raw mut (*c).task_thread.lock);
                                    current_block = 0;
                                } else if pthread_cond_init(
                                    &raw mut (*c).task_thread.delayed_fg.cond,
                                    0 as *const pthread_condattr_t,
                                ) != 0
                                {
                                    pthread_cond_destroy(&raw mut (*c).task_thread.cond);
                                    pthread_mutex_destroy(&raw mut (*c).task_thread.lock);
                                    current_block = 0;
                                } else {
                                    (*c).task_thread.cur = (*c).n_fc;
                                    *&raw mut (*c).task_thread.reset_task_cur = UINT_MAX;
                                    *&raw mut (*c).task_thread.cond_signaled = 0;
                                    (*c).task_thread.inited = 1;
                                    current_block = 2;
                                }
                            } else {
                                current_block = 2;
                            }
                            match current_block {
                                0 => {}
                                _ => {
                                    if (*c).n_fc > 1 as u32 {
                                        let out_delayed_sz: usize =
                                            (::core::mem::size_of::<Dav1dThreadPicture>() as usize)
                                                .wrapping_mul((*c).n_fc as usize);
                                        (*c).frame_thread.out_delayed =
                                            malloc(out_delayed_sz) as *mut Dav1dThreadPicture;
                                        if ((*c).frame_thread.out_delayed).is_null() {
                                            current_block = 0;
                                        } else {
                                            memset(
                                                (*c).frame_thread.out_delayed
                                                    as *mut core::ffi::c_void,
                                                0,
                                                out_delayed_sz,
                                            );
                                            current_block = 3;
                                        }
                                    } else {
                                        current_block = 3;
                                    }
                                    match current_block {
                                        0 => {}
                                        _ => {
                                            let mut n: u32 = 0 as u32;
                                            loop {
                                                if !(n < (*c).n_fc) {
                                                    current_block = 4;
                                                    break;
                                                }
                                                let f: *mut Dav1dFrameContext = &raw mut *((*c).fc)
                                                    .offset(n as isize)
                                                    as *mut Dav1dFrameContext;
                                                if (*c).n_tc > 1 as u32 {
                                                    if pthread_mutex_init(
                                                        &raw mut (*f).task_thread.lock,
                                                        0 as *const pthread_mutexattr_t,
                                                    ) != 0
                                                    {
                                                        current_block = 0;
                                                        break;
                                                    }
                                                    if pthread_cond_init(
                                                        &raw mut (*f).task_thread.cond,
                                                        0 as *const pthread_condattr_t,
                                                    ) != 0
                                                    {
                                                        pthread_mutex_destroy(
                                                            &raw mut (*f).task_thread.lock,
                                                        );
                                                        current_block = 0;
                                                        break;
                                                    } else if pthread_mutex_init(
                                                        &raw mut (*f)
                                                            .task_thread
                                                            .pending_tasks
                                                            .lock,
                                                        0 as *const pthread_mutexattr_t,
                                                    ) != 0
                                                    {
                                                        pthread_cond_destroy(
                                                            &raw mut (*f).task_thread.cond,
                                                        );
                                                        pthread_mutex_destroy(
                                                            &raw mut (*f).task_thread.lock,
                                                        );
                                                        current_block = 0;
                                                        break;
                                                    }
                                                }
                                                (*f).c = c;
                                                (*f).task_thread.ttd = &raw mut (*c).task_thread
                                                    as *mut TaskThreadData;
                                                (*f).lf.last_sharpness = -1;
                                                n = n.wrapping_add(1);
                                            }
                                            match current_block {
                                                0 => {}
                                                _ => {
                                                    let mut m: u32 = 0 as u32;
                                                    loop {
                                                        if !(m < (*c).n_tc) {
                                                            current_block = 5;
                                                            break;
                                                        }
                                                        let t: *mut Dav1dTaskContext =
                                                            &raw mut *((*c).tc).offset(m as isize)
                                                                as *mut Dav1dTaskContext;
                                                        (*t).f = &raw mut *((*c).fc).offset(0)
                                                            as *mut Dav1dFrameContext;
                                                        (*t).task_thread.ttd = &raw mut (*c)
                                                            .task_thread
                                                            as *mut TaskThreadData;
                                                        (*t).c = c;
                                                        memset(
                                                            ((*t).c2rust_unnamed.cf_16bpc)
                                                                .as_mut_ptr()
                                                                as *mut core::ffi::c_void,
                                                            0,
                                                            ::core::mem::size_of::<[i32; 1024]>()
                                                                as usize,
                                                        );
                                                        if (*c).n_tc > 1 as u32 {
                                                            if pthread_mutex_init(
                                                                &raw mut (*t).task_thread.td.lock,
                                                                0 as *const pthread_mutexattr_t,
                                                            ) != 0
                                                            {
                                                                current_block = 0;
                                                                break;
                                                            }
                                                            if pthread_cond_init(
                                                                &raw mut (*t).task_thread.td.cond,
                                                                0 as *const pthread_condattr_t,
                                                            ) != 0
                                                            {
                                                                pthread_mutex_destroy(&raw mut (*t).task_thread.td.lock);
                                                                current_block = 0;
                                                                break;
                                                            } else if pthread_create(
                                                                &raw mut (*t).task_thread.td.thread,
                                                                &raw mut thread_attr,
                                                                Some(
                                                                    dav1d_worker_task
                                                                        as unsafe extern "C" fn(
                                                                            *mut core::ffi::c_void,
                                                                        ) -> *mut core::ffi::c_void,
                                                                ),
                                                                t as *mut core::ffi::c_void,
                                                            ) != 0
                                                            {
                                                                pthread_cond_destroy(&raw mut (*t).task_thread.td.cond);
                                                                pthread_mutex_destroy(&raw mut (*t).task_thread.td.lock);
                                                                current_block = 0;
                                                                break;
                                                            } else {
                                                                (*t).task_thread.td.inited = 1;
                                                            }
                                                        }
                                                        m = m.wrapping_add(1);
                                                    }
                                                    match current_block {
                                                        0 => {}
                                                        _ => {
                                                            dav1d_pal_dsp_init(
                                                                &raw mut (*c).pal_dsp,
                                                            );
                                                            dav1d_refmvs_dsp_init(
                                                                &raw mut (*c).refmvs_dsp,
                                                            );
                                                            pthread_attr_destroy(
                                                                &raw mut thread_attr,
                                                            );
                                                            return 0;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if !c.is_null() {
        close_internal(c_out, 0);
    }
    pthread_attr_destroy(&raw mut thread_attr);
    return -12;
}
unsafe extern "C" fn has_grain(pic: *const Dav1dPicture) -> i32 {
    let mut fgdata: *const Dav1dFilmGrainData = &raw mut (*(*pic).frame_hdr).film_grain.data;
    return ((*fgdata).num_y_points != 0
        || (*fgdata).num_uv_points[0] != 0
        || (*fgdata).num_uv_points[1] != 0
        || (*fgdata).clip_to_restricted_range != 0 && (*fgdata).chroma_scaling_from_luma != 0)
        as i32;
}
unsafe extern "C" fn output_image(c: *mut Dav1dContext, out: *mut Dav1dPicture) -> i32 {
    let mut res: i32 = 0;
    let in_0: *mut Dav1dThreadPicture = if (*c).all_layers != 0 || (*c).max_spatial_id == 0 {
        &raw mut (*c).out
    } else {
        &raw mut (*c).cache
    };
    if (*c).apply_grain == 0 || has_grain(&raw mut (*in_0).p) == 0 {
        dav1d_picture_move_ref(out, &raw mut (*in_0).p);
        dav1d_thread_picture_unref(in_0);
    } else {
        res = dav1d_apply_grain(c, out, &raw mut (*in_0).p);
        dav1d_thread_picture_unref(in_0);
    }
    if (*c).all_layers == 0 && (*c).max_spatial_id != 0 && !((*c).out.p.data[0]).is_null() {
        dav1d_thread_picture_move_ref(in_0, &raw mut (*c).out);
    }
    return res;
}
unsafe extern "C" fn output_picture_ready(c: *mut Dav1dContext, drain: i32) -> i32 {
    if (*c).cached_error != 0 {
        return 1;
    }
    if (*c).all_layers == 0 && (*c).max_spatial_id != 0 {
        if !((*c).out.p.data[0]).is_null() && !((*c).cache.p.data[0]).is_null() {
            if (*c).max_spatial_id == (*(*c).cache.p.frame_hdr).spatial_id as i32
                || (*c).out.flags as u32 & PICTURE_FLAG_NEW_TEMPORAL_UNIT as i32 as u32 != 0
            {
                return 1;
            }
            dav1d_thread_picture_unref(&raw mut (*c).cache);
            dav1d_thread_picture_move_ref(&raw mut (*c).cache, &raw mut (*c).out);
            return 0;
        } else if !((*c).cache.p.data[0]).is_null() && drain != 0 {
            return 1;
        } else if !((*c).out.p.data[0]).is_null() {
            dav1d_thread_picture_move_ref(&raw mut (*c).cache, &raw mut (*c).out);
            return 0;
        }
    }
    return !((*c).out.p.data[0]).is_null() as i32;
}
unsafe extern "C" fn drain_picture(c: *mut Dav1dContext, out: *mut Dav1dPicture) -> i32 {
    let mut drain_count: u32 = 0 as u32;
    let mut drained: i32 = 0;
    loop {
        let next: u32 = (*c).frame_thread.next;
        let f: *mut Dav1dFrameContext =
            &raw mut *((*c).fc).offset(next as isize) as *mut Dav1dFrameContext;
        pthread_mutex_lock(&raw mut (*c).task_thread.lock);
        while (*f).n_tile_data > 0 {
            pthread_cond_wait(
                &raw mut (*f).task_thread.cond,
                &raw mut (*(*f).task_thread.ttd).lock,
            );
        }
        let out_delayed: *mut Dav1dThreadPicture = &raw mut *((*c).frame_thread.out_delayed)
            .offset(next as isize)
            as *mut Dav1dThreadPicture;
        if !((*out_delayed).p.data[0]).is_null()
            || crate::platform::atomic_load_seqcst(
                &raw mut (*f).task_thread.error as *mut atomic_int,
            ) != 0
        {
            let mut first: u32 =
                crate::platform::atomic_load_seqcst(&raw mut (*c).task_thread.first);
            if first.wrapping_add(1 as u32) < (*c).n_fc {
                crate::platform::atomic_xadd_seqcst(&raw mut (*c).task_thread.first, 1 as u32);
            } else {
                crate::platform::atomic_store_seqcst(&raw mut (*c).task_thread.first, 0 as u32);
            }
            let fresh5 = crate::platform::atomic_cxchg_seqcst_seqcst(
                &raw mut (*c).task_thread.reset_task_cur,
                *&raw mut first,
                (2147483647 as u32)
                    .wrapping_mul(2 as u32)
                    .wrapping_add(1 as u32),
            );
            *&raw mut first = fresh5.0;
            fresh5.1;
            if (*c).task_thread.cur != 0 && (*c).task_thread.cur < (*c).n_fc {
                (*c).task_thread.cur = ((*c).task_thread.cur).wrapping_sub(1);
            }
            drained = 1;
        } else if drained != 0 {
            pthread_mutex_unlock(&raw mut (*c).task_thread.lock);
            break;
        }
        (*c).frame_thread.next = ((*c).frame_thread.next).wrapping_add(1);
        if (*c).frame_thread.next == (*c).n_fc {
            (*c).frame_thread.next = 0 as u32;
        }
        pthread_mutex_unlock(&raw mut (*c).task_thread.lock);
        let error: i32 = (*f).task_thread.retval;
        if error != 0 {
            (*f).task_thread.retval = 0;
            dav1d_data_props_copy(
                &raw mut (*c).cached_error_props,
                &raw mut (*out_delayed).p.m,
            );
            dav1d_thread_picture_unref(out_delayed);
            return error;
        }
        if !((*out_delayed).p.data[0]).is_null() {
            let progress: u32 = crate::platform::atomic_load_relaxed(
                &raw mut *((*out_delayed).progress).offset(1) as *mut atomic_uint,
            );
            if ((*out_delayed).visible != 0 || (*c).output_invisible_frames != 0)
                && progress != FRAME_ERROR
            {
                dav1d_thread_picture_ref(&raw mut (*c).out, out_delayed);
                (*c).event_flags = ::core::mem::transmute::<u32, Dav1dEventFlags>(
                    (*c).event_flags as u32 | dav1d_picture_get_event_flags(out_delayed) as u32,
                );
            }
            dav1d_thread_picture_unref(out_delayed);
            if output_picture_ready(c, 0) != 0 {
                return output_image(c, out);
            }
        }
        drain_count = drain_count.wrapping_add(1);
        if !(drain_count < (*c).n_fc) {
            break;
        }
    }
    if output_picture_ready(c, 1) != 0 {
        return output_image(c, out);
    }
    return -libc::EAGAIN;
}
unsafe extern "C" fn gen_picture(c: *mut Dav1dContext) -> i32 {
    let in_0: *mut Dav1dData = &raw mut (*c).in_0;
    if output_picture_ready(c, 0) != 0 {
        return 0;
    }
    while (*in_0).sz > 0 as usize {
        let res: isize = dav1d_parse_obus(c, in_0) as isize;
        if res < 0 as isize {
            dav1d_data_unref_internal(in_0);
        } else {
            if !(res as usize <= (*in_0).sz) as i32 as core::ffi::c_long != 0 {
                crate::platform::assertion(
                    (::core::mem::transmute::<[u8; 12], [core::ffi::c_char; 12]>(
                        *b"gen_picture\0",
                    ))
                    .as_ptr(),
                    b"lib.c\0" as *const u8 as *const core::ffi::c_char,
                    424,
                    b"(size_t)res <= in->sz\0" as *const u8 as *const core::ffi::c_char,
                );
            } else {
            };
            (*in_0).sz = ((*in_0).sz).wrapping_sub(res as usize);
            (*in_0).data = ((*in_0).data).offset(res as isize);
            if (*in_0).sz == 0 {
                dav1d_data_unref_internal(in_0);
            }
        }
        if output_picture_ready(c, 0) != 0 {
            break;
        }
        if res < 0 as isize {
            return res as i32;
        }
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_send_data")]
pub unsafe extern "C" fn dav1d_send_data(c: *mut Dav1dContext, in_0: *mut Dav1dData) -> i32 {
    if c.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"c != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_send_data\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if in_0.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"in != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_send_data\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if !((*in_0).data).is_null() {
        if !((*in_0).sz > 0 as usize
            && (*in_0).sz <= (18446744073709551615 as usize).wrapping_div(2 as usize))
        {
            #[cfg(debug_assertions)]
            crate::platform::validation_fail(
                b"in->sz > 0 && in->sz <= SIZE_MAX / 2\0" as *const u8 as *const core::ffi::c_char,
                b"dav1d_send_data\0" as *const u8 as *const core::ffi::c_char,
            );
            #[cfg(not(debug_assertions))]
            return -libc::EINVAL;
        }
        (*c).drain = 0;
    }
    if !((*c).in_0.data).is_null() {
        return -libc::EAGAIN;
    }
    dav1d_data_ref(&raw mut (*c).in_0, in_0);
    let mut res: i32 = gen_picture(c);
    if res == 0 {
        dav1d_data_unref_internal(in_0);
    }
    return res;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_get_picture")]
pub unsafe extern "C" fn dav1d_get_picture(c: *mut Dav1dContext, out: *mut Dav1dPicture) -> i32 {
    if c.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"c != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_get_picture\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if out.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"out != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_get_picture\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    let drain: i32 = (*c).drain;
    (*c).drain = 1;
    let mut res: i32 = gen_picture(c);
    if res < 0 {
        return res;
    }
    if (*c).cached_error != 0 {
        let res_0: i32 = (*c).cached_error;
        (*c).cached_error = 0;
        return res_0;
    }
    if output_picture_ready(c, ((*c).n_fc == 1 as u32) as i32) != 0 {
        return output_image(c, out);
    }
    if (*c).n_fc > 1 as u32 && drain != 0 {
        return drain_picture(c, out);
    }
    return -libc::EAGAIN;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_apply_grain")]
pub unsafe extern "C" fn dav1d_apply_grain(
    c: *mut Dav1dContext,
    out: *mut Dav1dPicture,
    in_0: *const Dav1dPicture,
) -> i32 {
    if c.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"c != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_apply_grain\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if out.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"out != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_apply_grain\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if in_0.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"in != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_apply_grain\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if has_grain(in_0) == 0 {
        dav1d_picture_ref(out, in_0);
        return 0;
    }
    let mut res: i32 = dav1d_picture_alloc_copy(c, out, (*in_0).p.w, in_0);
    if res < 0 {
        dav1d_picture_unref_internal(out);
        return res;
    } else {
        if (*c).n_tc > 1 as u32 {
            dav1d_task_delayed_fg(c, out, in_0);
        } else {
            match (*out).p.bpc {
                8 => {
                    dav1d_apply_grain_8bpc(
                        &raw mut (*((*c).dsp).as_mut_ptr().offset(0)).b8.fg,
                        out,
                        in_0,
                    );
                }
                10 | 12 => {
                    dav1d_apply_grain_16bpc(
                        &raw mut (*((*c).dsp)
                            .as_mut_ptr()
                            .offset((((*out).p.bpc >> 1) - 4) as isize))
                        .b16
                        .fg,
                        out,
                        in_0,
                    );
                }
                _ => {
                    abort();
                }
            }
        }
        return 0;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_flush")]
pub unsafe extern "C" fn dav1d_flush(c: *mut Dav1dContext) {
    dav1d_data_unref_internal(&raw mut (*c).in_0);
    if !((*c).out.p.frame_hdr).is_null() {
        dav1d_thread_picture_unref(&raw mut (*c).out);
    }
    if !((*c).cache.p.frame_hdr).is_null() {
        dav1d_thread_picture_unref(&raw mut (*c).cache);
    }
    (*c).drain = 0;
    (*c).cached_error = 0;
    let mut i: i32 = 0;
    while i < 8 {
        if !((*c).refs[i as usize].p.p.frame_hdr).is_null() {
            dav1d_thread_picture_unref(&raw mut (*((*c).refs).as_mut_ptr().offset(i as isize)).p);
        }
        dav1d_ref_dec(&raw mut (*((*c).refs).as_mut_ptr().offset(i as isize)).segmap);
        dav1d_ref_dec(&raw mut (*((*c).refs).as_mut_ptr().offset(i as isize)).refmvs);
        dav1d_cdf_thread_unref(&raw mut *((*c).cdf).as_mut_ptr().offset(i as isize));
        i += 1;
    }
    (*c).frame_hdr = 0 as *mut Dav1dFrameHeader;
    (*c).seq_hdr = 0 as *mut Dav1dSequenceHeader;
    dav1d_ref_dec(&raw mut (*c).seq_hdr_ref);
    (*c).mastering_display = 0 as *mut Dav1dMasteringDisplay;
    (*c).content_light = 0 as *mut Dav1dContentLightLevel;
    (*c).itut_t35 = 0 as *mut Dav1dITUTT35;
    (*c).n_itut_t35 = 0;
    dav1d_ref_dec(&raw mut (*c).mastering_display_ref);
    dav1d_ref_dec(&raw mut (*c).content_light_ref);
    dav1d_ref_dec(&raw mut (*c).itut_t35_ref);
    dav1d_data_props_unref_internal(&raw mut (*c).cached_error_props);
    if (*c).n_fc == 1 as u32 && (*c).n_tc == 1 as u32 {
        return;
    }
    crate::platform::atomic_store_seqcst((*c).flush, 1);
    if (*c).n_tc > 1 as u32 {
        pthread_mutex_lock(&raw mut (*c).task_thread.lock);
        let mut i_0: u32 = 0 as u32;
        while i_0 < (*c).n_tc {
            let tc: *mut Dav1dTaskContext =
                &raw mut *((*c).tc).offset(i_0 as isize) as *mut Dav1dTaskContext;
            while (*tc).task_thread.flushed == 0 {
                pthread_cond_wait(
                    &raw mut (*tc).task_thread.td.cond,
                    &raw mut (*c).task_thread.lock,
                );
            }
            i_0 = i_0.wrapping_add(1);
        }
        let mut i_1: u32 = 0 as u32;
        while i_1 < (*c).n_fc {
            let fresh0 = &raw mut (*((*c).fc).offset(i_1 as isize)).task_thread.task_head;
            *fresh0 = 0 as *mut Dav1dTask;
            let fresh1 = &raw mut (*((*c).fc).offset(i_1 as isize)).task_thread.task_tail;
            *fresh1 = 0 as *mut Dav1dTask;
            let fresh2 = &raw mut (*((*c).fc).offset(i_1 as isize)).task_thread.task_cur_prev;
            *fresh2 = 0 as *mut Dav1dTask;
            let fresh3 = &raw mut (*((*c).fc).offset(i_1 as isize))
                .task_thread
                .pending_tasks
                .head;
            *fresh3 = 0 as *mut Dav1dTask;
            let fresh4 = &raw mut (*((*c).fc).offset(i_1 as isize))
                .task_thread
                .pending_tasks
                .tail;
            *fresh4 = 0 as *mut Dav1dTask;
            *&raw mut (*((*c).fc).offset(i_1 as isize))
                .task_thread
                .pending_tasks
                .merge = 0;
            i_1 = i_1.wrapping_add(1);
        }
        *&raw mut (*c).task_thread.first = 0 as u32;
        (*c).task_thread.cur = (*c).n_fc;
        crate::platform::atomic_store_seqcst(
            &raw mut (*c).task_thread.reset_task_cur,
            (2147483647 as u32)
                .wrapping_mul(2 as u32)
                .wrapping_add(1 as u32),
        );
        crate::platform::atomic_store_seqcst(&raw mut (*c).task_thread.cond_signaled, 0);
        pthread_mutex_unlock(&raw mut (*c).task_thread.lock);
    }
    if (*c).n_fc > 1 as u32 {
        let mut n: u32 = 0 as u32;
        let mut next: u32 = (*c).frame_thread.next;
        while n < (*c).n_fc {
            if next == (*c).n_fc {
                next = 0 as u32;
            }
            let f: *mut Dav1dFrameContext =
                &raw mut *((*c).fc).offset(next as isize) as *mut Dav1dFrameContext;
            dav1d_decode_frame_exit(f, -1);
            (*f).n_tile_data = 0;
            (*f).task_thread.retval = 0;
            (*f).task_thread.error = 0;
            let mut out_delayed: *mut Dav1dThreadPicture = &raw mut *((*c).frame_thread.out_delayed)
                .offset(next as isize)
                as *mut Dav1dThreadPicture;
            if !((*out_delayed).p.frame_hdr).is_null() {
                dav1d_thread_picture_unref(out_delayed);
            }
            n = n.wrapping_add(1);
            next = next.wrapping_add(1);
        }
        (*c).frame_thread.next = 0 as u32;
    }
    crate::platform::atomic_store_seqcst((*c).flush, 0);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_close")]
#[cold]
pub unsafe extern "C" fn dav1d_close(c_out: *mut *mut Dav1dContext) {
    if c_out.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"c_out != ((void*)0)\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_close\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return;
    }
    close_internal(c_out, 1);
}
#[cold]
unsafe extern "C" fn close_internal(c_out: *mut *mut Dav1dContext, mut flush: i32) {
    let c: *mut Dav1dContext = *c_out;
    if c.is_null() {
        return;
    }
    if flush != 0 {
        dav1d_flush(c);
    }
    if !((*c).tc).is_null() {
        let mut ttd: *mut TaskThreadData = &raw mut (*c).task_thread;
        if (*ttd).inited != 0 {
            pthread_mutex_lock(&raw mut (*ttd).lock);
            let mut n: u32 = 0 as u32;
            while n < (*c).n_tc && (*((*c).tc).offset(n as isize)).task_thread.td.inited != 0 {
                (*((*c).tc).offset(n as isize)).task_thread.die = 1;
                n = n.wrapping_add(1);
            }
            pthread_cond_broadcast(&raw mut (*ttd).cond);
            pthread_mutex_unlock(&raw mut (*ttd).lock);
            let mut n_0: u32 = 0 as u32;
            while n_0 < (*c).n_tc {
                let pf: *mut Dav1dTaskContext =
                    &raw mut *((*c).tc).offset(n_0 as isize) as *mut Dav1dTaskContext;
                if (*pf).task_thread.td.inited == 0 {
                    break;
                }
                pthread_join(
                    (*pf).task_thread.td.thread as pthread_t,
                    0 as *mut *mut core::ffi::c_void,
                );
                pthread_cond_destroy(&raw mut (*pf).task_thread.td.cond);
                pthread_mutex_destroy(&raw mut (*pf).task_thread.td.lock);
                n_0 = n_0.wrapping_add(1);
            }
            pthread_cond_destroy(&raw mut (*ttd).delayed_fg.cond);
            pthread_cond_destroy(&raw mut (*ttd).cond);
            pthread_mutex_destroy(&raw mut (*ttd).lock);
        }
        dav1d_free_aligned_internal((*c).tc as *mut core::ffi::c_void);
    }
    let mut n_1: u32 = 0 as u32;
    while !((*c).fc).is_null() && n_1 < (*c).n_fc {
        let f: *mut Dav1dFrameContext =
            &raw mut *((*c).fc).offset(n_1 as isize) as *mut Dav1dFrameContext;
        if (*c).n_fc > 1 as u32 {
            free((*f).tile_thread.lowest_pixel_mem as *mut core::ffi::c_void);
            free((*f).frame_thread.b as *mut core::ffi::c_void);
            dav1d_free_aligned_internal((*f).frame_thread.cbi as *mut core::ffi::c_void);
            dav1d_free_aligned_internal((*f).frame_thread.pal_idx as *mut core::ffi::c_void);
            dav1d_free_aligned_internal((*f).frame_thread.cf.cast::<core::ffi::c_void>());
            free((*f).frame_thread.tile_start_off as *mut core::ffi::c_void);
            dav1d_free_aligned_internal((*f).frame_thread.pal.cast::<core::ffi::c_void>());
        }
        if (*c).n_tc > 1 as u32 {
            pthread_mutex_destroy(&raw mut (*f).task_thread.pending_tasks.lock);
            pthread_cond_destroy(&raw mut (*f).task_thread.cond);
            pthread_mutex_destroy(&raw mut (*f).task_thread.lock);
        }
        free((*f).frame_thread.frame_progress as *mut core::ffi::c_void);
        free((*f).task_thread.tasks as *mut core::ffi::c_void);
        free((*f).task_thread.tile_tasks[0] as *mut core::ffi::c_void);
        dav1d_free_aligned_internal((*f).ts as *mut core::ffi::c_void);
        dav1d_free_aligned_internal((*f).ipred_edge[0].cast::<core::ffi::c_void>());
        free((*f).a as *mut core::ffi::c_void);
        free((*f).tile as *mut core::ffi::c_void);
        free((*f).lf.mask as *mut core::ffi::c_void);
        free((*f).lf.level as *mut core::ffi::c_void);
        free((*f).lf.lr_mask as *mut core::ffi::c_void);
        free((*f).lf.tx_lpf_right_edge[0] as *mut core::ffi::c_void);
        free((*f).lf.start_of_tile_row as *mut core::ffi::c_void);
        dav1d_free_aligned_internal((*f).rf.r as *mut core::ffi::c_void);
        dav1d_free_aligned_internal((*f).lf.cdef_line_buf as *mut core::ffi::c_void);
        dav1d_free_aligned_internal((*f).lf.lr_line_buf as *mut core::ffi::c_void);
        n_1 = n_1.wrapping_add(1);
    }
    dav1d_free_aligned_internal((*c).fc as *mut core::ffi::c_void);
    if (*c).n_fc > 1 as u32 && !((*c).frame_thread.out_delayed).is_null() {
        let mut n_2: u32 = 0 as u32;
        while n_2 < (*c).n_fc {
            if !((*((*c).frame_thread.out_delayed).offset(n_2 as isize))
                .p
                .frame_hdr)
                .is_null()
            {
                dav1d_thread_picture_unref(
                    &raw mut *((*c).frame_thread.out_delayed).offset(n_2 as isize),
                );
            }
            n_2 = n_2.wrapping_add(1);
        }
        free((*c).frame_thread.out_delayed as *mut core::ffi::c_void);
    }
    let mut n_3: i32 = 0;
    while n_3 < (*c).n_tile_data {
        dav1d_data_unref_internal(&raw mut (*((*c).tile).offset(n_3 as isize)).data);
        n_3 += 1;
    }
    free((*c).tile as *mut core::ffi::c_void);
    let mut n_4: i32 = 0;
    while n_4 < 8 {
        dav1d_cdf_thread_unref(&raw mut *((*c).cdf).as_mut_ptr().offset(n_4 as isize));
        if !((*c).refs[n_4 as usize].p.p.frame_hdr).is_null() {
            dav1d_thread_picture_unref(&raw mut (*((*c).refs).as_mut_ptr().offset(n_4 as isize)).p);
        }
        dav1d_ref_dec(&raw mut (*((*c).refs).as_mut_ptr().offset(n_4 as isize)).refmvs);
        dav1d_ref_dec(&raw mut (*((*c).refs).as_mut_ptr().offset(n_4 as isize)).segmap);
        n_4 += 1;
    }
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
    dav1d_freep_aligned(c_out as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_get_event_flags")]
pub unsafe extern "C" fn dav1d_get_event_flags(
    c: *mut Dav1dContext,
    flags: *mut Dav1dEventFlags,
) -> i32 {
    if c.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"c != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_get_event_flags\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if flags.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"flags != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_get_event_flags\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    *flags = (*c).event_flags;
    (*c).event_flags = 0 as Dav1dEventFlags;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_get_decode_error_data_props"
)]
pub unsafe extern "C" fn dav1d_get_decode_error_data_props(
    c: *mut Dav1dContext,
    out: *mut Dav1dDataProps,
) -> i32 {
    if c.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"c != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_get_decode_error_data_props\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if out.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"out != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_get_decode_error_data_props\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    dav1d_data_props_unref_internal(out);
    *out = (*c).cached_error_props;
    dav1d_data_props_set_defaults(&raw mut (*c).cached_error_props);
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_picture_unref")]
pub unsafe extern "C" fn dav1d_picture_unref(p: *mut Dav1dPicture) {
    dav1d_picture_unref_internal(p);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_data_create")]
pub unsafe extern "C" fn dav1d_data_create(buf: *mut Dav1dData, sz: usize) -> *mut u8 {
    return dav1d_data_create_internal(buf, sz);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_data_wrap")]
pub unsafe extern "C" fn dav1d_data_wrap(
    buf: *mut Dav1dData,
    ptr: *const u8,
    sz: usize,
    free_callback: Option<unsafe extern "C" fn(*const u8, *mut core::ffi::c_void) -> ()>,
    user_data: *mut core::ffi::c_void,
) -> i32 {
    return dav1d_data_wrap_internal(buf, ptr, sz, free_callback, user_data);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_data_wrap_user_data"
)]
pub unsafe extern "C" fn dav1d_data_wrap_user_data(
    buf: *mut Dav1dData,
    user_data: *const u8,
    free_callback: Option<unsafe extern "C" fn(*const u8, *mut core::ffi::c_void) -> ()>,
    cookie: *mut core::ffi::c_void,
) -> i32 {
    return dav1d_data_wrap_user_data_internal(buf, user_data, free_callback, cookie);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_data_unref")]
pub unsafe extern "C" fn dav1d_data_unref(buf: *mut Dav1dData) {
    dav1d_data_unref_internal(buf);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_data_props_unref"
)]
pub unsafe extern "C" fn dav1d_data_props_unref(props: *mut Dav1dDataProps) {
    dav1d_data_props_unref_internal(props);
}
