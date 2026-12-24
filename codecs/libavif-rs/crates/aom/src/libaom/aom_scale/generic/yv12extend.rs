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

// Ported from upstream/aom/aom_scale/generic/yv12extend.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_scale::generic::yv12config::{aom_alloc_frame_buffer, aom_free_frame_buffer};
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
unsafe extern "C-unwind" fn extend_plane(
    src: *mut u8,
    src_stride: i32,
    width: i32,
    height: i32,
    extend_top: i32,
    extend_left: i32,
    extend_bottom: i32,
    extend_right: i32,
    v_start: i32,
    v_end: i32,
) {
    if cfg!(debug_assertions) as i32 != 0 && src.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"src != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            26 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"extend_plane\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut i: i32 = 0;
    let linesize: i32 = extend_left + extend_right + width;
    if cfg!(debug_assertions) as i32 != 0 && !(linesize <= src_stride) {
        crate::platform::ferrisma_assert_fail(
            b"linesize <= src_stride\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            29 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"extend_plane\0"))
                .as_ptr(),
        );
    } else {
    };
    let mut src_ptr1: *mut u8 = src.offset((v_start * src_stride) as isize);
    let mut src_ptr2: *mut u8 = src
        .offset((v_start * src_stride) as isize)
        .offset(width as isize)
        .offset(-(1 as isize));
    let mut dst_ptr1: *mut u8 = src
        .offset((v_start * src_stride) as isize)
        .offset(-(extend_left as isize));
    let mut dst_ptr2: *mut u8 = src_ptr2.offset(1);
    i = v_start;
    while i < v_end {
        memset(
            dst_ptr1 as *mut core::ffi::c_void,
            *src_ptr1.offset(0) as i32,
            extend_left as usize,
        );
        memset(
            dst_ptr2 as *mut core::ffi::c_void,
            *src_ptr2.offset(0) as i32,
            extend_right as usize,
        );
        src_ptr1 = src_ptr1.offset(src_stride as isize);
        src_ptr2 = src_ptr2.offset(src_stride as isize);
        dst_ptr1 = dst_ptr1.offset(src_stride as isize);
        dst_ptr2 = dst_ptr2.offset(src_stride as isize);
        i += 1;
    }
    src_ptr1 = src.offset(-(extend_left as isize));
    dst_ptr1 = src_ptr1.offset((src_stride * -extend_top) as isize);
    i = 0;
    while i < extend_top {
        memcpy(
            dst_ptr1 as *mut core::ffi::c_void,
            src_ptr1 as *const core::ffi::c_void,
            linesize as usize,
        );
        dst_ptr1 = dst_ptr1.offset(src_stride as isize);
        i += 1;
    }
    src_ptr2 = src_ptr1.offset((src_stride * (height - 1)) as isize);
    dst_ptr2 = src_ptr2;
    i = 0;
    while i < extend_bottom {
        dst_ptr2 = dst_ptr2.offset(src_stride as isize);
        memcpy(
            dst_ptr2 as *mut core::ffi::c_void,
            src_ptr2 as *const core::ffi::c_void,
            linesize as usize,
        );
        i += 1;
    }
}
unsafe extern "C-unwind" fn extend_plane_high(
    src8: *mut u8,
    src_stride: i32,
    width: i32,
    height: i32,
    extend_top: i32,
    extend_left: i32,
    extend_bottom: i32,
    extend_right: i32,
    v_start: i32,
    v_end: i32,
) {
    let mut i: i32 = 0;
    let linesize: i32 = extend_left + extend_right + width;
    if cfg!(debug_assertions) as i32 != 0 && !(linesize <= src_stride) {
        crate::platform::ferrisma_assert_fail(
            b"linesize <= src_stride\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            73 as u32,
            (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(*b"extend_plane_high\0"))
                .as_ptr(),
        );
    } else {
    };
    let src: *mut u16 = ((src8 as usize) << 1) as *mut u16;
    let mut src_ptr1: *mut u16 = src.offset((v_start * src_stride) as isize);
    let mut src_ptr2: *mut u16 = src
        .offset((v_start * src_stride) as isize)
        .offset(width as isize)
        .offset(-(1 as isize));
    let mut dst_ptr1: *mut u16 = src
        .offset((v_start * src_stride) as isize)
        .offset(-(extend_left as isize));
    let mut dst_ptr2: *mut u16 = src_ptr2.offset(1);
    i = v_start;
    while i < v_end {
        aom_memset16(
            dst_ptr1 as *mut core::ffi::c_void,
            *src_ptr1.offset(0) as i32,
            extend_left as usize,
        );
        aom_memset16(
            dst_ptr2 as *mut core::ffi::c_void,
            *src_ptr2.offset(0) as i32,
            extend_right as usize,
        );
        src_ptr1 = src_ptr1.offset(src_stride as isize);
        src_ptr2 = src_ptr2.offset(src_stride as isize);
        dst_ptr1 = dst_ptr1.offset(src_stride as isize);
        dst_ptr2 = dst_ptr2.offset(src_stride as isize);
        i += 1;
    }
    src_ptr1 = src.offset(-(extend_left as isize));
    dst_ptr1 = src_ptr1.offset((src_stride * -extend_top) as isize);
    i = 0;
    while i < extend_top {
        memcpy(
            dst_ptr1 as *mut core::ffi::c_void,
            src_ptr1 as *const core::ffi::c_void,
            (linesize as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        dst_ptr1 = dst_ptr1.offset(src_stride as isize);
        i += 1;
    }
    src_ptr2 = src_ptr1.offset((src_stride * (height - 1)) as isize);
    dst_ptr2 = src_ptr2;
    i = 0;
    while i < extend_bottom {
        dst_ptr2 = dst_ptr2.offset(src_stride as isize);
        memcpy(
            dst_ptr2 as *mut core::ffi::c_void,
            src_ptr2 as *const core::ffi::c_void,
            (linesize as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_extend_frame_borders_plane_row_c"
)]
pub unsafe extern "C-unwind" fn aom_extend_frame_borders_plane_row_c(
    ybf: *const YV12_BUFFER_CONFIG,
    plane: i32,
    v_start: i32,
    v_end: i32,
) {
    let ext_size: i32 = (*ybf).border;
    let ss_x: i32 = (*ybf).subsampling_x;
    let ss_y: i32 = (*ybf).subsampling_y;
    if cfg!(debug_assertions) as i32 != 0
        && !((*ybf).c2rust_unnamed_0.c2rust_unnamed.y_height
            - (*ybf).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
            < 16)
    {
        crate::platform::ferrisma_assert_fail(
            b"ybf->y_height - ybf->y_crop_height < 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            118 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"aom_extend_frame_borders_plane_row_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*ybf).c2rust_unnamed.c2rust_unnamed.y_width
            - (*ybf).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            < 16)
    {
        crate::platform::ferrisma_assert_fail(
            b"ybf->y_width - ybf->y_crop_width < 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            119 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"aom_extend_frame_borders_plane_row_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*ybf).c2rust_unnamed_0.c2rust_unnamed.y_height
            - (*ybf).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
            >= 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"ybf->y_height - ybf->y_crop_height >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            120 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"aom_extend_frame_borders_plane_row_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*ybf).c2rust_unnamed.c2rust_unnamed.y_width
            - (*ybf).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            >= 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"ybf->y_width - ybf->y_crop_width >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            121 as u32,
            (::core::mem::transmute::<[u8; 37], [core::ffi::c_char; 37]>(
                *b"aom_extend_frame_borders_plane_row_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let is_uv: i32 = (plane > 0) as i32;
    let top: i32 = ext_size >> (if is_uv != 0 { ss_y } else { 0 });
    let left: i32 = ext_size >> (if is_uv != 0 { ss_x } else { 0 });
    let bottom: i32 = top + (*ybf).c2rust_unnamed_0.heights[is_uv as usize]
        - (*ybf).c2rust_unnamed_2.crop_heights[is_uv as usize];
    let right: i32 = left + (*ybf).c2rust_unnamed.widths[is_uv as usize]
        - (*ybf).c2rust_unnamed_1.crop_widths[is_uv as usize];
    let extend_top_border: i32 = (v_start == 0) as i32;
    let extend_bottom_border: i32 =
        (v_end == (*ybf).c2rust_unnamed_2.crop_heights[is_uv as usize]) as i32;
    if (*ybf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        extend_plane_high(
            (*ybf).c2rust_unnamed_4.buffers[plane as usize],
            (*ybf).c2rust_unnamed_3.strides[is_uv as usize],
            (*ybf).c2rust_unnamed_1.crop_widths[is_uv as usize],
            (*ybf).c2rust_unnamed_2.crop_heights[is_uv as usize],
            if extend_top_border != 0 { top } else { 0 },
            left,
            if extend_bottom_border != 0 { bottom } else { 0 },
            right,
            v_start,
            v_end,
        );
        return;
    }
    extend_plane(
        (*ybf).c2rust_unnamed_4.buffers[plane as usize],
        (*ybf).c2rust_unnamed_3.strides[is_uv as usize],
        (*ybf).c2rust_unnamed_1.crop_widths[is_uv as usize],
        (*ybf).c2rust_unnamed_2.crop_heights[is_uv as usize],
        if extend_top_border != 0 { top } else { 0 },
        left,
        if extend_bottom_border != 0 { bottom } else { 0 },
        right,
        v_start,
        v_end,
    );
}
unsafe extern "C-unwind" fn extend_frame(
    ybf: *mut YV12_BUFFER_CONFIG,
    ext_size: i32,
    num_planes: i32,
) {
    let ss_x: i32 = (*ybf).subsampling_x;
    let ss_y: i32 = (*ybf).subsampling_y;
    if cfg!(debug_assertions) as i32 != 0
        && !((*ybf).c2rust_unnamed_0.c2rust_unnamed.y_height
            - (*ybf).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
            < 16)
    {
        crate::platform::ferrisma_assert_fail(
            b"ybf->y_height - ybf->y_crop_height < 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            152 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"extend_frame\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*ybf).c2rust_unnamed.c2rust_unnamed.y_width
            - (*ybf).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            < 16)
    {
        crate::platform::ferrisma_assert_fail(
            b"ybf->y_width - ybf->y_crop_width < 16\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            153 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"extend_frame\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*ybf).c2rust_unnamed_0.c2rust_unnamed.y_height
            - (*ybf).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
            >= 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"ybf->y_height - ybf->y_crop_height >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            154 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"extend_frame\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*ybf).c2rust_unnamed.c2rust_unnamed.y_width
            - (*ybf).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            >= 0)
    {
        crate::platform::ferrisma_assert_fail(
            b"ybf->y_width - ybf->y_crop_width >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            155 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"extend_frame\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*ybf).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let mut plane: i32 = 0;
        while plane < num_planes {
            let is_uv: i32 = (plane > 0) as i32;
            let top: i32 = ext_size >> (if is_uv != 0 { ss_y } else { 0 });
            let left: i32 = ext_size >> (if is_uv != 0 { ss_x } else { 0 });
            let bottom: i32 = top + (*ybf).c2rust_unnamed_0.heights[is_uv as usize]
                - (*ybf).c2rust_unnamed_2.crop_heights[is_uv as usize];
            let right: i32 = left + (*ybf).c2rust_unnamed.widths[is_uv as usize]
                - (*ybf).c2rust_unnamed_1.crop_widths[is_uv as usize];
            extend_plane_high(
                (*ybf).c2rust_unnamed_4.buffers[plane as usize],
                (*ybf).c2rust_unnamed_3.strides[is_uv as usize],
                (*ybf).c2rust_unnamed_1.crop_widths[is_uv as usize],
                (*ybf).c2rust_unnamed_2.crop_heights[is_uv as usize],
                top,
                left,
                bottom,
                right,
                0,
                (*ybf).c2rust_unnamed_2.crop_heights[is_uv as usize],
            );
            plane += 1;
        }
        return;
    }
    let mut plane_0: i32 = 0;
    while plane_0 < num_planes {
        let is_uv_0: i32 = (plane_0 > 0) as i32;
        let top_0: i32 = ext_size >> (if is_uv_0 != 0 { ss_y } else { 0 });
        let left_0: i32 = ext_size >> (if is_uv_0 != 0 { ss_x } else { 0 });
        let bottom_0: i32 = top_0 + (*ybf).c2rust_unnamed_0.heights[is_uv_0 as usize]
            - (*ybf).c2rust_unnamed_2.crop_heights[is_uv_0 as usize];
        let right_0: i32 = left_0 + (*ybf).c2rust_unnamed.widths[is_uv_0 as usize]
            - (*ybf).c2rust_unnamed_1.crop_widths[is_uv_0 as usize];
        extend_plane(
            (*ybf).c2rust_unnamed_4.buffers[plane_0 as usize],
            (*ybf).c2rust_unnamed_3.strides[is_uv_0 as usize],
            (*ybf).c2rust_unnamed_1.crop_widths[is_uv_0 as usize],
            (*ybf).c2rust_unnamed_2.crop_heights[is_uv_0 as usize],
            top_0,
            left_0,
            bottom_0,
            right_0,
            0,
            (*ybf).c2rust_unnamed_2.crop_heights[is_uv_0 as usize],
        );
        plane_0 += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_extend_frame_borders_c"
)]
pub unsafe extern "C-unwind" fn aom_extend_frame_borders_c(
    ybf: *mut YV12_BUFFER_CONFIG,
    num_planes: i32,
) {
    extend_frame(ybf, (*ybf).border, num_planes);
}
unsafe extern "C-unwind" fn memcpy_short_addr(dst8: *mut u8, src8: *const u8, num: i32) {
    let dst: *mut u16 = ((dst8 as usize) << 1) as *mut u16;
    let src: *mut u16 = ((src8 as usize) << 1) as *mut u16;
    memcpy(
        dst as *mut core::ffi::c_void,
        src as *const core::ffi::c_void,
        (num as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_yv12_copy_frame_c")]
pub unsafe extern "C-unwind" fn aom_yv12_copy_frame_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    num_planes: i32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !((*src_bc).c2rust_unnamed.c2rust_unnamed.y_width
            == (*dst_bc).c2rust_unnamed.c2rust_unnamed.y_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"src_bc->y_width == dst_bc->y_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            202 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"aom_yv12_copy_frame_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*src_bc).c2rust_unnamed_0.c2rust_unnamed.y_height
            == (*dst_bc).c2rust_unnamed_0.c2rust_unnamed.y_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"src_bc->y_height == dst_bc->y_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            203 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"aom_yv12_copy_frame_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*src_bc).flags & 8 == (*dst_bc).flags & 8) {
        crate::platform::ferrisma_assert_fail(
            b"(src_bc->flags & YV12_FLAG_HIGHBITDEPTH) == (dst_bc->flags & YV12_FLAG_HIGHBITDEPTH)\0"
                as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_scale/generic/yv12extend.c\0" as *const u8
                as *const core::ffi::c_char,
            207 as u32,
            (::core::mem::transmute::<
                [u8; 22],
                [core::ffi::c_char; 22],
            >(*b"aom_yv12_copy_frame_c\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*src_bc).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let mut plane: i32 = 0;
        while plane < num_planes {
            let mut plane_src: *const u8 = (*src_bc).c2rust_unnamed_4.buffers[plane as usize];
            let mut plane_dst: *mut u8 = (*dst_bc).c2rust_unnamed_4.buffers[plane as usize];
            let is_uv: i32 = (plane > 0) as i32;
            let mut row: i32 = 0;
            while row < (*src_bc).c2rust_unnamed_0.heights[is_uv as usize] {
                memcpy_short_addr(
                    plane_dst,
                    plane_src,
                    (*src_bc).c2rust_unnamed.widths[is_uv as usize],
                );
                plane_src =
                    plane_src.offset((*src_bc).c2rust_unnamed_3.strides[is_uv as usize] as isize);
                plane_dst =
                    plane_dst.offset((*dst_bc).c2rust_unnamed_3.strides[is_uv as usize] as isize);
                row += 1;
            }
            plane += 1;
        }
        aom_extend_frame_borders_c(dst_bc, num_planes);
        return;
    }
    let mut plane_0: i32 = 0;
    while plane_0 < num_planes {
        let mut plane_src_0: *const u8 = (*src_bc).c2rust_unnamed_4.buffers[plane_0 as usize];
        let mut plane_dst_0: *mut u8 = (*dst_bc).c2rust_unnamed_4.buffers[plane_0 as usize];
        let is_uv_0: i32 = (plane_0 > 0) as i32;
        let mut row_0: i32 = 0;
        while row_0 < (*src_bc).c2rust_unnamed_0.heights[is_uv_0 as usize] {
            memcpy(
                plane_dst_0 as *mut core::ffi::c_void,
                plane_src_0 as *const core::ffi::c_void,
                (*src_bc).c2rust_unnamed.widths[is_uv_0 as usize] as usize,
            );
            plane_src_0 =
                plane_src_0.offset((*src_bc).c2rust_unnamed_3.strides[is_uv_0 as usize] as isize);
            plane_dst_0 =
                plane_dst_0.offset((*dst_bc).c2rust_unnamed_3.strides[is_uv_0 as usize] as isize);
            row_0 += 1;
        }
        plane_0 += 1;
    }
    aom_extend_frame_borders_c(dst_bc, num_planes);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_yv12_copy_y_c")]
pub unsafe extern "C-unwind" fn aom_yv12_copy_y_c(
    src_ybc: *const YV12_BUFFER_CONFIG,
    dst_ybc: *mut YV12_BUFFER_CONFIG,
    use_crop: i32,
) {
    let mut row: i32 = 0;
    let width: i32 = if use_crop != 0 {
        (*src_ybc).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
    } else {
        (*src_ybc).c2rust_unnamed.c2rust_unnamed.y_width
    };
    let height: i32 = if use_crop != 0 {
        (*src_ybc).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
    } else {
        (*src_ybc).c2rust_unnamed_0.c2rust_unnamed.y_height
    };
    let mut src: *const u8 = (*src_ybc).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let mut dst: *mut u8 = (*dst_ybc).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    if (*src_ybc).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let mut src16: *const u16 = ((src as usize) << 1) as *mut u16;
        let mut dst16: *mut u16 = ((dst as usize) << 1) as *mut u16;
        row = 0;
        while row < height {
            memcpy(
                dst16 as *mut core::ffi::c_void,
                src16 as *const core::ffi::c_void,
                (width as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
            );
            src16 = src16.offset((*src_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize);
            dst16 = dst16.offset((*dst_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize);
            row += 1;
        }
        return;
    }
    row = 0;
    while row < height {
        memcpy(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            width as usize,
        );
        src = src.offset((*src_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize);
        dst = dst.offset((*dst_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize);
        row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_yv12_copy_u_c")]
pub unsafe extern "C-unwind" fn aom_yv12_copy_u_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    use_crop: i32,
) {
    let mut row: i32 = 0;
    let width: i32 = if use_crop != 0 {
        (*src_bc).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width
    } else {
        (*src_bc).c2rust_unnamed.c2rust_unnamed.uv_width
    };
    let height: i32 = if use_crop != 0 {
        (*src_bc).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height
    } else {
        (*src_bc).c2rust_unnamed_0.c2rust_unnamed.uv_height
    };
    let mut src: *const u8 = (*src_bc).c2rust_unnamed_4.c2rust_unnamed.u_buffer;
    let mut dst: *mut u8 = (*dst_bc).c2rust_unnamed_4.c2rust_unnamed.u_buffer;
    if (*src_bc).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let mut src16: *const u16 = ((src as usize) << 1) as *mut u16;
        let mut dst16: *mut u16 = ((dst as usize) << 1) as *mut u16;
        row = 0;
        while row < height {
            memcpy(
                dst16 as *mut core::ffi::c_void,
                src16 as *const core::ffi::c_void,
                (width as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
            );
            src16 = src16.offset((*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
            dst16 = dst16.offset((*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
            row += 1;
        }
        return;
    }
    row = 0;
    while row < height {
        memcpy(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            width as usize,
        );
        src = src.offset((*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
        dst = dst.offset((*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
        row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_yv12_copy_v_c")]
pub unsafe extern "C-unwind" fn aom_yv12_copy_v_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    use_crop: i32,
) {
    let mut row: i32 = 0;
    let width: i32 = if use_crop != 0 {
        (*src_bc).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width
    } else {
        (*src_bc).c2rust_unnamed.c2rust_unnamed.uv_width
    };
    let height: i32 = if use_crop != 0 {
        (*src_bc).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height
    } else {
        (*src_bc).c2rust_unnamed_0.c2rust_unnamed.uv_height
    };
    let mut src: *const u8 = (*src_bc).c2rust_unnamed_4.c2rust_unnamed.v_buffer;
    let mut dst: *mut u8 = (*dst_bc).c2rust_unnamed_4.c2rust_unnamed.v_buffer;
    if (*src_bc).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let mut src16: *const u16 = ((src as usize) << 1) as *mut u16;
        let mut dst16: *mut u16 = ((dst as usize) << 1) as *mut u16;
        row = 0;
        while row < height {
            memcpy(
                dst16 as *mut core::ffi::c_void,
                src16 as *const core::ffi::c_void,
                (width as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
            );
            src16 = src16.offset((*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
            dst16 = dst16.offset((*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
            row += 1;
        }
        return;
    }
    row = 0;
    while row < height {
        memcpy(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            width as usize,
        );
        src = src.offset((*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
        dst = dst.offset((*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
        row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_yv12_partial_copy_y_c"
)]
pub unsafe extern "C-unwind" fn aom_yv12_partial_copy_y_c(
    src_ybc: *const YV12_BUFFER_CONFIG,
    hstart1: i32,
    hend1: i32,
    vstart1: i32,
    vend1: i32,
    dst_ybc: *mut YV12_BUFFER_CONFIG,
    hstart2: i32,
    vstart2: i32,
) {
    let mut row: i32 = 0;
    let mut src: *const u8 = (*src_ybc).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let mut dst: *mut u8 = (*dst_ybc).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    if (*src_ybc).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let mut src16: *const u16 = ((src
            .offset((vstart1 * (*src_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize)
            .offset(hstart1 as isize) as usize)
            << 1) as *mut u16;
        let mut dst16: *mut u16 = ((dst
            .offset((vstart2 * (*dst_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize)
            .offset(hstart2 as isize) as usize)
            << 1) as *mut u16;
        row = vstart1;
        while row < vend1 {
            memcpy(
                dst16 as *mut core::ffi::c_void,
                src16 as *const core::ffi::c_void,
                ((hend1 - hstart1) as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
            );
            src16 = src16.offset((*src_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize);
            dst16 = dst16.offset((*dst_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize);
            row += 1;
        }
        return;
    }
    src = src
        .offset((vstart1 * (*src_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize)
        .offset(hstart1 as isize);
    dst = dst
        .offset((vstart2 * (*dst_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize)
        .offset(hstart2 as isize);
    row = vstart1;
    while row < vend1 {
        memcpy(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            (hend1 - hstart1) as usize,
        );
        src = src.offset((*src_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize);
        dst = dst.offset((*dst_ybc).c2rust_unnamed_3.c2rust_unnamed.y_stride as isize);
        row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_yv12_partial_coloc_copy_y_c"
)]
pub unsafe extern "C-unwind" fn aom_yv12_partial_coloc_copy_y_c(
    src_ybc: *const YV12_BUFFER_CONFIG,
    dst_ybc: *mut YV12_BUFFER_CONFIG,
    hstart: i32,
    hend: i32,
    vstart: i32,
    vend: i32,
) {
    aom_yv12_partial_copy_y_c(src_ybc, hstart, hend, vstart, vend, dst_ybc, hstart, vstart);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_yv12_partial_copy_u_c"
)]
pub unsafe extern "C-unwind" fn aom_yv12_partial_copy_u_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    hstart1: i32,
    hend1: i32,
    vstart1: i32,
    vend1: i32,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    hstart2: i32,
    vstart2: i32,
) {
    let mut row: i32 = 0;
    let mut src: *const u8 = (*src_bc).c2rust_unnamed_4.c2rust_unnamed.u_buffer;
    let mut dst: *mut u8 = (*dst_bc).c2rust_unnamed_4.c2rust_unnamed.u_buffer;
    if (*src_bc).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let mut src16: *const u16 = ((src
            .offset((vstart1 * (*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart1 as isize) as usize)
            << 1) as *mut u16;
        let mut dst16: *mut u16 = ((dst
            .offset((vstart2 * (*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart2 as isize) as usize)
            << 1) as *mut u16;
        row = vstart1;
        while row < vend1 {
            memcpy(
                dst16 as *mut core::ffi::c_void,
                src16 as *const core::ffi::c_void,
                ((hend1 - hstart1) as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
            );
            src16 = src16.offset((*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
            dst16 = dst16.offset((*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
            row += 1;
        }
        return;
    }
    src = src
        .offset((vstart1 * (*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
        .offset(hstart1 as isize);
    dst = dst
        .offset((vstart2 * (*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
        .offset(hstart2 as isize);
    row = vstart1;
    while row < vend1 {
        memcpy(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            (hend1 - hstart1) as usize,
        );
        src = src.offset((*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
        dst = dst.offset((*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
        row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_yv12_partial_coloc_copy_u_c"
)]
pub unsafe extern "C-unwind" fn aom_yv12_partial_coloc_copy_u_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    hstart: i32,
    hend: i32,
    vstart: i32,
    vend: i32,
) {
    aom_yv12_partial_copy_u_c(src_bc, hstart, hend, vstart, vend, dst_bc, hstart, vstart);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_yv12_partial_copy_v_c"
)]
pub unsafe extern "C-unwind" fn aom_yv12_partial_copy_v_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    hstart1: i32,
    hend1: i32,
    vstart1: i32,
    vend1: i32,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    hstart2: i32,
    vstart2: i32,
) {
    let mut row: i32 = 0;
    let mut src: *const u8 = (*src_bc).c2rust_unnamed_4.c2rust_unnamed.v_buffer;
    let mut dst: *mut u8 = (*dst_bc).c2rust_unnamed_4.c2rust_unnamed.v_buffer;
    if (*src_bc).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        let mut src16: *const u16 = ((src
            .offset((vstart1 * (*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart1 as isize) as usize)
            << 1) as *mut u16;
        let mut dst16: *mut u16 = ((dst
            .offset((vstart2 * (*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart2 as isize) as usize)
            << 1) as *mut u16;
        row = vstart1;
        while row < vend1 {
            memcpy(
                dst16 as *mut core::ffi::c_void,
                src16 as *const core::ffi::c_void,
                ((hend1 - hstart1) as usize).wrapping_mul(::core::mem::size_of::<u16>() as usize),
            );
            src16 = src16.offset((*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
            dst16 = dst16.offset((*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
            row += 1;
        }
        return;
    }
    src = src
        .offset((vstart1 * (*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
        .offset(hstart1 as isize);
    dst = dst
        .offset((vstart2 * (*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
        .offset(hstart2 as isize);
    row = vstart1;
    while row < vend1 {
        memcpy(
            dst as *mut core::ffi::c_void,
            src as *const core::ffi::c_void,
            (hend1 - hstart1) as usize,
        );
        src = src.offset((*src_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
        dst = dst.offset((*dst_bc).c2rust_unnamed_3.c2rust_unnamed.uv_stride as isize);
        row += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_yv12_partial_coloc_copy_v_c"
)]
pub unsafe extern "C-unwind" fn aom_yv12_partial_coloc_copy_v_c(
    src_bc: *const YV12_BUFFER_CONFIG,
    dst_bc: *mut YV12_BUFFER_CONFIG,
    hstart: i32,
    hend: i32,
    vstart: i32,
    vend: i32,
) {
    aom_yv12_partial_copy_v_c(src_bc, hstart, hend, vstart, vend, dst_bc, hstart, vstart);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_yv12_realloc_with_new_border_c"
)]
pub unsafe extern "C-unwind" fn aom_yv12_realloc_with_new_border_c(
    ybf: *mut YV12_BUFFER_CONFIG,
    new_border: i32,
    byte_alignment: i32,
    alloc_pyramid: bool,
    num_planes: i32,
) -> i32 {
    if !ybf.is_null() {
        if new_border == (*ybf).border {
            return 0;
        }
        let mut new_buf: YV12_BUFFER_CONFIG = yv12_buffer_config {
            c2rust_unnamed: yv12_buffer_config_widths {
                c2rust_unnamed: yv12_buffer_config_plane_widths {
                    y_width: 0,
                    uv_width: 0,
                },
            },
            c2rust_unnamed_0: yv12_buffer_config_heights {
                c2rust_unnamed: yv12_buffer_config_plane_heights {
                    y_height: 0,
                    uv_height: 0,
                },
            },
            c2rust_unnamed_1: yv12_buffer_config_crop_widths {
                c2rust_unnamed: yv12_buffer_config_plane_crop_widths {
                    y_crop_width: 0,
                    uv_crop_width: 0,
                },
            },
            c2rust_unnamed_2: yv12_buffer_config_crop_heights {
                c2rust_unnamed: yv12_buffer_config_plane_crop_heights {
                    y_crop_height: 0,
                    uv_crop_height: 0,
                },
            },
            c2rust_unnamed_3: yv12_buffer_config_strides {
                c2rust_unnamed: yv12_buffer_config_plane_strides {
                    y_stride: 0,
                    uv_stride: 0,
                },
            },
            c2rust_unnamed_4: yv12_buffer_config_buffers {
                c2rust_unnamed: yv12_buffer_config_plane_buffers {
                    y_buffer: 0 as *mut u8,
                    u_buffer: 0 as *mut u8,
                    v_buffer: 0 as *mut u8,
                },
            },
            use_external_reference_buffers: 0,
            store_buf_adr: [0 as *mut u8; 3],
            y_pyramid: 0 as *mut image_pyramid,
            corners: 0 as *mut corner_list,
            buffer_alloc: 0 as *mut u8,
            buffer_alloc_sz: 0,
            border: 0,
            frame_size: 0,
            subsampling_x: 0,
            subsampling_y: 0,
            bit_depth: 0,
            color_primaries: AOM_CICP_CP_RESERVED_0,
            transfer_characteristics: AOM_CICP_TC_RESERVED_0,
            matrix_coefficients: AOM_CICP_MC_IDENTITY,
            monochrome: 0,
            chroma_sample_position: AOM_CSP_UNKNOWN,
            color_range: AOM_CR_STUDIO_RANGE,
            render_width: 0,
            render_height: 0,
            corrupted: 0,
            flags: 0,
            metadata: 0 as *mut aom_metadata_array_t,
        };
        memset(
            &raw mut new_buf as *mut YV12_BUFFER_CONFIG as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<YV12_BUFFER_CONFIG>() as usize,
        );
        let error: i32 = aom_alloc_frame_buffer(
            &raw mut new_buf,
            (*ybf).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
            (*ybf).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
            (*ybf).subsampling_x,
            (*ybf).subsampling_y,
            (*ybf).flags & YV12_FLAG_HIGHBITDEPTH,
            new_border,
            byte_alignment,
            alloc_pyramid,
            0,
        ) as i32;
        if error != 0 {
            return error;
        }
        aom_yv12_copy_frame_c(ybf, &raw mut new_buf, num_planes);
        aom_free_frame_buffer(ybf);
        *ybf = new_buf;
        return 0;
    }
    return -2;
}
