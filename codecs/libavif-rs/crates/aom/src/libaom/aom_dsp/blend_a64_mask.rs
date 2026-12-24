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

// Ported from upstream/aom/aom_dsp/blend_a64_mask.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;

#[inline]
extern "C-unwind" fn clip_pixel(val: i32) -> u8 {
    return (if val > 255 {
        255
    } else if val < 0 {
        0
    } else {
        val
    }) as u8;
}
#[inline]
extern "C-unwind" fn negative_to_zero(value: i32) -> u32 {
    return (value
        & !(value
            >> (::core::mem::size_of::<i32>() as usize)
                .wrapping_mul(8 as usize)
                .wrapping_sub(1 as usize))) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_lowbd_blend_a64_d16_mask_c"
)]
pub unsafe extern "C-unwind" fn aom_lowbd_blend_a64_d16_mask_c(
    dst: *mut u8,
    dst_stride: u32,
    src0: *const CONV_BUF_TYPE,
    src0_stride: u32,
    src1: *const CONV_BUF_TYPE,
    src1_stride: u32,
    mask: *const u8,
    mask_stride: u32,
    w: i32,
    h: i32,
    subw: i32,
    subh: i32,
    conv_params: *mut ConvolveParams,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let bd: i32 = 8;
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let round_offset: i32 = (1 << offset_bits - (*conv_params).round_1)
        + (1 << offset_bits - (*conv_params).round_1 - 1);
    let round_bits: i32 = 2 * FILTER_BITS - (*conv_params).round_0 - (*conv_params).round_1;
    if cfg!(debug_assertions) as i32 != 0
        && !(!(src0 as *mut core::ffi::c_void == dst as *mut core::ffi::c_void)
            || src0_stride == dst_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES((void *)src0 == dst, src0_stride == dst_stride)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            49 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"aom_lowbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!(src1 as *mut core::ffi::c_void == dst as *mut core::ffi::c_void)
            || src1_stride == dst_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES((void *)src1 == dst, src1_stride == dst_stride)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            50 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"aom_lowbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h >= 4) {
        crate::platform::ferrisma_assert_fail(
            b"h >= 4\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            52 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"aom_lowbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w >= 4) {
        crate::platform::ferrisma_assert_fail(
            b"w >= 4\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            53 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"aom_lowbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h & h - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(h)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            54 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"aom_lowbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w & w - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(w)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            55 as u32,
            (::core::mem::transmute::<[u8; 31], [core::ffi::c_char; 31]>(
                *b"aom_lowbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if subw == 0 && subh == 0 {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let mut res: i32 = 0;
                let m: i32 = *mask
                    .offset((i as u32).wrapping_mul(mask_stride).wrapping_add(j as u32) as isize)
                    as i32;
                res =
                    m as i32
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + (AOM_BLEND_A64_MAX_ALPHA as i32 - m as i32)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        >> AOM_BLEND_A64_ROUND_BITS;
                res = (res as i32 - round_offset) as i32;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    clip_pixel(res as i32 + (1 << round_bits >> 1) >> round_bits);
                j += 1;
            }
            i += 1;
        }
    } else if subw == 1 && subh == 1 {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let mut res_0: i32 = 0;
                let m_0: i32 = *mask.offset(
                    ((2 * i) as u32)
                        .wrapping_mul(mask_stride)
                        .wrapping_add((2 * j) as u32) as isize,
                ) as i32
                    + *mask.offset(
                        ((2 * i + 1) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j) as u32) as isize,
                    ) as i32
                    + *mask.offset(
                        ((2 * i) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j + 1) as u32) as isize,
                    ) as i32
                    + *mask.offset(
                        ((2 * i + 1) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j + 1) as u32) as isize,
                    ) as i32
                    + (1 << 2 >> 1)
                    >> 2;
                res_0 =
                    m_0 as i32
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + (AOM_BLEND_A64_MAX_ALPHA as i32 - m_0 as i32)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        >> AOM_BLEND_A64_ROUND_BITS;
                res_0 = (res_0 as i32 - round_offset) as i32;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    clip_pixel(res_0 as i32 + (1 << round_bits >> 1) >> round_bits);
                j += 1;
            }
            i += 1;
        }
    } else if subw == 1 && subh == 0 {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let mut res_1: i32 = 0;
                let m_1: i32 = *mask.offset(
                    (i as u32)
                        .wrapping_mul(mask_stride)
                        .wrapping_add((2 * j) as u32) as isize,
                ) as i32
                    + *mask.offset(
                        (i as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j + 1) as u32) as isize,
                    ) as i32
                    + (1 << 1 >> 1)
                    >> 1;
                res_1 =
                    m_1 as i32
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + (AOM_BLEND_A64_MAX_ALPHA as i32 - m_1 as i32)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        >> AOM_BLEND_A64_ROUND_BITS;
                res_1 = (res_1 as i32 - round_offset) as i32;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    clip_pixel(res_1 as i32 + (1 << round_bits >> 1) >> round_bits);
                j += 1;
            }
            i += 1;
        }
    } else {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let mut res_2: i32 = 0;
                let m_2: i32 = *mask.offset(
                    ((2 * i) as u32)
                        .wrapping_mul(mask_stride)
                        .wrapping_add(j as u32) as isize,
                ) as i32
                    + *mask.offset(
                        ((2 * i + 1) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add(j as u32) as isize,
                    ) as i32
                    + (1 << 1 >> 1)
                    >> 1;
                res_2 =
                    m_2 as i32
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + (AOM_BLEND_A64_MAX_ALPHA as i32 - m_2 as i32)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        >> AOM_BLEND_A64_ROUND_BITS;
                res_2 = (res_2 as i32 - round_offset) as i32;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    clip_pixel(res_2 as i32 + (1 << round_bits >> 1) >> round_bits);
                j += 1;
            }
            i += 1;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_blend_a64_d16_mask_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_blend_a64_d16_mask_c(
    dst_8: *mut u8,
    dst_stride: u32,
    mut src0: *const CONV_BUF_TYPE,
    src0_stride: u32,
    mut src1: *const CONV_BUF_TYPE,
    src1_stride: u32,
    mut mask: *const u8,
    mask_stride: u32,
    w: i32,
    h: i32,
    subw: i32,
    subh: i32,
    conv_params: *mut ConvolveParams,
    bd: i32,
) {
    let offset_bits: i32 = bd + 2 * FILTER_BITS - (*conv_params).round_0;
    let round_offset: i32 = (1 << offset_bits - (*conv_params).round_1)
        + (1 << offset_bits - (*conv_params).round_1 - 1);
    let round_bits: i32 = 2 * FILTER_BITS - (*conv_params).round_0 - (*conv_params).round_1;
    let mut dst: *mut u16 = ((dst_8 as usize) << 1) as *mut u16;
    if cfg!(debug_assertions) as i32 != 0
        && !(!(src0 == dst as *const CONV_BUF_TYPE) || src0_stride == dst_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(src0 == dst, src0_stride == dst_stride)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            136 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"aom_highbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!(src1 == dst as *const CONV_BUF_TYPE) || src1_stride == dst_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(src1 == dst, src1_stride == dst_stride)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            137 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"aom_highbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"h >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            139 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"aom_highbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"w >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            140 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"aom_highbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h & h - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(h)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            141 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"aom_highbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w & w - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(w)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            142 as u32,
            (::core::mem::transmute::<[u8; 32], [core::ffi::c_char; 32]>(
                *b"aom_highbd_blend_a64_d16_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let mut saturation_value: u32 = 0;
    match bd {
        10 => {
            saturation_value = 1023 as u32;
        }
        12 => {
            saturation_value = 4095 as u32;
        }
        8 | _ => {
            saturation_value = 255 as u32;
        }
    }
    if subw == 0 && subh == 0 {
        let mut i: i32 = 0;
        while i < h {
            let mut j: i32 = 0;
            while j < w {
                let mut res: i32 = 0;
                let m: i32 = *mask.offset(j as isize) as i32;
                res = (m * *src0.offset(j as isize) as i32
                    + (AOM_BLEND_A64_MAX_ALPHA - m) * *src1.offset(j as isize) as i32
                    >> AOM_BLEND_A64_ROUND_BITS) as i32;
                res = (res as i32 - round_offset) as i32;
                let v: u32 = negative_to_zero(res as i32 + (1 << round_bits >> 1) >> round_bits);
                *dst.offset(j as isize) = (if v < saturation_value {
                    v
                } else {
                    saturation_value
                }) as u16;
                j += 1;
            }
            mask = mask.offset(mask_stride as isize);
            src0 = src0.offset(src0_stride as isize);
            src1 = src1.offset(src1_stride as isize);
            dst = dst.offset(dst_stride as isize);
            i += 1;
        }
    } else if subw == 1 && subh == 1 {
        let mut i_0: i32 = 0;
        while i_0 < h {
            let mut j_0: i32 = 0;
            while j_0 < w {
                let mut res_0: i32 = 0;
                let m_0: i32 = *mask.offset((2 * j_0) as isize) as i32
                    + *mask.offset(mask_stride.wrapping_add((2 * j_0) as u32) as isize) as i32
                    + *mask.offset((2 * j_0 + 1) as isize) as i32
                    + *mask.offset(
                        mask_stride
                            .wrapping_add((2 * j_0) as u32)
                            .wrapping_add(1 as u32) as isize,
                    ) as i32
                    + (1 << 2 >> 1)
                    >> 2;
                res_0 = (m_0 * *src0.offset(j_0 as isize) as i32
                    + (AOM_BLEND_A64_MAX_ALPHA - m_0) * *src1.offset(j_0 as isize) as i32
                    >> AOM_BLEND_A64_ROUND_BITS) as i32;
                res_0 = (res_0 as i32 - round_offset) as i32;
                let v_0: u32 =
                    negative_to_zero(res_0 as i32 + (1 << round_bits >> 1) >> round_bits);
                *dst.offset(j_0 as isize) = (if v_0 < saturation_value {
                    v_0
                } else {
                    saturation_value
                }) as u16;
                j_0 += 1;
            }
            mask = mask.offset((2 as u32).wrapping_mul(mask_stride) as isize);
            src0 = src0.offset(src0_stride as isize);
            src1 = src1.offset(src1_stride as isize);
            dst = dst.offset(dst_stride as isize);
            i_0 += 1;
        }
    } else if subw == 1 && subh == 0 {
        let mut i_1: i32 = 0;
        while i_1 < h {
            let mut j_1: i32 = 0;
            while j_1 < w {
                let mut res_1: i32 = 0;
                let m_1: i32 = *mask.offset((2 * j_1) as isize) as i32
                    + *mask.offset((2 * j_1 + 1) as isize) as i32
                    + (1 << 1 >> 1)
                    >> 1;
                res_1 = (m_1 * *src0.offset(j_1 as isize) as i32
                    + (AOM_BLEND_A64_MAX_ALPHA - m_1) * *src1.offset(j_1 as isize) as i32
                    >> AOM_BLEND_A64_ROUND_BITS) as i32;
                res_1 = (res_1 as i32 - round_offset) as i32;
                let v_1: u32 =
                    negative_to_zero(res_1 as i32 + (1 << round_bits >> 1) >> round_bits);
                *dst.offset(j_1 as isize) = (if v_1 < saturation_value {
                    v_1
                } else {
                    saturation_value
                }) as u16;
                j_1 += 1;
            }
            mask = mask.offset(mask_stride as isize);
            src0 = src0.offset(src0_stride as isize);
            src1 = src1.offset(src1_stride as isize);
            dst = dst.offset(dst_stride as isize);
            i_1 += 1;
        }
    } else {
        let mut i_2: i32 = 0;
        while i_2 < h {
            let mut j_2: i32 = 0;
            while j_2 < w {
                let mut res_2: i32 = 0;
                let m_2: i32 = *mask.offset(j_2 as isize) as i32
                    + *mask.offset(mask_stride.wrapping_add(j_2 as u32) as isize) as i32
                    + (1 << 1 >> 1)
                    >> 1;
                res_2 = (m_2 * *src0.offset(j_2 as isize) as i32
                    + (AOM_BLEND_A64_MAX_ALPHA - m_2) * *src1.offset(j_2 as isize) as i32
                    >> AOM_BLEND_A64_ROUND_BITS) as i32;
                res_2 = (res_2 as i32 - round_offset) as i32;
                let v_2: u32 =
                    negative_to_zero(res_2 as i32 + (1 << round_bits >> 1) >> round_bits);
                *dst.offset(j_2 as isize) = (if v_2 < saturation_value {
                    v_2
                } else {
                    saturation_value
                }) as u16;
                j_2 += 1;
            }
            mask = mask.offset((2 as u32).wrapping_mul(mask_stride) as isize);
            src0 = src0.offset(src0_stride as isize);
            src1 = src1.offset(src1_stride as isize);
            dst = dst.offset(dst_stride as isize);
            i_2 += 1;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_blend_a64_mask_c")]
pub unsafe extern "C-unwind" fn aom_blend_a64_mask_c(
    dst: *mut u8,
    dst_stride: u32,
    src0: *const u8,
    src0_stride: u32,
    src1: *const u8,
    src1_stride: u32,
    mask: *const u8,
    mask_stride: u32,
    w: i32,
    h: i32,
    subw: i32,
    subh: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0
        && !(!(src0 == dst as *const u8) || src0_stride == dst_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(src0 == dst, src0_stride == dst_stride)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            236 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!(src1 == dst as *const u8) || src1_stride == dst_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(src1 == dst, src1_stride == dst_stride)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            237 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"h >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            239 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"w >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            240 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h & h - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(h)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            241 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w & w - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(w)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            242 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if subw == 0 && subh == 0 {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let m: i32 = *mask
                    .offset((i as u32).wrapping_mul(mask_stride).wrapping_add(j as u32) as isize)
                    as i32;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    (m
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + ((1 << 6) - m)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        + (1 << 6 >> 1)
                        >> 6) as u8;
                j += 1;
            }
            i += 1;
        }
    } else if subw == 1 && subh == 1 {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let m_0: i32 = *mask.offset(
                    ((2 * i) as u32)
                        .wrapping_mul(mask_stride)
                        .wrapping_add((2 * j) as u32) as isize,
                ) as i32
                    + *mask.offset(
                        ((2 * i + 1) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j) as u32) as isize,
                    ) as i32
                    + *mask.offset(
                        ((2 * i) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j + 1) as u32) as isize,
                    ) as i32
                    + *mask.offset(
                        ((2 * i + 1) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j + 1) as u32) as isize,
                    ) as i32
                    + (1 << 2 >> 1)
                    >> 2;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    (m_0
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + ((1 << 6) - m_0)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        + (1 << 6 >> 1)
                        >> 6) as u8;
                j += 1;
            }
            i += 1;
        }
    } else if subw == 1 && subh == 0 {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let m_1: i32 = *mask.offset(
                    (i as u32)
                        .wrapping_mul(mask_stride)
                        .wrapping_add((2 * j) as u32) as isize,
                ) as i32
                    + *mask.offset(
                        (i as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j + 1) as u32) as isize,
                    ) as i32
                    + (1 << 1 >> 1)
                    >> 1;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    (m_1
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + ((1 << 6) - m_1)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        + (1 << 6 >> 1)
                        >> 6) as u8;
                j += 1;
            }
            i += 1;
        }
    } else {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let m_2: i32 = *mask.offset(
                    ((2 * i) as u32)
                        .wrapping_mul(mask_stride)
                        .wrapping_add(j as u32) as isize,
                ) as i32
                    + *mask.offset(
                        ((2 * i + 1) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add(j as u32) as isize,
                    ) as i32
                    + (1 << 1 >> 1)
                    >> 1;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    (m_2
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + ((1 << 6) - m_2)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        + (1 << 6 >> 1)
                        >> 6) as u8;
                j += 1;
            }
            i += 1;
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_blend_a64_mask_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_blend_a64_mask_c(
    dst_8: *mut u8,
    dst_stride: u32,
    src0_8: *const u8,
    src0_stride: u32,
    src1_8: *const u8,
    src1_stride: u32,
    mask: *const u8,
    mask_stride: u32,
    w: i32,
    h: i32,
    subw: i32,
    subh: i32,
    bd: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let dst: *mut u16 = ((dst_8 as usize) << 1) as *mut u16;
    let src0: *const u16 = ((src0_8 as usize) << 1) as *mut u16;
    let src1: *const u16 = ((src1_8 as usize) << 1) as *mut u16;
    if cfg!(debug_assertions) as i32 != 0
        && !(!(src0 == dst as *const u16) || src0_stride == dst_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(src0 == dst, src0_stride == dst_stride)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            298 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"aom_highbd_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !(!(src1 == dst as *const u16) || src1_stride == dst_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(src1 == dst, src1_stride == dst_stride)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            299 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"aom_highbd_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"h >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            301 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"aom_highbd_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"w >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            302 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"aom_highbd_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h & h - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(h)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            303 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"aom_highbd_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w & w - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(w)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            304 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"aom_highbd_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(bd == 8 || bd == 10 || bd == 12) {
        crate::platform::ferrisma_assert_fail(
            b"bd == 8 || bd == 10 || bd == 12\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_mask.c\0" as *const u8 as *const core::ffi::c_char,
            306 as u32,
            (::core::mem::transmute::<[u8; 28], [core::ffi::c_char; 28]>(
                *b"aom_highbd_blend_a64_mask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if subw == 0 && subh == 0 {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let m: i32 = *mask
                    .offset((i as u32).wrapping_mul(mask_stride).wrapping_add(j as u32) as isize)
                    as i32;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    (m
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + ((1 << 6) - m)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        + (1 << 6 >> 1)
                        >> 6) as u16;
                j += 1;
            }
            i += 1;
        }
    } else if subw == 1 && subh == 1 {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let m_0: i32 = *mask.offset(
                    ((2 * i) as u32)
                        .wrapping_mul(mask_stride)
                        .wrapping_add((2 * j) as u32) as isize,
                ) as i32
                    + *mask.offset(
                        ((2 * i + 1) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j) as u32) as isize,
                    ) as i32
                    + *mask.offset(
                        ((2 * i) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j + 1) as u32) as isize,
                    ) as i32
                    + *mask.offset(
                        ((2 * i + 1) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j + 1) as u32) as isize,
                    ) as i32
                    + (1 << 2 >> 1)
                    >> 2;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    (m_0
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + ((1 << 6) - m_0)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        + (1 << 6 >> 1)
                        >> 6) as u16;
                j += 1;
            }
            i += 1;
        }
    } else if subw == 1 && subh == 0 {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let m_1: i32 = *mask.offset(
                    (i as u32)
                        .wrapping_mul(mask_stride)
                        .wrapping_add((2 * j) as u32) as isize,
                ) as i32
                    + *mask.offset(
                        (i as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add((2 * j + 1) as u32) as isize,
                    ) as i32
                    + (1 << 1 >> 1)
                    >> 1;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    (m_1
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + ((1 << 6) - m_1)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        + (1 << 6 >> 1)
                        >> 6) as u16;
                j += 1;
            }
            i += 1;
        }
    } else {
        i = 0;
        while i < h {
            j = 0;
            while j < w {
                let m_2: i32 = *mask.offset(
                    ((2 * i) as u32)
                        .wrapping_mul(mask_stride)
                        .wrapping_add(j as u32) as isize,
                ) as i32
                    + *mask.offset(
                        ((2 * i + 1) as u32)
                            .wrapping_mul(mask_stride)
                            .wrapping_add(j as u32) as isize,
                    ) as i32
                    + (1 << 1 >> 1)
                    >> 1;
                *dst.offset((i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32) as isize) =
                    (m_2
                        * *src0
                            .offset((i as u32).wrapping_mul(src0_stride).wrapping_add(j as u32)
                                as isize) as i32
                        + ((1 << 6) - m_2)
                            * *src1
                                .offset((i as u32).wrapping_mul(src1_stride).wrapping_add(j as u32)
                                    as isize) as i32
                        + (1 << 6 >> 1)
                        >> 6) as u16;
                j += 1;
            }
            i += 1;
        }
    };
}
