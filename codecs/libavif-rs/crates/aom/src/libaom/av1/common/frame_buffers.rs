/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/common/frame_buffers.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::types::*;
use libc::memset;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_alloc_internal_frame_buffers"
)]
pub unsafe extern "C-unwind" fn av1_alloc_internal_frame_buffers(
    list: *mut InternalFrameBufferList,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && list.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"list != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/frame_buffers.c\0" as *const u8 as *const core::ffi::c_char,
            18 as u32,
            (::core::mem::transmute::<[u8; 33], [core::ffi::c_char; 33]>(
                *b"av1_alloc_internal_frame_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    av1_free_internal_frame_buffers(list);
    (*list).num_internal_frame_buffers = AOM_MAXIMUM_REF_BUFFERS + AOM_MAXIMUM_WORK_BUFFERS;
    (*list).int_fb = aom_calloc(
        (*list).num_internal_frame_buffers as usize,
        ::core::mem::size_of::<InternalFrameBuffer>() as usize,
    ) as *mut InternalFrameBuffer;
    if ((*list).int_fb).is_null() {
        (*list).num_internal_frame_buffers = 0;
        return 1;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_free_internal_frame_buffers"
)]
pub unsafe extern "C-unwind" fn av1_free_internal_frame_buffers(
    list: *mut InternalFrameBufferList,
) {
    let mut i: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && list.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"list != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/frame_buffers.c\0" as *const u8 as *const core::ffi::c_char,
            35 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"av1_free_internal_frame_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    i = 0;
    while i < (*list).num_internal_frame_buffers {
        aom_free((*((*list).int_fb).offset(i as isize)).data as *mut core::ffi::c_void);
        let fresh0 = &raw mut (*((*list).int_fb).offset(i as isize)).data;
        *fresh0 = 0 as *mut u8;
        i += 1;
    }
    aom_free((*list).int_fb as *mut core::ffi::c_void);
    (*list).int_fb = 0 as *mut InternalFrameBuffer;
    (*list).num_internal_frame_buffers = 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_zero_unused_internal_frame_buffers"
)]
pub unsafe extern "C-unwind" fn av1_zero_unused_internal_frame_buffers(
    list: *mut InternalFrameBufferList,
) {
    let mut i: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0 && list.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"list != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/common/frame_buffers.c\0" as *const u8 as *const core::ffi::c_char,
            49 as u32,
            (::core::mem::transmute::<[u8; 39], [core::ffi::c_char; 39]>(
                *b"av1_zero_unused_internal_frame_buffers\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    i = 0;
    while i < (*list).num_internal_frame_buffers {
        if !((*((*list).int_fb).offset(i as isize)).data).is_null()
            && (*((*list).int_fb).offset(i as isize)).in_use == 0
        {
            memset(
                (*((*list).int_fb).offset(i as isize)).data as *mut core::ffi::c_void,
                0,
                (*((*list).int_fb).offset(i as isize)).size,
            );
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_get_frame_buffer")]
pub unsafe extern "C-unwind" fn av1_get_frame_buffer(
    cb_priv: *mut core::ffi::c_void,
    min_size: usize,
    fb: *mut aom_codec_frame_buffer_t,
) -> i32 {
    let mut i: i32 = 0;
    let int_fb_list: *mut InternalFrameBufferList = cb_priv as *mut InternalFrameBufferList;
    if int_fb_list.is_null() {
        return -1;
    }
    i = 0;
    while i < (*int_fb_list).num_internal_frame_buffers {
        if (*((*int_fb_list).int_fb).offset(i as isize)).in_use == 0 {
            break;
        }
        i += 1;
    }
    if i == (*int_fb_list).num_internal_frame_buffers {
        return -1;
    }
    if (*((*int_fb_list).int_fb).offset(i as isize)).size < min_size {
        aom_free((*((*int_fb_list).int_fb).offset(i as isize)).data as *mut core::ffi::c_void);
        let fresh1 = &raw mut (*((*int_fb_list).int_fb).offset(i as isize)).data;
        *fresh1 = aom_calloc(1 as usize, min_size) as *mut u8;
        if ((*((*int_fb_list).int_fb).offset(i as isize)).data).is_null() {
            (*((*int_fb_list).int_fb).offset(i as isize)).size = 0 as usize;
            return -1;
        }
        (*((*int_fb_list).int_fb).offset(i as isize)).size = min_size;
    }
    (*fb).data = (*((*int_fb_list).int_fb).offset(i as isize)).data;
    (*fb).size = (*((*int_fb_list).int_fb).offset(i as isize)).size;
    (*((*int_fb_list).int_fb).offset(i as isize)).in_use = 1;
    (*fb).priv_0 = &raw mut *((*int_fb_list).int_fb).offset(i as isize) as *mut InternalFrameBuffer
        as *mut core::ffi::c_void;
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_release_frame_buffer"
)]
pub unsafe extern "C-unwind" fn av1_release_frame_buffer(
    cb_priv: *mut core::ffi::c_void,
    fb: *mut aom_codec_frame_buffer_t,
) -> i32 {
    let int_fb: *mut InternalFrameBuffer = (*fb).priv_0 as *mut InternalFrameBuffer;
    if !int_fb.is_null() {
        (*int_fb).in_use = 0;
    }
    return 0;
}
