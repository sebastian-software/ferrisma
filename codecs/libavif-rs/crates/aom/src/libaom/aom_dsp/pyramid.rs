/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/pyramid.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::av1::common::resize::{
    av1_resize_plane, av1_resize_plane_to_half, should_resize_by_half,
};
use crate::platform::pthread_mutexattr_t;
use crate::types::*;
use libc::{memcpy, memset};

#[inline]
unsafe extern "C-unwind" fn get_msb(n: u32) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && !(n != 0 as u32) {
        crate::platform::ferrisma_assert_fail(
            b"n != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_ports/bitops.h\0" as *const u8 as *const core::ffi::c_char,
            43 as u32,
            (::core::mem::transmute::<[u8; 8], [core::ffi::c_char; 8]>(*b"get_msb\0")).as_ptr(),
        );
    } else {
    };
    return 31 ^ n.leading_zeros() as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_get_pyramid_alloc_size"
)]
pub unsafe extern "C-unwind" fn aom_get_pyramid_alloc_size(
    width: i32,
    height: i32,
    image_is_16bit: bool,
) -> usize {
    let msb: i32 = get_msb((if width < height { width } else { height }) as u32) as i32;
    let n_levels: i32 = if msb - 3 > 1 { msb - 3 } else { 1 };
    let mut alloc_size: usize = 0 as usize;
    alloc_size = alloc_size.wrapping_add(::core::mem::size_of::<ImagePyramid>() as usize);
    alloc_size = alloc_size.wrapping_add(
        (n_levels as usize).wrapping_mul(::core::mem::size_of::<PyramidLayer>() as usize),
    );
    let mut buffer_size: usize = 0 as usize;
    let first_px_offset: usize =
        (PYRAMID_PADDING + PYRAMID_ALIGNMENT - 1 & !(PYRAMID_ALIGNMENT - 1)) as usize;
    let extra_bytes: usize = first_px_offset.wrapping_sub(PYRAMID_PADDING as usize);
    buffer_size = buffer_size.wrapping_add(extra_bytes);
    let first_allocated_level: i32 = if image_is_16bit as i32 != 0 { 0 } else { 1 };
    let mut level: i32 = first_allocated_level;
    while level < n_levels {
        let level_width: i32 = width >> level;
        let level_height: i32 = height >> level;
        let padded_width: i32 = level_width + 2 * PYRAMID_PADDING;
        let padded_height: i32 = level_height + 2 * PYRAMID_PADDING;
        let level_stride: i32 = padded_width + PYRAMID_ALIGNMENT - 1 & !(PYRAMID_ALIGNMENT - 1);
        buffer_size = buffer_size.wrapping_add((level_stride * padded_height) as usize);
        level += 1;
    }
    alloc_size = alloc_size.wrapping_add(buffer_size);
    return alloc_size;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_alloc_pyramid")]
pub unsafe extern "C-unwind" fn aom_alloc_pyramid(
    width: i32,
    height: i32,
    image_is_16bit: bool,
) -> *mut ImagePyramid {
    let msb: i32 = get_msb((if width < height { width } else { height }) as u32) as i32;
    let n_levels: i32 = if msb - 3 > 1 { msb - 3 } else { 1 };
    let pyr: *mut ImagePyramid =
        aom_calloc(1 as usize, ::core::mem::size_of::<ImagePyramid>() as usize)
            as *mut ImagePyramid;
    if pyr.is_null() {
        return 0 as *mut ImagePyramid;
    }
    (*pyr).layers = aom_calloc(
        n_levels as usize,
        ::core::mem::size_of::<PyramidLayer>() as usize,
    ) as *mut PyramidLayer;
    if ((*pyr).layers).is_null() {
        aom_free(pyr as *mut core::ffi::c_void);
        return 0 as *mut ImagePyramid;
    }
    (*pyr).max_levels = n_levels;
    (*pyr).filled_levels = 0;
    let mut buffer_size: usize = 0 as usize;
    let layer_offsets: *mut usize =
        aom_calloc(n_levels as usize, ::core::mem::size_of::<usize>() as usize) as *mut usize;
    if layer_offsets.is_null() {
        aom_free((*pyr).layers as *mut core::ffi::c_void);
        aom_free(pyr as *mut core::ffi::c_void);
        return 0 as *mut ImagePyramid;
    }
    let first_px_offset: usize =
        (PYRAMID_PADDING + PYRAMID_ALIGNMENT - 1 & !(PYRAMID_ALIGNMENT - 1)) as usize;
    let extra_bytes: usize = first_px_offset.wrapping_sub(PYRAMID_PADDING as usize);
    buffer_size = buffer_size.wrapping_add(extra_bytes);
    let first_allocated_level: i32 = if image_is_16bit as i32 != 0 { 0 } else { 1 };
    let mut level: i32 = first_allocated_level;
    while level < n_levels {
        let layer: *mut PyramidLayer =
            &raw mut *((*pyr).layers).offset(level as isize) as *mut PyramidLayer;
        let level_width: i32 = width >> level;
        let level_height: i32 = height >> level;
        let padded_width: i32 = level_width + 2 * PYRAMID_PADDING;
        let padded_height: i32 = level_height + 2 * PYRAMID_PADDING;
        let level_stride: i32 = padded_width + PYRAMID_ALIGNMENT - 1 & !(PYRAMID_ALIGNMENT - 1);
        let level_alloc_start: usize = buffer_size;
        let level_start: usize = level_alloc_start
            .wrapping_add((PYRAMID_PADDING * level_stride) as usize)
            .wrapping_add(PYRAMID_PADDING as usize);
        buffer_size = buffer_size.wrapping_add((level_stride * padded_height) as usize);
        *layer_offsets.offset(level as isize) = level_start;
        (*layer).width = level_width;
        (*layer).height = level_height;
        (*layer).stride = level_stride;
        level += 1;
    }
    (*pyr).buffer_alloc = aom_memalign(
        PYRAMID_ALIGNMENT as usize,
        buffer_size.wrapping_mul(::core::mem::size_of::<u8>() as usize),
    ) as *mut u8;
    if ((*pyr).buffer_alloc).is_null() {
        aom_free((*pyr).layers as *mut core::ffi::c_void);
        aom_free(pyr as *mut core::ffi::c_void);
        aom_free(layer_offsets as *mut core::ffi::c_void);
        return 0 as *mut ImagePyramid;
    }
    let mut level_0: i32 = first_allocated_level;
    while level_0 < n_levels {
        let layer_0: *mut PyramidLayer =
            &raw mut *((*pyr).layers).offset(level_0 as isize) as *mut PyramidLayer;
        (*layer_0).buffer =
            ((*pyr).buffer_alloc).offset(*layer_offsets.offset(level_0 as isize) as isize);
        level_0 += 1;
    }
    crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
        &raw mut (*pyr).mutex,
        0 as *const pthread_mutexattr_t,
    ));
    aom_free(layer_offsets as *mut core::ffi::c_void);
    return pyr;
}
#[inline]
unsafe extern "C-unwind" fn fill_border(img_buf: *mut u8, width: i32, height: i32, stride: i32) {
    let mut row: i32 = 0;
    while row < height {
        let row_start: *mut u8 = &raw mut *img_buf.offset((row * stride) as isize) as *mut u8;
        let left_pixel: u8 = *row_start.offset(0);
        memset(
            row_start.offset(-(PYRAMID_PADDING as isize)) as *mut core::ffi::c_void,
            left_pixel as i32,
            PYRAMID_PADDING as usize,
        );
        let right_pixel: u8 = *row_start.offset((width - 1) as isize);
        memset(
            row_start.offset(width as isize) as *mut core::ffi::c_void,
            right_pixel as i32,
            PYRAMID_PADDING as usize,
        );
        row += 1;
    }
    let mut row_0: i32 = -PYRAMID_PADDING;
    while row_0 < 0 {
        let row_start_0: *mut u8 = &raw mut *img_buf.offset((row_0 * stride) as isize) as *mut u8;
        memcpy(
            row_start_0.offset(-(PYRAMID_PADDING as isize)) as *mut core::ffi::c_void,
            img_buf.offset(-(PYRAMID_PADDING as isize)) as *const core::ffi::c_void,
            (width + 2 * PYRAMID_PADDING) as usize,
        );
        row_0 += 1;
    }
    let last_row_start: *mut u8 =
        &raw mut *img_buf.offset(((height - 1) * stride) as isize) as *mut u8;
    let mut row_1: i32 = height;
    while row_1 < height + PYRAMID_PADDING {
        let row_start_1: *mut u8 = &raw mut *img_buf.offset((row_1 * stride) as isize) as *mut u8;
        memcpy(
            row_start_1.offset(-(PYRAMID_PADDING as isize)) as *mut core::ffi::c_void,
            last_row_start.offset(-(PYRAMID_PADDING as isize)) as *const core::ffi::c_void,
            (width + 2 * PYRAMID_PADDING) as usize,
        );
        row_1 += 1;
    }
}
#[inline]
unsafe extern "C-unwind" fn fill_pyramid(
    frame: *const YV12_BUFFER_CONFIG,
    bit_depth: i32,
    n_levels: i32,
    frame_pyr: *mut ImagePyramid,
) -> i32 {
    let mut already_filled_levels: i32 = (*frame_pyr).filled_levels;
    if cfg!(debug_assertions) as i32 != 0 && !(n_levels <= (*frame_pyr).max_levels) {
        crate::platform::ferrisma_assert_fail(
            b"n_levels <= frame_pyr->max_levels\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/pyramid.c\0" as *const u8 as *const core::ffi::c_char,
            262 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"fill_pyramid\0"))
                .as_ptr(),
        );
    } else {
    };
    if already_filled_levels >= n_levels {
        return n_levels;
    }
    let frame_width: i32 = (*frame).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let frame_height: i32 = (*frame).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let frame_stride: i32 = (*frame).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    if cfg!(debug_assertions) as i32 != 0 && !(frame_width >> n_levels >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"(frame_width >> n_levels) >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/pyramid.c\0" as *const u8 as *const core::ffi::c_char,
            271 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"fill_pyramid\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(frame_height >> n_levels >= 0) {
        crate::platform::ferrisma_assert_fail(
            b"(frame_height >> n_levels) >= 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/pyramid.c\0" as *const u8 as *const core::ffi::c_char,
            272 as u32,
            (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(*b"fill_pyramid\0"))
                .as_ptr(),
        );
    } else {
    };
    if already_filled_levels == 0 {
        let first_layer: *mut PyramidLayer =
            &raw mut *((*frame_pyr).layers).offset(0) as *mut PyramidLayer;
        if (*frame).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
            if cfg!(debug_assertions) as i32 != 0 && !((*first_layer).width == frame_width) {
                crate::platform::ferrisma_assert_fail(
                    b"first_layer->width == frame_width\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/pyramid.c\0" as *const u8 as *const core::ffi::c_char,
                    279 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"fill_pyramid\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if cfg!(debug_assertions) as i32 != 0 && !((*first_layer).height == frame_height) {
                crate::platform::ferrisma_assert_fail(
                    b"first_layer->height == frame_height\0" as *const u8
                        as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/pyramid.c\0" as *const u8 as *const core::ffi::c_char,
                    280 as u32,
                    (::core::mem::transmute::<[u8; 13], [core::ffi::c_char; 13]>(
                        *b"fill_pyramid\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            let frame_buffer: *mut u16 =
                (((*frame).c2rust_unnamed_4.c2rust_unnamed.y_buffer as usize) << 1) as *mut u16;
            let pyr_buffer: *mut u8 = (*first_layer).buffer;
            let pyr_stride: i32 = (*first_layer).stride;
            let mut y: i32 = 0;
            while y < frame_height {
                let frame_row: *mut u16 = frame_buffer.offset((y * frame_stride) as isize);
                let pyr_row: *mut u8 = pyr_buffer.offset((y * pyr_stride) as isize);
                let mut x: i32 = 0;
                while x < frame_width {
                    *pyr_row.offset(x as isize) =
                        (*frame_row.offset(x as isize) as i32 >> bit_depth - 8) as u8;
                    x += 1;
                }
                y += 1;
            }
            fill_border(pyr_buffer, frame_width, frame_height, pyr_stride);
        } else {
            (*first_layer).buffer = (*frame).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
            (*first_layer).width = frame_width;
            (*first_layer).height = frame_height;
            (*first_layer).stride = frame_stride;
        }
        already_filled_levels = 1;
    }
    let mut level: i32 = already_filled_levels;
    while level < n_levels {
        let mut mem_status: bool = 0 != 0;
        let prev_layer: *mut PyramidLayer =
            &raw mut *((*frame_pyr).layers).offset((level - 1) as isize) as *mut PyramidLayer;
        let prev_buffer: *mut u8 = (*prev_layer).buffer;
        let prev_stride: i32 = (*prev_layer).stride;
        let this_layer: *mut PyramidLayer =
            &raw mut *((*frame_pyr).layers).offset(level as isize) as *mut PyramidLayer;
        let this_buffer: *mut u8 = (*this_layer).buffer;
        let this_width: i32 = (*this_layer).width;
        let this_height: i32 = (*this_layer).height;
        let this_stride: i32 = (*this_layer).stride;
        let input_layer_width: i32 = this_width << 1;
        let input_layer_height: i32 = this_height << 1;
        if should_resize_by_half(
            input_layer_height,
            input_layer_width,
            this_height,
            this_width,
        ) {
            if cfg!(debug_assertions) as i32 != 0
                && !(input_layer_height % 2 == 0 && input_layer_width % 2 == 0)
            {
                crate::platform::ferrisma_assert_fail(
                    b"input_layer_height % 2 == 0 && input_layer_width % 2 == 0 && \"Input width or height cannot be odd.\"\0"
                        as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/aom_dsp/pyramid.c\0" as *const u8
                        as *const core::ffi::c_char,
                    346 as u32,
                    (::core::mem::transmute::<
                        [u8; 13],
                        [core::ffi::c_char; 13],
                    >(*b"fill_pyramid\0"))
                        .as_ptr(),
                );
            } else {
            };
            mem_status = av1_resize_plane_to_half(
                prev_buffer,
                input_layer_height,
                input_layer_width,
                prev_stride,
                this_buffer,
                this_height,
                this_width,
                this_stride,
            );
        } else {
            mem_status = av1_resize_plane(
                prev_buffer,
                input_layer_height,
                input_layer_width,
                prev_stride,
                this_buffer,
                this_height,
                this_width,
                this_stride,
            );
        }
        if !mem_status {
            (*frame_pyr).filled_levels = n_levels;
            return -1;
        }
        fill_border(this_buffer, this_width, this_height, this_stride);
        level += 1;
    }
    (*frame_pyr).filled_levels = n_levels;
    return n_levels;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_compute_pyramid")]
pub unsafe extern "C-unwind" fn aom_compute_pyramid(
    frame: *const YV12_BUFFER_CONFIG,
    bit_depth: i32,
    mut n_levels: i32,
    pyr: *mut ImagePyramid,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && pyr.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"pyr\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/pyramid.c\0" as *const u8 as *const core::ffi::c_char,
            385 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"aom_compute_pyramid\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(&raw mut (*pyr).mutex));
    n_levels = if n_levels < (*pyr).max_levels {
        n_levels
    } else {
        (*pyr).max_levels
    };
    let mut result: i32 = n_levels;
    if (*pyr).filled_levels < n_levels {
        result = fill_pyramid(frame, bit_depth, n_levels, pyr);
    }
    if cfg!(debug_assertions) as i32 != 0 && !(!(result >= 0) || (*pyr).filled_levels >= n_levels) {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(result >= 0, pyr->filled_levels >= n_levels)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/pyramid.c\0" as *const u8 as *const core::ffi::c_char,
            405 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"aom_compute_pyramid\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(&raw mut (*pyr).mutex));
    return result;
}
#[cfg_attr(all(debug_assertions, feature = "c-abi"), no_mangle)]
#[cfg_attr(
    all(debug_assertions, not(feature = "c-abi")),
    export_name = "ferrisma_aom_is_pyramid_valid"
)]
pub unsafe extern "C-unwind" fn aom_is_pyramid_valid(
    pyr: *mut ImagePyramid,
    n_levels: i32,
) -> bool {
    if cfg!(debug_assertions) as i32 != 0 && pyr.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"pyr\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/pyramid.c\0" as *const u8 as *const core::ffi::c_char,
            425 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_is_pyramid_valid\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(&raw mut (*pyr).mutex));
    let result: bool = (*pyr).filled_levels >= n_levels;
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(&raw mut (*pyr).mutex));
    return result;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_invalidate_pyramid"
)]
pub unsafe extern "C-unwind" fn aom_invalidate_pyramid(pyr: *mut ImagePyramid) {
    if !pyr.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(&raw mut (*pyr).mutex));
        (*pyr).filled_levels = 0;
        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(&raw mut (*pyr).mutex));
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_free_pyramid")]
pub unsafe extern "C-unwind" fn aom_free_pyramid(pyr: *mut ImagePyramid) {
    if !pyr.is_null() {
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(&raw mut (*pyr).mutex));
        aom_free((*pyr).buffer_alloc as *mut core::ffi::c_void);
        aom_free((*pyr).layers as *mut core::ffi::c_void);
        aom_free(pyr as *mut core::ffi::c_void);
    }
}
