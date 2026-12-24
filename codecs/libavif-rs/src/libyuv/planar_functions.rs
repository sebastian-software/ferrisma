/*
 *  Copyright 2011 The LibYuv Project Authors. All rights reserved.
 *
 *  Use of this source code is governed by a BSD-style license
 *  that can be found in the LICENSE file in the root of the source
 *  tree. An additional intellectual property rights grant can be found
 *  in the file PATENTS. All contributing project authors may
 *  be found in the AUTHORS file in the root of the source tree.
 */

// Mechanically translated from upstream/libavif/third_party/libyuv/source/planar_functions.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_CopyRow_C")]
    fn CopyRow_C(src: *const u8, dst: *mut u8, count: i32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_CopyPlane")]
pub unsafe extern "C" fn CopyPlane(
    mut src_y: *const u8,
    mut src_stride_y: i32,
    mut dst_y: *mut u8,
    mut dst_stride_y: i32,
    mut width: i32,
    mut height: i32,
) {
    let mut y: i32 = 0;
    let mut CopyRow: Option<
        unsafe extern "C" fn(*const u8, *mut u8, i32) -> (),
    > = Some(
        CopyRow_C
            as unsafe extern "C" fn(*const u8, *mut u8, i32) -> (),
    );
    if width <= 0 as i32 || height == 0 as i32 {
        return;
    }
    if height < 0 as i32 {
        height = -height;
        dst_y = dst_y.offset(((height - 1 as i32) * dst_stride_y) as isize);
        dst_stride_y = -dst_stride_y;
    }
    if src_stride_y == width && dst_stride_y == width {
        width *= height;
        height = 1 as i32;
        dst_stride_y = 0 as i32;
        src_stride_y = dst_stride_y;
    }
    if src_y == dst_y as *const u8 && src_stride_y == dst_stride_y {
        return;
    }
    y = 0 as i32;
    while y < height {
        CopyRow.expect("non-null function pointer")(src_y, dst_y, width);
        src_y = src_y.offset(src_stride_y as isize);
        dst_y = dst_y.offset(dst_stride_y as isize);
        y += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_CopyPlane_16")]
pub unsafe extern "C" fn CopyPlane_16(
    mut src_y: *const u16,
    mut src_stride_y: i32,
    mut dst_y: *mut u16,
    mut dst_stride_y: i32,
    mut width: i32,
    mut height: i32,
) {
    CopyPlane(
        src_y as *const u8,
        src_stride_y * 2 as i32,
        dst_y as *mut u8,
        dst_stride_y * 2 as i32,
        width * 2 as i32,
        height,
    );
}
