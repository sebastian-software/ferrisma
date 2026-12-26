/*
 *  Copyright 2013 The LibYuv Project Authors. All rights reserved.
 *
 *  Use of this source code is governed by a BSD-style license
 *  that can be found in the LICENSE file in the root of the source
 *  tree. An additional intellectual property rights grant can be found
 *  in the file PATENTS. All contributing project authors may
 *  be found in the AUTHORS file in the root of the source tree.
 */

// Ported from upstream/libavif/third_party/libyuv/source/scale_common.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::libyuv::row_common::{InterpolateRow_16_C, InterpolateRow_C};

pub type FilterMode = u32;
pub const kFilterBox: FilterMode = 3;
pub const kFilterBilinear: FilterMode = 2;
pub const kFilterLinear: FilterMode = 1;
pub const kFilterNone: FilterMode = 0;
#[inline]
unsafe extern "C" fn Abs(v: i32) -> i32 {
    if v >= 0 {
        v
    } else {
        -v
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleRowUp2_Linear_C")]
pub unsafe extern "C" fn ScaleRowUp2_Linear_C(
    src_ptr: *const u8,
    dst_ptr: *mut u8,
    dst_width: i32,
) {
    let src_width: i32 = dst_width >> 1;
    let mut x: i32 = 0;
    x = 0;
    while x < src_width {
        *dst_ptr.offset((2 * x) as isize) = (*src_ptr.offset(x as isize) as i32 * 3
            + (*src_ptr.offset((x + 1) as isize) as i32)
            + 2
            >> 2) as u8;
        *dst_ptr.offset((2 * x + 1) as isize) = ((*src_ptr.offset(x as isize) as i32)
            + *src_ptr.offset((x + 1) as isize) as i32 * 3
            + 2
            >> 2) as u8;
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_ScaleRowUp2_Bilinear_C"
)]
pub unsafe extern "C" fn ScaleRowUp2_Bilinear_C(
    src_ptr: *const u8,
    src_stride: isize,
    dst_ptr: *mut u8,
    dst_stride: isize,
    dst_width: i32,
) {
    let s: *const u8 = src_ptr;
    let t: *const u8 = src_ptr.offset(src_stride);
    let d: *mut u8 = dst_ptr;
    let e: *mut u8 = dst_ptr.offset(dst_stride);
    let src_width: i32 = dst_width >> 1;
    let mut x: i32 = 0;
    x = 0;
    while x < src_width {
        *d.offset((2 * x) as isize) = (*s.offset(x as isize) as i32 * 9
            + *s.offset((x + 1) as isize) as i32 * 3
            + *t.offset(x as isize) as i32 * 3
            + (*t.offset((x + 1) as isize) as i32)
            + 8
            >> 4) as u8;
        *d.offset((2 * x + 1) as isize) = (*s.offset(x as isize) as i32 * 3
            + *s.offset((x + 1) as isize) as i32 * 9
            + (*t.offset(x as isize) as i32)
            + *t.offset((x + 1) as isize) as i32 * 3
            + 8
            >> 4) as u8;
        *e.offset((2 * x) as isize) = (*s.offset(x as isize) as i32 * 3
            + (*s.offset((x + 1) as isize) as i32)
            + *t.offset(x as isize) as i32 * 9
            + *t.offset((x + 1) as isize) as i32 * 3
            + 8
            >> 4) as u8;
        *e.offset((2 * x + 1) as isize) = ((*s.offset(x as isize) as i32)
            + *s.offset((x + 1) as isize) as i32 * 3
            + *t.offset(x as isize) as i32 * 3
            + *t.offset((x + 1) as isize) as i32 * 9
            + 8
            >> 4) as u8;
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_ScaleRowUp2_Linear_16_C"
)]
pub unsafe extern "C" fn ScaleRowUp2_Linear_16_C(
    src_ptr: *const u16,
    dst_ptr: *mut u16,
    dst_width: i32,
) {
    let src_width: i32 = dst_width >> 1;
    let mut x: i32 = 0;
    x = 0;
    while x < src_width {
        *dst_ptr.offset((2 * x) as isize) = (*src_ptr.offset(x as isize) as i32 * 3
            + (*src_ptr.offset((x + 1) as isize) as i32)
            + 2
            >> 2) as u16;
        *dst_ptr.offset((2 * x + 1) as isize) = ((*src_ptr.offset(x as isize) as i32)
            + *src_ptr.offset((x + 1) as isize) as i32 * 3
            + 2
            >> 2) as u16;
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_ScaleRowUp2_Bilinear_16_C"
)]
pub unsafe extern "C" fn ScaleRowUp2_Bilinear_16_C(
    src_ptr: *const u16,
    src_stride: isize,
    dst_ptr: *mut u16,
    dst_stride: isize,
    dst_width: i32,
) {
    let s: *const u16 = src_ptr;
    let t: *const u16 = src_ptr.offset(src_stride);
    let d: *mut u16 = dst_ptr;
    let e: *mut u16 = dst_ptr.offset(dst_stride);
    let src_width: i32 = dst_width >> 1;
    let mut x: i32 = 0;
    x = 0;
    while x < src_width {
        *d.offset((2 * x) as isize) = (*s.offset(x as isize) as i32 * 9
            + *s.offset((x + 1) as isize) as i32 * 3
            + *t.offset(x as isize) as i32 * 3
            + (*t.offset((x + 1) as isize) as i32)
            + 8
            >> 4) as u16;
        *d.offset((2 * x + 1) as isize) = (*s.offset(x as isize) as i32 * 3
            + *s.offset((x + 1) as isize) as i32 * 9
            + (*t.offset(x as isize) as i32)
            + *t.offset((x + 1) as isize) as i32 * 3
            + 8
            >> 4) as u16;
        *e.offset((2 * x) as isize) = (*s.offset(x as isize) as i32 * 3
            + (*s.offset((x + 1) as isize) as i32)
            + *t.offset(x as isize) as i32 * 9
            + *t.offset((x + 1) as isize) as i32 * 3
            + 8
            >> 4) as u16;
        *e.offset((2 * x + 1) as isize) = ((*s.offset(x as isize) as i32)
            + *s.offset((x + 1) as isize) as i32 * 3
            + *t.offset(x as isize) as i32 * 3
            + *t.offset((x + 1) as isize) as i32 * 9
            + 8
            >> 4) as u16;
        x += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleCols_C")]
pub unsafe extern "C" fn ScaleCols_C(
    mut dst_ptr: *mut u8,
    src_ptr: *const u8,
    dst_width: i32,
    mut x: i32,
    dx: i32,
) {
    let mut j: i32 = 0;
    j = 0;
    while j < dst_width - 1 {
        *dst_ptr = *src_ptr.offset((x >> 16) as isize);
        x += dx;
        *dst_ptr.add(1) = *src_ptr.offset((x >> 16) as isize);
        x += dx;
        dst_ptr = dst_ptr.add(2);
        j += 2;
    }
    if dst_width & 1 != 0 {
        *dst_ptr = *src_ptr.offset((x >> 16) as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleCols_16_C")]
pub unsafe extern "C" fn ScaleCols_16_C(
    mut dst_ptr: *mut u16,
    src_ptr: *const u16,
    dst_width: i32,
    mut x: i32,
    dx: i32,
) {
    let mut j: i32 = 0;
    j = 0;
    while j < dst_width - 1 {
        *dst_ptr = *src_ptr.offset((x >> 16) as isize);
        x += dx;
        *dst_ptr.add(1) = *src_ptr.offset((x >> 16) as isize);
        x += dx;
        dst_ptr = dst_ptr.add(2);
        j += 2;
    }
    if dst_width & 1 != 0 {
        *dst_ptr = *src_ptr.offset((x >> 16) as isize);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleColsUp2_C")]
pub unsafe extern "C" fn ScaleColsUp2_C(
    mut dst_ptr: *mut u8,
    mut src_ptr: *const u8,
    dst_width: i32,
    x: i32,
    dx: i32,
) {
    let mut j: i32 = 0;
    j = 0;
    while j < dst_width - 1 {
        let fresh0 = &mut *dst_ptr;
        *fresh0 = *src_ptr;
        *dst_ptr.add(1) = *fresh0;
        src_ptr = src_ptr.add(1);
        dst_ptr = dst_ptr.add(2);
        j += 2;
    }
    if dst_width & 1 != 0 {
        *dst_ptr = *src_ptr;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleColsUp2_16_C")]
pub unsafe extern "C" fn ScaleColsUp2_16_C(
    mut dst_ptr: *mut u16,
    mut src_ptr: *const u16,
    dst_width: i32,
    x: i32,
    dx: i32,
) {
    let mut j: i32 = 0;
    j = 0;
    while j < dst_width - 1 {
        let fresh1 = &mut *dst_ptr;
        *fresh1 = *src_ptr;
        *dst_ptr.add(1) = *fresh1;
        src_ptr = src_ptr.add(1);
        dst_ptr = dst_ptr.add(2);
        j += 2;
    }
    if dst_width & 1 != 0 {
        *dst_ptr = *src_ptr;
    }
}
/// The value between two samples. As in libyuv, each architecture rounds like its assembly.
fn blend(a: i32, b: i32, fraction: i32) -> u8 {
    let difference = b - a;
    let change = if cfg!(target_arch = "aarch64") {
        (fraction * difference + 0x8000) >> 16
    } else {
        ((fraction >> 9) * difference + 0x40) >> 7
    };
    (a + change) as u8
}

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleFilterCols_C")]
pub unsafe extern "C" fn ScaleFilterCols_C(
    mut dst_ptr: *mut u8,
    src_ptr: *const u8,
    dst_width: i32,
    mut x: i32,
    dx: i32,
) {
    let mut j: i32 = 0;
    j = 0;
    while j < dst_width - 1 {
        let mut xi: i32 = x >> 16;
        let mut a: i32 = *src_ptr.offset(xi as isize) as i32;
        let mut b: i32 = *src_ptr.offset((xi + 1) as isize) as i32;
        *dst_ptr = blend(a, b, x & 0xffff);
        x += dx;
        xi = x >> 16;
        a = *src_ptr.offset(xi as isize) as i32;
        b = *src_ptr.offset((xi + 1) as isize) as i32;
        *dst_ptr.add(1) = blend(a, b, x & 0xffff);
        x += dx;
        dst_ptr = dst_ptr.add(2);
        j += 2;
    }
    if dst_width & 1 != 0 {
        let xi_0: i32 = x >> 16;
        let a_0: i32 = *src_ptr.offset(xi_0 as isize) as i32;
        let b_0: i32 = *src_ptr.offset((xi_0 + 1) as isize) as i32;
        *dst_ptr = blend(a_0, b_0, x & 0xffff);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleFilterCols64_C")]
pub unsafe extern "C" fn ScaleFilterCols64_C(
    mut dst_ptr: *mut u8,
    src_ptr: *const u8,
    dst_width: i32,
    x32: i32,
    dx: i32,
) {
    let mut x: i64 = x32 as i64;
    let mut j: i32 = 0;
    j = 0;
    while j < dst_width - 1 {
        let mut xi: i64 = x >> 16;
        let mut a: i32 = *src_ptr.offset(xi as isize) as i32;
        let mut b: i32 = *src_ptr.offset((xi + 1) as isize) as i32;
        *dst_ptr = blend(a, b, (x & 0xffff) as i32);
        x += dx as i64;
        xi = x >> 16;
        a = *src_ptr.offset(xi as isize) as i32;
        b = *src_ptr.offset((xi + 1) as isize) as i32;
        *dst_ptr.add(1) = blend(a, b, (x & 0xffff) as i32);
        x += dx as i64;
        dst_ptr = dst_ptr.add(2);
        j += 2;
    }
    if dst_width & 1 != 0 {
        let xi_0: i64 = x >> 16;
        let a_0: i32 = *src_ptr.offset(xi_0 as isize) as i32;
        let b_0: i32 = *src_ptr.offset((xi_0 + 1) as isize) as i32;
        *dst_ptr = blend(a_0, b_0, (x & 0xffff) as i32);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleFilterCols_16_C")]
pub unsafe extern "C" fn ScaleFilterCols_16_C(
    mut dst_ptr: *mut u16,
    src_ptr: *const u16,
    dst_width: i32,
    mut x: i32,
    dx: i32,
) {
    let mut j: i32 = 0;
    j = 0;
    while j < dst_width - 1 {
        let mut xi: i32 = x >> 16;
        let mut a: i32 = *src_ptr.offset(xi as isize) as i32;
        let mut b: i32 = *src_ptr.offset((xi + 1) as isize) as i32;
        *dst_ptr = (a + ((x & 0xffff) as i64 * (b as i64 - a as i64) + 0x8000 >> 16) as i32) as u16;
        x += dx;
        xi = x >> 16;
        a = *src_ptr.offset(xi as isize) as i32;
        b = *src_ptr.offset((xi + 1) as isize) as i32;
        *dst_ptr.add(1) =
            (a + ((x & 0xffff) as i64 * (b as i64 - a as i64) + 0x8000 >> 16) as i32) as u16;
        x += dx;
        dst_ptr = dst_ptr.add(2);
        j += 2;
    }
    if dst_width & 1 != 0 {
        let xi_0: i32 = x >> 16;
        let a_0: i32 = *src_ptr.offset(xi_0 as isize) as i32;
        let b_0: i32 = *src_ptr.offset((xi_0 + 1) as isize) as i32;
        *dst_ptr =
            (a_0 + ((x & 0xffff) as i64 * (b_0 as i64 - a_0 as i64) + 0x8000 >> 16) as i32) as u16;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_ScaleFilterCols64_16_C"
)]
pub unsafe extern "C" fn ScaleFilterCols64_16_C(
    mut dst_ptr: *mut u16,
    src_ptr: *const u16,
    dst_width: i32,
    x32: i32,
    dx: i32,
) {
    let mut x: i64 = x32 as i64;
    let mut j: i32 = 0;
    j = 0;
    while j < dst_width - 1 {
        let mut xi: i64 = x >> 16;
        let mut a: i32 = *src_ptr.offset(xi as isize) as i32;
        let mut b: i32 = *src_ptr.offset((xi + 1) as isize) as i32;
        *dst_ptr = (a + ((x & 0xffff) * (b as i64 - a as i64) + 0x8000 >> 16) as i32) as u16;
        x += dx as i64;
        xi = x >> 16;
        a = *src_ptr.offset(xi as isize) as i32;
        b = *src_ptr.offset((xi + 1) as isize) as i32;
        *dst_ptr.add(1) = (a + ((x & 0xffff) * (b as i64 - a as i64) + 0x8000 >> 16) as i32) as u16;
        x += dx as i64;
        dst_ptr = dst_ptr.add(2);
        j += 2;
    }
    if dst_width & 1 != 0 {
        let xi_0: i64 = x >> 16;
        let a_0: i32 = *src_ptr.offset(xi_0 as isize) as i32;
        let b_0: i32 = *src_ptr.offset((xi_0 + 1) as isize) as i32;
        *dst_ptr = (a_0 + ((x & 0xffff) * (b_0 as i64 - a_0 as i64) + 0x8000 >> 16) as i32) as u16;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleAddRow_C")]
pub unsafe extern "C" fn ScaleAddRow_C(
    mut src_ptr: *const u8,
    mut dst_ptr: *mut u16,
    src_width: i32,
) {
    let mut x: i32 = 0;
    x = 0;
    while x < src_width - 1 {
        let fresh2 = &mut *dst_ptr;
        *fresh2 = (*fresh2 as i32 + *src_ptr as i32) as u16;
        let fresh3 = dst_ptr.add(1);
        *fresh3 = (*fresh3 as i32 + *src_ptr.add(1) as i32) as u16;
        src_ptr = src_ptr.add(2);
        dst_ptr = dst_ptr.add(2);
        x += 2;
    }
    if src_width & 1 != 0 {
        let fresh4 = &mut *dst_ptr;
        *fresh4 = (*fresh4 as i32 + *src_ptr as i32) as u16;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleAddRow_16_C")]
pub unsafe extern "C" fn ScaleAddRow_16_C(
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u32,
    src_width: i32,
) {
    let mut x: i32 = 0;
    x = 0;
    while x < src_width - 1 {
        let fresh5 = &mut *dst_ptr;
        *fresh5 = (*fresh5).wrapping_add(*src_ptr as u32);
        let fresh6 = dst_ptr.add(1);
        *fresh6 = (*fresh6).wrapping_add(*src_ptr.add(1) as u32);
        src_ptr = src_ptr.add(2);
        dst_ptr = dst_ptr.add(2);
        x += 2;
    }
    if src_width & 1 != 0 {
        let fresh7 = &mut *dst_ptr;
        *fresh7 = (*fresh7).wrapping_add(*src_ptr as u32);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScalePlaneVertical")]
pub unsafe extern "C" fn ScalePlaneVertical(
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    mut src_argb: *const u8,
    mut dst_argb: *mut u8,
    x: i32,
    mut y: i32,
    dy: i32,
    bpp: i32,
    filtering: FilterMode,
) {
    let dst_width_bytes: i32 = dst_width * bpp;
    let InterpolateRow: Option<unsafe extern "C" fn(*mut u8, *const u8, isize, i32, i32) -> ()> =
        Some(InterpolateRow_C as unsafe extern "C" fn(*mut u8, *const u8, isize, i32, i32) -> ());
    let max_y: i32 = if src_height > 1 {
        ((src_height - 1) << 16) - 1
    } else {
        0
    };
    let mut j: i32 = 0;
    src_argb = src_argb.offset(((x >> 16) * bpp) as isize);
    j = 0;
    while j < dst_height {
        let mut yi: i32 = 0;
        let mut yf: i32 = 0;
        if y > max_y {
            y = max_y;
        }
        yi = y >> 16;
        yf = if filtering != 0 { y >> 8 & 255 } else { 0 };
        InterpolateRow.expect("non-null function pointer")(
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
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    mut src_argb: *const u16,
    mut dst_argb: *mut u16,
    x: i32,
    mut y: i32,
    dy: i32,
    wpp: i32,
    filtering: FilterMode,
) {
    let dst_width_words: i32 = dst_width * wpp;
    let InterpolateRow: Option<unsafe extern "C" fn(*mut u16, *const u16, isize, i32, i32) -> ()> =
        Some(
            InterpolateRow_16_C
                as unsafe extern "C" fn(*mut u16, *const u16, isize, i32, i32) -> (),
        );
    let max_y: i32 = if src_height > 1 {
        ((src_height - 1) << 16) - 1
    } else {
        0
    };
    let mut j: i32 = 0;
    src_argb = src_argb.offset(((x >> 16) * wpp) as isize);
    j = 0;
    while j < dst_height {
        let mut yi: i32 = 0;
        let mut yf: i32 = 0;
        if y > max_y {
            y = max_y;
        }
        yi = y >> 16;
        yf = if filtering != 0 { y >> 8 & 255 } else { 0 };
        InterpolateRow.expect("non-null function pointer")(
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
    dst_width: i32,
    dst_height: i32,
    mut filtering: FilterMode,
) -> FilterMode {
    if src_width < 0 {
        src_width = -src_width;
    }
    if src_height < 0 {
        src_height = -src_height;
    }
    if filtering == kFilterBox {
        if dst_width * 2 >= src_width || dst_height * 2 >= src_height {
            filtering = kFilterBilinear;
        }
    }
    if filtering == kFilterBilinear {
        if src_height == 1 {
            filtering = kFilterLinear;
        }
        if dst_height == src_height || dst_height * 3 == src_height {
            filtering = kFilterLinear;
        }
        if src_width == 1 {
            filtering = kFilterNone;
        }
    }
    if filtering == kFilterLinear {
        if src_width == 1 {
            filtering = kFilterNone;
        }
        if dst_width == src_width || dst_width * 3 == src_width {
            filtering = kFilterNone;
        }
    }
    filtering
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_FixedDiv_C")]
pub unsafe extern "C" fn FixedDiv_C(num: i32, div: i32) -> i32 {
    (((num as i64) << 16) / div as i64) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_FixedDiv1_C")]
pub unsafe extern "C" fn FixedDiv1_C(num: i32, div: i32) -> i32 {
    ((((num as i64) << 16) - 0x10001) / (div - 1) as i64) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleSlope")]
pub unsafe extern "C" fn ScaleSlope(
    src_width: i32,
    src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    filtering: FilterMode,
    x: *mut i32,
    y: *mut i32,
    dx: *mut i32,
    dy: *mut i32,
) {
    if dst_width == 1 && src_width >= 32768 {
        dst_width = src_width;
    }
    if dst_height == 1 && src_height >= 32768 {
        dst_height = src_height;
    }
    if filtering == kFilterBox {
        *dx = FixedDiv_C(Abs(src_width), dst_width);
        *dy = FixedDiv_C(src_height, dst_height);
        *x = 0;
        *y = 0;
    } else if filtering == kFilterBilinear {
        if dst_width <= Abs(src_width) {
            *dx = FixedDiv_C(Abs(src_width), dst_width);
            *x = if *dx < 0 {
                -((-*dx >> 1) + -(32768))
            } else {
                (*dx >> 1) + -(32768)
            };
        } else if src_width > 1 && dst_width > 1 {
            *dx = FixedDiv1_C(Abs(src_width), dst_width);
            *x = 0;
        }
        if dst_height <= src_height {
            *dy = FixedDiv_C(src_height, dst_height);
            *y = if *dy < 0 {
                -((-*dy >> 1) + -(32768))
            } else {
                (*dy >> 1) + -(32768)
            };
        } else if src_height > 1 && dst_height > 1 {
            *dy = FixedDiv1_C(src_height, dst_height);
            *y = 0;
        }
    } else if filtering == kFilterLinear {
        if dst_width <= Abs(src_width) {
            *dx = FixedDiv_C(Abs(src_width), dst_width);
            *x = if *dx < 0 {
                -((-*dx >> 1) + -(32768))
            } else {
                (*dx >> 1) + -(32768)
            };
        } else if src_width > 1 && dst_width > 1 {
            *dx = FixedDiv1_C(Abs(src_width), dst_width);
            *x = 0;
        }
        *dy = FixedDiv_C(src_height, dst_height);
        *y = *dy >> 1;
    } else {
        *dx = FixedDiv_C(Abs(src_width), dst_width);
        *dy = FixedDiv_C(src_height, dst_height);
        *x = if *dx < 0 { -(-*dx >> 1) } else { *dx >> 1 };
        *y = if *dy < 0 { -(-*dy >> 1) } else { *dy >> 1 };
    }
    if src_width < 0 {
        *x += (dst_width - 1) * *dx;
        *dx = -*dx;
    }
}
