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

// Mechanically translated from upstream/dav1d/src/ref.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::common::mem::{dav1d_mem_pool_pop, dav1d_mem_pool_push};
use crate::types::*;
use libc::free;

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
unsafe extern "C" fn default_free_callback(data: *const u8, user_data: *mut core::ffi::c_void) {
    if !(data == user_data as *const u8) as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"default_free_callback\0",
            ))
            .as_ptr(),
            b"ref.c\0" as *const u8 as *const core::ffi::c_char,
            33,
            b"data == user_data\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    dav1d_free_aligned_internal(user_data);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_ref_create")]
pub unsafe extern "C" fn dav1d_ref_create(mut size: usize) -> *mut Dav1dRef {
    size = size
        .wrapping_add(::core::mem::size_of::<*mut core::ffi::c_void>() as usize)
        .wrapping_sub(1 as usize)
        & !(::core::mem::size_of::<*mut core::ffi::c_void>() as usize).wrapping_sub(1 as usize);
    let data: *mut u8 = dav1d_alloc_aligned_internal(
        size.wrapping_add(::core::mem::size_of::<Dav1dRef>() as usize),
        64 as usize,
    ) as *mut u8;
    if data.is_null() {
        return 0 as *mut Dav1dRef;
    }
    let res: *mut Dav1dRef = data.offset(size as isize) as *mut Dav1dRef;
    (*res).data = data as *mut core::ffi::c_void;
    (*res).user_data = (*res).data;
    (*res).const_data = (*res).user_data;
    *&raw mut (*res).ref_cnt = 1;
    (*res).free_ref = 0;
    (*res).free_callback = Some(default_free_callback);
    return res;
}
unsafe extern "C" fn pool_free_callback(data: *const u8, user_data: *mut core::ffi::c_void) {
    dav1d_mem_pool_push(data as *mut Dav1dMemPool, user_data);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_ref_create_using_pool"
)]
pub unsafe extern "C" fn dav1d_ref_create_using_pool(
    pool: *mut Dav1dMemPool,
    mut size: usize,
) -> *mut Dav1dRef {
    let buf: *mut core::ffi::c_void = dav1d_mem_pool_pop(pool, size) as *mut core::ffi::c_void;
    if buf.is_null() {
        return 0 as *mut Dav1dRef;
    }
    if !((::core::mem::size_of::<Dav1dMemPoolBuffer>() as usize)
        .wrapping_add(::core::mem::size_of::<Dav1dRef>() as usize)
        <= 64 as usize) as i32 as core::ffi::c_long
        != 0
    {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"dav1d_ref_create_using_pool\0",
            ))
            .as_ptr(),
            b"ref.c\0" as *const u8 as *const core::ffi::c_char,
            61,
            b"sizeof(Dav1dMemPoolBuffer) + sizeof(Dav1dRef) <= 64\0" as *const u8
                as *const core::ffi::c_char,
        );
    } else {
    };
    let res: *mut Dav1dRef = &raw mut *(buf as *mut Dav1dRef).offset(-1 as isize) as *mut Dav1dRef;
    (*res).data = buf;
    (*res).const_data = pool as *const core::ffi::c_void;
    *&raw mut (*res).ref_cnt = 1;
    (*res).free_ref = 0;
    (*res).free_callback = Some(pool_free_callback);
    (*res).user_data = buf;
    return res;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_ref_dec")]
pub unsafe extern "C" fn dav1d_ref_dec(pref: *mut *mut Dav1dRef) {
    if pref.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"dav1d_ref_dec\0"))
                .as_ptr(),
            b"ref.c\0" as *const u8 as *const core::ffi::c_char,
            74,
            b"pref != NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    let ref_0: *mut Dav1dRef = *pref;
    if ref_0.is_null() {
        return;
    }
    *pref = 0 as *mut Dav1dRef;
    if crate::platform::atomic_xsub_seqcst(&raw mut (*ref_0).ref_cnt as *mut atomic_int, 1) == 1 {
        let free_ref: i32 = (*ref_0).free_ref;
        ((*ref_0).free_callback).expect("non-null function pointer")(
            (*ref_0).const_data as *const u8,
            (*ref_0).user_data,
        );
        if free_ref != 0 {
            free(ref_0 as *mut core::ffi::c_void);
        }
    }
}
