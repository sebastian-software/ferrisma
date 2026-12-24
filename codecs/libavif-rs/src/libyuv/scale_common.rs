/*
 *  Copyright 2013 The LibYuv Project Authors. All rights reserved.
 *
 *  Use of this source code is governed by a BSD-style license
 *  that can be found in the LICENSE file in the root of the source
 *  tree. An additional intellectual property rights grant can be found
 *  in the file PATENTS. All contributing project authors may
 *  be found in the AUTHORS file in the root of the source tree.
 */

// Mechanically translated from upstream/libavif/third_party/libyuv/source/scale_common.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_InterpolateRow_C")]
    fn InterpolateRow_C(
        dst_ptr: *mut u8,
        src_ptr: *const u8,
        src_stride: isize,
        width: i32,
        source_y_fraction: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_InterpolateRow_16_C")]
    fn InterpolateRow_16_C(
        dst_ptr: *mut u16,
        src_ptr: *const u16,
        src_stride: isize,
        width: i32,
        source_y_fraction: i32,
    );
}
pub type FilterMode = u32;
pub const kFilterBox: FilterMode = 3;
pub const kFilterBilinear: FilterMode = 2;
pub const kFilterLinear: FilterMode = 1;
pub const kFilterNone: FilterMode = 0;
#[inline]
unsafe extern "C" fn Abs(mut v: i32) -> i32 {
    return if v >= 0 as i32 { v } else { -v };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleRowUp2_Linear_C")]
pub unsafe extern "C" fn ScaleRowUp2_Linear_C(
    mut src_ptr: *const u8,
    mut dst_ptr: *mut u8,
    mut dst_width: i32,
) {
    let mut src_width: i32 = dst_width >> 1 as i32;
    let mut x: i32 = 0;
    x = 0 as i32;
    while x < src_width {
        *dst_ptr.offset((2 as i32 * x + 0 as i32) as isize) = (*src_ptr
            .offset((x + 0 as i32) as isize) as i32
            * 3 as i32
            + *src_ptr.offset((x + 1 as i32) as isize) as i32
                * 1 as i32 + 2 as i32 >> 2 as i32)
            as u8;
        *dst_ptr.offset((2 as i32 * x + 1 as i32) as isize) = (*src_ptr
            .offset((x + 0 as i32) as isize) as i32
            * 1 as i32
            + *src_ptr.offset((x + 1 as i32) as isize) as i32
                * 3 as i32 + 2 as i32 >> 2 as i32)
            as u8;
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleRowUp2_Bilinear_C")]
pub unsafe extern "C" fn ScaleRowUp2_Bilinear_C(
    mut src_ptr: *const u8,
    mut src_stride: isize,
    mut dst_ptr: *mut u8,
    mut dst_stride: isize,
    mut dst_width: i32,
) {
    let mut s: *const u8 = src_ptr;
    let mut t: *const u8 = src_ptr.offset(src_stride as isize);
    let mut d: *mut u8 = dst_ptr;
    let mut e: *mut u8 = dst_ptr.offset(dst_stride as isize);
    let mut src_width: i32 = dst_width >> 1 as i32;
    let mut x: i32 = 0;
    x = 0 as i32;
    while x < src_width {
        *d.offset((2 as i32 * x + 0 as i32) as isize) = (*s
            .offset((x + 0 as i32) as isize) as i32
            * 9 as i32
            + *s.offset((x + 1 as i32) as isize) as i32
                * 3 as i32
            + *t.offset((x + 0 as i32) as isize) as i32
                * 3 as i32
            + *t.offset((x + 1 as i32) as isize) as i32
                * 1 as i32 + 8 as i32 >> 4 as i32)
            as u8;
        *d.offset((2 as i32 * x + 1 as i32) as isize) = (*s
            .offset((x + 0 as i32) as isize) as i32
            * 3 as i32
            + *s.offset((x + 1 as i32) as isize) as i32
                * 9 as i32
            + *t.offset((x + 0 as i32) as isize) as i32
                * 1 as i32
            + *t.offset((x + 1 as i32) as isize) as i32
                * 3 as i32 + 8 as i32 >> 4 as i32)
            as u8;
        *e.offset((2 as i32 * x + 0 as i32) as isize) = (*s
            .offset((x + 0 as i32) as isize) as i32
            * 3 as i32
            + *s.offset((x + 1 as i32) as isize) as i32
                * 1 as i32
            + *t.offset((x + 0 as i32) as isize) as i32
                * 9 as i32
            + *t.offset((x + 1 as i32) as isize) as i32
                * 3 as i32 + 8 as i32 >> 4 as i32)
            as u8;
        *e.offset((2 as i32 * x + 1 as i32) as isize) = (*s
            .offset((x + 0 as i32) as isize) as i32
            * 1 as i32
            + *s.offset((x + 1 as i32) as isize) as i32
                * 3 as i32
            + *t.offset((x + 0 as i32) as isize) as i32
                * 3 as i32
            + *t.offset((x + 1 as i32) as isize) as i32
                * 9 as i32 + 8 as i32 >> 4 as i32)
            as u8;
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleRowUp2_Linear_16_C")]
pub unsafe extern "C" fn ScaleRowUp2_Linear_16_C(
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
    mut dst_width: i32,
) {
    let mut src_width: i32 = dst_width >> 1 as i32;
    let mut x: i32 = 0;
    x = 0 as i32;
    while x < src_width {
        *dst_ptr.offset((2 as i32 * x + 0 as i32) as isize) = (*src_ptr
            .offset((x + 0 as i32) as isize) as i32
            * 3 as i32
            + *src_ptr.offset((x + 1 as i32) as isize) as i32
                * 1 as i32 + 2 as i32 >> 2 as i32)
            as u16;
        *dst_ptr.offset((2 as i32 * x + 1 as i32) as isize) = (*src_ptr
            .offset((x + 0 as i32) as isize) as i32
            * 1 as i32
            + *src_ptr.offset((x + 1 as i32) as isize) as i32
                * 3 as i32 + 2 as i32 >> 2 as i32)
            as u16;
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleRowUp2_Bilinear_16_C")]
pub unsafe extern "C" fn ScaleRowUp2_Bilinear_16_C(
    mut src_ptr: *const u16,
    mut src_stride: isize,
    mut dst_ptr: *mut u16,
    mut dst_stride: isize,
    mut dst_width: i32,
) {
    let mut s: *const u16 = src_ptr;
    let mut t: *const u16 = src_ptr.offset(src_stride as isize);
    let mut d: *mut u16 = dst_ptr;
    let mut e: *mut u16 = dst_ptr.offset(dst_stride as isize);
    let mut src_width: i32 = dst_width >> 1 as i32;
    let mut x: i32 = 0;
    x = 0 as i32;
    while x < src_width {
        *d.offset((2 as i32 * x + 0 as i32) as isize) = (*s
            .offset((x + 0 as i32) as isize) as i32
            * 9 as i32
            + *s.offset((x + 1 as i32) as isize) as i32
                * 3 as i32
            + *t.offset((x + 0 as i32) as isize) as i32
                * 3 as i32
            + *t.offset((x + 1 as i32) as isize) as i32
                * 1 as i32 + 8 as i32 >> 4 as i32)
            as u16;
        *d.offset((2 as i32 * x + 1 as i32) as isize) = (*s
            .offset((x + 0 as i32) as isize) as i32
            * 3 as i32
            + *s.offset((x + 1 as i32) as isize) as i32
                * 9 as i32
            + *t.offset((x + 0 as i32) as isize) as i32
                * 1 as i32
            + *t.offset((x + 1 as i32) as isize) as i32
                * 3 as i32 + 8 as i32 >> 4 as i32)
            as u16;
        *e.offset((2 as i32 * x + 0 as i32) as isize) = (*s
            .offset((x + 0 as i32) as isize) as i32
            * 3 as i32
            + *s.offset((x + 1 as i32) as isize) as i32
                * 1 as i32
            + *t.offset((x + 0 as i32) as isize) as i32
                * 9 as i32
            + *t.offset((x + 1 as i32) as isize) as i32
                * 3 as i32 + 8 as i32 >> 4 as i32)
            as u16;
        *e.offset((2 as i32 * x + 1 as i32) as isize) = (*s
            .offset((x + 0 as i32) as isize) as i32
            * 1 as i32
            + *s.offset((x + 1 as i32) as isize) as i32
                * 3 as i32
            + *t.offset((x + 0 as i32) as isize) as i32
                * 3 as i32
            + *t.offset((x + 1 as i32) as isize) as i32
                * 9 as i32 + 8 as i32 >> 4 as i32)
            as u16;
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleCols_C")]
pub unsafe extern "C" fn ScaleCols_C(
    mut dst_ptr: *mut u8,
    mut src_ptr: *const u8,
    mut dst_width: i32,
    mut x: i32,
    mut dx: i32,
) {
    let mut j: i32 = 0;
    j = 0 as i32;
    while j < dst_width - 1 as i32 {
        *dst_ptr.offset(0 as i32 as isize) = *src_ptr
            .offset((x >> 16 as i32) as isize);
        x += dx;
        *dst_ptr.offset(1 as i32 as isize) = *src_ptr
            .offset((x >> 16 as i32) as isize);
        x += dx;
        dst_ptr = dst_ptr.offset(2 as i32 as isize);
        j += 2 as i32;
    }
    if dst_width & 1 as i32 != 0 {
        *dst_ptr.offset(0 as i32 as isize) = *src_ptr
            .offset((x >> 16 as i32) as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleCols_16_C")]
pub unsafe extern "C" fn ScaleCols_16_C(
    mut dst_ptr: *mut u16,
    mut src_ptr: *const u16,
    mut dst_width: i32,
    mut x: i32,
    mut dx: i32,
) {
    let mut j: i32 = 0;
    j = 0 as i32;
    while j < dst_width - 1 as i32 {
        *dst_ptr.offset(0 as i32 as isize) = *src_ptr
            .offset((x >> 16 as i32) as isize);
        x += dx;
        *dst_ptr.offset(1 as i32 as isize) = *src_ptr
            .offset((x >> 16 as i32) as isize);
        x += dx;
        dst_ptr = dst_ptr.offset(2 as i32 as isize);
        j += 2 as i32;
    }
    if dst_width & 1 as i32 != 0 {
        *dst_ptr.offset(0 as i32 as isize) = *src_ptr
            .offset((x >> 16 as i32) as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleColsUp2_C")]
pub unsafe extern "C" fn ScaleColsUp2_C(
    mut dst_ptr: *mut u8,
    mut src_ptr: *const u8,
    mut dst_width: i32,
    mut x: i32,
    mut dx: i32,
) {
    let mut j: i32 = 0;
    j = 0 as i32;
    while j < dst_width - 1 as i32 {
        let ref mut fresh0 = *dst_ptr.offset(0 as i32 as isize);
        *fresh0 = *src_ptr.offset(0 as i32 as isize);
        *dst_ptr.offset(1 as i32 as isize) = *fresh0;
        src_ptr = src_ptr.offset(1 as i32 as isize);
        dst_ptr = dst_ptr.offset(2 as i32 as isize);
        j += 2 as i32;
    }
    if dst_width & 1 as i32 != 0 {
        *dst_ptr.offset(0 as i32 as isize) = *src_ptr
            .offset(0 as i32 as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleColsUp2_16_C")]
pub unsafe extern "C" fn ScaleColsUp2_16_C(
    mut dst_ptr: *mut u16,
    mut src_ptr: *const u16,
    mut dst_width: i32,
    mut x: i32,
    mut dx: i32,
) {
    let mut j: i32 = 0;
    j = 0 as i32;
    while j < dst_width - 1 as i32 {
        let ref mut fresh1 = *dst_ptr.offset(0 as i32 as isize);
        *fresh1 = *src_ptr.offset(0 as i32 as isize);
        *dst_ptr.offset(1 as i32 as isize) = *fresh1;
        src_ptr = src_ptr.offset(1 as i32 as isize);
        dst_ptr = dst_ptr.offset(2 as i32 as isize);
        j += 2 as i32;
    }
    if dst_width & 1 as i32 != 0 {
        *dst_ptr.offset(0 as i32 as isize) = *src_ptr
            .offset(0 as i32 as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleFilterCols_C")]
pub unsafe extern "C" fn ScaleFilterCols_C(
    mut dst_ptr: *mut u8,
    mut src_ptr: *const u8,
    mut dst_width: i32,
    mut x: i32,
    mut dx: i32,
) {
    let mut j: i32 = 0;
    j = 0 as i32;
    while j < dst_width - 1 as i32 {
        let mut xi: i32 = x >> 16 as i32;
        let mut a: i32 = *src_ptr.offset(xi as isize) as i32;
        let mut b: i32 = *src_ptr
            .offset((xi + 1 as i32) as isize) as i32;
        *dst_ptr.offset(0 as i32 as isize) = (a
            + ((x & 0xffff as i32) * (b - a) + 0x8000 as i32
                >> 16 as i32)) as u8;
        x += dx;
        xi = x >> 16 as i32;
        a = *src_ptr.offset(xi as isize) as i32;
        b = *src_ptr.offset((xi + 1 as i32) as isize) as i32;
        *dst_ptr.offset(1 as i32 as isize) = (a
            + ((x & 0xffff as i32) * (b - a) + 0x8000 as i32
                >> 16 as i32)) as u8;
        x += dx;
        dst_ptr = dst_ptr.offset(2 as i32 as isize);
        j += 2 as i32;
    }
    if dst_width & 1 as i32 != 0 {
        let mut xi_0: i32 = x >> 16 as i32;
        let mut a_0: i32 = *src_ptr.offset(xi_0 as isize)
            as i32;
        let mut b_0: i32 = *src_ptr
            .offset((xi_0 + 1 as i32) as isize) as i32;
        *dst_ptr.offset(0 as i32 as isize) = (a_0
            + ((x & 0xffff as i32) * (b_0 - a_0)
                + 0x8000 as i32 >> 16 as i32)) as u8;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleFilterCols64_C")]
pub unsafe extern "C" fn ScaleFilterCols64_C(
    mut dst_ptr: *mut u8,
    mut src_ptr: *const u8,
    mut dst_width: i32,
    mut x32: i32,
    mut dx: i32,
) {
    let mut x: i64 = x32 as i64;
    let mut j: i32 = 0;
    j = 0 as i32;
    while j < dst_width - 1 as i32 {
        let mut xi: i64 = x >> 16 as i32;
        let mut a: i32 = *src_ptr.offset(xi as isize) as i32;
        let mut b: i32 = *src_ptr.offset((xi + 1 as i64) as isize)
            as i32;
        *dst_ptr.offset(0 as i32 as isize) = (a
            + ((x & 0xffff as i64) as i32 * (b - a)
                + 0x8000 as i32 >> 16 as i32)) as u8;
        x += dx as i64;
        xi = x >> 16 as i32;
        a = *src_ptr.offset(xi as isize) as i32;
        b = *src_ptr.offset((xi + 1 as i64) as isize) as i32;
        *dst_ptr.offset(1 as i32 as isize) = (a
            + ((x & 0xffff as i64) as i32 * (b - a)
                + 0x8000 as i32 >> 16 as i32)) as u8;
        x += dx as i64;
        dst_ptr = dst_ptr.offset(2 as i32 as isize);
        j += 2 as i32;
    }
    if dst_width & 1 as i32 != 0 {
        let mut xi_0: i64 = x >> 16 as i32;
        let mut a_0: i32 = *src_ptr.offset(xi_0 as isize)
            as i32;
        let mut b_0: i32 = *src_ptr.offset((xi_0 + 1 as i64) as isize)
            as i32;
        *dst_ptr.offset(0 as i32 as isize) = (a_0
            + ((x & 0xffff as i64) as i32 * (b_0 - a_0)
                + 0x8000 as i32 >> 16 as i32)) as u8;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleFilterCols_16_C")]
pub unsafe extern "C" fn ScaleFilterCols_16_C(
    mut dst_ptr: *mut u16,
    mut src_ptr: *const u16,
    mut dst_width: i32,
    mut x: i32,
    mut dx: i32,
) {
    let mut j: i32 = 0;
    j = 0 as i32;
    while j < dst_width - 1 as i32 {
        let mut xi: i32 = x >> 16 as i32;
        let mut a: i32 = *src_ptr.offset(xi as isize) as i32;
        let mut b: i32 = *src_ptr
            .offset((xi + 1 as i32) as isize) as i32;
        *dst_ptr.offset(0 as i32 as isize) = (a
            + ((x & 0xffff as i32) as i64
                * (b as i64 - a as i64) + 0x8000 as i64
                >> 16 as i32) as i32) as u16;
        x += dx;
        xi = x >> 16 as i32;
        a = *src_ptr.offset(xi as isize) as i32;
        b = *src_ptr.offset((xi + 1 as i32) as isize) as i32;
        *dst_ptr.offset(1 as i32 as isize) = (a
            + ((x & 0xffff as i32) as i64
                * (b as i64 - a as i64) + 0x8000 as i64
                >> 16 as i32) as i32) as u16;
        x += dx;
        dst_ptr = dst_ptr.offset(2 as i32 as isize);
        j += 2 as i32;
    }
    if dst_width & 1 as i32 != 0 {
        let mut xi_0: i32 = x >> 16 as i32;
        let mut a_0: i32 = *src_ptr.offset(xi_0 as isize)
            as i32;
        let mut b_0: i32 = *src_ptr
            .offset((xi_0 + 1 as i32) as isize) as i32;
        *dst_ptr.offset(0 as i32 as isize) = (a_0
            + ((x & 0xffff as i32) as i64
                * (b_0 as i64 - a_0 as i64) + 0x8000 as i64
                >> 16 as i32) as i32) as u16;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleFilterCols64_16_C")]
pub unsafe extern "C" fn ScaleFilterCols64_16_C(
    mut dst_ptr: *mut u16,
    mut src_ptr: *const u16,
    mut dst_width: i32,
    mut x32: i32,
    mut dx: i32,
) {
    let mut x: i64 = x32 as i64;
    let mut j: i32 = 0;
    j = 0 as i32;
    while j < dst_width - 1 as i32 {
        let mut xi: i64 = x >> 16 as i32;
        let mut a: i32 = *src_ptr.offset(xi as isize) as i32;
        let mut b: i32 = *src_ptr.offset((xi + 1 as i64) as isize)
            as i32;
        *dst_ptr.offset(0 as i32 as isize) = (a
            + ((x & 0xffff as i64) * (b as i64 - a as i64)
                + 0x8000 as i64 >> 16 as i32) as i32)
            as u16;
        x += dx as i64;
        xi = x >> 16 as i32;
        a = *src_ptr.offset(xi as isize) as i32;
        b = *src_ptr.offset((xi + 1 as i64) as isize) as i32;
        *dst_ptr.offset(1 as i32 as isize) = (a
            + ((x & 0xffff as i64) * (b as i64 - a as i64)
                + 0x8000 as i64 >> 16 as i32) as i32)
            as u16;
        x += dx as i64;
        dst_ptr = dst_ptr.offset(2 as i32 as isize);
        j += 2 as i32;
    }
    if dst_width & 1 as i32 != 0 {
        let mut xi_0: i64 = x >> 16 as i32;
        let mut a_0: i32 = *src_ptr.offset(xi_0 as isize)
            as i32;
        let mut b_0: i32 = *src_ptr.offset((xi_0 + 1 as i64) as isize)
            as i32;
        *dst_ptr.offset(0 as i32 as isize) = (a_0
            + ((x & 0xffff as i64) * (b_0 as i64 - a_0 as i64)
                + 0x8000 as i64 >> 16 as i32) as i32)
            as u16;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleAddRow_C")]
pub unsafe extern "C" fn ScaleAddRow_C(
    mut src_ptr: *const u8,
    mut dst_ptr: *mut u16,
    mut src_width: i32,
) {
    let mut x: i32 = 0;
    x = 0 as i32;
    while x < src_width - 1 as i32 {
        let ref mut fresh2 = *dst_ptr.offset(0 as i32 as isize);
        *fresh2 = (*fresh2 as i32
            + *src_ptr.offset(0 as i32 as isize) as i32)
            as u16;
        let ref mut fresh3 = *dst_ptr.offset(1 as i32 as isize);
        *fresh3 = (*fresh3 as i32
            + *src_ptr.offset(1 as i32 as isize) as i32)
            as u16;
        src_ptr = src_ptr.offset(2 as i32 as isize);
        dst_ptr = dst_ptr.offset(2 as i32 as isize);
        x += 2 as i32;
    }
    if src_width & 1 as i32 != 0 {
        let ref mut fresh4 = *dst_ptr.offset(0 as i32 as isize);
        *fresh4 = (*fresh4 as i32
            + *src_ptr.offset(0 as i32 as isize) as i32)
            as u16;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleAddRow_16_C")]
pub unsafe extern "C" fn ScaleAddRow_16_C(
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u32,
    mut src_width: i32,
) {
    let mut x: i32 = 0;
    x = 0 as i32;
    while x < src_width - 1 as i32 {
        let ref mut fresh5 = *dst_ptr.offset(0 as i32 as isize);
        *fresh5 = (*fresh5)
            .wrapping_add(*src_ptr.offset(0 as i32 as isize) as u32);
        let ref mut fresh6 = *dst_ptr.offset(1 as i32 as isize);
        *fresh6 = (*fresh6)
            .wrapping_add(*src_ptr.offset(1 as i32 as isize) as u32);
        src_ptr = src_ptr.offset(2 as i32 as isize);
        dst_ptr = dst_ptr.offset(2 as i32 as isize);
        x += 2 as i32;
    }
    if src_width & 1 as i32 != 0 {
        let ref mut fresh7 = *dst_ptr.offset(0 as i32 as isize);
        *fresh7 = (*fresh7)
            .wrapping_add(*src_ptr.offset(0 as i32 as isize) as u32);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScalePlaneVertical")]
pub unsafe extern "C" fn ScalePlaneVertical(
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_argb: *const u8,
    mut dst_argb: *mut u8,
    mut x: i32,
    mut y: i32,
    mut dy: i32,
    mut bpp: i32,
    mut filtering: FilterMode,
) {
    let mut dst_width_bytes: i32 = dst_width * bpp;
    let mut InterpolateRow: Option<
        unsafe extern "C" fn(
            *mut u8,
            *const u8,
            isize,
            i32,
            i32,
        ) -> (),
    > = Some(
        InterpolateRow_C
            as unsafe extern "C" fn(
                *mut u8,
                *const u8,
                isize,
                i32,
                i32,
            ) -> (),
    );
    let max_y: i32 = if src_height > 1 as i32 {
        ((src_height - 1 as i32) << 16 as i32)
            - 1 as i32
    } else {
        0 as i32
    };
    let mut j: i32 = 0;
    src_argb = src_argb.offset(((x >> 16 as i32) * bpp) as isize);
    j = 0 as i32;
    while j < dst_height {
        let mut yi: i32 = 0;
        let mut yf: i32 = 0;
        if y > max_y {
            y = max_y;
        }
        yi = y >> 16 as i32;
        yf = if filtering as u32 != 0 {
            y >> 8 as i32 & 255 as i32
        } else {
            0 as i32
        };
        InterpolateRow
            .expect(
                "non-null function pointer",
            )(
            dst_argb,
            src_argb.offset((yi * src_stride) as isize),
            src_stride as isize,
            dst_width_bytes,
            yf,
        );
        dst_argb = dst_argb.offset(dst_stride as isize);
        y += dy;
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScalePlaneVertical_16")]
pub unsafe extern "C" fn ScalePlaneVertical_16(
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_argb: *const u16,
    mut dst_argb: *mut u16,
    mut x: i32,
    mut y: i32,
    mut dy: i32,
    mut wpp: i32,
    mut filtering: FilterMode,
) {
    let mut dst_width_words: i32 = dst_width * wpp;
    let mut InterpolateRow: Option<
        unsafe extern "C" fn(
            *mut u16,
            *const u16,
            isize,
            i32,
            i32,
        ) -> (),
    > = Some(
        InterpolateRow_16_C
            as unsafe extern "C" fn(
                *mut u16,
                *const u16,
                isize,
                i32,
                i32,
            ) -> (),
    );
    let max_y: i32 = if src_height > 1 as i32 {
        ((src_height - 1 as i32) << 16 as i32)
            - 1 as i32
    } else {
        0 as i32
    };
    let mut j: i32 = 0;
    src_argb = src_argb.offset(((x >> 16 as i32) * wpp) as isize);
    j = 0 as i32;
    while j < dst_height {
        let mut yi: i32 = 0;
        let mut yf: i32 = 0;
        if y > max_y {
            y = max_y;
        }
        yi = y >> 16 as i32;
        yf = if filtering as u32 != 0 {
            y >> 8 as i32 & 255 as i32
        } else {
            0 as i32
        };
        InterpolateRow
            .expect(
                "non-null function pointer",
            )(
            dst_argb,
            src_argb.offset((yi * src_stride) as isize),
            src_stride as isize,
            dst_width_words,
            yf,
        );
        dst_argb = dst_argb.offset(dst_stride as isize);
        y += dy;
        j += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleFilterReduce")]
pub unsafe extern "C" fn ScaleFilterReduce(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut filtering: FilterMode,
) -> FilterMode {
    if src_width < 0 as i32 {
        src_width = -src_width;
    }
    if src_height < 0 as i32 {
        src_height = -src_height;
    }
    if filtering as u32
        == kFilterBox as i32 as u32
    {
        if dst_width * 2 as i32 >= src_width
            || dst_height * 2 as i32 >= src_height
        {
            filtering = kFilterBilinear;
        }
    }
    if filtering as u32
        == kFilterBilinear as i32 as u32
    {
        if src_height == 1 as i32 {
            filtering = kFilterLinear;
        }
        if dst_height == src_height || dst_height * 3 as i32 == src_height {
            filtering = kFilterLinear;
        }
        if src_width == 1 as i32 {
            filtering = kFilterNone;
        }
    }
    if filtering as u32
        == kFilterLinear as i32 as u32
    {
        if src_width == 1 as i32 {
            filtering = kFilterNone;
        }
        if dst_width == src_width || dst_width * 3 as i32 == src_width {
            filtering = kFilterNone;
        }
    }
    return filtering;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_FixedDiv_C")]
pub unsafe extern "C" fn FixedDiv_C(
    mut num: i32,
    mut div: i32,
) -> i32 {
    return (((num as i64) << 16 as i32) / div as i64)
        as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_FixedDiv1_C")]
pub unsafe extern "C" fn FixedDiv1_C(
    mut num: i32,
    mut div: i32,
) -> i32 {
    return ((((num as i64) << 16 as i32) - 0x10001 as i64)
        / (div - 1 as i32) as i64) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleSlope")]
pub unsafe extern "C" fn ScaleSlope(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut filtering: FilterMode,
    mut x: *mut i32,
    mut y: *mut i32,
    mut dx: *mut i32,
    mut dy: *mut i32,
) {
    if dst_width == 1 as i32 && src_width >= 32768 as i32 {
        dst_width = src_width;
    }
    if dst_height == 1 as i32 && src_height >= 32768 as i32 {
        dst_height = src_height;
    }
    if filtering as u32
        == kFilterBox as i32 as u32
    {
        *dx = FixedDiv_C(Abs(src_width), dst_width);
        *dy = FixedDiv_C(src_height, dst_height);
        *x = 0 as i32;
        *y = 0 as i32;
    } else if filtering as u32
        == kFilterBilinear as i32 as u32
    {
        if dst_width <= Abs(src_width) {
            *dx = FixedDiv_C(Abs(src_width), dst_width);
            *x = if *dx < 0 as i32 {
                -((-*dx >> 1 as i32) + -(32768 as i32))
            } else {
                (*dx >> 1 as i32) + -(32768 as i32)
            };
        } else if src_width > 1 as i32 && dst_width > 1 as i32
        {
            *dx = FixedDiv1_C(Abs(src_width), dst_width);
            *x = 0 as i32;
        }
        if dst_height <= src_height {
            *dy = FixedDiv_C(src_height, dst_height);
            *y = if *dy < 0 as i32 {
                -((-*dy >> 1 as i32) + -(32768 as i32))
            } else {
                (*dy >> 1 as i32) + -(32768 as i32)
            };
        } else if src_height > 1 as i32
            && dst_height > 1 as i32
        {
            *dy = FixedDiv1_C(src_height, dst_height);
            *y = 0 as i32;
        }
    } else if filtering as u32
        == kFilterLinear as i32 as u32
    {
        if dst_width <= Abs(src_width) {
            *dx = FixedDiv_C(Abs(src_width), dst_width);
            *x = if *dx < 0 as i32 {
                -((-*dx >> 1 as i32) + -(32768 as i32))
            } else {
                (*dx >> 1 as i32) + -(32768 as i32)
            };
        } else if src_width > 1 as i32 && dst_width > 1 as i32
        {
            *dx = FixedDiv1_C(Abs(src_width), dst_width);
            *x = 0 as i32;
        }
        *dy = FixedDiv_C(src_height, dst_height);
        *y = *dy >> 1 as i32;
    } else {
        *dx = FixedDiv_C(Abs(src_width), dst_width);
        *dy = FixedDiv_C(src_height, dst_height);
        *x = if *dx < 0 as i32 {
            -((-*dx >> 1 as i32) + 0 as i32)
        } else {
            (*dx >> 1 as i32) + 0 as i32
        };
        *y = if *dy < 0 as i32 {
            -((-*dy >> 1 as i32) + 0 as i32)
        } else {
            (*dy >> 1 as i32) + 0 as i32
        };
    }
    if src_width < 0 as i32 {
        *x += (dst_width - 1 as i32) * *dx;
        *dx = -*dx;
    }
}
