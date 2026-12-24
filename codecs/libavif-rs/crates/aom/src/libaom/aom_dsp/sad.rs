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

// Ported from upstream/aom/aom_dsp/sad.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::variance::{aom_comp_avg_pred_c, aom_highbd_comp_avg_pred_c};
use libc::abs;

#[inline]
unsafe extern "C-unwind" fn sad(
    mut a: *const u8,
    a_stride: i32,
    mut b: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> u32 {
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let mut sad_0: u32 = 0 as u32;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            sad_0 = sad_0.wrapping_add(abs(
                *a.offset(x as isize) as i32 - *b.offset(x as isize) as i32
            ) as u32);
            x += 1;
        }
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        y += 1;
    }
    return sad_0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad128x128_c")]
pub unsafe extern "C-unwind" fn aom_sad128x128_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 128, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad128x128_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad128x128_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 16384] = [0; 16384];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        128,
        128,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 128, 128, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_128x128_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        128,
        128 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad128x128x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad128x128x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad128x128_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_128x128x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_128x128x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            128,
            128 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad128x128x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad128x128x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad128x128x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad128x64_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad128x64_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 8192] = [0; 8192];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        128,
        64,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 128, 128, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad128x64_c")]
pub unsafe extern "C-unwind" fn aom_sad128x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 128, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_128x64_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_128x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 128, 64 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad128x64x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad128x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad128x64_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_128x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_128x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            128,
            64 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad128x64x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad128x64x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad128x64x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x128_c")]
pub unsafe extern "C-unwind" fn aom_sad64x128_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 64, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x128_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad64x128_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 8192] = [0; 8192];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        64,
        128,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 64, 64, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_64x128_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_64x128_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 64, 128 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x128x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad64x128x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad64x128_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_64x128x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_64x128x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            64,
            128 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x128x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad64x128x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad64x128x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_64x64_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_64x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 64, 64 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x64_c")]
pub unsafe extern "C-unwind" fn aom_sad64x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 64, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x64_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad64x64_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 4096] = [0; 4096];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        64,
        64,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 64, 64, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_64x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_64x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            64,
            64 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x64x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad64x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad64x64_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x64x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad64x64x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad64x64x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x32_c")]
pub unsafe extern "C-unwind" fn aom_sad64x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 64, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x32_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad64x32_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 2048] = [0; 2048];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        64,
        32,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 64, 64, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_64x32_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_64x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 64, 32 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_64x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_64x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            64,
            32 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x32x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad64x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad64x32_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x32x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad64x32x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad64x32x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x64_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad32x64_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 2048] = [0; 2048];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        32,
        64,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 32, 32, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_32x64_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_32x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 32, 64 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x64_c")]
pub unsafe extern "C-unwind" fn aom_sad32x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 32, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x64x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad32x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad32x64_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_32x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_32x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            32,
            64 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x64x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad32x64x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad32x64x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x32_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad32x32_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 1024] = [0; 1024];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        32,
        32,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 32, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x32_c")]
pub unsafe extern "C-unwind" fn aom_sad32x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_32x32_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_32x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 32, 32 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x32x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad32x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad32x32_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_32x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_32x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            32,
            32 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x32x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad32x32x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad32x32x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_32x16_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_32x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 32, 16 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x16_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad32x16_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 512] = [0; 512];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        32,
        16,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 32, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x16_c")]
pub unsafe extern "C-unwind" fn aom_sad32x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_32x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_32x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            32,
            16 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x16x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad32x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad32x16_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x16x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad32x16x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad32x16x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x32_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad16x32_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 512] = [0; 512];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        16,
        32,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 16, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_16x32_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_16x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 16, 32 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x32_c")]
pub unsafe extern "C-unwind" fn aom_sad16x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x32x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad16x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad16x32_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_16x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_16x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            16,
            32 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x32x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad16x32x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad16x32x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x16_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad16x16_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 256] = [0; 256];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        16,
        16,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 16, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_16x16_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_16x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 16, 16 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x16_c")]
pub unsafe extern "C-unwind" fn aom_sad16x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x16x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad16x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad16x16_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_16x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_16x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            16,
            16 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x16x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad16x16x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad16x16x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x8_c")]
pub unsafe extern "C-unwind" fn aom_sad16x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x8_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad16x8_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 128] = [0; 128];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        16,
        8,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 16, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x8x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad16x8x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad16x8_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x8x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad16x8x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad16x8x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_8x16_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_8x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 8, 16 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x16_c")]
pub unsafe extern "C-unwind" fn aom_sad8x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x16_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad8x16_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 128] = [0; 128];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        8,
        16,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 8, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x16x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad8x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad8x16_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_8x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_8x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            8,
            16 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x16x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad8x16x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad8x16x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x8_c")]
