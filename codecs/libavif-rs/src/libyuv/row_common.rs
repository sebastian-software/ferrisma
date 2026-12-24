/*
 *  Copyright 2011 The LibYuv Project Authors. All rights reserved.
 *
 *  Use of this source code is governed by a BSD-style license
 *  that can be found in the LICENSE file in the root of the source
 *  tree. An additional intellectual property rights grant can be found
 *  in the file PATENTS. All contributing project authors may
 *  be found in the AUTHORS file in the root of the source tree.
 */

// Mechanically translated from upstream/libavif/third_party/libyuv/source/row_common.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    fn memcpy(
        __dst: *mut core::ffi::c_void,
        __src: *const core::ffi::c_void,
        __n: usize,
    ) -> *mut core::ffi::c_void;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_CopyRow_C")]
pub unsafe extern "C" fn CopyRow_C(
    mut src: *const u8,
    mut dst: *mut u8,
    mut count: i32,
) {
    memcpy(
        dst as *mut core::ffi::c_void,
        src as *const core::ffi::c_void,
        count as usize,
    );
}
unsafe extern "C" fn HalfRow_C(
    mut src_uv: *const u8,
    mut src_uv_stride: isize,
    mut dst_uv: *mut u8,
    mut width: i32,
) {
    let mut x: i32 = 0;
    x = 0 as i32;
    while x < width {
        *dst_uv.offset(x as isize) = (*src_uv.offset(x as isize) as i32
            + *src_uv.offset((src_uv_stride + x as isize) as isize)
                as i32 + 1 as i32 >> 1 as i32)
            as u8;
        x += 1;
    }
}
unsafe extern "C" fn HalfRow_16_C(
    mut src_uv: *const u16,
    mut src_uv_stride: isize,
    mut dst_uv: *mut u16,
    mut width: i32,
) {
    let mut x: i32 = 0;
    x = 0 as i32;
    while x < width {
        *dst_uv.offset(x as isize) = (*src_uv.offset(x as isize) as i32
            + *src_uv.offset((src_uv_stride + x as isize) as isize)
                as i32 + 1 as i32 >> 1 as i32)
            as u16;
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_InterpolateRow_C")]
pub unsafe extern "C" fn InterpolateRow_C(
    mut dst_ptr: *mut u8,
    mut src_ptr: *const u8,
    mut src_stride: isize,
    mut width: i32,
    mut source_y_fraction: i32,
) {
    let mut y1_fraction: i32 = source_y_fraction;
    let mut y0_fraction: i32 = 256 as i32 - y1_fraction;
    let mut src_ptr1: *const u8 = src_ptr.offset(src_stride as isize);
    let mut x: i32 = 0;
    if y1_fraction == 0 as i32 {
        memcpy(
            dst_ptr as *mut core::ffi::c_void,
            src_ptr as *const core::ffi::c_void,
            width as usize,
        );
        return;
    }
    if y1_fraction == 128 as i32 {
        HalfRow_C(src_ptr, src_stride, dst_ptr, width);
        return;
    }
    x = 0 as i32;
    while x < width {
        *dst_ptr.offset(0 as i32 as isize) = (*src_ptr
            .offset(0 as i32 as isize) as i32 * y0_fraction
            + *src_ptr1.offset(0 as i32 as isize) as i32
                * y1_fraction + 128 as i32 >> 8 as i32)
            as u8;
        src_ptr = src_ptr.offset(1);
        src_ptr1 = src_ptr1.offset(1);
        dst_ptr = dst_ptr.offset(1);
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_InterpolateRow_16_C")]
pub unsafe extern "C" fn InterpolateRow_16_C(
    mut dst_ptr: *mut u16,
    mut src_ptr: *const u16,
    mut src_stride: isize,
    mut width: i32,
    mut source_y_fraction: i32,
) {
    let mut y1_fraction: i32 = source_y_fraction;
    let mut y0_fraction: i32 = 256 as i32 - y1_fraction;
    let mut src_ptr1: *const u16 = src_ptr.offset(src_stride as isize);
    let mut x: i32 = 0;
    if y1_fraction == 0 as i32 {
        memcpy(
            dst_ptr as *mut core::ffi::c_void,
            src_ptr as *const core::ffi::c_void,
            (width * 2 as i32) as usize,
        );
        return;
    }
    if y1_fraction == 128 as i32 {
        HalfRow_16_C(src_ptr, src_stride, dst_ptr, width);
        return;
    }
    x = 0 as i32;
    while x < width {
        *dst_ptr.offset(0 as i32 as isize) = (*src_ptr
            .offset(0 as i32 as isize) as i32 * y0_fraction
            + *src_ptr1.offset(0 as i32 as isize) as i32
                * y1_fraction + 128 as i32 >> 8 as i32)
            as u16;
        src_ptr = src_ptr.offset(1);
        src_ptr1 = src_ptr1.offset(1);
        dst_ptr = dst_ptr.offset(1);
        x += 1;
    }
}
