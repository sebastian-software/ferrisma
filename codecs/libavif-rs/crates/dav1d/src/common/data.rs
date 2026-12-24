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

// Mechanically translated from upstream/dav1d/src/data.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::common::r#ref::{dav1d_ref_create, dav1d_ref_dec};
use crate::types::*;
use libc::{malloc, memset};

extern "C" {
    fn fprintf(_: *mut FILE, _: *const core::ffi::c_char, ...) -> i32;
}
pub const INT64_MIN: i64 = -i64::MAX - 1 as i64;
#[inline]
unsafe extern "C" fn dav1d_ref_init(
    ref_0: *mut Dav1dRef,
    ptr: *const core::ffi::c_void,
    free_callback: Option<unsafe extern "C" fn(*const u8, *mut core::ffi::c_void) -> ()>,
    user_data: *mut core::ffi::c_void,
    free_ref: i32,
) -> *mut Dav1dRef {
    (*ref_0).data = core::ptr::null_mut::<core::ffi::c_void>();
    (*ref_0).const_data = ptr;
    *&raw mut (*ref_0).ref_cnt = 1;
    (*ref_0).free_ref = free_ref;
    (*ref_0).free_callback = free_callback;
    (*ref_0).user_data = user_data;
    return ref_0;
}
#[inline]
unsafe extern "C" fn dav1d_ref_inc(ref_0: *mut Dav1dRef) {
    crate::platform::atomic_xadd_relaxed(&raw mut (*ref_0).ref_cnt, 1);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_data_create_internal"
)]
pub unsafe extern "C" fn dav1d_data_create_internal(buf: *mut Dav1dData, sz: usize) -> *mut u8 {
    if buf.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"buf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_data_create_internal\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return 0 as *mut u8;
    }
    if sz > (usize::MAX as usize).wrapping_div(2 as usize) {
        return 0 as *mut u8;
    }
    (*buf).ref_0 = dav1d_ref_create(sz) as *mut Dav1dRef;
    if ((*buf).ref_0).is_null() {
        return 0 as *mut u8;
    }
    (*buf).data = (*(*buf).ref_0).const_data as *const u8;
    (*buf).sz = sz;
    dav1d_data_props_set_defaults(&raw mut (*buf).m);
    (*buf).m.size = sz;
    return (*(*buf).ref_0).data as *mut u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_data_wrap_internal"
)]
pub unsafe extern "C" fn dav1d_data_wrap_internal(
    buf: *mut Dav1dData,
    ptr: *const u8,
    sz: usize,
    free_callback: Option<unsafe extern "C" fn(*const u8, *mut core::ffi::c_void) -> ()>,
    cookie: *mut core::ffi::c_void,
) -> i32 {
    if buf.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"buf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_data_wrap_internal\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if ptr.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"ptr != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_data_wrap_internal\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if free_callback.is_none() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"free_callback != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_data_wrap_internal\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if sz > (usize::MAX as usize).wrapping_div(2 as usize) {
        return -22;
    }
    let ref_0: *mut Dav1dRef = malloc(::core::mem::size_of::<Dav1dRef>() as usize) as *mut Dav1dRef;
    if ref_0.is_null() {
        return -12;
    }
    (*buf).ref_0 = dav1d_ref_init(
        ref_0,
        ptr as *const core::ffi::c_void,
        free_callback,
        cookie,
        1,
    ) as *mut Dav1dRef;
    (*buf).data = ptr;
    (*buf).sz = sz;
    dav1d_data_props_set_defaults(&raw mut (*buf).m);
    (*buf).m.size = sz;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_data_wrap_user_data_internal"
)]
pub unsafe extern "C" fn dav1d_data_wrap_user_data_internal(
    buf: *mut Dav1dData,
    user_data: *const u8,
    free_callback: Option<unsafe extern "C" fn(*const u8, *mut core::ffi::c_void) -> ()>,
    cookie: *mut core::ffi::c_void,
) -> i32 {
    if buf.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"buf != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_data_wrap_user_data_internal\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    if free_callback.is_none() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"free_callback != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_data_wrap_user_data_internal\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return -libc::EINVAL;
    }
    let ref_0: *mut Dav1dRef = malloc(::core::mem::size_of::<Dav1dRef>() as usize) as *mut Dav1dRef;
    if ref_0.is_null() {
        return -12;
    }
    (*buf).m.user_data.ref_0 = dav1d_ref_init(
        ref_0,
        user_data as *const core::ffi::c_void,
        free_callback,
        cookie,
        1,
    ) as *mut Dav1dRef;
    (*buf).m.user_data.data = user_data;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_data_ref")]
