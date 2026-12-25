/*
 *  Copyright 2015 The LibYuv Project Authors. All rights reserved.
 *
 *  Use of this source code is governed by a BSD-style license
 *  that can be found in the LICENSE file in the root of the source
 *  tree. An additional intellectual property rights grant can be found
 *  in the file PATENTS. All contributing project authors may
 *  be found in the AUTHORS file in the root of the source tree.
 */

// Ported from upstream/libavif/third_party/libyuv/source/scale_any.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::libyuv::scale_common::{
    ScaleRowUp2_Bilinear_16_C, ScaleRowUp2_Bilinear_C, ScaleRowUp2_Linear_16_C,
    ScaleRowUp2_Linear_C,
};

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_ScaleRowUp2_Linear_Any_C"
)]
pub unsafe extern "C" fn ScaleRowUp2_Linear_Any_C(
    src_ptr: *const u8,
    dst_ptr: *mut u8,
    dst_width: i32,
) {
    let work_width: i32 = dst_width - 1 & !(1);
    let r: i32 = work_width & 0;
    let n: i32 = work_width;
    *dst_ptr = *src_ptr;
    if work_width > 0 {
        if n != 0 {
            ScaleRowUp2_Linear_C(src_ptr, dst_ptr.add(1), n);
        }
        ScaleRowUp2_Linear_C(
            src_ptr.offset((n / 2) as isize),
            dst_ptr.offset(n as isize).add(1),
            r,
        );
    }
    *dst_ptr.offset((dst_width - 1) as isize) = *src_ptr.offset(((dst_width - 1) / 2) as isize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_ScaleRowUp2_Linear_16_Any_C"
)]
pub unsafe extern "C" fn ScaleRowUp2_Linear_16_Any_C(
    src_ptr: *const u16,
    dst_ptr: *mut u16,
    dst_width: i32,
) {
    let work_width: i32 = dst_width - 1 & !(1);
    let r: i32 = work_width & 0;
    let n: i32 = work_width;
    *dst_ptr = *src_ptr;
    if work_width > 0 {
        if n != 0 {
            ScaleRowUp2_Linear_16_C(src_ptr, dst_ptr.add(1), n);
        }
        ScaleRowUp2_Linear_16_C(
            src_ptr.offset((n / 2) as isize),
            dst_ptr.offset(n as isize).add(1),
            r,
        );
    }
    *dst_ptr.offset((dst_width - 1) as isize) = *src_ptr.offset(((dst_width - 1) / 2) as isize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_ScaleRowUp2_Bilinear_Any_C"
)]
pub unsafe extern "C" fn ScaleRowUp2_Bilinear_Any_C(
    src_ptr: *const u8,
    src_stride: isize,
    dst_ptr: *mut u8,
    dst_stride: isize,
    dst_width: i32,
) {
    let work_width: i32 = dst_width - 1 & !(1);
    let r: i32 = work_width & 0;
    let n: i32 = work_width;
    let sa: *const u8 = src_ptr;
    let sb: *const u8 = src_ptr.offset(src_stride);
    let da: *mut u8 = dst_ptr;
    let db: *mut u8 = dst_ptr.offset(dst_stride);
    *da = (3 * *sa as i32 + *sb as i32 + 2 >> 2) as u8;
    *db = (*sa as i32 + 3 * *sb as i32 + 2 >> 2) as u8;
    if work_width > 0 {
        if n != 0 {
            ScaleRowUp2_Bilinear_C(sa, sb.offset_from(sa), da.add(1), db.offset_from(da), n);
        }
        ScaleRowUp2_Bilinear_C(
            sa.offset((n / 2) as isize),
            sb.offset_from(sa),
            da.offset(n as isize).add(1),
            db.offset_from(da),
            r,
        );
    }
    *da.offset((dst_width - 1) as isize) = (3 * *sa.offset(((dst_width - 1) / 2) as isize) as i32
        + *sb.offset(((dst_width - 1) / 2) as isize) as i32
        + 2
        >> 2) as u8;
    *db.offset((dst_width - 1) as isize) = (*sa.offset(((dst_width - 1) / 2) as isize) as i32
        + 3 * *sb.offset(((dst_width - 1) / 2) as isize) as i32
        + 2
        >> 2) as u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_ScaleRowUp2_Bilinear_16_Any_C"
)]
pub unsafe extern "C" fn ScaleRowUp2_Bilinear_16_Any_C(
    src_ptr: *const u16,
    src_stride: isize,
    dst_ptr: *mut u16,
    dst_stride: isize,
    dst_width: i32,
) {
    let work_width: i32 = dst_width - 1 & !(1);
    let r: i32 = work_width & 0;
    let n: i32 = work_width;
    let sa: *const u16 = src_ptr;
    let sb: *const u16 = src_ptr.offset(src_stride);
    let da: *mut u16 = dst_ptr;
    let db: *mut u16 = dst_ptr.offset(dst_stride);
    *da = (3 * *sa as i32 + *sb as i32 + 2 >> 2) as u16;
    *db = (*sa as i32 + 3 * *sb as i32 + 2 >> 2) as u16;
    if work_width > 0 {
        if n != 0 {
            ScaleRowUp2_Bilinear_16_C(sa, sb.offset_from(sa), da.add(1), db.offset_from(da), n);
        }
        ScaleRowUp2_Bilinear_16_C(
            sa.offset((n / 2) as isize),
            sb.offset_from(sa),
            da.offset(n as isize).add(1),
            db.offset_from(da),
            r,
        );
    }
    *da.offset((dst_width - 1) as isize) = (3 * *sa.offset(((dst_width - 1) / 2) as isize) as i32
        + *sb.offset(((dst_width - 1) / 2) as isize) as i32
        + 2
        >> 2) as u16;
    *db.offset((dst_width - 1) as isize) = (*sa.offset(((dst_width - 1) / 2) as isize) as i32
        + 3 * *sb.offset(((dst_width - 1) / 2) as isize) as i32
        + 2
        >> 2) as u16;
}
