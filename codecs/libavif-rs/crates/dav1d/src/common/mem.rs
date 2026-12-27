/*
 * Copyright © 2020, VideoLAN and dav1d authors
 * Copyright © 2020, Two Orioles, LLC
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

// Ported from upstream/dav1d/src/mem.c.

use core::ffi::c_void;
use core::ptr;

use libc::free;

use crate::platform::{
    calloc, malloc, pthread_mutex_destroy, pthread_mutex_init, pthread_mutex_lock,
    pthread_mutex_unlock,
};
use crate::types::{Dav1dMemPool, Dav1dMemPoolBuffer};

/// The space before the data of a buffer. A reference can be at its end.
const HEADER: usize = 64;

const ALIGN: usize = 64;

#[cold]
unsafe fn mem_pool_destroy(pool: *mut Dav1dMemPool) {
    pthread_mutex_destroy(&raw mut (*pool).lock);
    free(pool.cast());
}

/// Returns a buffer from [`dav1d_mem_pool_pop`] to its pool.
pub(crate) unsafe fn dav1d_mem_pool_push(pool: *mut Dav1dMemPool, data: *mut c_void) {
    let buffer = data.byte_sub(HEADER).cast::<Dav1dMemPoolBuffer>();
    pthread_mutex_lock(&raw mut (*pool).lock);
    (*pool).ref_cnt -= 1;
    let ref_cnt = (*pool).ref_cnt;
    if (*pool).end == 0 {
        (*buffer).next = (*pool).buf;
        (*pool).buf = buffer;
        pthread_mutex_unlock(&raw mut (*pool).lock);
        debug_assert!(ref_cnt > 0);
    } else {
        pthread_mutex_unlock(&raw mut (*pool).lock);
        free((*buffer).memory);
        if ref_cnt == 0 {
            mem_pool_destroy(pool);
        }
    }
}

/// Null without memory. The buffer has an alignment of 64 bytes.
///
/// It has zeros or what an earlier user wrote. In C, new memory has no value, but a frame can
/// refer to a damaged one that was never written, and then callers would see this memory.
pub(crate) unsafe fn dav1d_mem_pool_pop(pool: *mut Dav1dMemPool, size: usize) -> *mut c_void {
    pthread_mutex_lock(&raw mut (*pool).lock);
    let mut buffer = (*pool).buf;
    (*pool).ref_cnt += 1;
    if !buffer.is_null() {
        (*pool).buf = (*buffer).next;
    }
    pthread_mutex_unlock(&raw mut (*pool).lock);
    if !buffer.is_null() && (*buffer).size != size {
        free((*buffer).memory);
        buffer = ptr::null_mut();
    }
    if buffer.is_null() {
        // The system usually has zeros for large buffers already.
        let memory = calloc(size + HEADER + ALIGN);
        if memory.is_null() {
            pthread_mutex_lock(&raw mut (*pool).lock);
            (*pool).ref_cnt -= 1;
            let ref_cnt = (*pool).ref_cnt;
            pthread_mutex_unlock(&raw mut (*pool).lock);
            if ref_cnt == 0 {
                mem_pool_destroy(pool);
            }
            return ptr::null_mut();
        }
        buffer = memory.byte_add(memory.align_offset(ALIGN)).cast();
        (*buffer).memory = memory;
        (*buffer).size = size;
    }
    buffer.byte_add(HEADER).cast()
}

/// `None` without memory. [`dav1d_mem_pool_end`] is for the result.
#[cold]
pub(crate) unsafe fn dav1d_mem_pool_new() -> Option<*mut Dav1dMemPool> {
    let pool = malloc(size_of::<Dav1dMemPool>()).cast::<Dav1dMemPool>();
    if pool.is_null() {
        return None;
    }
    if pthread_mutex_init(&raw mut (*pool).lock, ptr::null()) != 0 {
        free(pool.cast());
        return None;
    }
    (*pool).buf = ptr::null_mut();
    (*pool).ref_cnt = 1;
    (*pool).end = 0;
    Some(pool)
}

/// Frees the buffers in the pool. The pool itself stays until the last buffer is back. The
/// pointer can be null.
#[cold]
pub(crate) unsafe fn dav1d_mem_pool_end(pool: *mut Dav1dMemPool) {
    if pool.is_null() {
        return;
    }
    pthread_mutex_lock(&raw mut (*pool).lock);
    let mut buffer = (*pool).buf;
    (*pool).ref_cnt -= 1;
    let ref_cnt = (*pool).ref_cnt;
    (*pool).buf = ptr::null_mut();
    (*pool).end = 1;
    pthread_mutex_unlock(&raw mut (*pool).lock);
    while !buffer.is_null() {
        let next = (*buffer).next;
        free((*buffer).memory);
        buffer = next;
    }
    if ref_cnt == 0 {
        mem_pool_destroy(pool);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::slice;

    #[test]
    fn buffers_always_have_a_value() {
        const SIZE: usize = 1 << 16;
        // SAFETY: each buffer has its size, and returns to its pool before the end of the pool.
        unsafe {
            // Memory that is not zero, which the next buffer probably gets
            let used = malloc(SIZE + HEADER + ALIGN).cast::<u8>();
            used.write_bytes(0xa5, SIZE + HEADER + ALIGN);
            core::hint::black_box(used);
            free(used.cast());

            let pool = dav1d_mem_pool_new().unwrap();
            let data = dav1d_mem_pool_pop(pool, SIZE).cast::<u8>();
            assert!(data.addr().is_multiple_of(ALIGN));
            assert!(slice::from_raw_parts(data, SIZE)
                .iter()
                .all(|&byte| byte == 0));
            dav1d_mem_pool_push(pool, data.cast());
            dav1d_mem_pool_end(pool);
        }
    }
}
