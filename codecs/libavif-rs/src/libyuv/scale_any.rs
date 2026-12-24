/*
 *  Copyright 2015 The LibYuv Project Authors. All rights reserved.
 *
 *  Use of this source code is governed by a BSD-style license
 *  that can be found in the LICENSE file in the root of the source
 *  tree. An additional intellectual property rights grant can be found
 *  in the file PATENTS. All contributing project authors may
 *  be found in the AUTHORS file in the root of the source tree.
 */

// Mechanically translated from upstream/libavif/third_party/libyuv/source/scale_any.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleRowUp2_Linear_C")]
    fn ScaleRowUp2_Linear_C(
        src_ptr: *const u8,
        dst_ptr: *mut u8,
        dst_width: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleRowUp2_Bilinear_C")]
    fn ScaleRowUp2_Bilinear_C(
        src_ptr: *const u8,
        src_stride: isize,
        dst_ptr: *mut u8,
        dst_stride: isize,
        dst_width: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleRowUp2_Linear_16_C")]
    fn ScaleRowUp2_Linear_16_C(
        src_ptr: *const u16,
        dst_ptr: *mut u16,
        dst_width: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleRowUp2_Bilinear_16_C")]
    fn ScaleRowUp2_Bilinear_16_C(
        src_ptr: *const u16,
        src_stride: isize,
        dst_ptr: *mut u16,
        dst_stride: isize,
        dst_width: i32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleRowUp2_Linear_Any_C")]
pub unsafe extern "C" fn ScaleRowUp2_Linear_Any_C(
    mut src_ptr: *const u8,
    mut dst_ptr: *mut u8,
    mut dst_width: i32,
) {
    let mut work_width: i32 = dst_width - 1 as i32
        & !(1 as i32);
    let mut r: i32 = work_width & 0 as i32;
    let mut n: i32 = work_width & !(0 as i32);
    *dst_ptr.offset(0 as i32 as isize) = *src_ptr
        .offset(0 as i32 as isize);
    if work_width > 0 as i32 {
        if n != 0 as i32 {
            ScaleRowUp2_Linear_C(
                src_ptr,
                dst_ptr.offset(1 as i32 as isize),
                n,
            );
        }
        ScaleRowUp2_Linear_C(
            src_ptr.offset((n / 2 as i32) as isize),
            dst_ptr.offset(n as isize).offset(1 as i32 as isize),
            r,
        );
    }
    *dst_ptr.offset((dst_width - 1 as i32) as isize) = *src_ptr
        .offset(((dst_width - 1 as i32) / 2 as i32) as isize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleRowUp2_Linear_16_Any_C")]
pub unsafe extern "C" fn ScaleRowUp2_Linear_16_Any_C(
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
    mut dst_width: i32,
) {
    let mut work_width: i32 = dst_width - 1 as i32
        & !(1 as i32);
    let mut r: i32 = work_width & 0 as i32;
    let mut n: i32 = work_width & !(0 as i32);
    *dst_ptr.offset(0 as i32 as isize) = *src_ptr
        .offset(0 as i32 as isize);
    if work_width > 0 as i32 {
        if n != 0 as i32 {
            ScaleRowUp2_Linear_16_C(
                src_ptr,
                dst_ptr.offset(1 as i32 as isize),
                n,
            );
        }
        ScaleRowUp2_Linear_16_C(
            src_ptr.offset((n / 2 as i32) as isize),
            dst_ptr.offset(n as isize).offset(1 as i32 as isize),
            r,
        );
    }
    *dst_ptr.offset((dst_width - 1 as i32) as isize) = *src_ptr
        .offset(((dst_width - 1 as i32) / 2 as i32) as isize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleRowUp2_Bilinear_Any_C")]
pub unsafe extern "C" fn ScaleRowUp2_Bilinear_Any_C(
    mut src_ptr: *const u8,
    mut src_stride: isize,
    mut dst_ptr: *mut u8,
    mut dst_stride: isize,
    mut dst_width: i32,
) {
    let mut work_width: i32 = dst_width - 1 as i32
        & !(1 as i32);
    let mut r: i32 = work_width & 0 as i32;
    let mut n: i32 = work_width & !(0 as i32);
    let mut sa: *const u8 = src_ptr;
    let mut sb: *const u8 = src_ptr.offset(src_stride as isize);
    let mut da: *mut u8 = dst_ptr;
    let mut db: *mut u8 = dst_ptr.offset(dst_stride as isize);
    *da.offset(0 as i32 as isize) = (3 as i32
        * *sa.offset(0 as i32 as isize) as i32
        + *sb.offset(0 as i32 as isize) as i32
        + 2 as i32 >> 2 as i32) as u8;
    *db.offset(0 as i32 as isize) = (*sa
        .offset(0 as i32 as isize) as i32
        + 3 as i32
            * *sb.offset(0 as i32 as isize) as i32
        + 2 as i32 >> 2 as i32) as u8;
    if work_width > 0 as i32 {
        if n != 0 as i32 {
            ScaleRowUp2_Bilinear_C(
                sa,
                sb.offset_from(sa) as isize,
                da.offset(1 as i32 as isize),
                db.offset_from(da) as isize,
                n,
            );
        }
        ScaleRowUp2_Bilinear_C(
            sa.offset((n / 2 as i32) as isize),
            sb.offset_from(sa) as isize,
            da.offset(n as isize).offset(1 as i32 as isize),
            db.offset_from(da) as isize,
            r,
        );
    }
    *da.offset((dst_width - 1 as i32) as isize) = (3 as i32
        * *sa
            .offset(
                ((dst_width - 1 as i32) / 2 as i32) as isize,
            ) as i32
        + *sb
            .offset(
                ((dst_width - 1 as i32) / 2 as i32) as isize,
            ) as i32 + 2 as i32 >> 2 as i32)
        as u8;
    *db.offset((dst_width - 1 as i32) as isize) = (*sa
        .offset(((dst_width - 1 as i32) / 2 as i32) as isize)
        as i32
        + 3 as i32
            * *sb
                .offset(
                    ((dst_width - 1 as i32) / 2 as i32)
                        as isize,
                ) as i32 + 2 as i32 >> 2 as i32)
        as u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScaleRowUp2_Bilinear_16_Any_C")]
pub unsafe extern "C" fn ScaleRowUp2_Bilinear_16_Any_C(
    mut src_ptr: *const u16,
    mut src_stride: isize,
    mut dst_ptr: *mut u16,
    mut dst_stride: isize,
    mut dst_width: i32,
) {
    let mut work_width: i32 = dst_width - 1 as i32
        & !(1 as i32);
    let mut r: i32 = work_width & 0 as i32;
    let mut n: i32 = work_width & !(0 as i32);
    let mut sa: *const u16 = src_ptr;
    let mut sb: *const u16 = src_ptr.offset(src_stride as isize);
    let mut da: *mut u16 = dst_ptr;
    let mut db: *mut u16 = dst_ptr.offset(dst_stride as isize);
    *da.offset(0 as i32 as isize) = (3 as i32
        * *sa.offset(0 as i32 as isize) as i32
        + *sb.offset(0 as i32 as isize) as i32
        + 2 as i32 >> 2 as i32) as u16;
    *db.offset(0 as i32 as isize) = (*sa
        .offset(0 as i32 as isize) as i32
        + 3 as i32
            * *sb.offset(0 as i32 as isize) as i32
        + 2 as i32 >> 2 as i32) as u16;
    if work_width > 0 as i32 {
        if n != 0 as i32 {
            ScaleRowUp2_Bilinear_16_C(
                sa,
                sb.offset_from(sa) as isize,
                da.offset(1 as i32 as isize),
                db.offset_from(da) as isize,
                n,
            );
        }
        ScaleRowUp2_Bilinear_16_C(
            sa.offset((n / 2 as i32) as isize),
            sb.offset_from(sa) as isize,
            da.offset(n as isize).offset(1 as i32 as isize),
            db.offset_from(da) as isize,
            r,
        );
    }
    *da.offset((dst_width - 1 as i32) as isize) = (3 as i32
        * *sa
            .offset(
                ((dst_width - 1 as i32) / 2 as i32) as isize,
            ) as i32
        + *sb
            .offset(
                ((dst_width - 1 as i32) / 2 as i32) as isize,
            ) as i32 + 2 as i32 >> 2 as i32)
        as u16;
    *db.offset((dst_width - 1 as i32) as isize) = (*sa
        .offset(((dst_width - 1 as i32) / 2 as i32) as isize)
        as i32
        + 3 as i32
            * *sb
                .offset(
                    ((dst_width - 1 as i32) / 2 as i32)
                        as isize,
                ) as i32 + 2 as i32 >> 2 as i32)
        as u16;
}
