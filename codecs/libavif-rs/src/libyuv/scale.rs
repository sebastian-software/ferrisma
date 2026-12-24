/*
 *  Copyright 2011 The LibYuv Project Authors. All rights reserved.
 *
 *  Use of this source code is governed by a BSD-style license
 *  that can be found in the LICENSE file in the root of the source
 *  tree. An additional intellectual property rights grant can be found
 *  in the file PATENTS. All contributing project authors may
 *  be found in the AUTHORS file in the root of the source tree.
 */

// Mechanically translated from upstream/libavif/third_party/libyuv/source/scale.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    fn memset(
        __b: *mut core::ffi::c_void,
        __c: i32,
        __len: usize,
    ) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_CopyPlane")]
    fn CopyPlane(
        src_y: *const u8,
        src_stride_y: i32,
        dst_y: *mut u8,
        dst_stride_y: i32,
        width: i32,
        height: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_CopyPlane_16")]
    fn CopyPlane_16(
        src_y: *const u16,
        src_stride_y: i32,
        dst_y: *mut u16,
        dst_stride_y: i32,
        width: i32,
        height: i32,
    );
    fn malloc(__size: usize) -> *mut core::ffi::c_void;
    fn free(_: *mut core::ffi::c_void);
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
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScalePlaneVertical")]
    fn ScalePlaneVertical(
        src_height: i32,
        dst_width: i32,
        dst_height: i32,
        src_stride: i32,
        dst_stride: i32,
        src_argb: *const u8,
        dst_argb: *mut u8,
        x: i32,
        y: i32,
        dy: i32,
        bpp: i32,
        filtering: FilterMode,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScalePlaneVertical_16")]
    fn ScalePlaneVertical_16(
        src_height: i32,
        dst_width: i32,
        dst_height: i32,
        src_stride: i32,
        dst_stride: i32,
        src_argb: *const u16,
        dst_argb: *mut u16,
        x: i32,
        y: i32,
        dy: i32,
        wpp: i32,
        filtering: FilterMode,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleFilterReduce")]
    fn ScaleFilterReduce(
        src_width: i32,
        src_height: i32,
        dst_width: i32,
        dst_height: i32,
        filtering: FilterMode,
    ) -> FilterMode;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_FixedDiv_C")]
    fn FixedDiv_C(num: i32, div: i32) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_FixedDiv1_C")]
    fn FixedDiv1_C(num: i32, div: i32) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleSlope")]
    fn ScaleSlope(
        src_width: i32,
        src_height: i32,
        dst_width: i32,
        dst_height: i32,
        filtering: FilterMode,
        x: *mut i32,
        y: *mut i32,
        dx: *mut i32,
        dy: *mut i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleRowUp2_Linear_Any_C")]
    fn ScaleRowUp2_Linear_Any_C(
        src_ptr: *const u8,
        dst_ptr: *mut u8,
        dst_width: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleRowUp2_Bilinear_Any_C")]
    fn ScaleRowUp2_Bilinear_Any_C(
        src_ptr: *const u8,
        src_stride: isize,
        dst_ptr: *mut u8,
        dst_stride: isize,
        dst_width: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleRowUp2_Linear_16_Any_C")]
    fn ScaleRowUp2_Linear_16_Any_C(
        src_ptr: *const u16,
        dst_ptr: *mut u16,
        dst_width: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleRowUp2_Bilinear_16_Any_C")]
    fn ScaleRowUp2_Bilinear_16_Any_C(
        src_ptr: *const u16,
        src_stride: isize,
        dst_ptr: *mut u16,
        dst_stride: isize,
        dst_width: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleCols_C")]
    fn ScaleCols_C(
        dst_ptr: *mut u8,
        src_ptr: *const u8,
        dst_width: i32,
        x: i32,
        dx: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleCols_16_C")]
    fn ScaleCols_16_C(
        dst_ptr: *mut u16,
        src_ptr: *const u16,
        dst_width: i32,
        x: i32,
        dx: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleColsUp2_C")]
    fn ScaleColsUp2_C(
        dst_ptr: *mut u8,
        src_ptr: *const u8,
        dst_width: i32,
        _: i32,
        _: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleColsUp2_16_C")]
    fn ScaleColsUp2_16_C(
        dst_ptr: *mut u16,
        src_ptr: *const u16,
        dst_width: i32,
        _: i32,
        _: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleFilterCols_C")]
    fn ScaleFilterCols_C(
        dst_ptr: *mut u8,
        src_ptr: *const u8,
        dst_width: i32,
        x: i32,
        dx: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleFilterCols_16_C")]
    fn ScaleFilterCols_16_C(
        dst_ptr: *mut u16,
        src_ptr: *const u16,
        dst_width: i32,
        x: i32,
        dx: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleFilterCols64_C")]
    fn ScaleFilterCols64_C(
        dst_ptr: *mut u8,
        src_ptr: *const u8,
        dst_width: i32,
        x32: i32,
        dx: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleFilterCols64_16_C")]
    fn ScaleFilterCols64_16_C(
        dst_ptr: *mut u16,
        src_ptr: *const u16,
        dst_width: i32,
        x32: i32,
        dx: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleAddRow_C")]
    fn ScaleAddRow_C(
        src_ptr: *const u8,
        dst_ptr: *mut u16,
        src_width: i32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScaleAddRow_16_C")]
    fn ScaleAddRow_16_C(
        src_ptr: *const u16,
        dst_ptr: *mut u32,
        src_width: i32,
    );
}
pub type FilterMode = u32;
pub const kFilterBox: FilterMode = 3;
pub const kFilterBilinear: FilterMode = 2;
pub const kFilterLinear: FilterMode = 1;
pub const kFilterNone: FilterMode = 0;
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
#[inline]
unsafe extern "C" fn Abs(mut v: i32) -> i32 {
    return if v >= 0 as i32 { v } else { -v };
}
#[inline]
unsafe extern "C" fn SumPixels(
    mut iboxwidth: i32,
    mut src_ptr: *const u16,
) -> u32 {
    let mut sum: u32 = 0 as u32;
    let mut x: i32 = 0;
    x = 0 as i32;
    while x < iboxwidth {
        sum = sum.wrapping_add(*src_ptr.offset(x as isize) as u32);
        x += 1;
    }
    return sum;
}
#[inline]
unsafe extern "C" fn SumPixels_16(
    mut iboxwidth: i32,
    mut src_ptr: *const u32,
) -> u32 {
    let mut sum: u32 = 0 as u32;
    let mut x: i32 = 0;
    x = 0 as i32;
    while x < iboxwidth {
        sum = sum.wrapping_add(*src_ptr.offset(x as isize));
        x += 1;
    }
    return sum;
}
unsafe extern "C" fn ScaleAddCols2_C(
    mut dst_width: i32,
    mut boxheight: i32,
    mut x: i32,
    mut dx: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u8,
) {
    let mut i: i32 = 0;
    let mut scaletbl: [i32; 2] = [0; 2];
    let mut minboxwidth: i32 = dx >> 16 as i32;
    let mut boxwidth: i32 = 0;
    scaletbl[0 as i32 as usize] = 65536 as i32
        / ((if minboxwidth < 1 as i32 {
            1 as i32
        } else {
            minboxwidth
        }) * boxheight);
    scaletbl[1 as i32 as usize] = 65536 as i32
        / ((if (minboxwidth + 1 as i32) < 1 as i32 {
            1 as i32
        } else {
            minboxwidth + 1 as i32
        }) * boxheight);
    i = 0 as i32;
    while i < dst_width {
        let mut ix: i32 = x >> 16 as i32;
        x += dx;
        boxwidth = if (x >> 16 as i32) - ix < 1 as i32 {
            1 as i32
        } else {
            (x >> 16 as i32) - ix
        };
        let mut scaletbl_index: i32 = boxwidth - minboxwidth;
        let fresh2 = dst_ptr;
        dst_ptr = dst_ptr.offset(1);
        *fresh2 = ((SumPixels(boxwidth, src_ptr.offset(ix as isize)))
            .wrapping_mul(scaletbl[scaletbl_index as usize] as u32)
            >> 16 as i32) as u8;
        i += 1;
    }
}
unsafe extern "C" fn ScaleAddCols2_16_C(
    mut dst_width: i32,
    mut boxheight: i32,
    mut x: i32,
    mut dx: i32,
    mut src_ptr: *const u32,
    mut dst_ptr: *mut u16,
) {
    let mut i: i32 = 0;
    let mut scaletbl: [i32; 2] = [0; 2];
    let mut minboxwidth: i32 = dx >> 16 as i32;
    let mut boxwidth: i32 = 0;
    scaletbl[0 as i32 as usize] = 65536 as i32
        / ((if minboxwidth < 1 as i32 {
            1 as i32
        } else {
            minboxwidth
        }) * boxheight);
    scaletbl[1 as i32 as usize] = 65536 as i32
        / ((if (minboxwidth + 1 as i32) < 1 as i32 {
            1 as i32
        } else {
            minboxwidth + 1 as i32
        }) * boxheight);
    i = 0 as i32;
    while i < dst_width {
        let mut ix: i32 = x >> 16 as i32;
        x += dx;
        boxwidth = if (x >> 16 as i32) - ix < 1 as i32 {
            1 as i32
        } else {
            (x >> 16 as i32) - ix
        };
        let mut scaletbl_index: i32 = boxwidth - minboxwidth;
        let fresh4 = dst_ptr;
        dst_ptr = dst_ptr.offset(1);
        *fresh4 = ((SumPixels_16(boxwidth, src_ptr.offset(ix as isize)))
            .wrapping_mul(scaletbl[scaletbl_index as usize] as u32)
            >> 16 as i32) as u16;
        i += 1;
    }
}
unsafe extern "C" fn ScaleAddCols0_C(
    mut dst_width: i32,
    mut boxheight: i32,
    mut x: i32,
    mut dx: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u8,
) {
    let mut scaleval: i32 = 65536 as i32 / boxheight;
    let mut i: i32 = 0;
    src_ptr = src_ptr.offset((x >> 16 as i32) as isize);
    i = 0 as i32;
    while i < dst_width {
        let fresh0 = dst_ptr;
        dst_ptr = dst_ptr.offset(1);
        *fresh0 = (*src_ptr.offset(i as isize) as i32 * scaleval
            >> 16 as i32) as u8;
        i += 1;
    }
}
unsafe extern "C" fn ScaleAddCols1_C(
    mut dst_width: i32,
    mut boxheight: i32,
    mut x: i32,
    mut dx: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u8,
) {
    let mut boxwidth: i32 = if (dx >> 16 as i32)
        < 1 as i32
    {
        1 as i32
    } else {
        dx >> 16 as i32
    };
    let mut scaleval: i32 = 65536 as i32
        / (boxwidth * boxheight);
    let mut i: i32 = 0;
    x >>= 16 as i32;
    i = 0 as i32;
    while i < dst_width {
        let fresh1 = dst_ptr;
        dst_ptr = dst_ptr.offset(1);
        *fresh1 = ((SumPixels(boxwidth, src_ptr.offset(x as isize)))
            .wrapping_mul(scaleval as u32) >> 16 as i32) as u8;
        x += boxwidth;
        i += 1;
    }
}
unsafe extern "C" fn ScaleAddCols1_16_C(
    mut dst_width: i32,
    mut boxheight: i32,
    mut x: i32,
    mut dx: i32,
    mut src_ptr: *const u32,
    mut dst_ptr: *mut u16,
) {
    let mut boxwidth: i32 = if (dx >> 16 as i32)
        < 1 as i32
    {
        1 as i32
    } else {
        dx >> 16 as i32
    };
    let mut scaleval: i32 = 65536 as i32
        / (boxwidth * boxheight);
    let mut i: i32 = 0;
    i = 0 as i32;
    while i < dst_width {
        let fresh3 = dst_ptr;
        dst_ptr = dst_ptr.offset(1);
        *fresh3 = ((SumPixels_16(boxwidth, src_ptr.offset(x as isize)))
            .wrapping_mul(scaleval as u32) >> 16 as i32) as u16;
        x += boxwidth;
        i += 1;
    }
}
unsafe extern "C" fn ScalePlaneBox(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u8,
    mut dst_ptr: *mut u8,
) -> i32 {
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    let mut x: i32 = 0 as i32;
    let mut y: i32 = 0 as i32;
    let mut dx: i32 = 0 as i32;
    let mut dy: i32 = 0 as i32;
    let max_y: i32 = src_height << 16 as i32;
    ScaleSlope(
        src_width,
        src_height,
        dst_width,
        dst_height,
        kFilterBox,
        &mut x,
        &mut y,
        &mut dx,
        &mut dy,
    );
    src_width = Abs(src_width);
    let mut row16_mem: *mut core::ffi::c_void = malloc(
        (src_width * 2 as i32 + 63 as i32) as usize,
    );
    let mut row16: *mut u8 = (row16_mem as isize + 63 as isize
        & !(63 as i32) as isize) as *mut u8;
    if row16.is_null() {
        return 1 as i32;
    }
    let mut ScaleAddCols: Option<
        unsafe extern "C" fn(
            i32,
            i32,
            i32,
            i32,
            *const u16,
            *mut u8,
        ) -> (),
    > = if dx & 0xffff as i32 != 0 {
        Some(
            ScaleAddCols2_C
                as unsafe extern "C" fn(
                    i32,
                    i32,
                    i32,
                    i32,
                    *const u16,
                    *mut u8,
                ) -> (),
        )
    } else if dx != 0x10000 as i32 {
        Some(
            ScaleAddCols1_C
                as unsafe extern "C" fn(
                    i32,
                    i32,
                    i32,
                    i32,
                    *const u16,
                    *mut u8,
                ) -> (),
        )
    } else {
        Some(
            ScaleAddCols0_C
                as unsafe extern "C" fn(
                    i32,
                    i32,
                    i32,
                    i32,
                    *const u16,
                    *mut u8,
                ) -> (),
        )
    };
    let mut ScaleAddRow: Option<
        unsafe extern "C" fn(*const u8, *mut u16, i32) -> (),
    > = Some(
        ScaleAddRow_C
            as unsafe extern "C" fn(
                *const u8,
                *mut u16,
                i32,
            ) -> (),
    );
    j = 0 as i32;
    while j < dst_height {
        let mut boxheight: i32 = 0;
        let mut iy: i32 = y >> 16 as i32;
        let mut src: *const u8 = src_ptr
            .offset((iy as i64 * src_stride as i64) as isize);
        y += dy;
        if y > max_y {
            y = max_y;
        }
        boxheight = if (y >> 16 as i32) - iy < 1 as i32 {
            1 as i32
        } else {
            (y >> 16 as i32) - iy
        };
        memset(
            row16 as *mut core::ffi::c_void,
            0 as i32,
            (src_width * 2 as i32) as usize,
        );
        k = 0 as i32;
        while k < boxheight {
            ScaleAddRow
                .expect(
                    "non-null function pointer",
                )(src, row16 as *mut u16, src_width);
            src = src.offset(src_stride as isize);
            k += 1;
        }
        ScaleAddCols
            .expect(
                "non-null function pointer",
            )(dst_width, boxheight, x, dx, row16 as *mut u16, dst_ptr);
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        j += 1;
    }
    free(row16_mem);
    row16 = 0 as *mut u8;
    return 0 as i32;
}
unsafe extern "C" fn ScalePlaneBox_16(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) -> i32 {
    let mut j: i32 = 0;
    let mut k: i32 = 0;
    let mut x: i32 = 0 as i32;
    let mut y: i32 = 0 as i32;
    let mut dx: i32 = 0 as i32;
    let mut dy: i32 = 0 as i32;
    let max_y: i32 = src_height << 16 as i32;
    ScaleSlope(
        src_width,
        src_height,
        dst_width,
        dst_height,
        kFilterBox,
        &mut x,
        &mut y,
        &mut dx,
        &mut dy,
    );
    src_width = Abs(src_width);
    let mut row32_mem: *mut core::ffi::c_void = malloc(
        (src_width * 4 as i32 + 63 as i32) as usize,
    );
    let mut row32: *mut u8 = (row32_mem as isize + 63 as isize
        & !(63 as i32) as isize) as *mut u8;
    if row32.is_null() {
        return 1 as i32;
    }
    let mut ScaleAddCols: Option<
        unsafe extern "C" fn(
            i32,
            i32,
            i32,
            i32,
            *const u32,
            *mut u16,
        ) -> (),
    > = if dx & 0xffff as i32 != 0 {
        Some(
            ScaleAddCols2_16_C
                as unsafe extern "C" fn(
                    i32,
                    i32,
                    i32,
                    i32,
                    *const u32,
                    *mut u16,
                ) -> (),
        )
    } else {
        Some(
            ScaleAddCols1_16_C
                as unsafe extern "C" fn(
                    i32,
                    i32,
                    i32,
                    i32,
                    *const u32,
                    *mut u16,
                ) -> (),
        )
    };
    let mut ScaleAddRow: Option<
        unsafe extern "C" fn(*const u16, *mut u32, i32) -> (),
    > = Some(
        ScaleAddRow_16_C
            as unsafe extern "C" fn(
                *const u16,
                *mut u32,
                i32,
            ) -> (),
    );
    j = 0 as i32;
    while j < dst_height {
        let mut boxheight: i32 = 0;
        let mut iy: i32 = y >> 16 as i32;
        let mut src: *const u16 = src_ptr
            .offset((iy as i64 * src_stride as i64) as isize);
        y += dy;
        if y > max_y {
            y = max_y;
        }
        boxheight = if (y >> 16 as i32) - iy < 1 as i32 {
            1 as i32
        } else {
            (y >> 16 as i32) - iy
        };
        memset(
            row32 as *mut core::ffi::c_void,
            0 as i32,
            (src_width * 4 as i32) as usize,
        );
        k = 0 as i32;
        while k < boxheight {
            ScaleAddRow
                .expect(
                    "non-null function pointer",
                )(src, row32 as *mut u32, src_width);
            src = src.offset(src_stride as isize);
            k += 1;
        }
        ScaleAddCols
            .expect(
                "non-null function pointer",
            )(dst_width, boxheight, x, dx, row32 as *mut u32, dst_ptr);
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        j += 1;
    }
    free(row32_mem);
    row32 = 0 as *mut u8;
    return 0 as i32;
}
unsafe extern "C" fn ScalePlaneBilinearDown(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u8,
    mut dst_ptr: *mut u8,
    mut filtering: FilterMode,
) -> i32 {
    let mut x: i32 = 0 as i32;
    let mut y: i32 = 0 as i32;
    let mut dx: i32 = 0 as i32;
    let mut dy: i32 = 0 as i32;
    let mut row_mem: *mut core::ffi::c_void = malloc(
        (src_width + 63 as i32) as usize,
    );
    let mut row: *mut u8 = (row_mem as isize + 63 as isize
        & !(63 as i32) as isize) as *mut u8;
    if row.is_null() {
        return 1 as i32;
    }
    let max_y: i32 = (src_height - 1 as i32)
        << 16 as i32;
    let mut j: i32 = 0;
    let mut ScaleFilterCols: Option<
        unsafe extern "C" fn(
            *mut u8,
            *const u8,
            i32,
            i32,
            i32,
        ) -> (),
    > = if src_width >= 32768 as i32 {
        Some(
            ScaleFilterCols64_C
                as unsafe extern "C" fn(
                    *mut u8,
                    *const u8,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
    } else {
        Some(
            ScaleFilterCols_C
                as unsafe extern "C" fn(
                    *mut u8,
                    *const u8,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
    };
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
    ScaleSlope(
        src_width,
        src_height,
        dst_width,
        dst_height,
        filtering,
        &mut x,
        &mut y,
        &mut dx,
        &mut dy,
    );
    src_width = Abs(src_width);
    if y > max_y {
        y = max_y;
    }
    j = 0 as i32;
    while j < dst_height {
        let mut yi: i32 = y >> 16 as i32;
        let mut src: *const u8 = src_ptr
            .offset((yi as i64 * src_stride as i64) as isize);
        if filtering as u32
            == kFilterLinear as i32 as u32
        {
            ScaleFilterCols
                .expect("non-null function pointer")(dst_ptr, src, dst_width, x, dx);
        } else {
            let mut yf: i32 = y >> 8 as i32
                & 255 as i32;
            InterpolateRow
                .expect(
                    "non-null function pointer",
                )(row, src, src_stride as isize, src_width, yf);
            ScaleFilterCols
                .expect("non-null function pointer")(dst_ptr, row, dst_width, x, dx);
        }
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        y += dy;
        if y > max_y {
            y = max_y;
        }
        j += 1;
    }
    free(row_mem);
    row = 0 as *mut u8;
    return 0 as i32;
}
unsafe extern "C" fn ScalePlaneBilinearDown_16(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
    mut filtering: FilterMode,
) -> i32 {
    let mut x: i32 = 0 as i32;
    let mut y: i32 = 0 as i32;
    let mut dx: i32 = 0 as i32;
    let mut dy: i32 = 0 as i32;
    let mut row_mem: *mut core::ffi::c_void = malloc(
        (src_width * 2 as i32 + 63 as i32) as usize,
    );
    let mut row: *mut u8 = (row_mem as isize + 63 as isize
        & !(63 as i32) as isize) as *mut u8;
    if row.is_null() {
        return 1 as i32;
    }
    let max_y: i32 = (src_height - 1 as i32)
        << 16 as i32;
    let mut j: i32 = 0;
    let mut ScaleFilterCols: Option<
        unsafe extern "C" fn(
            *mut u16,
            *const u16,
            i32,
            i32,
            i32,
        ) -> (),
    > = if src_width >= 32768 as i32 {
        Some(
            ScaleFilterCols64_16_C
                as unsafe extern "C" fn(
                    *mut u16,
                    *const u16,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
    } else {
        Some(
            ScaleFilterCols_16_C
                as unsafe extern "C" fn(
                    *mut u16,
                    *const u16,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
    };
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
    ScaleSlope(
        src_width,
        src_height,
        dst_width,
        dst_height,
        filtering,
        &mut x,
        &mut y,
        &mut dx,
        &mut dy,
    );
    src_width = Abs(src_width);
    if y > max_y {
        y = max_y;
    }
    j = 0 as i32;
    while j < dst_height {
        let mut yi: i32 = y >> 16 as i32;
        let mut src: *const u16 = src_ptr
            .offset((yi as i64 * src_stride as i64) as isize);
        if filtering as u32
            == kFilterLinear as i32 as u32
        {
            ScaleFilterCols
                .expect("non-null function pointer")(dst_ptr, src, dst_width, x, dx);
        } else {
            let mut yf: i32 = y >> 8 as i32
                & 255 as i32;
            InterpolateRow
                .expect(
                    "non-null function pointer",
                )(row as *mut u16, src, src_stride as isize, src_width, yf);
            ScaleFilterCols
                .expect(
                    "non-null function pointer",
                )(dst_ptr, row as *mut u16, dst_width, x, dx);
        }
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        y += dy;
        if y > max_y {
            y = max_y;
        }
        j += 1;
    }
    free(row_mem);
    row = 0 as *mut u8;
    return 0 as i32;
}
unsafe extern "C" fn ScalePlaneBilinearUp(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u8,
    mut dst_ptr: *mut u8,
    mut filtering: FilterMode,
) -> i32 {
    let mut j: i32 = 0;
    let mut x: i32 = 0 as i32;
    let mut y: i32 = 0 as i32;
    let mut dx: i32 = 0 as i32;
    let mut dy: i32 = 0 as i32;
    let max_y: i32 = (src_height - 1 as i32)
        << 16 as i32;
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
    let mut ScaleFilterCols: Option<
        unsafe extern "C" fn(
            *mut u8,
            *const u8,
            i32,
            i32,
            i32,
        ) -> (),
    > = if filtering as u32 != 0 {
        Some(
            ScaleFilterCols_C
                as unsafe extern "C" fn(
                    *mut u8,
                    *const u8,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
    } else {
        Some(
            ScaleCols_C
                as unsafe extern "C" fn(
                    *mut u8,
                    *const u8,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
    };
    ScaleSlope(
        src_width,
        src_height,
        dst_width,
        dst_height,
        filtering,
        &mut x,
        &mut y,
        &mut dx,
        &mut dy,
    );
    src_width = Abs(src_width);
    if filtering as u32 != 0 && src_width >= 32768 as i32 {
        ScaleFilterCols = Some(
            ScaleFilterCols64_C
                as unsafe extern "C" fn(
                    *mut u8,
                    *const u8,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
            as Option<
                unsafe extern "C" fn(
                    *mut u8,
                    *const u8,
                    i32,
                    i32,
                    i32,
                ) -> (),
            >;
    }
    if filtering as u64 == 0 && src_width * 2 as i32 == dst_width
        && x < 0x8000 as i32
    {
        ScaleFilterCols = Some(
            ScaleColsUp2_C
                as unsafe extern "C" fn(
                    *mut u8,
                    *const u8,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
            as Option<
                unsafe extern "C" fn(
                    *mut u8,
                    *const u8,
                    i32,
                    i32,
                    i32,
                ) -> (),
            >;
    }
    if y > max_y {
        y = max_y;
    }
    let mut yi: i32 = y >> 16 as i32;
    let mut src: *const u8 = src_ptr
        .offset((yi as i64 * src_stride as i64) as isize);
    let row_size: i32 = dst_width + 31 as i32
        & !(31 as i32);
    let mut row_mem: *mut core::ffi::c_void = malloc(
        (row_size * 2 as i32 + 63 as i32) as usize,
    );
    let mut row: *mut u8 = (row_mem as isize + 63 as isize
        & !(63 as i32) as isize) as *mut u8;
    if row.is_null() {
        return 1 as i32;
    }
    let mut rowptr: *mut u8 = row;
    let mut rowstride: i32 = row_size;
    let mut lasty: i32 = yi;
    ScaleFilterCols.expect("non-null function pointer")(rowptr, src, dst_width, x, dx);
    if src_height > 1 as i32 {
        src = src.offset(src_stride as isize);
    }
    ScaleFilterCols
        .expect(
            "non-null function pointer",
        )(rowptr.offset(rowstride as isize), src, dst_width, x, dx);
    if src_height > 2 as i32 {
        src = src.offset(src_stride as isize);
    }
    j = 0 as i32;
    while j < dst_height {
        yi = y >> 16 as i32;
        if yi != lasty {
            if y > max_y {
                y = max_y;
                yi = y >> 16 as i32;
                src = src_ptr.offset((yi as i64 * src_stride as i64) as isize);
            }
            if yi != lasty {
                ScaleFilterCols
                    .expect("non-null function pointer")(rowptr, src, dst_width, x, dx);
                rowptr = rowptr.offset(rowstride as isize);
                rowstride = -rowstride;
                lasty = yi;
                if (y + 65536 as i32) < max_y {
                    src = src.offset(src_stride as isize);
                }
            }
        }
        if filtering as u32
            == kFilterLinear as i32 as u32
        {
            InterpolateRow
                .expect(
                    "non-null function pointer",
                )(dst_ptr, rowptr, 0 as isize, dst_width, 0 as i32);
        } else {
            let mut yf: i32 = y >> 8 as i32
                & 255 as i32;
            InterpolateRow
                .expect(
                    "non-null function pointer",
                )(dst_ptr, rowptr, rowstride as isize, dst_width, yf);
        }
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        y += dy;
        j += 1;
    }
    free(row_mem);
    row = 0 as *mut u8;
    return 0 as i32;
}
unsafe extern "C" fn ScalePlaneUp2_Linear(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u8,
    mut dst_ptr: *mut u8,
) {
    let mut ScaleRowUp: Option<
        unsafe extern "C" fn(*const u8, *mut u8, i32) -> (),
    > = Some(
        ScaleRowUp2_Linear_Any_C
            as unsafe extern "C" fn(*const u8, *mut u8, i32) -> (),
    );
    let mut i: i32 = 0;
    let mut y: i32 = 0;
    let mut dy: i32 = 0;
    if dst_height == 1 as i32 {
        ScaleRowUp
            .expect(
                "non-null function pointer",
            )(
            src_ptr
                .offset(
                    (((src_height - 1 as i32) / 2 as i32)
                        as i64 * src_stride as i64) as isize,
                ),
            dst_ptr,
            dst_width,
        );
    } else {
        dy = FixedDiv_C(
            src_height - 1 as i32,
            dst_height - 1 as i32,
        );
        y = ((1 as i32) << 15 as i32) - 1 as i32;
        i = 0 as i32;
        while i < dst_height {
            ScaleRowUp
                .expect(
                    "non-null function pointer",
                )(
                src_ptr
                    .offset(
                        ((y >> 16 as i32) as i64
                            * src_stride as i64) as isize,
                    ),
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
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u8,
    mut dst_ptr: *mut u8,
) {
    let mut Scale2RowUp: Option<
        unsafe extern "C" fn(
            *const u8,
            isize,
            *mut u8,
            isize,
            i32,
        ) -> (),
    > = Some(
        ScaleRowUp2_Bilinear_Any_C
            as unsafe extern "C" fn(
                *const u8,
                isize,
                *mut u8,
                isize,
                i32,
            ) -> (),
    );
    let mut x: i32 = 0;
    Scale2RowUp
        .expect(
            "non-null function pointer",
        )(src_ptr, 0 as isize, dst_ptr, 0 as isize, dst_width);
    dst_ptr = dst_ptr.offset(dst_stride as isize);
    x = 0 as i32;
    while x < src_height - 1 as i32 {
        Scale2RowUp
            .expect(
                "non-null function pointer",
            )(
            src_ptr,
            src_stride as isize,
            dst_ptr,
            dst_stride as isize,
            dst_width,
        );
        src_ptr = src_ptr.offset(src_stride as isize);
        dst_ptr = dst_ptr.offset((2 as i32 * dst_stride) as isize);
        x += 1;
    }
    if dst_height & 1 as i32 == 0 {
        Scale2RowUp
            .expect(
                "non-null function pointer",
            )(src_ptr, 0 as isize, dst_ptr, 0 as isize, dst_width);
    }
}
unsafe extern "C" fn ScalePlaneUp2_12_Linear(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) {
    let mut ScaleRowUp: Option<
        unsafe extern "C" fn(*const u16, *mut u16, i32) -> (),
    > = Some(
        ScaleRowUp2_Linear_16_Any_C
            as unsafe extern "C" fn(
                *const u16,
                *mut u16,
                i32,
            ) -> (),
    );
    let mut i: i32 = 0;
    let mut y: i32 = 0;
    let mut dy: i32 = 0;
    if dst_height == 1 as i32 {
        ScaleRowUp
            .expect(
                "non-null function pointer",
            )(
            src_ptr
                .offset(
                    (((src_height - 1 as i32) / 2 as i32)
                        as i64 * src_stride as i64) as isize,
                ),
            dst_ptr,
            dst_width,
        );
    } else {
        dy = FixedDiv_C(
            src_height - 1 as i32,
            dst_height - 1 as i32,
        );
        y = ((1 as i32) << 15 as i32) - 1 as i32;
        i = 0 as i32;
        while i < dst_height {
            ScaleRowUp
                .expect(
                    "non-null function pointer",
                )(
                src_ptr
                    .offset(
                        ((y >> 16 as i32) as i64
                            * src_stride as i64) as isize,
                    ),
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
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) {
    let mut Scale2RowUp: Option<
        unsafe extern "C" fn(
            *const u16,
            isize,
            *mut u16,
            isize,
            i32,
        ) -> (),
    > = Some(
        ScaleRowUp2_Bilinear_16_Any_C
            as unsafe extern "C" fn(
                *const u16,
                isize,
                *mut u16,
                isize,
                i32,
            ) -> (),
    );
    let mut x: i32 = 0;
    Scale2RowUp
        .expect(
            "non-null function pointer",
        )(src_ptr, 0 as isize, dst_ptr, 0 as isize, dst_width);
    dst_ptr = dst_ptr.offset(dst_stride as isize);
    x = 0 as i32;
    while x < src_height - 1 as i32 {
        Scale2RowUp
            .expect(
                "non-null function pointer",
            )(
            src_ptr,
            src_stride as isize,
            dst_ptr,
            dst_stride as isize,
            dst_width,
        );
        src_ptr = src_ptr.offset(src_stride as isize);
        dst_ptr = dst_ptr.offset((2 as i32 * dst_stride) as isize);
        x += 1;
    }
    if dst_height & 1 as i32 == 0 {
        Scale2RowUp
            .expect(
                "non-null function pointer",
            )(src_ptr, 0 as isize, dst_ptr, 0 as isize, dst_width);
    }
}
unsafe extern "C" fn ScalePlaneUp2_16_Linear(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) {
    let mut ScaleRowUp: Option<
        unsafe extern "C" fn(*const u16, *mut u16, i32) -> (),
    > = Some(
        ScaleRowUp2_Linear_16_Any_C
            as unsafe extern "C" fn(
                *const u16,
                *mut u16,
                i32,
            ) -> (),
    );
    let mut i: i32 = 0;
    let mut y: i32 = 0;
    let mut dy: i32 = 0;
    if dst_height == 1 as i32 {
        ScaleRowUp
            .expect(
                "non-null function pointer",
            )(
            src_ptr
                .offset(
                    (((src_height - 1 as i32) / 2 as i32)
                        as i64 * src_stride as i64) as isize,
                ),
            dst_ptr,
            dst_width,
        );
    } else {
        dy = FixedDiv_C(
            src_height - 1 as i32,
            dst_height - 1 as i32,
        );
        y = ((1 as i32) << 15 as i32) - 1 as i32;
        i = 0 as i32;
        while i < dst_height {
            ScaleRowUp
                .expect(
                    "non-null function pointer",
                )(
                src_ptr
                    .offset(
                        ((y >> 16 as i32) as i64
                            * src_stride as i64) as isize,
                    ),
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
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) {
    let mut Scale2RowUp: Option<
        unsafe extern "C" fn(
            *const u16,
            isize,
            *mut u16,
            isize,
            i32,
        ) -> (),
    > = Some(
        ScaleRowUp2_Bilinear_16_Any_C
            as unsafe extern "C" fn(
                *const u16,
                isize,
                *mut u16,
                isize,
                i32,
            ) -> (),
    );
    let mut x: i32 = 0;
    Scale2RowUp
        .expect(
            "non-null function pointer",
        )(src_ptr, 0 as isize, dst_ptr, 0 as isize, dst_width);
    dst_ptr = dst_ptr.offset(dst_stride as isize);
    x = 0 as i32;
    while x < src_height - 1 as i32 {
        Scale2RowUp
            .expect(
                "non-null function pointer",
            )(
            src_ptr,
            src_stride as isize,
            dst_ptr,
            dst_stride as isize,
            dst_width,
        );
        src_ptr = src_ptr.offset(src_stride as isize);
        dst_ptr = dst_ptr.offset((2 as i32 * dst_stride) as isize);
        x += 1;
    }
    if dst_height & 1 as i32 == 0 {
        Scale2RowUp
            .expect(
                "non-null function pointer",
            )(src_ptr, 0 as isize, dst_ptr, 0 as isize, dst_width);
    }
}
unsafe extern "C" fn ScalePlaneBilinearUp_16(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
    mut filtering: FilterMode,
) -> i32 {
    let mut j: i32 = 0;
    let mut x: i32 = 0 as i32;
    let mut y: i32 = 0 as i32;
    let mut dx: i32 = 0 as i32;
    let mut dy: i32 = 0 as i32;
    let max_y: i32 = (src_height - 1 as i32)
        << 16 as i32;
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
    let mut ScaleFilterCols: Option<
        unsafe extern "C" fn(
            *mut u16,
            *const u16,
            i32,
            i32,
            i32,
        ) -> (),
    > = if filtering as u32 != 0 {
        Some(
            ScaleFilterCols_16_C
                as unsafe extern "C" fn(
                    *mut u16,
                    *const u16,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
    } else {
        Some(
            ScaleCols_16_C
                as unsafe extern "C" fn(
                    *mut u16,
                    *const u16,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
    };
    ScaleSlope(
        src_width,
        src_height,
        dst_width,
        dst_height,
        filtering,
        &mut x,
        &mut y,
        &mut dx,
        &mut dy,
    );
    src_width = Abs(src_width);
    if filtering as u32 != 0 && src_width >= 32768 as i32 {
        ScaleFilterCols = Some(
            ScaleFilterCols64_16_C
                as unsafe extern "C" fn(
                    *mut u16,
                    *const u16,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
            as Option<
                unsafe extern "C" fn(
                    *mut u16,
                    *const u16,
                    i32,
                    i32,
                    i32,
                ) -> (),
            >;
    }
    if filtering as u64 == 0 && src_width * 2 as i32 == dst_width
        && x < 0x8000 as i32
    {
        ScaleFilterCols = Some(
            ScaleColsUp2_16_C
                as unsafe extern "C" fn(
                    *mut u16,
                    *const u16,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
            as Option<
                unsafe extern "C" fn(
                    *mut u16,
                    *const u16,
                    i32,
                    i32,
                    i32,
                ) -> (),
            >;
    }
    if y > max_y {
        y = max_y;
    }
    let mut yi: i32 = y >> 16 as i32;
    let mut src: *const u16 = src_ptr
        .offset((yi as i64 * src_stride as i64) as isize);
    let row_size: i32 = dst_width + 31 as i32
        & !(31 as i32);
    let mut row_mem: *mut core::ffi::c_void = malloc(
        (row_size * 4 as i32 + 63 as i32) as usize,
    );
    let mut row: *mut u8 = (row_mem as isize + 63 as isize
        & !(63 as i32) as isize) as *mut u8;
    let mut rowstride: i32 = row_size;
    let mut lasty: i32 = yi;
    let mut rowptr: *mut u16 = row as *mut u16;
    if row.is_null() {
        return 1 as i32;
    }
    ScaleFilterCols.expect("non-null function pointer")(rowptr, src, dst_width, x, dx);
    if src_height > 1 as i32 {
        src = src.offset(src_stride as isize);
    }
    ScaleFilterCols
        .expect(
            "non-null function pointer",
        )(rowptr.offset(rowstride as isize), src, dst_width, x, dx);
    if src_height > 2 as i32 {
        src = src.offset(src_stride as isize);
    }
    j = 0 as i32;
    while j < dst_height {
        yi = y >> 16 as i32;
        if yi != lasty {
            if y > max_y {
                y = max_y;
                yi = y >> 16 as i32;
                src = src_ptr.offset((yi as i64 * src_stride as i64) as isize);
            }
            if yi != lasty {
                ScaleFilterCols
                    .expect("non-null function pointer")(rowptr, src, dst_width, x, dx);
                rowptr = rowptr.offset(rowstride as isize);
                rowstride = -rowstride;
                lasty = yi;
                if (y + 65536 as i32) < max_y {
                    src = src.offset(src_stride as isize);
                }
            }
        }
        if filtering as u32
            == kFilterLinear as i32 as u32
        {
            InterpolateRow
                .expect(
                    "non-null function pointer",
                )(dst_ptr, rowptr, 0 as isize, dst_width, 0 as i32);
        } else {
            let mut yf: i32 = y >> 8 as i32
                & 255 as i32;
            InterpolateRow
                .expect(
                    "non-null function pointer",
                )(dst_ptr, rowptr, rowstride as isize, dst_width, yf);
        }
        dst_ptr = dst_ptr.offset(dst_stride as isize);
        y += dy;
        j += 1;
    }
    free(row_mem);
    row = 0 as *mut u8;
    return 0 as i32;
}
unsafe extern "C" fn ScalePlaneSimple(
    mut src_width: i32,
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u8,
    mut dst_ptr: *mut u8,
) {
    let mut i: i32 = 0;
    let mut ScaleCols: Option<
        unsafe extern "C" fn(
            *mut u8,
            *const u8,
            i32,
            i32,
            i32,
        ) -> (),
    > = Some(
        ScaleCols_C
            as unsafe extern "C" fn(
                *mut u8,
                *const u8,
                i32,
                i32,
                i32,
            ) -> (),
    );
    let mut x: i32 = 0 as i32;
    let mut y: i32 = 0 as i32;
    let mut dx: i32 = 0 as i32;
    let mut dy: i32 = 0 as i32;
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
    if src_width * 2 as i32 == dst_width && x < 0x8000 as i32 {
        ScaleCols = Some(
            ScaleColsUp2_C
                as unsafe extern "C" fn(
                    *mut u8,
                    *const u8,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
            as Option<
                unsafe extern "C" fn(
                    *mut u8,
                    *const u8,
                    i32,
                    i32,
                    i32,
                ) -> (),
            >;
    }
    i = 0 as i32;
    while i < dst_height {
        ScaleCols
            .expect(
                "non-null function pointer",
            )(
            dst_ptr,
            src_ptr
                .offset(
                    ((y >> 16 as i32) as i64 * src_stride as i64)
                        as isize,
                ),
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
    mut src_height: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut src_stride: i32,
    mut dst_stride: i32,
    mut src_ptr: *const u16,
    mut dst_ptr: *mut u16,
) {
    let mut i: i32 = 0;
    let mut ScaleCols: Option<
        unsafe extern "C" fn(
            *mut u16,
            *const u16,
            i32,
            i32,
            i32,
        ) -> (),
    > = Some(
        ScaleCols_16_C
            as unsafe extern "C" fn(
                *mut u16,
                *const u16,
                i32,
                i32,
                i32,
            ) -> (),
    );
    let mut x: i32 = 0 as i32;
    let mut y: i32 = 0 as i32;
    let mut dx: i32 = 0 as i32;
    let mut dy: i32 = 0 as i32;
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
    if src_width * 2 as i32 == dst_width && x < 0x8000 as i32 {
        ScaleCols = Some(
            ScaleColsUp2_16_C
                as unsafe extern "C" fn(
                    *mut u16,
                    *const u16,
                    i32,
                    i32,
                    i32,
                ) -> (),
        )
            as Option<
                unsafe extern "C" fn(
                    *mut u16,
                    *const u16,
                    i32,
                    i32,
                    i32,
                ) -> (),
            >;
    }
    i = 0 as i32;
    while i < dst_height {
        ScaleCols
            .expect(
                "non-null function pointer",
            )(
            dst_ptr,
            src_ptr
                .offset(
                    ((y >> 16 as i32) as i64 * src_stride as i64)
                        as isize,
                ),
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
    mut src_width: i32,
    mut src_height: i32,
    mut dst: *mut u8,
    mut dst_stride: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut filtering: FilterMode,
) -> i32 {
    filtering = ScaleFilterReduce(
        src_width,
        src_height,
        dst_width,
        dst_height,
        filtering,
    );
    if src_height < 0 as i32 {
        src_height = -src_height;
        src = src
            .offset(
                ((src_height - 1 as i32) as i64 * src_stride as i64)
                    as isize,
            );
        src_stride = -src_stride;
    }
    if dst_width == src_width && dst_height == src_height {
        CopyPlane(src, src_stride, dst, dst_stride, dst_width, dst_height);
        return 0 as i32;
    }
    if dst_width == src_width
        && filtering as u32
            != kFilterBox as i32 as u32
    {
        let mut dy: i32 = 0 as i32;
        let mut y: i32 = 0 as i32;
        if dst_height <= src_height {
            dy = FixedDiv_C(src_height, dst_height);
            y = if dy < 0 as i32 {
                -((-dy >> 1 as i32) + -(32768 as i32))
            } else {
                (dy >> 1 as i32) + -(32768 as i32)
            };
        } else if src_height > 1 as i32
            && dst_height > 1 as i32
        {
            dy = FixedDiv1_C(src_height, dst_height);
        }
        ScalePlaneVertical(
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
            0 as i32,
            y,
            dy,
            1 as i32,
            filtering,
        );
        return 0 as i32;
    }
    if filtering as u32
        == kFilterBox as i32 as u32
        && (dst_height * 2 as i32) < src_height
    {
        return ScalePlaneBox(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
        );
    }
    if (dst_width + 1 as i32) / 2 as i32 == src_width
        && filtering as u32
            == kFilterLinear as i32 as u32
    {
        ScalePlaneUp2_Linear(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
        );
        return 0 as i32;
    }
    if (dst_height + 1 as i32) / 2 as i32 == src_height
        && (dst_width + 1 as i32) / 2 as i32 == src_width
        && (filtering as u32
            == kFilterBilinear as i32 as u32
            || filtering as u32
                == kFilterBox as i32 as u32)
    {
        ScalePlaneUp2_Bilinear(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
        );
        return 0 as i32;
    }
    if filtering as u32 != 0 && dst_height > src_height {
        return ScalePlaneBilinearUp(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
            filtering,
        );
    }
    if filtering as u64 != 0 {
        return ScalePlaneBilinearDown(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
            filtering,
        );
    }
    ScalePlaneSimple(
        src_width,
        src_height,
        dst_width,
        dst_height,
        src_stride,
        dst_stride,
        src,
        dst,
    );
    return 0 as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScalePlane_16")]
pub unsafe extern "C" fn ScalePlane_16(
    mut src: *const u16,
    mut src_stride: i32,
    mut src_width: i32,
    mut src_height: i32,
    mut dst: *mut u16,
    mut dst_stride: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut filtering: FilterMode,
) -> i32 {
    filtering = ScaleFilterReduce(
        src_width,
        src_height,
        dst_width,
        dst_height,
        filtering,
    );
    if src_height < 0 as i32 {
        src_height = -src_height;
        src = src
            .offset(
                ((src_height - 1 as i32) as i64 * src_stride as i64)
                    as isize,
            );
        src_stride = -src_stride;
    }
    if dst_width == src_width && dst_height == src_height {
        CopyPlane_16(src, src_stride, dst, dst_stride, dst_width, dst_height);
        return 0 as i32;
    }
    if dst_width == src_width
        && filtering as u32
            != kFilterBox as i32 as u32
    {
        let mut dy: i32 = 0 as i32;
        let mut y: i32 = 0 as i32;
        if dst_height <= src_height {
            dy = FixedDiv_C(src_height, dst_height);
            y = if dy < 0 as i32 {
                -((-dy >> 1 as i32) + -(32768 as i32))
            } else {
                (dy >> 1 as i32) + -(32768 as i32)
            };
        } else if src_height > 1 as i32
            && dst_height > 1 as i32
        {
            dy = FixedDiv1_C(src_height, dst_height);
        }
        ScalePlaneVertical_16(
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
            0 as i32,
            y,
            dy,
            1 as i32,
            filtering,
        );
        return 0 as i32;
    }
    if filtering as u32
        == kFilterBox as i32 as u32
        && (dst_height * 2 as i32) < src_height
    {
        return ScalePlaneBox_16(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
        );
    }
    if (dst_width + 1 as i32) / 2 as i32 == src_width
        && filtering as u32
            == kFilterLinear as i32 as u32
    {
        ScalePlaneUp2_16_Linear(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
        );
        return 0 as i32;
    }
    if (dst_height + 1 as i32) / 2 as i32 == src_height
        && (dst_width + 1 as i32) / 2 as i32 == src_width
        && (filtering as u32
            == kFilterBilinear as i32 as u32
            || filtering as u32
                == kFilterBox as i32 as u32)
    {
        ScalePlaneUp2_16_Bilinear(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
        );
        return 0 as i32;
    }
    if filtering as u32 != 0 && dst_height > src_height {
        return ScalePlaneBilinearUp_16(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
            filtering,
        );
    }
    if filtering as u64 != 0 {
        return ScalePlaneBilinearDown_16(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
            filtering,
        );
    }
    ScalePlaneSimple_16(
        src_width,
        src_height,
        dst_width,
        dst_height,
        src_stride,
        dst_stride,
        src,
        dst,
    );
    return 0 as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_ScalePlane_12")]
pub unsafe extern "C" fn ScalePlane_12(
    mut src: *const u16,
    mut src_stride: i32,
    mut src_width: i32,
    mut src_height: i32,
    mut dst: *mut u16,
    mut dst_stride: i32,
    mut dst_width: i32,
    mut dst_height: i32,
    mut filtering: FilterMode,
) -> i32 {
    filtering = ScaleFilterReduce(
        src_width,
        src_height,
        dst_width,
        dst_height,
        filtering,
    );
    if src_height < 0 as i32 {
        src_height = -src_height;
        src = src
            .offset(
                ((src_height - 1 as i32) as i64 * src_stride as i64)
                    as isize,
            );
        src_stride = -src_stride;
    }
    if (dst_width + 1 as i32) / 2 as i32 == src_width
        && filtering as u32
            == kFilterLinear as i32 as u32
    {
        ScalePlaneUp2_12_Linear(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
        );
        return 0 as i32;
    }
    if (dst_height + 1 as i32) / 2 as i32 == src_height
        && (dst_width + 1 as i32) / 2 as i32 == src_width
        && (filtering as u32
            == kFilterBilinear as i32 as u32
            || filtering as u32
                == kFilterBox as i32 as u32)
    {
        ScalePlaneUp2_12_Bilinear(
            src_width,
            src_height,
            dst_width,
            dst_height,
            src_stride,
            dst_stride,
            src,
            dst,
        );
        return 0 as i32;
    }
    return ScalePlane_16(
        src,
        src_stride,
        src_width,
        src_height,
        dst,
        dst_stride,
        dst_width,
        dst_height,
        filtering,
    );
}
