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

// Ported from upstream/aom/aom_scale/generic/yv12config.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_image::{
    aom_img_metadata_alloc, aom_img_metadata_array_alloc, aom_img_metadata_array_free,
};
use crate::aom_dsp::flow_estimation::corner_detect::{
    av1_alloc_corner_list, av1_free_corner_list, av1_get_corner_list_size,
};
use crate::aom_dsp::pyramid::{aom_alloc_pyramid, aom_free_pyramid, aom_get_pyramid_alloc_size};
use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::types::*;
use libc::memset;

#[inline]
pub(crate) extern "C-unwind" fn aom_calc_y_stride(aligned_width: i32, border: i32) -> i32 {
    return aligned_width + 2 * border + 31 & !(31);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_free_frame_buffer")]
pub unsafe extern "C-unwind" fn aom_free_frame_buffer(ybf: *mut YV12_BUFFER_CONFIG) -> i32 {
    if !ybf.is_null() {
        if (*ybf).buffer_alloc_sz > 0 as usize {
            aom_free((*ybf).buffer_alloc as *mut core::ffi::c_void);
        }
        if !((*ybf).y_pyramid).is_null() {
            aom_free_pyramid((*ybf).y_pyramid as *mut ImagePyramid);
        }
        if !((*ybf).corners).is_null() {
            av1_free_corner_list((*ybf).corners as *mut CornerList);
        }
        aom_remove_metadata_from_frame_buffer(ybf);
        memset(
            ybf as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<YV12_BUFFER_CONFIG>() as usize,
        );
        return 0;
    }
    return AOM_CODEC_MEM_ERROR as i32;
}
unsafe extern "C-unwind" fn realloc_frame_buffer_aligned(
    ybf: *mut YV12_BUFFER_CONFIG,
    width: i32,
    height: i32,
    ss_x: i32,
    ss_y: i32,
    use_highbitdepth: i32,
    border: i32,
    byte_alignment: i32,
    fb: *mut aom_codec_frame_buffer_t,
    cb: aom_get_frame_buffer_cb_fn_t,
    cb_priv: *mut core::ffi::c_void,
    y_stride: i32,
    yplane_size: u64,
    uvplane_size: u64,
    aligned_width: i32,
    aligned_height: i32,
    uv_width: i32,
    uv_height: i32,
    uv_stride: i32,
    uv_border_w: i32,
    uv_border_h: i32,
    alloc_pyramid: bool,
    alloc_y_plane_only: i32,
) -> i32 {
    if !ybf.is_null() {
        let aom_byte_align: i32 = if byte_alignment == 0 {
            1
        } else {
            byte_alignment
        };
        let frame_size: u64 = ((1 + use_highbitdepth) as u64)
            .wrapping_mul(yplane_size.wrapping_add((2 as u64).wrapping_mul(uvplane_size)));
        let mut buf: *mut u8 = 0 as *mut u8;
        let mut alloc_size: u64 = frame_size;
        if alloc_pyramid {
            alloc_size = alloc_size.wrapping_add(aom_get_pyramid_alloc_size(
                width,
                height,
                use_highbitdepth != 0,
            ) as u64);
            alloc_size = alloc_size.wrapping_add(av1_get_corner_list_size() as u64);
        }
        if alloc_size > (AOM_MAX_ALLOCABLE_MEMORY / REF_FRAMES as i32 as u64) as u64 {
            return AOM_CODEC_MEM_ERROR as i32;
        }
        if cb.is_some() {
            let align_addr_extra_size: i32 = 31;
            let external_frame_size: u64 = frame_size.wrapping_add(align_addr_extra_size as u64);
            if cfg!(debug_assertions) as i32 != 0 && fb.is_null() {
                crate::platform::ferrisma_assert_fail(
                    b"fb != NULL\0" as *const u8 as *const core::ffi::c_char,
                    b"upstream/aom/aom_scale/generic/yv12config.c\0" as *const u8
                        as *const core::ffi::c_char,
                    102 as u32,
                    (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                        *b"realloc_frame_buffer_aligned\0",
                    ))
                    .as_ptr(),
                );
            } else {
            };
            if external_frame_size != external_frame_size as usize as u64 {
                return AOM_CODEC_MEM_ERROR as i32;
            }
            if cb.expect("non-null function pointer")(cb_priv, external_frame_size as usize, fb) < 0
            {
                return AOM_CODEC_MEM_ERROR as i32;
            }
            if ((*fb).data).is_null() || ((*fb).size as u64) < external_frame_size {
                return AOM_CODEC_MEM_ERROR as i32;
            }
            (*ybf).buffer_alloc = (((*fb).data as usize).wrapping_add((32 - 1) as usize)
                & !((32 - 1) as usize)) as *mut core::ffi::c_void
                as *mut u8;
        } else if frame_size > (*ybf).buffer_alloc_sz as u64 {
            aom_free((*ybf).buffer_alloc as *mut core::ffi::c_void);
            (*ybf).buffer_alloc = 0 as *mut u8;
            (*ybf).buffer_alloc_sz = 0 as usize;
            if frame_size != frame_size as usize as u64 {
                return AOM_CODEC_MEM_ERROR as i32;
            }
            (*ybf).buffer_alloc = aom_memalign(32 as usize, frame_size as usize) as *mut u8;
            if ((*ybf).buffer_alloc).is_null() {
                return AOM_CODEC_MEM_ERROR as i32;
            }
            (*ybf).buffer_alloc_sz = frame_size as usize;
            memset(
                (*ybf).buffer_alloc as *mut core::ffi::c_void,
                0,
                (*ybf).buffer_alloc_sz,
            );
        }
        (*ybf).c2rust_unnamed_1.c2rust_unnamed.y_crop_width = width;
        (*ybf).c2rust_unnamed_2.c2rust_unnamed.y_crop_height = height;
        (*ybf).c2rust_unnamed.c2rust_unnamed.y_width = aligned_width;
        (*ybf).c2rust_unnamed_0.c2rust_unnamed.y_height = aligned_height;
        (*ybf).c2rust_unnamed_3.c2rust_unnamed.y_stride = y_stride;
        (*ybf).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width = width + ss_x >> ss_x;
        (*ybf).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height = height + ss_y >> ss_y;
        (*ybf).c2rust_unnamed.c2rust_unnamed.uv_width = uv_width;
        (*ybf).c2rust_unnamed_0.c2rust_unnamed.uv_height = uv_height;
        (*ybf).c2rust_unnamed_3.c2rust_unnamed.uv_stride = uv_stride;
        (*ybf).border = border;
        (*ybf).frame_size = frame_size as usize;
        (*ybf).subsampling_x = ss_x;
        (*ybf).subsampling_y = ss_y;
        buf = (*ybf).buffer_alloc;
        if use_highbitdepth != 0 {
            buf = ((*ybf).buffer_alloc as usize >> 1) as *mut u8;
            (*ybf).flags = YV12_FLAG_HIGHBITDEPTH;
        } else {
            (*ybf).flags = 0;
        }
        (*ybf).c2rust_unnamed_4.c2rust_unnamed.y_buffer =
            ((buf
                .offset((border * y_stride) as isize)
                .offset(border as isize) as usize)
                .wrapping_add((aom_byte_align - 1) as usize)
                & !((aom_byte_align - 1) as usize)) as *mut core::ffi::c_void
                as *mut u8;
        if alloc_y_plane_only == 0 {
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.u_buffer =
                ((buf
                    .offset(yplane_size as isize)
                    .offset((uv_border_h * uv_stride) as isize)
                    .offset(uv_border_w as isize) as usize)
                    .wrapping_add((aom_byte_align - 1) as usize)
                    & !((aom_byte_align - 1) as usize)) as *mut core::ffi::c_void
                    as *mut u8;
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.v_buffer =
                ((buf
                    .offset(yplane_size as isize)
                    .offset(uvplane_size as isize)
                    .offset((uv_border_h * uv_stride) as isize)
                    .offset(uv_border_w as isize) as usize)
                    .wrapping_add((aom_byte_align - 1) as usize)
                    & !((aom_byte_align - 1) as usize)) as *mut core::ffi::c_void
                    as *mut u8;
        } else {
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.u_buffer = 0 as *mut u8;
            (*ybf).c2rust_unnamed_4.c2rust_unnamed.v_buffer = 0 as *mut u8;
        }
        (*ybf).use_external_reference_buffers = 0;
        if !((*ybf).y_pyramid).is_null() {
            aom_free_pyramid((*ybf).y_pyramid as *mut ImagePyramid);
            (*ybf).y_pyramid = 0 as *mut image_pyramid;
        }
        if !((*ybf).corners).is_null() {
            av1_free_corner_list((*ybf).corners as *mut CornerList);
            (*ybf).corners = 0 as *mut corner_list;
        }
        if alloc_pyramid {
            (*ybf).y_pyramid =
                aom_alloc_pyramid(width, height, use_highbitdepth != 0) as *mut image_pyramid;
            if ((*ybf).y_pyramid).is_null() {
                return AOM_CODEC_MEM_ERROR as i32;
            }
            (*ybf).corners = av1_alloc_corner_list() as *mut corner_list;
            if ((*ybf).corners).is_null() {
                return AOM_CODEC_MEM_ERROR as i32;
            }
        }
        (*ybf).corrupted = 0;
        return 0;
    }
    return AOM_CODEC_MEM_ERROR as i32;
}
unsafe extern "C-unwind" fn calc_stride_and_planesize(
    ss_x: i32,
    ss_y: i32,
    aligned_width: i32,
    aligned_height: i32,
    border: i32,
    byte_alignment: i32,
    alloc_y_plane_only: i32,
    y_stride: *mut i32,
    uv_stride: *mut i32,
    yplane_size: *mut u64,
    uvplane_size: *mut u64,
    uv_height: i32,
) -> i32 {
    if border & 0x1f != 0 {
        return AOM_CODEC_MEM_ERROR as i32;
    }
    *y_stride = aom_calc_y_stride(aligned_width, border);
    *yplane_size = ((aligned_height + 2 * border) as u64)
        .wrapping_mul(*y_stride as u64)
        .wrapping_add(byte_alignment as u64);
    if alloc_y_plane_only == 0 {
        *uv_stride = *y_stride >> ss_x;
        *uvplane_size = ((uv_height + 2 * (border >> ss_y)) as u64)
            .wrapping_mul(*uv_stride as u64)
            .wrapping_add(byte_alignment as u64);
    } else {
        *uv_stride = 0;
        *uvplane_size = 0 as u64;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_realloc_frame_buffer"
)]
pub unsafe extern "C-unwind" fn aom_realloc_frame_buffer(
    ybf: *mut YV12_BUFFER_CONFIG,
    width: i32,
    height: i32,
    ss_x: i32,
    ss_y: i32,
    use_highbitdepth: i32,
    border: i32,
    byte_alignment: i32,
    fb: *mut aom_codec_frame_buffer_t,
    cb: aom_get_frame_buffer_cb_fn_t,
    cb_priv: *mut core::ffi::c_void,
    alloc_pyramid: bool,
    alloc_y_plane_only: i32,
) -> i32 {
    if !ybf.is_null() {
        let mut y_stride: i32 = 0;
        let mut uv_stride: i32 = 0;
        let mut yplane_size: u64 = 0 as u64;
        let mut uvplane_size: u64 = 0 as u64;
        let aligned_width: i32 = width + 7 & !(7);
        let aligned_height: i32 = height + 7 & !(7);
        let uv_width: i32 = aligned_width >> ss_x;
        let uv_height: i32 = aligned_height >> ss_y;
        let uv_border_w: i32 = border >> ss_x;
        let uv_border_h: i32 = border >> ss_y;
        let error: i32 = calc_stride_and_planesize(
            ss_x,
            ss_y,
            aligned_width,
            aligned_height,
            border,
            byte_alignment,
            alloc_y_plane_only,
            &raw mut y_stride,
            &raw mut uv_stride,
            &raw mut yplane_size,
            &raw mut uvplane_size,
            uv_height,
        );
        if error != 0 {
            return error;
        }
        return realloc_frame_buffer_aligned(
            ybf,
            width,
            height,
            ss_x,
            ss_y,
            use_highbitdepth,
            border,
            byte_alignment,
            fb,
            cb,
            cb_priv,
            y_stride,
            yplane_size,
            uvplane_size,
            aligned_width,
            aligned_height,
            uv_width,
            uv_height,
            uv_stride,
            uv_border_w,
            uv_border_h,
            alloc_pyramid,
            alloc_y_plane_only,
        );
    }
    return AOM_CODEC_MEM_ERROR as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_alloc_frame_buffer"
)]
pub unsafe extern "C-unwind" fn aom_alloc_frame_buffer(
    ybf: *mut YV12_BUFFER_CONFIG,
    width: i32,
    height: i32,
    ss_x: i32,
    ss_y: i32,
    use_highbitdepth: i32,
    border: i32,
    byte_alignment: i32,
    alloc_pyramid: bool,
    alloc_y_plane_only: i32,
) -> i32 {
    if !ybf.is_null() {
        aom_free_frame_buffer(ybf);
        return aom_realloc_frame_buffer(
            ybf,
            width,
            height,
            ss_x,
            ss_y,
            use_highbitdepth,
            border,
            byte_alignment,
            0 as *mut aom_codec_frame_buffer_t,
            None,
            core::ptr::null_mut::<core::ffi::c_void>(),
            alloc_pyramid,
            alloc_y_plane_only,
        );
    }
    return AOM_CODEC_MEM_ERROR as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_remove_metadata_from_frame_buffer"
)]
pub unsafe extern "C-unwind" fn aom_remove_metadata_from_frame_buffer(
    ybf: *mut YV12_BUFFER_CONFIG,
) {
    if !ybf.is_null() && !((*ybf).metadata).is_null() {
        aom_img_metadata_array_free((*ybf).metadata);
        (*ybf).metadata = 0 as *mut aom_metadata_array_t;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_copy_metadata_to_frame_buffer"
)]
pub unsafe extern "C-unwind" fn aom_copy_metadata_to_frame_buffer(
    ybf: *mut YV12_BUFFER_CONFIG,
    arr: *const aom_metadata_array_t,
) -> i32 {
    if ybf.is_null() || arr.is_null() || ((*arr).metadata_array).is_null() {
        return -1;
    }
    if (*ybf).metadata == arr as *mut aom_metadata_array_t {
        return 0;
    }
    aom_remove_metadata_from_frame_buffer(ybf);
    (*ybf).metadata = aom_img_metadata_array_alloc((*arr).sz);
    if ((*ybf).metadata).is_null() {
        return -1;
    }
    let mut i: usize = 0 as usize;
    while i < (*(*ybf).metadata).sz {
        let fresh0 = &raw mut *((*(*ybf).metadata).metadata_array).offset(i as isize);
        *fresh0 = aom_img_metadata_alloc(
            (**((*arr).metadata_array).offset(i as isize)).type_0,
            (**((*arr).metadata_array).offset(i as isize)).payload,
            (**((*arr).metadata_array).offset(i as isize)).sz,
            (**((*arr).metadata_array).offset(i as isize)).insert_flag,
        );
        if (*((*(*ybf).metadata).metadata_array).offset(i as isize)).is_null() {
            aom_img_metadata_array_free((*ybf).metadata);
            (*ybf).metadata = 0 as *mut aom_metadata_array_t;
            return -1;
        }
        i = i.wrapping_add(1);
    }
    (*(*ybf).metadata).sz = (*arr).sz;
    return 0;
}