pub unsafe extern "C" fn dav1d_data_ref(dst: *mut Dav1dData, src: *const Dav1dData) {
    if dst.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"dav1d_data_ref\0"))
                .as_ptr(),
            b"data.c\0" as *const u8 as *const core::ffi::c_char,
            99,
            b"dst != NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !((*dst).data).is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"dav1d_data_ref\0"))
                .as_ptr(),
            b"data.c\0" as *const u8 as *const core::ffi::c_char,
            100,
            b"dst->data == NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if src.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"dav1d_data_ref\0"))
                .as_ptr(),
            b"data.c\0" as *const u8 as *const core::ffi::c_char,
            101,
            b"src != NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if !((*src).ref_0).is_null() {
        if ((*src).data).is_null() as i32 as core::ffi::c_long != 0 {
            crate::platform::assertion(
                (::core::mem::transmute::<[u8; 15], [core::ffi::c_char; 15]>(*b"dav1d_data_ref\0"))
                    .as_ptr(),
                b"data.c\0" as *const u8 as *const core::ffi::c_char,
                104,
                b"src->data != NULL\0" as *const u8 as *const core::ffi::c_char,
            );
        } else {
        };
        dav1d_ref_inc((*src).ref_0 as *mut Dav1dRef);
    }
    if !((*src).m.user_data.ref_0).is_null() {
        dav1d_ref_inc((*src).m.user_data.ref_0 as *mut Dav1dRef);
    }
    *dst = *src;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_dav1d_data_props_copy")]
pub unsafe extern "C" fn dav1d_data_props_copy(
    dst: *mut Dav1dDataProps,
    src: *const Dav1dDataProps,
) {
    if dst.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"dav1d_data_props_copy\0",
            ))
            .as_ptr(),
            b"data.c\0" as *const u8 as *const core::ffi::c_char,
            114,
            b"dst != NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    if src.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"dav1d_data_props_copy\0",
            ))
            .as_ptr(),
            b"data.c\0" as *const u8 as *const core::ffi::c_char,
            115,
            b"src != NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    dav1d_ref_dec(&raw mut (*dst).user_data.ref_0);
    *dst = *src;
    if !((*dst).user_data.ref_0).is_null() {
        dav1d_ref_inc((*dst).user_data.ref_0 as *mut Dav1dRef);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_data_props_set_defaults"
)]
pub unsafe extern "C" fn dav1d_data_props_set_defaults(props: *mut Dav1dDataProps) {
    if props.is_null() as i32 as core::ffi::c_long != 0 {
        crate::platform::assertion(
            (::core::mem::transmute::<[u8; 30], [core::ffi::c_char; 30]>(
                *b"dav1d_data_props_set_defaults\0",
            ))
            .as_ptr(),
            b"data.c\0" as *const u8 as *const core::ffi::c_char,
            123,
            b"props != NULL\0" as *const u8 as *const core::ffi::c_char,
        );
    } else {
    };
    memset(
        props as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<Dav1dDataProps>() as usize,
    );
    (*props).timestamp = INT64_MIN as i64;
    (*props).offset = -1 as i64;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_data_props_unref_internal"
)]
pub unsafe extern "C" fn dav1d_data_props_unref_internal(props: *mut Dav1dDataProps) {
    if props.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"props != ((void*)0)\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_data_props_unref_internal\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return;
    }
    let mut user_data_ref: *mut Dav1dRef = (*props).user_data.ref_0 as *mut Dav1dRef;
    dav1d_data_props_set_defaults(props);
    dav1d_ref_dec(&raw mut user_data_ref);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_dav1d_data_unref_internal"
)]
pub unsafe extern "C" fn dav1d_data_unref_internal(buf: *mut Dav1dData) {
    if buf.is_null() {
        #[cfg(debug_assertions)]
        crate::platform::validation_fail(
            b"buf != ((void*)0)\0" as *const u8 as *const core::ffi::c_char,
            b"dav1d_data_unref_internal\0" as *const u8 as *const core::ffi::c_char,
        );
        #[cfg(not(debug_assertions))]
        return;
    }
    let mut user_data_ref: *mut Dav1dRef = (*buf).m.user_data.ref_0 as *mut Dav1dRef;
    if !((*buf).ref_0).is_null() {
        if ((*buf).data).is_null() {
            #[cfg(debug_assertions)]
            crate::platform::validation_fail(
                b"buf->data != ((void*)0)\0" as *const u8 as *const core::ffi::c_char,
                b"dav1d_data_unref_internal\0" as *const u8 as *const core::ffi::c_char,
            );
            #[cfg(not(debug_assertions))]
            return;
        }
        dav1d_ref_dec(&raw mut (*buf).ref_0);
    }
    memset(
        buf as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<Dav1dData>() as usize,
    );
    dav1d_data_props_set_defaults(&raw mut (*buf).m);
    dav1d_ref_dec(&raw mut user_data_ref);
}
