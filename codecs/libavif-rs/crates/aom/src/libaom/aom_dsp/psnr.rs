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

// Ported from upstream/aom/aom_dsp/psnr.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_dsp::aom_dsp_rtcd::{aom_highbd_sse, aom_sse, aom_var_2d_u16, aom_var_2d_u8};
use crate::platform::libm::log10;
use crate::types::*;

unsafe extern "C-unwind" fn aom_sse_to_psnr(samples: f64, peak: f64, sse: f64) -> f64 {
    if sse > 0.0f64 {
        let psnr: f64 = 10.0f64 * log10(samples * peak * peak / sse) as f64;
        return if psnr > MAX_PSNR { MAX_PSNR } else { psnr };
    } else {
        return MAX_PSNR;
    };
}
unsafe extern "C-unwind" fn encoder_sse(
    mut a: *const u8,
    a_stride: i32,
    mut b: *const u8,
    b_stride: i32,
    w: i32,
    h: i32,
) -> i64 {
    let mut i: i32 = 0;
    let mut j: i32 = 0;
    let mut sse: i64 = 0 as i64;
    i = 0;
    while i < h {
        j = 0;
        while j < w {
            let diff: i32 = *a.offset(j as isize) as i32 - *b.offset(j as isize) as i32;
            sse += (diff * diff) as i64;
            j += 1;
        }
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        i += 1;
    }
    return sse;
}
unsafe extern "C-unwind" fn encoder_highbd_sse(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    w: i32,
    h: i32,
) -> i64 {
    let mut a: *const u16 = ((a8 as usize) << 1) as *mut u16;
    let mut b: *const u16 = ((b8 as usize) << 1) as *mut u16;
    let mut sse: i64 = 0 as i64;
    let mut i: i32 = 0;
    while i < h {
        let mut j: i32 = 0;
        while j < w {
            let diff: i32 = *a.offset(j as isize) as i32 - *b.offset(j as isize) as i32;
            sse += (diff * diff) as i64;
            j += 1;
        }
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        i += 1;
    }
    return sse;
}
unsafe extern "C-unwind" fn get_sse(
    mut a: *const u8,
    a_stride: i32,
    mut b: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    let dw: i32 = width % 16;
    let dh: i32 = height % 16;
    let mut total_sse: i64 = 0 as i64;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    if dw > 0 {
        total_sse += encoder_sse(
            &*a.offset((width - dw) as isize),
            a_stride,
            &*b.offset((width - dw) as isize),
            b_stride,
            dw,
            height,
        );
    }
    if dh > 0 {
        total_sse += encoder_sse(
            &*a.offset(((height - dh) * a_stride) as isize),
            a_stride,
            &*b.offset(((height - dh) * b_stride) as isize),
            b_stride,
            width - dw,
            dh,
        );
    }
    y = 0;
    while y < height / 16 {
        let mut pa: *const u8 = a;
        let mut pb: *const u8 = b;
        x = 0;
        while x < width / 16 {
            total_sse +=
                aom_sse.expect("non-null function pointer")(pa, a_stride, pb, b_stride, 16, 16);
            pa = pa.offset(16);
            pb = pb.offset(16);
            x += 1;
        }
        a = a.offset((16 * a_stride) as isize);
        b = b.offset((16 * b_stride) as isize);
        y += 1;
    }
    return total_sse;
}
unsafe extern "C-unwind" fn highbd_get_sse_shift(
    a8: *const u8,
    a_stride: i32,
    b8: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
    input_shift: u32,
) -> i64 {
    let mut a: *const u16 = ((a8 as usize) << 1) as *mut u16;
    let mut b: *const u16 = ((b8 as usize) << 1) as *mut u16;
    let mut total_sse: i64 = 0 as i64;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    y = 0;
    while y < height {
        x = 0;
        while x < width {
            let mut diff: i64 = 0;
            diff = ((*a.offset(x as isize) as i32 >> input_shift)
                - (*b.offset(x as isize) as i32 >> input_shift)) as i64;
            total_sse += diff * diff;
            x += 1;
        }
        a = a.offset(a_stride as isize);
        b = b.offset(b_stride as isize);
        y += 1;
    }
    return total_sse;
}
unsafe extern "C-unwind" fn highbd_get_sse(
    mut a: *const u8,
    a_stride: i32,
    mut b: *const u8,
    b_stride: i32,
    width: i32,
    height: i32,
) -> i64 {
    let mut total_sse: i64 = 0 as i64;
    let mut x: i32 = 0;
    let mut y: i32 = 0;
    let dw: i32 = width % 16;
    let dh: i32 = height % 16;
    if dw > 0 {
        total_sse += encoder_highbd_sse(
            &*a.offset((width - dw) as isize),
            a_stride,
            &*b.offset((width - dw) as isize),
            b_stride,
            dw,
            height,
        );
    }
    if dh > 0 {
        total_sse += encoder_highbd_sse(
            &*a.offset(((height - dh) * a_stride) as isize),
            a_stride,
            &*b.offset(((height - dh) * b_stride) as isize),
            b_stride,
            width - dw,
            dh,
        );
    }
    y = 0;
    while y < height / 16 {
        let mut pa: *const u8 = a;
        let mut pb: *const u8 = b;
        x = 0;
        while x < width / 16 {
            total_sse += aom_highbd_sse.expect("non-null function pointer")(
                pa, a_stride, pb, b_stride, 16, 16,
            );
            pa = pa.offset(16);
            pb = pb.offset(16);
            x += 1;
        }
        a = a.offset((16 * a_stride) as isize);
        b = b.offset((16 * b_stride) as isize);
        y += 1;
    }
    return total_sse;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_y_var")]
pub unsafe extern "C-unwind" fn aom_get_y_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    return (aom_var_2d_u8.expect("non-null function pointer")(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        width,
        height,
    ))
    .wrapping_div((width * height) as u64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_u_var")]
pub unsafe extern "C-unwind" fn aom_get_u_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    return (aom_var_2d_u8.expect("non-null function pointer")(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.u_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        width,
        height,
    ))
    .wrapping_div((width * height) as u64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_v_var")]
pub unsafe extern "C-unwind" fn aom_get_v_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    return (aom_var_2d_u8.expect("non-null function pointer")(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.v_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        width,
        height,
    ))
    .wrapping_div((width * height) as u64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_y_sse_part")]
pub unsafe extern "C-unwind" fn aom_get_y_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    return get_sse(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        ((*b).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
            .offset((vstart * (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize)
            .offset(hstart as isize),
        (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        width,
        height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_y_sse")]
pub unsafe extern "C-unwind" fn aom_get_y_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            == (*b).c2rust_unnamed_1.c2rust_unnamed.y_crop_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->y_crop_width == b->y_crop_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            193 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_get_y_sse\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
            == (*b).c2rust_unnamed_2.c2rust_unnamed.y_crop_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->y_crop_height == b->y_crop_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            194 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_get_y_sse\0"))
                .as_ptr(),
        );
    } else {
    };
    return get_sse(
        (*a).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*b).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*a).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*a).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_u_sse_part")]
pub unsafe extern "C-unwind" fn aom_get_u_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    return get_sse(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.u_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        ((*b).c2rust_unnamed_4.c2rust_unnamed.u_buffer)
            .offset((vstart * (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        width,
        height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_u_sse")]
pub unsafe extern "C-unwind" fn aom_get_u_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width
            == (*b).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_width == b->uv_crop_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            210 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_get_u_sse\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height
            == (*b).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_height == b->uv_crop_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            211 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_get_u_sse\0"))
                .as_ptr(),
        );
    } else {
    };
    return get_sse(
        (*a).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*b).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
        (*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_v_sse_part")]
pub unsafe extern "C-unwind" fn aom_get_v_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    return get_sse(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.v_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        ((*b).c2rust_unnamed_4.c2rust_unnamed.v_buffer)
            .offset((vstart * (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        width,
        height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_v_sse")]
pub unsafe extern "C-unwind" fn aom_get_v_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width
            == (*b).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_width == b->uv_crop_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            227 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_get_v_sse\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height
            == (*b).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_height == b->uv_crop_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            228 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_get_v_sse\0"))
                .as_ptr(),
        );
    } else {
    };
    return get_sse(
        (*a).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*b).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
        (*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_get_y_var")]
pub unsafe extern "C-unwind" fn aom_highbd_get_y_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    return (aom_var_2d_u16.expect("non-null function pointer")(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        width,
        height,
    ))
    .wrapping_div((width * height) as u64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_get_u_var")]
pub unsafe extern "C-unwind" fn aom_highbd_get_u_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    return (aom_var_2d_u16.expect("non-null function pointer")(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.u_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        width,
        height,
    ))
    .wrapping_div((width * height) as u64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_get_v_var")]
pub unsafe extern "C-unwind" fn aom_highbd_get_v_var(
    a: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> u64 {
    return (aom_var_2d_u16.expect("non-null function pointer")(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.v_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        width,
        height,
    ))
    .wrapping_div((width * height) as u64);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_get_y_sse_part"
)]
pub unsafe extern "C-unwind" fn aom_highbd_get_y_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    return highbd_get_sse(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        ((*b).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
            .offset((vstart * (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize)
            .offset(hstart as isize),
        (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        width,
        height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_get_y_sse")]
pub unsafe extern "C-unwind" fn aom_highbd_get_y_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            == (*b).c2rust_unnamed_1.c2rust_unnamed.y_crop_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->y_crop_width == b->y_crop_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            266 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_y_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
            == (*b).c2rust_unnamed_2.c2rust_unnamed.y_crop_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->y_crop_height == b->y_crop_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            267 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_y_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*a).flags & 8 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"(a->flags & YV12_FLAG_HIGHBITDEPTH) != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            268 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_y_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*b).flags & 8 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"(b->flags & YV12_FLAG_HIGHBITDEPTH) != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            269 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_y_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return highbd_get_sse(
        (*a).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*b).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*a).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*a).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_get_u_sse_part"
)]
pub unsafe extern "C-unwind" fn aom_highbd_get_u_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    return highbd_get_sse(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.u_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        ((*b).c2rust_unnamed_4.c2rust_unnamed.u_buffer)
            .offset((vstart * (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        width,
        height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_get_u_sse")]
pub unsafe extern "C-unwind" fn aom_highbd_get_u_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width
            == (*b).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_width == b->uv_crop_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            286 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_u_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height
            == (*b).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_height == b->uv_crop_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            287 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_u_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*a).flags & 8 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"(a->flags & YV12_FLAG_HIGHBITDEPTH) != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            288 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_u_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*b).flags & 8 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"(b->flags & YV12_FLAG_HIGHBITDEPTH) != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            289 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_u_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return highbd_get_sse(
        (*a).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*b).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
        (*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_highbd_get_v_sse_part"
)]
pub unsafe extern "C-unwind" fn aom_highbd_get_v_sse_part(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    hstart: i32,
    width: i32,
    vstart: i32,
    height: i32,
) -> i64 {
    return highbd_get_sse(
        ((*a).c2rust_unnamed_4.c2rust_unnamed.v_buffer)
            .offset((vstart * (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        ((*b).c2rust_unnamed_4.c2rust_unnamed.v_buffer)
            .offset((vstart * (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride) as isize)
            .offset(hstart as isize),
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        width,
        height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_highbd_get_v_sse")]
pub unsafe extern "C-unwind" fn aom_highbd_get_v_sse(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
) -> i64 {
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width
            == (*b).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_width == b->uv_crop_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            306 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_v_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height
            == (*b).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_height == b->uv_crop_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            307 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_v_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*a).flags & 8 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"(a->flags & YV12_FLAG_HIGHBITDEPTH) != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            308 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_v_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0 && !((*b).flags & 8 != 0) {
        crate::platform::ferrisma_assert_fail(
            b"(b->flags & YV12_FLAG_HIGHBITDEPTH) != 0\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            309 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_highbd_get_v_sse\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return highbd_get_sse(
        (*a).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*b).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
        (*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_get_sse_plane")]
pub unsafe extern "C-unwind" fn aom_get_sse_plane(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    plane: i32,
    highbd: i32,
) -> i64 {
    if highbd != 0 {
        match plane {
            0 => return aom_highbd_get_y_sse(a, b),
            1 => return aom_highbd_get_u_sse(a, b),
            2 => return aom_highbd_get_v_sse(a, b),
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(plane >= 0 && plane <= 2) {
                    crate::platform::ferrisma_assert_fail(
                        b"plane >= 0 && plane <= 2\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
                        324 as u32,
                        (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                            *b"aom_get_sse_plane\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                return 0 as i64;
            }
        }
    } else {
        match plane {
            0 => return aom_get_y_sse(a, b),
            1 => return aom_get_u_sse(a, b),
            2 => return aom_get_v_sse(a, b),
            _ => {
                if cfg!(debug_assertions) as i32 != 0 && !(plane >= 0 && plane <= 2) {
                    crate::platform::ferrisma_assert_fail(
                        b"plane >= 0 && plane <= 2\0" as *const u8 as *const core::ffi::c_char,
                        b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
                        331 as u32,
                        (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                            *b"aom_get_sse_plane\0",
                        ))
                        .as_ptr(),
                    );
                } else {
                };
                return 0 as i64;
            }
        }
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_calc_highbd_psnr")]
pub unsafe extern "C-unwind" fn aom_calc_highbd_psnr(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    psnr: *mut PSNR_STATS,
    bit_depth: u32,
    in_bit_depth: u32,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            == (*b).c2rust_unnamed_1.c2rust_unnamed.y_crop_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->y_crop_width == b->y_crop_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            349 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_calc_highbd_psnr\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
            == (*b).c2rust_unnamed_2.c2rust_unnamed.y_crop_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->y_crop_height == b->y_crop_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            350 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_calc_highbd_psnr\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width
            == (*b).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_width == b->uv_crop_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            351 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_calc_highbd_psnr\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height
            == (*b).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_height == b->uv_crop_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            352 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"aom_calc_highbd_psnr\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let widths: [i32; 3] = [
        (*a).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
        (*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
    ];
    let heights: [i32; 3] = [
        (*a).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        (*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
        (*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
    ];
    let a_strides: [i32; 3] = [
        (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let b_strides: [i32; 3] = [
        (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let mut i: i32 = 0;
    let mut total_sse: u64 = 0 as u64;
    let mut total_samples: u32 = 0 as u32;
    let mut peak: f64 = (255 << in_bit_depth.wrapping_sub(8 as u32)) as f64;
    let input_shift: u32 = (bit_depth as u32).wrapping_sub(in_bit_depth as u32);
    i = 0;
    while i < 3 {
        let w: i32 = widths[i as usize];
        let h: i32 = heights[i as usize];
        let samples: u32 = (w * h) as u32;
        let mut sse: u64 = 0;
        if (*a).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
            if input_shift != 0 {
                sse = highbd_get_sse_shift(
                    (*a).c2rust_unnamed_4.buffers[i as usize],
                    a_strides[i as usize],
                    (*b).c2rust_unnamed_4.buffers[i as usize],
                    b_strides[i as usize],
                    w,
                    h,
                    input_shift,
                ) as u64;
            } else {
                sse = highbd_get_sse(
                    (*a).c2rust_unnamed_4.buffers[i as usize],
                    a_strides[i as usize],
                    (*b).c2rust_unnamed_4.buffers[i as usize],
                    b_strides[i as usize],
                    w,
                    h,
                ) as u64;
            }
        } else {
            sse = get_sse(
                (*a).c2rust_unnamed_4.buffers[i as usize],
                a_strides[i as usize],
                (*b).c2rust_unnamed_4.buffers[i as usize],
                b_strides[i as usize],
                w,
                h,
            ) as u64;
        }
        (*psnr).sse[(1 + i) as usize] = sse;
        (*psnr).samples[(1 + i) as usize] = samples;
        (*psnr).psnr[(1 + i) as usize] = aom_sse_to_psnr(samples as f64, peak, sse as f64);
        total_sse = total_sse.wrapping_add(sse);
        total_samples = total_samples.wrapping_add(samples);
        i += 1;
    }
    (*psnr).sse[0] = total_sse;
    (*psnr).samples[0] = total_samples;
    (*psnr).psnr[0] = aom_sse_to_psnr(total_samples as f64, peak, total_sse as f64);
    if (*a).flags & YV12_FLAG_HIGHBITDEPTH != 0 && in_bit_depth < bit_depth {
        peak = (255 << bit_depth.wrapping_sub(8 as u32)) as f64;
        total_sse = 0 as u64;
        total_samples = 0 as u32;
        i = 0;
        while i < 3 {
            let w_0: i32 = widths[i as usize];
            let h_0: i32 = heights[i as usize];
            let samples_0: u32 = (w_0 * h_0) as u32;
            let mut sse_0: u64 = 0;
            sse_0 = highbd_get_sse(
                (*a).c2rust_unnamed_4.buffers[i as usize],
                a_strides[i as usize],
                (*b).c2rust_unnamed_4.buffers[i as usize],
                b_strides[i as usize],
                w_0,
                h_0,
            ) as u64;
            (*psnr).sse_hbd[(1 + i) as usize] = sse_0;
            (*psnr).samples_hbd[(1 + i) as usize] = samples_0;
            (*psnr).psnr_hbd[(1 + i) as usize] =
                aom_sse_to_psnr(samples_0 as f64, peak, sse_0 as f64);
            total_sse = total_sse.wrapping_add(sse_0);
            total_samples = total_samples.wrapping_add(samples_0);
            i += 1;
        }
        (*psnr).sse_hbd[0] = total_sse;
        (*psnr).samples_hbd[0] = total_samples;
        (*psnr).psnr_hbd[0] = aom_sse_to_psnr(total_samples as f64, peak, total_sse as f64);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_calc_psnr")]
pub unsafe extern "C-unwind" fn aom_calc_psnr(
    a: *const YV12_BUFFER_CONFIG,
    b: *const YV12_BUFFER_CONFIG,
    psnr: *mut PSNR_STATS,
) {
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_1.c2rust_unnamed.y_crop_width
            == (*b).c2rust_unnamed_1.c2rust_unnamed.y_crop_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->y_crop_width == b->y_crop_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            431 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_calc_psnr\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_2.c2rust_unnamed.y_crop_height
            == (*b).c2rust_unnamed_2.c2rust_unnamed.y_crop_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->y_crop_height == b->y_crop_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            432 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_calc_psnr\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width
            == (*b).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_width == b->uv_crop_width\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            433 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_calc_psnr\0"))
                .as_ptr(),
        );
    } else {
    };
    if cfg!(debug_assertions) as i32 != 0
        && !((*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height
            == (*b).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height)
    {
        crate::platform::ferrisma_assert_fail(
            b"a->uv_crop_height == b->uv_crop_height\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/aom_dsp/psnr.c\0" as *const u8 as *const core::ffi::c_char,
            434 as u32,
            (::core::mem::transmute::<[u8; 14], [core::ffi::c_char; 14]>(*b"aom_calc_psnr\0"))
                .as_ptr(),
        );
    } else {
    };
    static peak: f64 = 255.0f64;
    let widths: [i32; 3] = [
        (*a).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
        (*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
        (*a).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width,
    ];
    let heights: [i32; 3] = [
        (*a).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
        (*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
        (*a).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height,
    ];
    let a_strides: [i32; 3] = [
        (*a).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*a).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let b_strides: [i32; 3] = [
        (*b).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*b).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let mut i: i32 = 0;
    let mut total_sse: u64 = 0 as u64;
    let mut total_samples: u32 = 0 as u32;
    i = 0;
    while i < 3 {
        let w: i32 = widths[i as usize];
        let h: i32 = heights[i as usize];
        let samples: u32 = (w * h) as u32;
        let sse: u64 = get_sse(
            (*a).c2rust_unnamed_4.buffers[i as usize],
            a_strides[i as usize],
            (*b).c2rust_unnamed_4.buffers[i as usize],
            b_strides[i as usize],
            w,
            h,
        ) as u64;
        (*psnr).sse[(1 + i) as usize] = sse;
        (*psnr).samples[(1 + i) as usize] = samples;
        (*psnr).psnr[(1 + i) as usize] = aom_sse_to_psnr(samples as f64, peak, sse as f64);
        total_sse = total_sse.wrapping_add(sse);
        total_samples = total_samples.wrapping_add(samples);
        i += 1;
    }
    (*psnr).sse[0] = total_sse;
    (*psnr).samples[0] = total_samples;
    (*psnr).psnr[0] = aom_sse_to_psnr(total_samples as f64, peak, total_sse as f64);
}
