/*
 *  Copyright 2011 The LibYuv Project Authors. All rights reserved.
 *
 *  Use of this source code is governed by a BSD-style license
 *  that can be found in the LICENSE file in the root of the source
 *  tree. An additional intellectual property rights grant can be found
 *  in the file PATENTS. All contributing project authors may
 *  be found in the AUTHORS file in the root of the source tree.
 */

// Ported from upstream/libavif/third_party/libyuv/source/scale.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::libyuv::planar_functions::{CopyPlane, CopyPlane_16};
use crate::libyuv::row_common::{InterpolateRow_16_C, InterpolateRow_C};
use crate::libyuv::scale_any::{
    ScaleRowUp2_Bilinear_16_Any_C, ScaleRowUp2_Bilinear_Any_C, ScaleRowUp2_Linear_16_Any_C,
    ScaleRowUp2_Linear_Any_C,
};
use crate::libyuv::scale_common::{
    kFilterBilinear, kFilterBox, kFilterLinear, kFilterNone, FilterMode, FixedDiv1_C, FixedDiv_C,
    ScaleAddRow_16_C, ScaleAddRow_C, ScaleColsUp2_16_C, ScaleColsUp2_C, ScaleCols_16_C,
    ScaleCols_C, ScaleFilterCols64_16_C, ScaleFilterCols64_C, ScaleFilterCols_16_C,
    ScaleFilterCols_C, ScaleFilterReduce, ScalePlaneVertical, ScalePlaneVertical_16, ScaleSlope,
};
use libc::{free, malloc, memset};

