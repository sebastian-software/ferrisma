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

// Mechanically translated from upstream/dav1d/src/mem.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::platform::pthread_mutexattr_t;
use crate::types::*;
use libc::{free, malloc};

use crate::platform::{
    pthread_mutex_destroy, pthread_mutex_init, pthread_mutex_lock, pthread_mutex_unlock,
};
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
#[cold]
unsafe extern "C" fn mem_pool_destroy(pool: *mut Dav1dMemPool) {
    pthread_mutex_destroy(&raw mut (*pool).lock);
    free(pool as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_mem_pool_push")]
pub unsafe extern "C" fn dav1d_mem_pool_push(pool: *mut Dav1dMemPool, ptr: *mut core::ffi::c_void) {
    pthread_mutex_lock(&raw mut (*pool).lock);
    let buf: *mut Dav1dMemPoolBuffer =
        (ptr as usize).wrapping_sub(64 as usize) as *mut Dav1dMemPoolBuffer;
    (*pool).ref_cnt -= 1;
    let ref_cnt: i32 = (*pool).ref_cnt;
    if (*pool).end == 0 {
        (*buf).next = (*pool).buf as *mut Dav1dMemPoolBuffer;
        (*pool).buf = buf;
        pthread_mutex_unlock(&raw mut (*pool).lock);
        if !(ref_cnt > 0) as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                    *b"dav1d_mem_pool_push\0",
                ))
                .as_ptr(),
                b"mem.c\0" as *const u8 as *const core::ffi::c_char,
                232,
                b"ref_cnt > 0\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
    } else {
        pthread_mutex_unlock(&raw mut (*pool).lock);
        dav1d_free_aligned_internal(buf as *mut core::ffi::c_void);
        if ref_cnt == 0 {
            mem_pool_destroy(pool);
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_mem_pool_pop")]
pub unsafe extern "C" fn dav1d_mem_pool_pop(
    pool: *mut Dav1dMemPool,
    size: usize,
) -> *mut core::ffi::c_void {
    pthread_mutex_lock(&raw mut (*pool).lock);
    let mut buf: *mut Dav1dMemPoolBuffer = (*pool).buf;
    (*pool).ref_cnt += 1;
    let mut current_block_14: u64;
    if !buf.is_null() {
        (*pool).buf = (*buf).next as *mut Dav1dMemPoolBuffer;
        pthread_mutex_unlock(&raw mut (*pool).lock);
        if (*buf).size != size {
            dav1d_free_aligned_internal(buf as *mut core::ffi::c_void);
            current_block_14 = 0;
        } else {
            current_block_14 = 1;
        }
    } else {
        pthread_mutex_unlock(&raw mut (*pool).lock);
        current_block_14 = 0;
    }
    match current_block_14 {
        0 => {
            buf = dav1d_alloc_aligned_internal(size.wrapping_add(64 as usize), 64 as usize)
                as *mut Dav1dMemPoolBuffer;
            if buf.is_null() {
                pthread_mutex_lock(&raw mut (*pool).lock);
                (*pool).ref_cnt -= 1;
                let ref_cnt: i32 = (*pool).ref_cnt;
                pthread_mutex_unlock(&raw mut (*pool).lock);
                if ref_cnt == 0 {
                    mem_pool_destroy(pool);
                }
                return core::ptr::null_mut::<core::ffi::c_void>();
            }
            (*buf).size = size;
        }
        _ => {}
    }
    return (buf as usize).wrapping_add(64 as usize) as *mut core::ffi::c_void;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_mem_pool_init")]
#[cold]
pub unsafe extern "C" fn dav1d_mem_pool_init(ppool: *mut *mut Dav1dMemPool) -> i32 {
    let pool: *mut Dav1dMemPool =
        malloc(::core::mem::size_of::<Dav1dMemPool>() as usize) as *mut Dav1dMemPool;
    if !pool.is_null() {
        if pthread_mutex_init(&raw mut (*pool).lock, 0 as *const pthread_mutexattr_t) == 0 {
            (*pool).buf = 0 as *mut Dav1dMemPoolBuffer;
            (*pool).ref_cnt = 1;
            (*pool).end = 0;
            *ppool = pool;
            return 0;
        }
        free(pool as *mut core::ffi::c_void);
    }
    *ppool = 0 as *mut Dav1dMemPool;
    return -12;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_mem_pool_end")]
#[cold]
pub unsafe extern "C" fn dav1d_mem_pool_end(pool: *mut Dav1dMemPool) {
    if !pool.is_null() {
        pthread_mutex_lock(&raw mut (*pool).lock);
        let mut buf: *mut Dav1dMemPoolBuffer = (*pool).buf;
        (*pool).ref_cnt -= 1;
        let ref_cnt: i32 = (*pool).ref_cnt;
        (*pool).buf = 0 as *mut Dav1dMemPoolBuffer;
        (*pool).end = 1;
        pthread_mutex_unlock(&raw mut (*pool).lock);
        while !buf.is_null() {
            let ptr: *mut core::ffi::c_void = buf as *mut core::ffi::c_void;
            buf = (*buf).next as *mut Dav1dMemPoolBuffer;
            dav1d_free_aligned_internal(ptr);
        }
        if ref_cnt == 0 {
            mem_pool_destroy(pool);
        }
    }
}