pub unsafe extern "C-unwind" fn aom_sad8x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x8_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad8x8_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 64] = [0; 64];
    aom_comp_avg_pred_c(comp_pred.as_mut_ptr(), second_pred, 8, 8, ref_0, ref_stride);
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 8, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x8x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad8x8x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad8x8_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x8x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad8x8x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad8x8x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x4_c")]
pub unsafe extern "C-unwind" fn aom_sad8x4_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x4x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad8x4x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad8x4_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x4x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad8x4x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad8x4x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad4x8_c")]
pub unsafe extern "C-unwind" fn aom_sad4x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad4x8x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad4x8x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad4x8_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad4x8x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad4x8x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad4x8x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad4x4_c")]
pub unsafe extern "C-unwind" fn aom_sad4x4_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad4x4x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad4x4x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad4x4_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad4x4x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad4x4x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad4x4x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad4x16_c")]
pub unsafe extern "C-unwind" fn aom_sad4x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_4x16_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_4x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 4, 16 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad4x16x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad4x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad4x16_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_4x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_4x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            4,
            16 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x4_c")]
pub unsafe extern "C-unwind" fn aom_sad16x4_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 16, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x4x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad16x4x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad16x4_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x32_c")]
pub unsafe extern "C-unwind" fn aom_sad8x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x32_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad8x32_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 256] = [0; 256];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        8,
        32,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 8, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_8x32_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_8x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 8, 32 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_8x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_8x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            8,
            32 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x32x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad8x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad8x32_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x8_c")]
pub unsafe extern "C-unwind" fn aom_sad32x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x8_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad32x8_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 256] = [0; 256];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        32,
        8,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 32, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x8x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad32x8x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad32x8_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x64_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad16x64_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 1024] = [0; 1024];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        16,
        64,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 16, 16, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_16x64_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_16x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 16, 64 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x64_c")]
pub unsafe extern "C-unwind" fn aom_sad16x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 16, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x64x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad16x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad16x64_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_16x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_16x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            16,
            64 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad_skip_64x16_c")]