#[inline]
unsafe extern "C" fn Abs(v: i32) -> i32 {
    if v >= 0 {
        v
    } else {
        -v
    }
}
#[inline]
unsafe extern "C" fn SumPixels(iboxwidth: i32, src_ptr: *const u16) -> u32 {
    let mut sum: u32 = 0;
    let mut x: i32 = 0;
    x = 0;
    while x < iboxwidth {
        sum = sum.wrapping_add(*src_ptr.offset(x as isize) as u32);
        x += 1;
    }
    sum
}
#[inline]
unsafe extern "C" fn SumPixels_16(iboxwidth: i32, src_ptr: *const u32) -> u32 {
    let mut sum: u32 = 0;
    let mut x: i32 = 0;
    x = 0;
    while x < iboxwidth {
        sum = sum.wrapping_add(*src_ptr.offset(x as isize));
        x += 1;
    }
    sum
}
unsafe extern "C" fn ScaleAddCols2_C(
    dst_width: i32,
    boxheight: i32,
    mut x: i32,
    dx: i32,
    src_ptr: *const u16,
    mut dst_ptr: *mut u8,
) {
    let mut i: i32 = 0;
    let mut scaletbl: [i32; 2] = [0; 2];
    let minboxwidth: i32 = dx >> 16;
    let mut boxwidth: i32 = 0;
    scaletbl[0] = 65536 / ((if minboxwidth < 1 { 1 } else { minboxwidth }) * boxheight);
    scaletbl[1] = 65536
        / ((if (minboxwidth + 1) < 1 {
            1
        } else {
            minboxwidth + 1
        }) * boxheight);
    i = 0;
    while i < dst_width {
        let ix: i32 = x >> 16;
        x += dx;
        boxwidth = if (x >> 16) - ix < 1 {
            1
        } else {
            (x >> 16) - ix
        };
        let scaletbl_index: i32 = boxwidth - minboxwidth;
        let fresh2 = dst_ptr;
        dst_ptr = dst_ptr.add(1);
        *fresh2 = (SumPixels(boxwidth, src_ptr.offset(ix as isize))
            .wrapping_mul(scaletbl[scaletbl_index as usize] as u32)
            >> 16) as u8;
        i += 1;
    }
}
unsafe extern "C" fn ScaleAddCols2_16_C(
    dst_width: i32,
    boxheight: i32,
    mut x: i32,
    dx: i32,
    src_ptr: *const u32,
    mut dst_ptr: *mut u16,
) {
    let mut i: i32 = 0;
    let mut scaletbl: [i32; 2] = [0; 2];
    let minboxwidth: i32 = dx >> 16;
    let mut boxwidth: i32 = 0;
    scaletbl[0] = 65536 / ((if minboxwidth < 1 { 1 } else { minboxwidth }) * boxheight);
    scaletbl[1] = 65536
        / ((if (minboxwidth + 1) < 1 {
            1
        } else {
            minboxwidth + 1
        }) * boxheight);
    i = 0;
    while i < dst_width {
        let ix: i32 = x >> 16;
        x += dx;
        boxwidth = if (x >> 16) - ix < 1 {
            1
        } else {
            (x >> 16) - ix
        };
        let scaletbl_index: i32 = boxwidth - minboxwidth;
        let fresh4 = dst_ptr;
        dst_ptr = dst_ptr.add(1);
        *fresh4 = (SumPixels_16(boxwidth, src_ptr.offset(ix as isize))
            .wrapping_mul(scaletbl[scaletbl_index as usize] as u32)
            >> 16) as u16;
        i += 1;
    }
}
unsafe extern "C" fn ScaleAddCols0_C(
    dst_width: i32,
    boxheight: i32,
    x: i32,
    dx: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u8,
) {
    let scaleval: i32 = 65536 / boxheight;
    let mut i: i32 = 0;
    src_ptr = src_ptr.offset((x >> 16) as isize);
    i = 0;
    while i < dst_width {
        let fresh0 = dst_ptr;
        dst_ptr = dst_ptr.add(1);
        *fresh0 = (*src_ptr.offset(i as isize) as i32 * scaleval >> 16) as u8;
        i += 1;
    }
}
unsafe extern "C" fn ScaleAddCols1_C(
    dst_width: i32,
    boxheight: i32,
    mut x: i32,
    dx: i32,
    src_ptr: *const u16,
    mut dst_ptr: *mut u8,
) {
    let boxwidth: i32 = if (dx >> 16) < 1 { 1 } else { dx >> 16 };
    let scaleval: i32 = 65536 / (boxwidth * boxheight);
    let mut i: i32 = 0;
    x >>= 16;
    i = 0;
    while i < dst_width {
        let fresh1 = dst_ptr;
        dst_ptr = dst_ptr.add(1);
        *fresh1 = (SumPixels(boxwidth, src_ptr.offset(x as isize)).wrapping_mul(scaleval as u32)
            >> 16) as u8;
        x += boxwidth;
        i += 1;
    }
}
unsafe extern "C" fn ScaleAddCols1_16_C(
    dst_width: i32,
    boxheight: i32,
    mut x: i32,
    dx: i32,
    src_ptr: *const u32,
    mut dst_ptr: *mut u16,
) {
    let boxwidth: i32 = if (dx >> 16) < 1 { 1 } else { dx >> 16 };
    let scaleval: i32 = 65536 / (boxwidth * boxheight);
    let mut i: i32 = 0;
    i = 0;
    while i < dst_width {
        let fresh3 = dst_ptr;
        dst_ptr = dst_ptr.add(1);
        *fresh3 = (SumPixels_16(boxwidth, src_ptr.offset(x as isize)).wrapping_mul(scaleval as u32)
            >> 16) as u16;
        x += boxwidth;
        i += 1;
    }
}
unsafe extern "C" fn ScalePlaneBox(
    mut src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    src_ptr: *const u8,
    mut dst_ptr: *mut u8,
) -> i32 {
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut dx: i32 = 0;
    let mut dy: i32 = 0;
    let max_y: i32 = src_height << 16;
    ScaleSlope(
        src_width, src_height, dst_width, dst_height, kFilterBox, &mut x, &mut y, &mut dx, &mut dy,
    );
    src_width = Abs(src_width);
    let row16_mem: *mut core::ffi::c_void = malloc((src_width * 2 + 63) as usize);
    let mut row16: *mut u8 = (row16_mem as isize + 63 & !63_isize) as *mut u8;
    if row16.is_null() {
        return 1;
    }
    let ScaleAddCols: Option<unsafe extern "C" fn(i32, i32, i32, i32, *const u16, *mut u8) -> ()> =
        if dx & 0xffff != 0 {
            Some(
                ScaleAddCols2_C
                    as unsafe extern "C" fn(i32, i32, i32, i32, *const u16, *mut u8) -> (),
            )
        } else if dx != 0x10000 {
            Some(
                ScaleAddCols1_C
                    as unsafe extern "C" fn(i32, i32, i32, i32, *const u16, *mut u8) -> (),
            )
        } else {
            Some(
                ScaleAddCols0_C
                    as unsafe extern "C" fn(i32, i32, i32, i32, *const u16, *mut u8) -> (),
            )
        };
    let ScaleAddRow: Option<unsafe extern "C" fn(*const u8, *mut u16, i32) -> ()> =
        Some(ScaleAddRow_C as unsafe extern "C" fn(*const u8, *mut u16, i32) -> ());
    j = 0;
    while j < dst_height {
        let mut boxheight: i32 = 0;
        let iy: i32 = y >> 16;
        let mut src: *const u8 = src_ptr.offset((iy as i64 * src_stride as i64) as isize);
        y += dy;
        if y > max_y {
            y = max_y;
        }
        boxheight = if (y >> 16) - iy < 1 {
            1
        } else {
            (y >> 16) - iy
        };
        memset(row16 as *mut core::ffi::c_void, 0, (src_width * 2) as usize);
        k = 0;
        while k < boxheight {
            ScaleAddRow.expect("non-null function pointer")(src, row16 as *mut u16, src_width);
            src = src.offset(src_stride as isize);
            k += 1;
        }
        ScaleAddCols.expect("non-null function pointer")(
            dst_width,
            boxheight,
            x,
            dx,
            row16 as *mut u16,
            dst_ptr,
        );
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        j += 1;
    }
    free(row16_mem);
    row16 = core::ptr::null_mut();
    0
}
unsafe extern "C" fn ScalePlaneBox_16(
    mut src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) -> i32 {
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut dx: i32 = 0;
    let mut dy: i32 = 0;
    let max_y: i32 = src_height << 16;
    ScaleSlope(
        src_width, src_height, dst_width, dst_height, kFilterBox, &mut x, &mut y, &mut dx, &mut dy,
    );
    src_width = Abs(src_width);
    let row32_mem: *mut core::ffi::c_void = malloc((src_width * 4 + 63) as usize);
    let mut row32: *mut u8 = (row32_mem as isize + 63 & !63_isize) as *mut u8;
    if row32.is_null() {
        return 1;
    }
    let ScaleAddCols: Option<unsafe extern "C" fn(i32, i32, i32, i32, *const u32, *mut u16) -> ()> =
        if dx & 0xffff != 0 {
            Some(
                ScaleAddCols2_16_C
                    as unsafe extern "C" fn(i32, i32, i32, i32, *const u32, *mut u16) -> (),
            )
        } else {
            Some(
                ScaleAddCols1_16_C
                    as unsafe extern "C" fn(i32, i32, i32, i32, *const u32, *mut u16) -> (),
            )
        };
    let ScaleAddRow: Option<unsafe extern "C" fn(*const u16, *mut u32, i32) -> ()> =
        Some(ScaleAddRow_16_C as unsafe extern "C" fn(*const u16, *mut u32, i32) -> ());
    j = 0;
    while j < dst_height {
        let mut boxheight: i32 = 0;
        let iy: i32 = y >> 16;
        let mut src: *const u16 = src_ptr.offset((iy as i64 * src_stride as i64) as isize);
        y += dy;
        if y > max_y {
            y = max_y;
        }
        boxheight = if (y >> 16) - iy < 1 {
            1
        } else {
            (y >> 16) - iy
        };
        memset(row32 as *mut core::ffi::c_void, 0, (src_width * 4) as usize);
        k = 0;
        while k < boxheight {
            ScaleAddRow.expect("non-null function pointer")(src, row32 as *mut u32, src_width);
            src = src.offset(src_stride as isize);
            k += 1;
        }
        ScaleAddCols.expect("non-null function pointer")(
            dst_width,
            boxheight,
            x,
            dx,
            row32 as *mut u32,
            dst_ptr,
        );
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        j += 1;
    }
    free(row32_mem);
    row32 = core::ptr::null_mut();
    0
}
unsafe extern "C" fn ScalePlaneBilinearDown(
    mut src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    src_ptr: *const u8,
    mut dst_ptr: *mut u8,
    filtering: FilterMode,
) -> i32 {
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut dx: i32 = 0;
    let mut dy: i32 = 0;
    let row_mem: *mut core::ffi::c_void = malloc((src_width + 63) as usize);
    let mut row: *mut u8 = (row_mem as isize + 63 & !63_isize) as *mut u8;
    if row.is_null() {
        return 1;
    }
    let max_y: i32 = (src_height - 1) << 16;
    let mut j: i32 = 0;
    let ScaleFilterCols: Option<unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ()> =
        if src_width >= 32768 {
            Some(
                ScaleFilterCols64_C
                    as unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> (),
            )
        } else {
            Some(ScaleFilterCols_C as unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ())
        };
    let InterpolateRow: Option<unsafe extern "C" fn(*mut u8, *const u8, isize, i32, i32) -> ()> =
        Some(InterpolateRow_C as unsafe extern "C" fn(*mut u8, *const u8, isize, i32, i32) -> ());
    ScaleSlope(
        src_width, src_height, dst_width, dst_height, filtering, &mut x, &mut y, &mut dx, &mut dy,
    );
    src_width = Abs(src_width);
    if y > max_y {
        y = max_y;
    }
    j = 0;
    while j < dst_height {
        let yi: i32 = y >> 16;
        let src: *const u8 = src_ptr.offset((yi as i64 * src_stride as i64) as isize);
        if filtering == kFilterLinear {
            ScaleFilterCols.expect("non-null function pointer")(dst_ptr, src, dst_width, x, dx);
        } else {
            let yf: i32 = y >> 8 & 255;
            InterpolateRow.expect("non-null function pointer")(
                row,
                src,
                src_stride as isize,
                src_width,
                yf,
            );
            ScaleFilterCols.expect("non-null function pointer")(dst_ptr, row, dst_width, x, dx);
        }
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        y += dy;
        if y > max_y {
            y = max_y;
        }
        j += 1;
    }
    free(row_mem);
    row = core::ptr::null_mut();
    0
}
unsafe extern "C" fn ScalePlaneBilinearDown_16(
    mut src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    src_ptr: *const u16,
    mut dst_ptr: *mut u16,
    filtering: FilterMode,
) -> i32 {
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut dx: i32 = 0;
    let mut dy: i32 = 0;
    let row_mem: *mut core::ffi::c_void = malloc((src_width * 2 + 63) as usize);
    let mut row: *mut u8 = (row_mem as isize + 63 & !63_isize) as *mut u8;
    if row.is_null() {
        return 1;
    }
    let max_y: i32 = (src_height - 1) << 16;
    let mut j: i32 = 0;
    let ScaleFilterCols: Option<unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> ()> =
        if src_width >= 32768 {
            Some(
                ScaleFilterCols64_16_C
                    as unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> (),
            )
        } else {
            Some(
                ScaleFilterCols_16_C
                    as unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> (),
            )
        };
    let InterpolateRow: Option<unsafe extern "C" fn(*mut u16, *const u16, isize, i32, i32) -> ()> =
        Some(
            InterpolateRow_16_C
                as unsafe extern "C" fn(*mut u16, *const u16, isize, i32, i32) -> (),
        );
    ScaleSlope(
        src_width, src_height, dst_width, dst_height, filtering, &mut x, &mut y, &mut dx, &mut dy,
    );
    src_width = Abs(src_width);
    if y > max_y {
        y = max_y;
    }
    j = 0;
    while j < dst_height {
        let yi: i32 = y >> 16;
        let src: *const u16 = src_ptr.offset((yi as i64 * src_stride as i64) as isize);
        if filtering == kFilterLinear {
            ScaleFilterCols.expect("non-null function pointer")(dst_ptr, src, dst_width, x, dx);
        } else {
            let yf: i32 = y >> 8 & 255;
            InterpolateRow.expect("non-null function pointer")(
                row as *mut u16,
                src,
                src_stride as isize,
                src_width,
                yf,
            );
            ScaleFilterCols.expect("non-null function pointer")(
                dst_ptr,
                row as *mut u16,
                dst_width,
                x,
                dx,
            );
        }
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        y += dy;
        if y > max_y {
            y = max_y;
        }
        j += 1;
    }
    free(row_mem);
    row = core::ptr::null_mut();
    0
}
unsafe extern "C" fn ScalePlaneBilinearUp(
    mut src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    src_ptr: *const u8,
    mut dst_ptr: *mut u8,
    filtering: FilterMode,
) -> i32 {
    let mut j: i32 = 0;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut dx: i32 = 0;
    let mut dy: i32 = 0;
    let max_y: i32 = (src_height - 1) << 16;
    let InterpolateRow: Option<unsafe extern "C" fn(*mut u8, *const u8, isize, i32, i32) -> ()> =
        Some(InterpolateRow_C as unsafe extern "C" fn(*mut u8, *const u8, isize, i32, i32) -> ());
    let mut ScaleFilterCols: Option<unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ()> =
        if filtering != 0 {
            Some(ScaleFilterCols_C as unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ())
        } else {
            Some(ScaleCols_C as unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ())
        };
    ScaleSlope(
        src_width, src_height, dst_width, dst_height, filtering, &mut x, &mut y, &mut dx, &mut dy,
    );
    src_width = Abs(src_width);
    if filtering != 0 && src_width >= 32768 {
        ScaleFilterCols = Some(
            ScaleFilterCols64_C as unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> (),
        )
            as Option<unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ()>;
    }
    if filtering as u64 == 0 && src_width * 2 == dst_width && x < 0x8000 {
        ScaleFilterCols =
            Some(ScaleColsUp2_C as unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ())
                as Option<unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ()>;
    }
    if y > max_y {
        y = max_y;
    }
    let mut yi: i32 = y >> 16;
    let mut src: *const u8 = src_ptr.offset((yi as i64 * src_stride as i64) as isize);
    let row_size: i32 = dst_width + 31 & !(31);
    let row_mem: *mut core::ffi::c_void = malloc((row_size * 2 + 63) as usize);
    let mut row: *mut u8 = (row_mem as isize + 63 & !63_isize) as *mut u8;
    if row.is_null() {
        return 1;
    }
    let mut rowptr: *mut u8 = row;
    let mut rowstride: i32 = row_size;
    let mut lasty: i32 = yi;
    ScaleFilterCols.expect("non-null function pointer")(rowptr, src, dst_width, x, dx);
    if src_height > 1 {
        src = src.offset(src_stride as isize);
    }
    ScaleFilterCols.expect("non-null function pointer")(
        rowptr.offset(rowstride as isize),
        src,
        dst_width,
        x,
        dx,
    );
    if src_height > 2 {
        src = src.offset(src_stride as isize);
    }
    j = 0;
    while j < dst_height {
        yi = y >> 16;
        if yi != lasty {
            if y > max_y {
                y = max_y;
                yi = y >> 16;
                src = src_ptr.offset((yi as i64 * src_stride as i64) as isize);
            }
            if yi != lasty {
                ScaleFilterCols.expect("non-null function pointer")(rowptr, src, dst_width, x, dx);
                rowptr = rowptr.offset(rowstride as isize);
                rowstride = -rowstride;
                lasty = yi;
                if (y + 65536) < max_y {
                    src = src.offset(src_stride as isize);
                }
            }
        }
        if filtering == kFilterLinear {
            InterpolateRow.expect("non-null function pointer")(dst_ptr, rowptr, 0, dst_width, 0);
        } else {
            let yf: i32 = y >> 8 & 255;
            InterpolateRow.expect("non-null function pointer")(
                dst_ptr,
                rowptr,
                rowstride as isize,
                dst_width,
                yf,
            );
        }
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        y += dy;
        j += 1;
    }
    free(row_mem);
    row = core::ptr::null_mut();
    0
}
unsafe extern "C" fn ScalePlaneUp2_Linear(
    src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    src_ptr: *const u8,
    mut dst_ptr: *mut u8,
) {
    let ScaleRowUp: Option<unsafe extern "C" fn(*const u8, *mut u8, i32) -> ()> =
        Some(ScaleRowUp2_Linear_Any_C as unsafe extern "C" fn(*const u8, *mut u8, i32) -> ());
    let mut i: i32 = 0;
    let mut y: i32 = 0;
    let mut dy: i32 = 0;
    if dst_height == 1 {
        ScaleRowUp.expect("non-null function pointer")(
            src_ptr.offset((((src_height - 1) / 2) as i64 * src_stride as i64) as isize),
            dst_ptr,
            dst_width,
        );
    } else {
        dy = FixedDiv_C(src_height - 1, dst_height - 1);
        y = ((1) << 15) - 1;
        i = 0;
        while i < dst_height {
            ScaleRowUp.expect("non-null function pointer")(
                src_ptr.offset(((y >> 16) as i64 * src_stride as i64) as isize),
                dst_ptr,
                dst_width,
            );
            dst_ptr = dst_ptr.offset(dst_stride as isize);
            y += dy;
            i += 1;
        }
    };
}
unsafe extern "C" fn ScalePlaneUp2_Bilinear(
    src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    mut src_ptr: *const u8,
    mut dst_ptr: *mut u8,
) {
    let Scale2RowUp: Option<unsafe extern "C" fn(*const u8, isize, *mut u8, isize, i32) -> ()> =
        Some(
            ScaleRowUp2_Bilinear_Any_C
                as unsafe extern "C" fn(*const u8, isize, *mut u8, isize, i32) -> (),
        );
    let mut x: i32 = 0;
    Scale2RowUp.expect("non-null function pointer")(src_ptr, 0, dst_ptr, 0, dst_width);
    dst_ptr = dst_ptr.offset(dst_stride as isize);
    x = 0;
    while x < src_height - 1 {
        Scale2RowUp.expect("non-null function pointer")(
            src_ptr,
            src_stride as isize,
            dst_ptr,
            dst_stride as isize,
            dst_width,
        );
        src_ptr = src_ptr.offset(src_stride as isize);
        dst_ptr = dst_ptr.offset((2 * dst_stride) as isize);
        x += 1;
    }
    if dst_height & 1 == 0 {
        Scale2RowUp.expect("non-null function pointer")(src_ptr, 0, dst_ptr, 0, dst_width);
    }
}
unsafe extern "C" fn ScalePlaneUp2_12_Linear(
    src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) {
    let ScaleRowUp: Option<unsafe extern "C" fn(*const u16, *mut u16, i32) -> ()> =
        Some(ScaleRowUp2_Linear_16_Any_C as unsafe extern "C" fn(*const u16, *mut u16, i32) -> ());
    let mut i: i32 = 0;
    let mut y: i32 = 0;
    let mut dy: i32 = 0;
    if dst_height == 1 {
        ScaleRowUp.expect("non-null function pointer")(
            src_ptr.offset((((src_height - 1) / 2) as i64 * src_stride as i64) as isize),
            dst_ptr,
            dst_width,
        );
    } else {
        dy = FixedDiv_C(src_height - 1, dst_height - 1);
        y = ((1) << 15) - 1;
        i = 0;
        while i < dst_height {
            ScaleRowUp.expect("non-null function pointer")(
                src_ptr.offset(((y >> 16) as i64 * src_stride as i64) as isize),
                dst_ptr,
                dst_width,
            );
            dst_ptr = dst_ptr.offset(dst_stride as isize);
            y += dy;
            i += 1;
        }
    };
}
unsafe extern "C" fn ScalePlaneUp2_12_Bilinear(
    src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) {
    let Scale2RowUp: Option<unsafe extern "C" fn(*const u16, isize, *mut u16, isize, i32) -> ()> =
        Some(
            ScaleRowUp2_Bilinear_16_Any_C
                as unsafe extern "C" fn(*const u16, isize, *mut u16, isize, i32) -> (),
        );
    let mut x: i32 = 0;
    Scale2RowUp.expect("non-null function pointer")(src_ptr, 0, dst_ptr, 0, dst_width);
    dst_ptr = dst_ptr.offset(dst_stride as isize);
    x = 0;
    while x < src_height - 1 {
        Scale2RowUp.expect("non-null function pointer")(
            src_ptr,
            src_stride as isize,
            dst_ptr,
            dst_stride as isize,
            dst_width,
        );
        src_ptr = src_ptr.offset(src_stride as isize);
        dst_ptr = dst_ptr.offset((2 * dst_stride) as isize);
        x += 1;
    }
    if dst_height & 1 == 0 {
        Scale2RowUp.expect("non-null function pointer")(src_ptr, 0, dst_ptr, 0, dst_width);
    }
}
unsafe extern "C" fn ScalePlaneUp2_16_Linear(
    src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) {
    let ScaleRowUp: Option<unsafe extern "C" fn(*const u16, *mut u16, i32) -> ()> =
        Some(ScaleRowUp2_Linear_16_Any_C as unsafe extern "C" fn(*const u16, *mut u16, i32) -> ());
    let mut i: i32 = 0;
    let mut y: i32 = 0;
    let mut dy: i32 = 0;
    if dst_height == 1 {
        ScaleRowUp.expect("non-null function pointer")(
            src_ptr.offset((((src_height - 1) / 2) as i64 * src_stride as i64) as isize),
            dst_ptr,
            dst_width,
        );
    } else {
        dy = FixedDiv_C(src_height - 1, dst_height - 1);
        y = ((1) << 15) - 1;
        i = 0;
        while i < dst_height {
            ScaleRowUp.expect("non-null function pointer")(
                src_ptr.offset(((y >> 16) as i64 * src_stride as i64) as isize),
                dst_ptr,
                dst_width,
            );
            dst_ptr = dst_ptr.offset(dst_stride as isize);
            y += dy;
            i += 1;
        }
    };
}
unsafe extern "C" fn ScalePlaneUp2_16_Bilinear(
    src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) {
    let Scale2RowUp: Option<unsafe extern "C" fn(*const u16, isize, *mut u16, isize, i32) -> ()> =
        Some(
            ScaleRowUp2_Bilinear_16_Any_C
                as unsafe extern "C" fn(*const u16, isize, *mut u16, isize, i32) -> (),
        );
    let mut x: i32 = 0;
    Scale2RowUp.expect("non-null function pointer")(src_ptr, 0, dst_ptr, 0, dst_width);
    dst_ptr = dst_ptr.offset(dst_stride as isize);
    x = 0;
    while x < src_height - 1 {
        Scale2RowUp.expect("non-null function pointer")(
            src_ptr,
            src_stride as isize,
            dst_ptr,
            dst_stride as isize,
            dst_width,
        );
        src_ptr = src_ptr.offset(src_stride as isize);
        dst_ptr = dst_ptr.offset((2 * dst_stride) as isize);
        x += 1;
    }
    if dst_height & 1 == 0 {
        Scale2RowUp.expect("non-null function pointer")(src_ptr, 0, dst_ptr, 0, dst_width);
    }
}
unsafe extern "C" fn ScalePlaneBilinearUp_16(
    mut src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    src_ptr: *const u16,
    mut dst_ptr: *mut u16,
    filtering: FilterMode,
) -> i32 {
    let mut j: i32 = 0;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut dx: i32 = 0;
    let mut dy: i32 = 0;
    let max_y: i32 = (src_height - 1) << 16;
    let InterpolateRow: Option<unsafe extern "C" fn(*mut u16, *const u16, isize, i32, i32) -> ()> =
        Some(
            InterpolateRow_16_C
                as unsafe extern "C" fn(*mut u16, *const u16, isize, i32, i32) -> (),
        );
    let mut ScaleFilterCols: Option<
        unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> (),
    > = if filtering != 0 {
        Some(
            ScaleFilterCols_16_C as unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> (),
        )
    } else {
        Some(ScaleCols_16_C as unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> ())
    };
    ScaleSlope(
        src_width, src_height, dst_width, dst_height, filtering, &mut x, &mut y, &mut dx, &mut dy,
    );
    src_width = Abs(src_width);
    if filtering != 0 && src_width >= 32768 {
        ScaleFilterCols = Some(
            ScaleFilterCols64_16_C
                as unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> (),
        )
            as Option<unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> ()>;
    }
    if filtering as u64 == 0 && src_width * 2 == dst_width && x < 0x8000 {
        ScaleFilterCols = Some(
            ScaleColsUp2_16_C as unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> (),
        )
            as Option<unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> ()>;
    }
    if y > max_y {
        y = max_y;
    }
    let mut yi: i32 = y >> 16;
    let mut src: *const u16 = src_ptr.offset((yi as i64 * src_stride as i64) as isize);
    let row_size: i32 = dst_width + 31 & !(31);
    let row_mem: *mut core::ffi::c_void = malloc((row_size * 4 + 63) as usize);
    let mut row: *mut u8 = (row_mem as isize + 63 & !63_isize) as *mut u8;
    let mut rowstride: i32 = row_size;
    let mut lasty: i32 = yi;
    let mut rowptr: *mut u16 = row as *mut u16;
    if row.is_null() {
        return 1;
    }
    ScaleFilterCols.expect("non-null function pointer")(rowptr, src, dst_width, x, dx);
    if src_height > 1 {
        src = src.offset(src_stride as isize);
    }
    ScaleFilterCols.expect("non-null function pointer")(
        rowptr.offset(rowstride as isize),
        src,
        dst_width,
        x,
        dx,
    );
    if src_height > 2 {
        src = src.offset(src_stride as isize);
    }
    j = 0;
    while j < dst_height {
        yi = y >> 16;
        if yi != lasty {
            if y > max_y {
                y = max_y;
                yi = y >> 16;
                src = src_ptr.offset((yi as i64 * src_stride as i64) as isize);
            }
            if yi != lasty {
                ScaleFilterCols.expect("non-null function pointer")(rowptr, src, dst_width, x, dx);
                rowptr = rowptr.offset(rowstride as isize);
                rowstride = -rowstride;
                lasty = yi;
                if (y + 65536) < max_y {
                    src = src.offset(src_stride as isize);
                }
            }
        }
        if filtering == kFilterLinear {
            InterpolateRow.expect("non-null function pointer")(dst_ptr, rowptr, 0, dst_width, 0);
        } else {
            let yf: i32 = y >> 8 & 255;
            InterpolateRow.expect("non-null function pointer")(
                dst_ptr,
                rowptr,
                rowstride as isize,
                dst_width,
                yf,
            );
        }
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        y += dy;
        j += 1;
    }
    free(row_mem);
    row = core::ptr::null_mut();
    0
}
unsafe extern "C" fn ScalePlaneSimple(
    mut src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    src_ptr: *const u8,
    mut dst_ptr: *mut u8,
) {
    let mut i: i32 = 0;
    let mut ScaleCols: Option<unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ()> =
        Some(ScaleCols_C as unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ());
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut dx: i32 = 0;
    let mut dy: i32 = 0;
    ScaleSlope(
        src_width,
        src_height,
        dst_width,
        dst_height,
        kFilterNone,
        &mut x,
        &mut y,
        &mut dx,
        &mut dy,
    );
    src_width = Abs(src_width);
    if src_width * 2 == dst_width && x < 0x8000 {
        ScaleCols =
            Some(ScaleColsUp2_C as unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ())
                as Option<unsafe extern "C" fn(*mut u8, *const u8, i32, i32, i32) -> ()>;
    }
    i = 0;
    while i < dst_height {
        ScaleCols.expect("non-null function pointer")(
            dst_ptr,
            src_ptr.offset(((y >> 16) as i64 * src_stride as i64) as isize),
            dst_width,
            x,
            dx,
        );
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        y += dy;
        i += 1;
    }
}
unsafe extern "C" fn ScalePlaneSimple_16(
    mut src_width: i32,
    src_height: i32,
    dst_width: i32,
    dst_height: i32,
    src_stride: i32,
    dst_stride: i32,
    src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) {
    let mut i: i32 = 0;
    let mut ScaleCols: Option<unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> ()> =
        Some(ScaleCols_16_C as unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> ());
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let mut dx: i32 = 0;
    let mut dy: i32 = 0;
    ScaleSlope(
        src_width,
        src_height,
        dst_width,
        dst_height,
        kFilterNone,
        &mut x,
        &mut y,
        &mut dx,
        &mut dy,
    );
    src_width = Abs(src_width);
    if src_width * 2 == dst_width && x < 0x8000 {
        ScaleCols = Some(
            ScaleColsUp2_16_C as unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> (),
        )
            as Option<unsafe extern "C" fn(*mut u16, *const u16, i32, i32, i32) -> ()>;
    }
    i = 0;
    while i < dst_height {
        ScaleCols.expect("non-null function pointer")(
            dst_ptr,
            src_ptr.offset(((y >> 16) as i64 * src_stride as i64) as isize),
            dst_width,
            x,
            dx,
        );
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        y += dy;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScalePlane")]
pub unsafe extern "C" fn ScalePlane(
    mut src: *const u8,
    mut src_stride: i32,
    src_width: i32,
    mut src_height: i32,
    dst: *mut u8,
    dst_stride: i32,
    dst_width: i32,
    dst_height: i32,
    mut filtering: FilterMode,
) -> i32 {
    filtering = ScaleFilterReduce(src_width, src_height, dst_width, dst_height, filtering);
    if src_height < 0 {
        src_height = -src_height;
        src = src.offset(((src_height - 1) as i64 * src_stride as i64) as isize);
        src_stride = -src_stride;
    }
    if dst_width == src_width && dst_height == src_height {
        CopyPlane(src, src_stride, dst, dst_stride, dst_width, dst_height);
        return 0;
    }
    if dst_width == src_width && filtering != kFilterBox {
        let mut dy: i32 = 0;
        let mut y: i32 = 0;
        if dst_height <= src_height {
            dy = FixedDiv_C(src_height, dst_height);
            y = if dy < 0 {
                -((-dy >> 1) + -(32768))
            } else {
                (dy >> 1) + -(32768)
            };
        } else if src_height > 1 && dst_height > 1 {
            dy = FixedDiv1_C(src_height, dst_height);
        }
        ScalePlaneVertical(
            src_height, dst_width, dst_height, src_stride, dst_stride, src, dst, 0, y, dy, 1,
            filtering,
        );
        return 0;
    }
    if filtering == kFilterBox && (dst_height * 2) < src_height {
        return ScalePlaneBox(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
        );
    }
    if (dst_width + 1) / 2 == src_width && filtering == kFilterLinear {
        ScalePlaneUp2_Linear(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
        );
        return 0;
    }
    if (dst_height + 1) / 2 == src_height
        && (dst_width + 1) / 2 == src_width
        && (filtering == kFilterBilinear || filtering == kFilterBox)
    {
        ScalePlaneUp2_Bilinear(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
        );
        return 0;
    }
    if filtering != 0 && dst_height > src_height {
        return ScalePlaneBilinearUp(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
            filtering,
        );
    }
    if filtering as u64 != 0 {
        return ScalePlaneBilinearDown(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
            filtering,
        );
    }
    ScalePlaneSimple(
        src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
    );
    0
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScalePlane_16")]
pub unsafe extern "C" fn ScalePlane_16(
    mut src: *const u16,
    mut src_stride: i32,
    src_width: i32,
    mut src_height: i32,
    dst: *mut u16,
    dst_stride: i32,
    dst_width: i32,
    dst_height: i32,
    mut filtering: FilterMode,
) -> i32 {
    filtering = ScaleFilterReduce(src_width, src_height, dst_width, dst_height, filtering);
    if src_height < 0 {
        src_height = -src_height;
        src = src.offset(((src_height - 1) as i64 * src_stride as i64) as isize);
        src_stride = -src_stride;
    }
    if dst_width == src_width && dst_height == src_height {
        CopyPlane_16(src, src_stride, dst, dst_stride, dst_width, dst_height);
        return 0;
    }
    if dst_width == src_width && filtering != kFilterBox {
        let mut dy: i32 = 0;
        let mut y: i32 = 0;
        if dst_height <= src_height {
            dy = FixedDiv_C(src_height, dst_height);
            y = if dy < 0 {
                -((-dy >> 1) + -(32768))
            } else {
                (dy >> 1) + -(32768)
            };
        } else if src_height > 1 && dst_height > 1 {
            dy = FixedDiv1_C(src_height, dst_height);
        }
        ScalePlaneVertical_16(
            src_height, dst_width, dst_height, src_stride, dst_stride, src, dst, 0, y, dy, 1,
            filtering,
        );
        return 0;
    }
    if filtering == kFilterBox && (dst_height * 2) < src_height {
        return ScalePlaneBox_16(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
        );
    }
    if (dst_width + 1) / 2 == src_width && filtering == kFilterLinear {
        ScalePlaneUp2_16_Linear(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
        );
        return 0;
    }
    if (dst_height + 1) / 2 == src_height
        && (dst_width + 1) / 2 == src_width
        && (filtering == kFilterBilinear || filtering == kFilterBox)
    {
        ScalePlaneUp2_16_Bilinear(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
        );
        return 0;
    }
    if filtering != 0 && dst_height > src_height {
        return ScalePlaneBilinearUp_16(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
            filtering,
        );
    }
    if filtering as u64 != 0 {
        return ScalePlaneBilinearDown_16(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
            filtering,
        );
    }
    ScalePlaneSimple_16(
        src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
    );
    0
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScalePlane_12")]
pub unsafe extern "C" fn ScalePlane_12(
    mut src: *const u16,
    mut src_stride: i32,
    src_width: i32,
    mut src_height: i32,
    dst: *mut u16,
    dst_stride: i32,
    dst_width: i32,
    dst_height: i32,
    mut filtering: FilterMode,
) -> i32 {
    filtering = ScaleFilterReduce(src_width, src_height, dst_width, dst_height, filtering);
    if src_height < 0 {
        src_height = -src_height;
        src = src.offset(((src_height - 1) as i64 * src_stride as i64) as isize);
        src_stride = -src_stride;
    }
    if (dst_width + 1) / 2 == src_width && filtering == kFilterLinear {
        ScalePlaneUp2_12_Linear(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
        );
        return 0;
    }
    if (dst_height + 1) / 2 == src_height
        && (dst_width + 1) / 2 == src_width
        && (filtering == kFilterBilinear || filtering == kFilterBox)
    {
        ScalePlaneUp2_12_Bilinear(
            src_width, src_height, dst_width, dst_height, src_stride, dst_stride, src, dst,
        );
        return 0;
    }
    ScalePlane_16(
        src, src_stride, src_width, src_height, dst, dst_stride, dst_width, dst_height, filtering,
    )
}
