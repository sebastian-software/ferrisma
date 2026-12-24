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

// Ported from upstream/aom/aom_dsp/blend_a64_hmask.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_blend_a64_hmask_c")]
pub unsafe extern "C-unwind" fn aom_blend_a64_hmask_c(
    dst: *mut u8,
    dst_stride: u32,
    src0: *const u8,
    src0_stride: u32,
    src1: *const u8,
    src1_stride: u32,
    mask: *const u8,
    w: i32,
    h: i32,
) {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0
        && !(!(src0 == dst as *const u8) || src0_stride == dst_stride)
    {
        crate::platform::ferrisma_assert_fail(
            b"IMPLIES(src0 == dst, src0_stride == dst_stride)\0" as *const u8
                as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            27 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"aom_blend_a64_hmask_c\0",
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
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            28 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"aom_blend_a64_hmask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"h >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            30 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"aom_blend_a64_hmask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"w >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            31 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"aom_blend_a64_hmask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h & h - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(h)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            32 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"aom_blend_a64_hmask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w & w - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(w)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            33 as u32,
            (::core::mem::transmute::<[u8; 22], [core::ffi::c_char; 22]>(
                *b"aom_blend_a64_hmask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    i = 0;
    while i < h {
        j = 0;
        while j < w {
            *dst
                .offset(
                    (i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32)
                        as isize,
                ) = (*mask.offset(j as isize) as i32
                * *src0
                    .offset(
                        (i as u32)
                            .wrapping_mul(src0_stride)
                            .wrapping_add(j as u32) as isize,
                    ) as i32
                + ((1 << 6)
                    - *mask.offset(j as isize) as i32)
                    * *src1
                        .offset(
                            (i as u32)
                                .wrapping_mul(src1_stride)
                                .wrapping_add(j as u32) as isize,
                        ) as i32
                + (1 << 6
                    >> 1) >> 6) as u8;
            j += 1;
        }
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_blend_a64_hmask_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_blend_a64_hmask_c(
    dst_8: *mut u8,
    dst_stride: u32,
    src0_8: *const u8,
    src0_stride: u32,
    src1_8: *const u8,
    src1_stride: u32,
    mask: *const u8,
    w: i32,
    h: i32,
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
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            54 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"aom_highbd_blend_a64_hmask_c\0",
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
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            55 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"aom_highbd_blend_a64_hmask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"h >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            57 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"aom_highbd_blend_a64_hmask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w >= 1) {
        crate::platform::ferrisma_assert_fail(
            b"w >= 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            58 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"aom_highbd_blend_a64_hmask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(h & h - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(h)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            59 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"aom_highbd_blend_a64_hmask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(w & w - 1 == 0) {
        crate::platform::ferrisma_assert_fail(
            b"IS_POWER_OF_TWO(w)\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            60 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"aom_highbd_blend_a64_hmask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !(bd == 8 || bd == 10 || bd == 12) {
        crate::platform::ferrisma_assert_fail(
            b"bd == 8 || bd == 10 || bd == 12\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/blend_a64_hmask.c\0" as *const u8 as *const core::ffi::c_char,
            62 as u32,
            (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                *b"aom_highbd_blend_a64_hmask_c\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    i = 0;
    while i < h {
        j = 0;
        while j < w {
            *dst
                .offset(
                    (i as u32).wrapping_mul(dst_stride).wrapping_add(j as u32)
                        as isize,
                ) = (*mask.offset(j as isize) as i32
                * *src0
                    .offset(
                        (i as u32)
                            .wrapping_mul(src0_stride)
                            .wrapping_add(j as u32) as isize,
                    ) as i32
                + ((1 << 6)
                    - *mask.offset(j as isize) as i32)
                    * *src1
                        .offset(
                            (i as u32)
                                .wrapping_mul(src1_stride)
                                .wrapping_add(j as u32) as isize,
                        ) as i32
                + (1 << 6
                    >> 1) >> 6) as u16;
            j += 1;
        }
        i += 1;
    }
}
