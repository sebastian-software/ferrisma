/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/av1_iface_common.h: the functions and tables that more than one module uses.

use crate::types::*;

#[inline]
pub(crate) unsafe extern "C-unwind" fn image2yuvconfig(
    img: *const aom_image_t,
    yv12: *mut YV12_BUFFER_CONFIG,
) -> aom_codec_err_t {
    (*yv12).c2rust_unnamed_4.c2rust_unnamed.y_buffer =
        (*img).planes[AOM_PLANE_Y as usize] as *mut u8;
    (*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer =
        (*img).planes[AOM_PLANE_U as usize] as *mut u8;
    (*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer =
        (*img).planes[AOM_PLANE_V as usize] as *mut u8;
    (*yv12).c2rust_unnamed_1.c2rust_unnamed.y_crop_width = (*img).d_w as i32;
    (*yv12).c2rust_unnamed_2.c2rust_unnamed.y_crop_height = (*img).d_h as i32;
    (*yv12).render_width = (*img).r_w as i32;
    (*yv12).render_height = (*img).r_h as i32;
    (*yv12).c2rust_unnamed.c2rust_unnamed.y_width = (*img).w as i32;
    (*yv12).c2rust_unnamed_0.c2rust_unnamed.y_height = (*img).h as i32;
    (*yv12).c2rust_unnamed.c2rust_unnamed.uv_width =
        (((*yv12).c2rust_unnamed.c2rust_unnamed.y_width as u32).wrapping_add((*img).x_chroma_shift)
            >> (*img).x_chroma_shift) as i32;
    (*yv12).c2rust_unnamed_0.c2rust_unnamed.uv_height =
        (((*yv12).c2rust_unnamed_0.c2rust_unnamed.y_height as u32)
            .wrapping_add((*img).y_chroma_shift)
            >> (*img).y_chroma_shift) as i32;
    (*yv12).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width =
        (((*yv12).c2rust_unnamed_1.c2rust_unnamed.y_crop_width as u32)
            .wrapping_add((*img).x_chroma_shift)
            >> (*img).x_chroma_shift) as i32;
    (*yv12).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height =
        (((*yv12).c2rust_unnamed_2.c2rust_unnamed.y_crop_height as u32)
            .wrapping_add((*img).y_chroma_shift)
            >> (*img).y_chroma_shift) as i32;
    (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride = (*img).stride[AOM_PLANE_Y as usize];
    (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride = (*img).stride[AOM_PLANE_U as usize];
    (*yv12).color_primaries = (*img).cp;
    (*yv12).transfer_characteristics = (*img).tc;
    (*yv12).matrix_coefficients = (*img).mc;
    (*yv12).monochrome = (*img).monochrome as u8;
    (*yv12).chroma_sample_position = (*img).csp;
    (*yv12).color_range = (*img).range;
    if (*img).fmt as u32 & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0 {
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.y_buffer =
            ((*yv12).c2rust_unnamed_4.c2rust_unnamed.y_buffer as usize >> 1) as *mut u8;
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer =
            ((*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer as usize >> 1) as *mut u8;
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer =
            ((*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer as usize >> 1) as *mut u8;
        (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride >>= 1;
        (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride >>= 1;
        (*yv12).flags = YV12_FLAG_HIGHBITDEPTH;
    } else {
        (*yv12).flags = 0;
    }
    let border: i32 = ((*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride
        - (((*img).w).wrapping_add(31 as u32) & !(31 as u32)) as i32)
        / 2;
    (*yv12).border = if border < 0 { 0 } else { border };
    (*yv12).subsampling_x = (*img).x_chroma_shift as i32;
    (*yv12).subsampling_y = (*img).y_chroma_shift as i32;
    (*yv12).metadata = (*img).metadata;
    return AOM_CODEC_OK;
}

#[inline]
pub(crate) unsafe extern "C-unwind" fn yuvconfig2image(
    img: *mut aom_image_t,
    yv12: *const YV12_BUFFER_CONFIG,
    user_priv: *mut core::ffi::c_void,
) {
    let mut bps: i32 = 0;
    if (*yv12).subsampling_y == 0 {
        if (*yv12).subsampling_x == 0 {
            (*img).fmt = AOM_IMG_FMT_I444;
            bps = 24;
        } else {
            (*img).fmt = AOM_IMG_FMT_I422;
            bps = 16;
        }
    } else {
        (*img).fmt = AOM_IMG_FMT_I420;
        bps = 12;
    }
    (*img).cp = (*yv12).color_primaries;
    (*img).tc = (*yv12).transfer_characteristics;
    (*img).mc = (*yv12).matrix_coefficients;
    (*img).monochrome = (*yv12).monochrome as i32;
    (*img).csp = (*yv12).chroma_sample_position;
    (*img).range = (*yv12).color_range;
    (*img).bit_depth = 8 as u32;
    (*img).w = (*yv12).c2rust_unnamed.c2rust_unnamed.y_width as u32;
    (*img).h = (*yv12).c2rust_unnamed_0.c2rust_unnamed.y_height as u32;
    (*img).d_w = (*yv12).c2rust_unnamed_1.c2rust_unnamed.y_crop_width as u32;
    (*img).d_h = (*yv12).c2rust_unnamed_2.c2rust_unnamed.y_crop_height as u32;
    (*img).r_w = (*yv12).render_width as u32;
    (*img).r_h = (*yv12).render_height as u32;
    (*img).x_chroma_shift = (*yv12).subsampling_x as u32;
    (*img).y_chroma_shift = (*yv12).subsampling_y as u32;
    (*img).planes[AOM_PLANE_Y as usize] =
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.y_buffer as *mut u8;
    (*img).planes[AOM_PLANE_U as usize] =
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer as *mut u8;
    (*img).planes[AOM_PLANE_V as usize] =
        (*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer as *mut u8;
    (*img).stride[AOM_PLANE_Y as usize] = (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    (*img).stride[AOM_PLANE_U as usize] = (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    (*img).stride[AOM_PLANE_V as usize] = (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    if (*yv12).flags & YV12_FLAG_HIGHBITDEPTH != 0 {
        bps *= 2;
        (*img).fmt = ((*img).fmt as u32 | AOM_IMG_FMT_HIGHBITDEPTH as u32) as aom_img_fmt_t;
        (*img).bit_depth = (*yv12).bit_depth;
        (*img).planes[AOM_PLANE_Y as usize] = (((*yv12).c2rust_unnamed_4.c2rust_unnamed.y_buffer
            as usize)
            << 1) as *mut u16 as *mut u8 as *mut u8;
        (*img).planes[AOM_PLANE_U as usize] = (((*yv12).c2rust_unnamed_4.c2rust_unnamed.u_buffer
            as usize)
            << 1) as *mut u16 as *mut u8 as *mut u8;
        (*img).planes[AOM_PLANE_V as usize] = (((*yv12).c2rust_unnamed_4.c2rust_unnamed.v_buffer
            as usize)
            << 1) as *mut u16 as *mut u8 as *mut u8;
        (*img).stride[AOM_PLANE_Y as usize] = 2 * (*yv12).c2rust_unnamed_3.c2rust_unnamed.y_stride;
        (*img).stride[AOM_PLANE_U as usize] = 2 * (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
        (*img).stride[AOM_PLANE_V as usize] = 2 * (*yv12).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    }
    (*img).bps = bps;
    (*img).user_priv = user_priv;
    (*img).img_data = (*yv12).buffer_alloc as *mut u8;
    (*img).img_data_owner = 0;
    (*img).self_allocd = 0;
    (*img).sz = (*yv12).frame_size;
    if cfg!(debug_assertions) as i32 != 0 && !((*yv12).metadata).is_null() {
        crate::platform::ferrisma_assert_fail(
            b"!yv12->metadata\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/av1_iface_common.h\0" as *const u8 as *const core::ffi::c_char,
            82 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"yuvconfig2image\0"))
                .as_ptr(),
        );
    } else {
    };
    (*img).metadata = 0 as *mut aom_metadata_array_t;
}
