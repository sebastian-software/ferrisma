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

// Ported from upstream/dav1d/src/ref.c.

use core::ffi::c_void;
use core::ptr;

use crate::common::mem::{dav1d_mem_pool_pop, dav1d_mem_pool_push};
use crate::platform::{alloc_aligned, atomic_xadd_relaxed, atomic_xsub_seqcst, free_aligned};
use crate::types::{Dav1dMemPool, Dav1dMemPoolBuffer, Dav1dRef};

/// `free` gets `data` and `user_data` when the last reference is gone.
pub(crate) unsafe fn dav1d_ref_init(
    ref_0: *mut Dav1dRef,
    data: *const c_void,
    free: unsafe fn(*const u8, *mut c_void),
    user_data: *mut c_void,
) -> *mut Dav1dRef {
    ref_0.write(Dav1dRef {
        data: ptr::null_mut(),
        const_data: data,
        ref_cnt: 1,
        free_callback: free,
        user_data,
    });
    ref_0
}

pub(crate) unsafe fn dav1d_ref_inc(ref_0: *mut Dav1dRef) {
    atomic_xadd_relaxed(&raw mut (*ref_0).ref_cnt, 1);
}

unsafe fn free_data(_: *const u8, data: *mut c_void) {
    free_aligned(data);
}

unsafe fn return_to_pool(pool: *const u8, data: *mut c_void) {
    dav1d_mem_pool_push(pool.cast::<Dav1dMemPool>().cast_mut(), data);
}

/// Null without memory.
pub(crate) unsafe fn dav1d_ref_create(size: usize) -> *mut Dav1dRef {
    let size = size.next_multiple_of(size_of::<*mut c_void>());
    let data = alloc_aligned(size + size_of::<Dav1dRef>(), 64).cast::<u8>();
    if data.is_null() {
        return ptr::null_mut();
    }
    let ref_0 = data.add(size).cast::<Dav1dRef>();
    dav1d_ref_init(ref_0, data.cast(), free_data, data.cast());
    (*ref_0).data = data.cast();
    ref_0
}

/// Null without memory.
pub(crate) unsafe fn dav1d_ref_create_using_pool(
    pool: *mut Dav1dMemPool,
    size: usize,
) -> *mut Dav1dRef {
    // The pool has 64 bytes before the data. Its own header is at the start.
    const { assert!(size_of::<Dav1dMemPoolBuffer>() + size_of::<Dav1dRef>() <= 64) };
    let data = dav1d_mem_pool_pop(pool, size);
    if data.is_null() {
        return ptr::null_mut();
    }
    let ref_0 = data.cast::<Dav1dRef>().sub(1);
    dav1d_ref_init(ref_0, pool.cast(), return_to_pool, data);
    (*ref_0).data = data;
    ref_0
}

/// Sets the pointer to null. It may already be null.
pub(crate) unsafe fn dav1d_ref_dec(pref: *mut *mut Dav1dRef) {
    let ref_0 = pref.replace(ptr::null_mut());
    if !ref_0.is_null() && atomic_xsub_seqcst(&raw mut (*ref_0).ref_cnt, 1) == 1 {
        ((*ref_0).free_callback)((*ref_0).const_data.cast(), (*ref_0).user_data);
    }
}