pub unsafe extern "C-unwind" fn aom_sad_skip_64x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(sad(src, 2 * src_stride, ref_0, 2 * ref_stride, 64, 16 / 2));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x16_c")]
pub unsafe extern "C-unwind" fn aom_sad64x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return sad(src, src_stride, ref_0, ref_stride, 64, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x16_avg_c")]
pub unsafe extern "C-unwind" fn aom_sad64x16_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u8; 1024] = [0; 1024];
    aom_comp_avg_pred_c(
        comp_pred.as_mut_ptr(),
        second_pred,
        64,
        16,
        ref_0,
        ref_stride,
    );
    return sad(src, src_stride, comp_pred.as_mut_ptr(), 64, 64, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x16x4d_c")]
pub unsafe extern "C-unwind" fn aom_sad64x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_sad64x16_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_sad_skip_64x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_sad_skip_64x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            64,
            16 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad4x16x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad4x16x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad4x16x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x4x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad16x4x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad16x4x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad8x32x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad8x32x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad8x32x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad32x8x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad32x8x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad32x8x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad16x64x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad16x64x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad16x64x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_sad64x16x3d_c")]
pub unsafe extern "C-unwind" fn aom_sad64x16x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_sad64x16x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[inline]
unsafe extern "C-unwind" fn highbd_sad(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> u32 {
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let mut sad_0: u32 = 0 as u32;
    let mut a: *const u16 = ((a8 as usize) << 1) as *mut u16;
    let mut b: *const u16 = ((b8 as usize) << 1) as *mut u16;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            sad_0 = sad_0.wrapping_add(abs(
                *a.offset(x as isize) as i32 - *b.offset(x as isize) as i32
            ) as u32);
            x += 1;
        }
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        y += 1;
    }
    return sad_0;
}
#[inline]
unsafe extern "C-unwind" fn highbd_sadb(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> u32 {
    let mut y: i32 = 0;
    let mut x: i32 = 0;
    let mut sad_0: u32 = 0 as u32;
    let mut a: *const u16 = ((a8 as usize) << 1) as *mut u16;
    let mut b: *const u16 = ((b8 as usize) << 1) as *mut u16;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            sad_0 = sad_0.wrapping_add(abs(
                *a.offset(x as isize) as i32 - *b.offset(x as isize) as i32
            ) as u32);
            x += 1;
        }
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        y += 1;
    }
    return sad_0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad128x128_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 128, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad128x128_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad128x128_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 16384] = [0; 16384];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 128, 128, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 128, 128, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_128x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x128_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        128,
        128 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad128x128x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad128x128x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad128x128_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_128x128x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x128x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            128,
            128 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad128x128x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad128x128x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad128x128x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad128x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 128, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_128x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        128,
        64 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad128x64_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad128x64_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 8192] = [0; 8192];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 128, 64, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 128, 128, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_128x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_128x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            128,
            64 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad128x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad128x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad128x64_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad128x64x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad128x64x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad128x64x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x128_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        64,
        128 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x128_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x128_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 64, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x128_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x128_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 8192] = [0; 8192];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 64, 128, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 64, 64, 128);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x128x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x128x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad64x128_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_64x128x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x128x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            64,
            128 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x128x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x128x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x128x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_64x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        64,
        64 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x64_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x64_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 4096] = [0; 4096];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 64, 64, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 64, 64, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad64x64_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 64, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_64x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            64,
            64 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad64x64_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x64x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x64x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x64x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad64x32_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 64, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_64x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        64,
        32 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x32_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x32_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 2048] = [0; 2048];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 64, 32, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 64, 64, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad64x32_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_64x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            64,
            32 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x32x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x32x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x32x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_32x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        32,
        64 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x64_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x64_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 2048] = [0; 2048];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 32, 64, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 32, 32, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad32x64_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 32, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad32x64_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_32x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            32,
            64 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x64x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x64x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x64x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_32x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        32,
        32 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad32x32_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x32_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x32_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 1024] = [0; 1024];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 32, 32, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 32, 32, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_32x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            32,
            32 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad32x32_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x32x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x32x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x32x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad32x16_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_32x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        32,
        16 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x16_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x16_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 512] = [0; 512];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 32, 16, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 32, 32, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad32x16_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_32x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_32x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            32,
            16 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x16x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x16x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x16x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_16x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        16,
        32 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x32_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x32_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 512] = [0; 512];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 16, 32, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 16, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad16x32_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 16, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_16x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            16,
            32 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad16x32_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x32x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x32x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x32x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad16x16_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_16x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        16,
        16 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x16_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x16_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 256] = [0; 256];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 16, 16, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 16, 16, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_16x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            16,
            16 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad16x16_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x16x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x16x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x16x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad16x8_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x8_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x8_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 128] = [0; 128];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 16, 8, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 16, 16, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x8x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x8x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad16x8_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x8x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x8x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x8x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad8x16_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x16_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 128] = [0; 128];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 8, 16, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 8, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad8x16_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 8, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_8x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        8,
        16 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_8x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            8,
            16 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad8x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad8x16_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad8x16x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x16x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x16x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad8x8_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x8_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 64] = [0; 64];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 8, 8, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 8, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad8x8_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 8, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad8x8x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x8x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad8x8_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad8x8x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x8x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x8x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad8x4_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x4_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 8, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad8x4x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x4x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad8x4_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad8x4x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x4x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x4x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad4x8_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad4x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 4, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad4x8x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad4x8x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad4x8_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad4x8x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad4x8x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad4x8x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad4x4_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad4x4_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 4, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad4x4x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad4x4x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad4x4_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad4x4x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad4x4x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad4x4x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad4x16_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad4x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 4, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_4x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_4x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        4,
        16 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad4x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad4x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad4x16_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_4x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_4x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            4,
            16 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad16x4_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x4_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 16, 4);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x4x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x4x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad16x4_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_8x32_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        8,
        32 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad8x32_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x32_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 256] = [0; 256];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 8, 32, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 8, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad8x32_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x32_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 8, 32);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_8x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_8x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            8,
            32 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad8x32x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x32x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad8x32_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x8_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x8_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 256] = [0; 256];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 32, 8, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 32, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad32x8_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x8_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 32, 8);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x8x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x8x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad32x8_c(src, src_stride, *ref_array.offset(i as isize), ref_stride) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_16x64_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        16,
        64 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x64_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x64_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 1024] = [0; 1024];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 16, 64, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 16, 16, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad16x64_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x64_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 16, 64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad16x64_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_16x64x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_16x64x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            16,
            64 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x16_avg_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x16_avg_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
    second_pred: *const u8,
) -> u32 {
    let mut comp_pred: [u16; 1024] = [0; 1024];
    let comp_pred8: *mut u8 = (comp_pred.as_mut_ptr() as usize >> 1) as *mut u8;
    aom_highbd_comp_avg_pred_c(comp_pred8, second_pred, 64, 16, ref_0, ref_stride);
    return highbd_sadb(src, src_stride, comp_pred8, 64, 64, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_sad64x16_c")]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return highbd_sad(src, src_stride, ref_0, ref_stride, 64, 16);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_64x16_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x16_c(
    src: *const u8,
    src_stride: i32,
    ref_0: *const u8,
    ref_stride: i32,
) -> u32 {
    return (2 as u32).wrapping_mul(highbd_sad(
        src,
        2 * src_stride,
        ref_0,
        2 * ref_stride,
        64,
        16 / 2,
    ));
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad_skip_64x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad_skip_64x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) = (2 as u32).wrapping_mul(highbd_sad(
            src,
            2 * src_stride,
            *ref_array.offset(i as isize),
            2 * ref_stride,
            64,
            16 / 2,
        )) as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x16x4d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x16x4d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    let mut i: i32 = 0;
    i = 0;
    while i < 4 {
        *sad_array.offset(i as isize) =
            aom_highbd_sad64x16_c(src, src_stride, *ref_array.offset(i as isize), ref_stride)
                as u32;
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad4x16x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad4x16x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad4x16x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x4x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x4x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x4x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad8x32x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad8x32x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad8x32x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad32x8x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad32x8x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad32x8x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad16x64x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad16x64x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad16x64x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_sad64x16x3d_c"
)]
pub unsafe extern "C-unwind" fn aom_highbd_sad64x16x3d_c(
    src: *const u8,
    src_stride: i32,
    ref_array: *const *const u8,
    ref_stride: i32,
    sad_array: *mut u32,
) {
    aom_highbd_sad64x16x4d_c(src, src_stride, ref_array, ref_stride, sad_array);
}
