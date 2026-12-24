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

// Ported from upstream/aom/av1/encoder/extend.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::{memcpy, memset};

#[inline]
unsafe extern "C-unwind" fn aom_memset16(
    dest: *mut core::ffi::c_void,
    val: i32,
    length: usize,
) -> *mut core::ffi::c_void {
    let mut i: usize = 0;
    let mut dest16: *mut u16 = dest as *mut u16;
    i = 0 as usize;
    while i < length {
        let fresh0 = dest16;
        dest16 = dest16.offset(1);
        *fresh0 = val as u16;
        i = i.wrapping_add(1);
    }
    return dest;
}
unsafe extern "C-unwind" fn copy_and_extend_plane(
    src: *const u8,
    src_pitch: i32,
    dst: *mut u8,
    dst_pitch: i32,
    w: i32,
    h: i32,
    extend_top: i32,
    extend_left: i32,
    extend_bottom: i32,
    extend_right: i32,
    chroma_step: i32,
) {
    let mut i: i32 = 0;
    let mut linesize: i32 = 0;
    let mut src_ptr1: *const u8 = src;
    let mut src_ptr2: *const u8 = src.offset(((w - 1) * chroma_step) as isize);
    let mut dst_ptr1: *mut u8 = dst.offset(-(extend_left as isize));
    let mut dst_ptr2: *mut u8 = dst.offset(w as isize);
    i = 0;
    while i < h {
        memset(
            dst_ptr1 as *mut core::ffi::c_void,
            *src_ptr1.offset(0) as i32,
            extend_left as usize,
        );
        if chroma_step == 1 {
            memcpy(
                dst_ptr1.offset(extend_left as isize) as *mut core::ffi::c_void,
                src_ptr1 as *const core::ffi::c_void,
                w as usize,
            );
        } else {
            let mut j: i32 = 0;
            while j < w {
                *dst_ptr1.offset((extend_left + j) as isize) =
                    *src_ptr1.offset((chroma_step * j) as isize);
                j += 1;
            }
        }
        memset(
            dst_ptr2 as *mut core::ffi::c_void,
            *src_ptr2.offset(0) as i32,
            extend_right as usize,
        );
        src_ptr1 = src_ptr1.offset(src_pitch as isize);
        src_ptr2 = src_ptr2.offset(src_pitch as isize);
        dst_ptr1 = dst_ptr1.offset(dst_pitch as isize);
        dst_ptr2 = dst_ptr2.offset(dst_pitch as isize);
        i += 1;
    }
    src_ptr1 = dst.offset(-(extend_left as isize));
    src_ptr2 = dst
        .offset((dst_pitch * (h - 1)) as isize)
        .offset(-(extend_left as isize));
    dst_ptr1 = dst
        .offset((dst_pitch * -extend_top) as isize)
        .offset(-(extend_left as isize));
    dst_ptr2 = dst
        .offset((dst_pitch * h) as isize)
        .offset(-(extend_left as isize));
    linesize = extend_left + extend_right + w;
    if cfg!(debug_assertions) as i32 != 0 && !(linesize <= dst_pitch) {
        crate::platform::ferrisma_assert_fail(
            b"linesize <= dst_pitch\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/extend.c\0" as *const u8 as *const core::ffi::c_char,
            56 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"copy_and_extend_plane\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    i = 0;
    while i < extend_top {
        memcpy(
            dst_ptr1 as *mut core::ffi::c_void,
            src_ptr1 as *const core::ffi::c_void,
            linesize as usize,
        );
        dst_ptr1 = dst_ptr1.offset(dst_pitch as isize);
        i += 1;
    }
    i = 0;
    while i < extend_bottom {
        memcpy(
            dst_ptr2 as *mut core::ffi::c_void,
            src_ptr2 as *const core::ffi::c_void,
            linesize as usize,
        );
        dst_ptr2 = dst_ptr2.offset(dst_pitch as isize);
        i += 1;
    }
}
unsafe extern "C-unwind" fn highbd_copy_and_extend_plane(
    src8: *const u8,
    src_pitch: i32,
    dst8: *mut u8,
    dst_pitch: i32,
    w: i32,
    h: i32,
    extend_top: i32,
    extend_left: i32,
    extend_bottom: i32,
    extend_right: i32,
) {
    let mut i: i32 = 0;
    let mut linesize: i32 = 0;
    let src: *mut u16 = ((src8 as usize) << 1) as *mut u16;
    let dst: *mut u16 = ((dst8 as usize) << 1) as *mut u16;
    let mut src_ptr1: *const u16 = src;
    let mut src_ptr2: *const u16 = src.offset(w as isize).offset(-(1 as isize));
    let mut dst_ptr1: *mut u16 = dst.offset(-(extend_left as isize));
    let mut dst_ptr2: *mut u16 = dst.offset(w as isize);
    i = 0;
    while i < h {
        aom_memset16(
            dst_ptr1 as *mut core::ffi::c_void,
            *src_ptr1.offset(0) as i32,
            extend_left as usize,
        );
        memcpy(
            dst_ptr1.offset(extend_left as isize) as *mut core::ffi::c_void,
            src_ptr1 as *const core::ffi::c_void,
            (w as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        aom_memset16(
            dst_ptr2 as *mut core::ffi::c_void,
            *src_ptr2.offset(0) as i32,
            extend_right as usize,
        );
        src_ptr1 = src_ptr1.offset(src_pitch as isize);
        src_ptr2 = src_ptr2.offset(src_pitch as isize);
        dst_ptr1 = dst_ptr1.offset(dst_pitch as isize);
        dst_ptr2 = dst_ptr2.offset(dst_pitch as isize);
        i += 1;
    }
    src_ptr1 = dst.offset(-(extend_left as isize));
    src_ptr2 = dst
        .offset((dst_pitch * (h - 1)) as isize)
        .offset(-(extend_left as isize));
    dst_ptr1 = dst
        .offset((dst_pitch * -extend_top) as isize)
        .offset(-(extend_left as isize));
    dst_ptr2 = dst
        .offset((dst_pitch * h) as isize)
        .offset(-(extend_left as isize));
    linesize = extend_left + extend_right + w;
    if cfg!(debug_assertions) as i32 != 0 && !(linesize <= dst_pitch) {
        crate::platform::ferrisma_assert_fail(
            b"linesize <= dst_pitch\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/extend.c\0" as *const u8 as *const core::ffi::c_char,
            100 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"highbd_copy_and_extend_plane\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    i = 0;
    while i < extend_top {
        memcpy(
            dst_ptr1 as *mut core::ffi::c_void,
            src_ptr1 as *const core::ffi::c_void,
            (linesize as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        dst_ptr1 = dst_ptr1.offset(dst_pitch as isize);
        i += 1;
    }
    i = 0;
    while i < extend_bottom {
        memcpy(
            dst_ptr2 as *mut core::ffi::c_void,
            src_ptr2 as *const core::ffi::c_void,
            (linesize as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        dst_ptr2 = dst_ptr2.offset(dst_pitch as isize);
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_av1_copy_and_extend_frame"
)]
pub unsafe extern "C-unwind" fn av1_copy_and_extend_frame(
    src: *const YV12_BUFFER_CONFIG,
    dst: *mut YV12_BUFFER_CONFIG,
) {
    let et_y: i32 = (*dst).border;
    let el_y: i32 = (*dst).border;
    let er_y: i32 = (if (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width + (*dst).border
        > (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width + ((1 << 6) - 1) & !((1 << 6) - 1)
    {
        (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width + (*dst).border
    } else {
        (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width + ((1 << 6) - 1) & !((1 << 6) - 1)
    }) - (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let eb_y: i32 = (if (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height + (*dst).border
        > (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height + ((1 << 6) - 1) & !((1 << 6) - 1)
    {
        (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height + (*dst).border
    } else {
        (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height + ((1 << 6) - 1) & !((1 << 6) - 1)
    }) - (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let uv_width_subsampling: i32 = (*src).subsampling_x;
    let uv_height_subsampling: i32 = (*src).subsampling_y;
    let et_uv: i32 = et_y >> uv_height_subsampling;
    let el_uv: i32 = el_y >> uv_width_subsampling;
    let eb_uv: i32 = eb_y >> uv_height_subsampling;
    let er_uv: i32 = er_y >> uv_width_subsampling;
    if (*src).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        highbd_copy_and_extend_plane(
            (*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
            (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride,
            (*dst).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
            (*dst).c2rust_unnamed_3.c2rust_unnamed.y_stride,
            (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
            (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
            et_y,
            el_y,
            eb_y,
            er_y,
        );
        if (*src).monochrome == 0 {
            highbd_copy_and_extend_plane(
                (*src).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
                (*src).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                (*dst).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
                (*dst).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                (*src).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                (*src).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                et_uv,
                el_uv,
                eb_uv,
                er_uv,
            );
            highbd_copy_and_extend_plane(
                (*src).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
                (*src).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                (*dst).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
                (*dst).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
                (*src).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
                (*src).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
                et_uv,
                el_uv,
                eb_uv,
                er_uv,
            );
        }
        return;
    }
    copy_and_extend_plane(
        (*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*dst).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*dst).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        et_y,
        el_y,
        eb_y,
        er_y,
        1,
    );
    if (*src).monochrome == 0 {
        let chroma_step: i32 = if !((*src).c2rust_unnamed_4.c2rust_unnamed.v_buffer).is_null() {
            1
        } else {
            2
        };
        let src_v_buffer: *const u8 =
            if !((*src).c2rust_unnamed_4.c2rust_unnamed.v_buffer).is_null() {
                (*src).c2rust_unnamed_4.c2rust_unnamed.v_buffer
            } else {
                ((*src).c2rust_unnamed_4.c2rust_unnamed.u_buffer).offset(1)
            };
        copy_and_extend_plane(
            (*src).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
            (*src).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
            (*dst).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
            (*dst).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
            (*src).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
            (*src).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
            et_uv,
            el_uv,
            eb_uv,
            er_uv,
            chroma_step,
        );
        copy_and_extend_plane(
            src_v_buffer,
            (*src).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
            (*dst).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
            (*dst).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
            (*src).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
            (*src).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
            et_uv,
            el_uv,
            eb_uv,
            er_uv,
            chroma_step,
        );
    }
}
