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

// Ported from upstream/aom/aom/src/aom_image.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
use crate::types::*;
use libc::{calloc, free, malloc, memcpy, memset, realloc};

#[inline]
extern "C-unwind" fn align_image_dimension(d: u32, subsampling: u32, size_align: u32) -> u32 {
    let mut align: u32 = 0;
    align = ((1 << subsampling) - 1) as u32;
    align = if size_align.wrapping_sub(1 as u32) > align {
        size_align.wrapping_sub(1 as u32)
    } else {
        align
    };
    return d.wrapping_add(align) & !align;
}
extern "C-unwind" fn is_valid_img_fmt(fmt: aom_img_fmt_t) -> bool {
    match fmt as u32 {
        769 | 258 | 261 | 262 | 263 | 2306 | 2817 | 2309 | 2310 => return 1 != 0,
        _ => return 0 != 0,
    };
}
unsafe extern "C-unwind" fn img_alloc_helper(
    mut img: *mut aom_image_t,
    fmt: aom_img_fmt_t,
    d_w: u32,
    d_h: u32,
    mut buf_align: u32,
    mut stride_align: u32,
    mut size_align: u32,
    border: u32,
    img_data: *mut u8,
    alloc_cb: aom_alloc_img_data_cb_fn_t,
    cb_priv: *mut core::ffi::c_void,
) -> *mut aom_image_t {
    let mut w: u32 = 0;
    let mut h: u32 = 0;
    let mut s: u64 = 0;
    let mut stride_in_bytes: i32 = 0;
    let mut ret: i32 = 0;
    let mut current_block: u64;
    let mut xcs: u32 = 0;
    let mut ycs: u32 = 0;
    let mut bps: u32 = 0;
    let mut bit_depth: u32 = 0;
    if !img.is_null() {
        memset(
            img as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<aom_image_t>() as usize,
        );
    }
    if is_valid_img_fmt(fmt) {
        if !(d_w > 0x8000000 as u32
            || d_h > 0x8000000 as u32
            || buf_align > 65536 as u32
            || stride_align > 65536 as u32
            || size_align > 65536 as u32
            || border > 65536 as u32)
        {
            if buf_align == 0 {
                buf_align = 1 as u32;
            }
            if !(buf_align & buf_align.wrapping_sub(1 as u32) != 0) {
                if stride_align == 0 {
                    stride_align = 1 as u32;
                }
                if !(stride_align & stride_align.wrapping_sub(1 as u32) != 0) {
                    if size_align == 0 {
                        size_align = 1 as u32;
                    }
                    if !(size_align & size_align.wrapping_sub(1 as u32) != 0) {
                        match fmt as u32 {
                            258 | 769 | 263 => {
                                bps = 12 as u32;
                            }
                            261 => {
                                bps = 16 as u32;
                            }
                            262 => {
                                bps = 24 as u32;
                            }
                            2817 | 2306 => {
                                bps = 24 as u32;
                            }
                            2309 => {
                                bps = 32 as u32;
                            }
                            2310 => {
                                bps = 48 as u32;
                            }
                            _ => {
                                bps = 16 as u32;
                            }
                        }
                        bit_depth = (if fmt as u32 & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0 {
                            16
                        } else {
                            8
                        }) as u32;
                        match fmt as u32 {
                            258 | 769 | 263 | 261 | 2306 | 2817 | 2309 => {
                                xcs = 1 as u32;
                            }
                            _ => {
                                xcs = 0 as u32;
                            }
                        }
                        match fmt as u32 {
                            258 | 769 | 263 | 2817 | 2306 => {
                                ycs = 1 as u32;
                            }
                            _ => {
                                ycs = 0 as u32;
                            }
                        }
                        w = align_image_dimension(d_w, xcs, size_align) as u32;
                        if cfg!(debug_assertions) as i32 != 0 && !(d_w <= w) {
                            crate::platform::ferrisma_assert_fail(
                                b"d_w <= w\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/aom/src/aom_image.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                129 as u32,
                                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                    *b"img_alloc_helper\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        h = align_image_dimension(d_h, ycs, size_align) as u32;
                        if cfg!(debug_assertions) as i32 != 0 && !(d_h <= h) {
                            crate::platform::ferrisma_assert_fail(
                                b"d_h <= h\0" as *const u8 as *const core::ffi::c_char,
                                b"upstream/aom/aom/src/aom_image.c\0" as *const u8
                                    as *const core::ffi::c_char,
                                131 as u32,
                                (::core::mem::transmute::<[u8; 17], [core::ffi::c_char; 17]>(
                                    *b"img_alloc_helper\0",
                                ))
                                .as_ptr(),
                            );
                        } else {
                        };
                        s = (w as u64).wrapping_add((2 as u32).wrapping_mul(border) as u64);
                        s = if fmt as u32 & AOM_IMG_FMT_PLANAR as u32 != 0 {
                            s
                        } else {
                            s.wrapping_mul(bps as u64).wrapping_div(bit_depth as u64)
                        };
                        s = s.wrapping_mul(bit_depth as u64).wrapping_div(8 as u64);
                        s = s.wrapping_add(stride_align as u64).wrapping_sub(1 as u64)
                            & !(stride_align as u64).wrapping_sub(1 as u64);
                        if !(s > i32::MAX as u64) {
                            stride_in_bytes = s as i32;
                            if img.is_null() {
                                img = calloc(
                                    1 as usize,
                                    ::core::mem::size_of::<aom_image_t>() as usize,
                                ) as *mut aom_image_t;
                                if img.is_null() {
                                    current_block = 0;
                                } else {
                                    (*img).self_allocd = 1;
                                    current_block = 1;
                                }
                            } else {
                                current_block = 1;
                            }
                            match current_block {
                                0 => {}
                                _ => {
                                    (*img).img_data = img_data;
                                    if img_data.is_null() {
                                        let alloc_size: u64 = if fmt as u32
                                            & AOM_IMG_FMT_PLANAR as u32
                                            != 0
                                        {
                                            (h.wrapping_add((2 as u32).wrapping_mul(border)) as u64)
                                                .wrapping_mul(stride_in_bytes as u64)
                                                .wrapping_mul(bps as u64)
                                                .wrapping_div(bit_depth as u64)
                                        } else {
                                            (h.wrapping_add((2 as u32).wrapping_mul(border)) as u64)
                                                .wrapping_mul(stride_in_bytes as u64)
                                        };
                                        if alloc_size != alloc_size as usize as u64 {
                                            current_block = 0;
                                        } else {
                                            if alloc_cb.is_some() {
                                                let padded_alloc_size: usize = (alloc_size
                                                    as usize)
                                                    .wrapping_add(buf_align as usize)
                                                    .wrapping_sub(1 as usize);
                                                (*img).img_data = alloc_cb
                                                    .expect("non-null function pointer")(
                                                    cb_priv,
                                                    padded_alloc_size,
                                                )
                                                    as *mut u8
                                                    as *mut u8;
                                                if !((*img).img_data).is_null() {
                                                    (*img).img_data =
                                                        (((*img).img_data as usize).wrapping_add(
                                                            buf_align.wrapping_sub(1 as u32)
                                                                as usize,
                                                        ) & !(buf_align.wrapping_sub(1 as u32)
                                                            as usize))
                                                            as *mut core::ffi::c_void
                                                            as *mut u8
                                                            as *mut u8;
                                                }
                                                (*img).img_data_owner = 0;
                                            } else {
                                                (*img).img_data = aom_memalign(
                                                    buf_align as usize,
                                                    alloc_size as usize,
                                                )
                                                    as *mut u8
                                                    as *mut u8;
                                                (*img).img_data_owner = 1;
                                            }
                                            (*img).sz = alloc_size as usize;
                                            current_block = 2;
                                        }
                                    } else {
                                        current_block = 2;
                                    }
                                    match current_block {
                                        0 => {}
                                        _ => {
                                            if !((*img).img_data).is_null() {
                                                (*img).fmt = fmt;
                                                (*img).bit_depth = bit_depth;
                                                (*img).w = w;
                                                (*img).h = h;
                                                (*img).x_chroma_shift = xcs;
                                                (*img).y_chroma_shift = ycs;
                                                (*img).bps = bps as i32;
                                                (*img).stride[AOM_PLANE_Y as usize] =
                                                    stride_in_bytes;
                                                (*img).stride[AOM_PLANE_V as usize] =
                                                    stride_in_bytes >> xcs;
                                                (*img).stride[AOM_PLANE_U as usize] =
                                                    (*img).stride[AOM_PLANE_V as usize];
                                                if fmt as u32 == AOM_IMG_FMT_NV12 as i32 as u32 {
                                                    (*img).stride[AOM_PLANE_U as usize] *= 2;
                                                    (*img).stride[AOM_PLANE_V as usize] = 0;
                                                }
                                                (*img).cp = AOM_CICP_CP_UNSPECIFIED;
                                                (*img).tc = AOM_CICP_TC_UNSPECIFIED;
                                                (*img).mc = AOM_CICP_MC_UNSPECIFIED;
                                                ret = aom_img_set_rect(
                                                    img, 0 as u32, 0 as u32, d_w, d_h, border,
                                                );
                                                if cfg!(debug_assertions) as i32 != 0 && !(ret == 0)
                                                {
                                                    crate::platform::ferrisma_assert_fail(
                                                        b"ret == 0\0" as *const u8
                                                            as *const core::ffi::c_char,
                                                        b"upstream/aom/aom/src/aom_image.c\0"
                                                            as *const u8
                                                            as *const core::ffi::c_char,
                                                        202 as u32,
                                                        (::core::mem::transmute::<
                                                            [u8; 17],
                                                            [core::ffi::c_char; 17],
                                                        >(
                                                            *b"img_alloc_helper\0"
                                                        ))
                                                        .as_ptr(),
                                                    );
                                                } else {
                                                };
                                                return img;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    aom_img_free(img);
    return 0 as *mut aom_image_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_alloc")]
pub unsafe extern "C-unwind" fn aom_img_alloc(
    img: *mut aom_image_t,
    fmt: aom_img_fmt_t,
    d_w: u32,
    d_h: u32,
    align: u32,
) -> *mut aom_image_t {
    return img_alloc_helper(
        img,
        fmt,
        d_w,
        d_h,
        align,
        align,
        1 as u32,
        0 as u32,
        0 as *mut u8,
        None,
        core::ptr::null_mut::<core::ffi::c_void>(),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_alloc_with_cb")]
pub unsafe extern "C-unwind" fn aom_img_alloc_with_cb(
    img: *mut aom_image_t,
    fmt: aom_img_fmt_t,
    d_w: u32,
    d_h: u32,
    align: u32,
    alloc_cb: aom_alloc_img_data_cb_fn_t,
    cb_priv: *mut core::ffi::c_void,
) -> *mut aom_image_t {
    return img_alloc_helper(
        img,
        fmt,
        d_w,
        d_h,
        align,
        align,
        1 as u32,
        0 as u32,
        0 as *mut u8,
        alloc_cb,
        cb_priv,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_wrap")]
pub unsafe extern "C-unwind" fn aom_img_wrap(
    img: *mut aom_image_t,
    fmt: aom_img_fmt_t,
    d_w: u32,
    d_h: u32,
    stride_align: u32,
    img_data: *mut u8,
) -> *mut aom_image_t {
    return img_alloc_helper(
        img,
        fmt,
        d_w,
        d_h,
        1 as u32,
        stride_align,
        1 as u32,
        0 as u32,
        img_data,
        None,
        core::ptr::null_mut::<core::ffi::c_void>(),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_img_alloc_with_border"
)]
pub unsafe extern "C-unwind" fn aom_img_alloc_with_border(
    img: *mut aom_image_t,
    fmt: aom_img_fmt_t,
    d_w: u32,
    d_h: u32,
    align: u32,
    size_align: u32,
    border: u32,
) -> *mut aom_image_t {
    return img_alloc_helper(
        img,
        fmt,
        d_w,
        d_h,
        align,
        align,
        size_align,
        border,
        0 as *mut u8,
        None,
        core::ptr::null_mut::<core::ffi::c_void>(),
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_set_rect")]
pub unsafe extern "C-unwind" fn aom_img_set_rect(
    img: *mut aom_image_t,
    mut x: u32,
    mut y: u32,
    w: u32,
    h: u32,
    border: u32,
) -> i32 {
    if x <= u32::MAX.wrapping_sub(w)
        && x.wrapping_add(w) <= (*img).w
        && y <= u32::MAX.wrapping_sub(h)
        && y.wrapping_add(h) <= (*img).h
    {
        (*img).d_w = w;
        (*img).d_h = h;
        x = x.wrapping_add(border);
        y = y.wrapping_add(border);
        if (*img).fmt as u32 & AOM_IMG_FMT_PLANAR as u32 == 0 {
            (*img).planes[AOM_PLANE_PACKED as usize] = ((*img).img_data)
                .offset(x.wrapping_mul((*img).bps as u32).wrapping_div(8 as u32) as isize)
                .offset(y.wrapping_mul((*img).stride[AOM_PLANE_PACKED as usize] as u32) as isize);
        } else {
            let bytes_per_sample: i32 = if (*img).fmt as u32 & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0
            {
                2
            } else {
                1
            };
            let mut data: *mut u8 = (*img).img_data;
            (*img).planes[AOM_PLANE_Y as usize] = data
                .offset(x.wrapping_mul(bytes_per_sample as u32) as isize)
                .offset(y.wrapping_mul((*img).stride[AOM_PLANE_Y as usize] as u32) as isize);
            data = data.offset(
                ((*img).h as usize)
                    .wrapping_add((2 as u32).wrapping_mul(border) as usize)
                    .wrapping_mul((*img).stride[AOM_PLANE_Y as usize] as usize)
                    as isize,
            );
            let uv_border_h: u32 = border >> (*img).y_chroma_shift;
            let uv_x: u32 = x >> (*img).x_chroma_shift;
            let uv_y: u32 = y >> (*img).y_chroma_shift;
            if (*img).fmt as u32 == AOM_IMG_FMT_NV12 as i32 as u32 {
                (*img).planes[AOM_PLANE_U as usize] = data
                    .offset(
                        uv_x.wrapping_mul(bytes_per_sample as u32)
                            .wrapping_mul(2 as u32) as isize,
                    )
                    .offset(uv_y.wrapping_mul((*img).stride[AOM_PLANE_U as usize] as u32) as isize);
                (*img).planes[AOM_PLANE_V as usize] = 0 as *mut u8;
            } else if (*img).fmt as u32 & AOM_IMG_FMT_UV_FLIP as u32 == 0 {
                (*img).planes[AOM_PLANE_U as usize] = data
                    .offset(uv_x.wrapping_mul(bytes_per_sample as u32) as isize)
                    .offset(uv_y.wrapping_mul((*img).stride[AOM_PLANE_U as usize] as u32) as isize);
                data = data.offset(
                    (((*img).h >> (*img).y_chroma_shift) as usize)
                        .wrapping_add((2 as u32).wrapping_mul(uv_border_h) as usize)
                        .wrapping_mul((*img).stride[AOM_PLANE_U as usize] as usize)
                        as isize,
                );
                (*img).planes[AOM_PLANE_V as usize] = data
                    .offset(uv_x.wrapping_mul(bytes_per_sample as u32) as isize)
                    .offset(uv_y.wrapping_mul((*img).stride[AOM_PLANE_V as usize] as u32) as isize);
            } else {
                (*img).planes[AOM_PLANE_V as usize] = data
                    .offset(uv_x.wrapping_mul(bytes_per_sample as u32) as isize)
                    .offset(uv_y.wrapping_mul((*img).stride[AOM_PLANE_V as usize] as u32) as isize);
                data = data.offset(
                    (((*img).h >> (*img).y_chroma_shift) as usize)
                        .wrapping_add((2 as u32).wrapping_mul(uv_border_h) as usize)
                        .wrapping_mul((*img).stride[AOM_PLANE_V as usize] as usize)
                        as isize,
                );
                (*img).planes[AOM_PLANE_U as usize] = data
                    .offset(uv_x.wrapping_mul(bytes_per_sample as u32) as isize)
                    .offset(uv_y.wrapping_mul((*img).stride[AOM_PLANE_U as usize] as u32) as isize);
            }
        }
        return 0;
    }
    return -1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_flip")]
pub unsafe extern "C-unwind" fn aom_img_flip(img: *mut aom_image_t) {
    let chroma_height: u32 =
        ((*img).d_h).wrapping_add((*img).y_chroma_shift) >> (*img).y_chroma_shift;
    if !((*img).planes[AOM_PLANE_Y as usize]).is_null() {
        (*img).planes[AOM_PLANE_Y as usize] = ((*img).planes[AOM_PLANE_Y as usize]).offset(
            (((*img).d_h).wrapping_sub(1 as u32) as isize
                * (*img).stride[AOM_PLANE_Y as usize] as isize) as isize,
        );
    }
    (*img).stride[AOM_PLANE_Y as usize] = -(*img).stride[AOM_PLANE_Y as usize];
    if !((*img).planes[AOM_PLANE_U as usize]).is_null() {
        (*img).planes[AOM_PLANE_U as usize] = ((*img).planes[AOM_PLANE_U as usize]).offset(
            (chroma_height.wrapping_sub(1 as u32) as isize
                * (*img).stride[AOM_PLANE_U as usize] as isize) as isize,
        );
    }
    (*img).stride[AOM_PLANE_U as usize] = -(*img).stride[AOM_PLANE_U as usize];
    if !((*img).planes[AOM_PLANE_V as usize]).is_null() {
        (*img).planes[AOM_PLANE_V as usize] = ((*img).planes[AOM_PLANE_V as usize]).offset(
            (chroma_height.wrapping_sub(1 as u32) as isize
                * (*img).stride[AOM_PLANE_V as usize] as isize) as isize,
        );
    }
    (*img).stride[AOM_PLANE_V as usize] = -(*img).stride[AOM_PLANE_V as usize];
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_free")]
pub unsafe extern "C-unwind" fn aom_img_free(img: *mut aom_image_t) {
    if !img.is_null() {
        aom_img_remove_metadata(img);
        if !((*img).img_data).is_null() && (*img).img_data_owner != 0 {
            aom_free((*img).img_data as *mut core::ffi::c_void);
        }
        if (*img).self_allocd != 0 {
            free(img as *mut core::ffi::c_void);
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_plane_width")]
pub unsafe extern "C-unwind" fn aom_img_plane_width(img: *const aom_image_t, plane: i32) -> i32 {
    if plane > 0 {
        return (((*img).d_w).wrapping_add((*img).x_chroma_shift) >> (*img).x_chroma_shift) as i32;
    } else {
        return (*img).d_w as i32;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_plane_height")]
pub unsafe extern "C-unwind" fn aom_img_plane_height(img: *const aom_image_t, plane: i32) -> i32 {
    if plane > 0 {
        return (((*img).d_h).wrapping_add((*img).y_chroma_shift) >> (*img).y_chroma_shift) as i32;
    } else {
        return (*img).d_h as i32;
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_img_metadata_alloc"
)]
pub unsafe extern "C-unwind" fn aom_img_metadata_alloc(
    type_0: u32,
    data: *const u8,
    sz: usize,
    insert_flag: aom_metadata_insert_flags_t,
) -> *mut aom_metadata_t {
    if data.is_null() || sz == 0 as usize {
        return 0 as *mut aom_metadata_t;
    }
    let metadata: *mut aom_metadata_t =
        malloc(::core::mem::size_of::<aom_metadata_t>() as usize) as *mut aom_metadata_t;
    if metadata.is_null() {
        return 0 as *mut aom_metadata_t;
    }
    (*metadata).type_0 = type_0;
    (*metadata).payload = malloc(sz) as *mut u8;
    if ((*metadata).payload).is_null() {
        free(metadata as *mut core::ffi::c_void);
        return 0 as *mut aom_metadata_t;
    }
    memcpy(
        (*metadata).payload as *mut core::ffi::c_void,
        data as *const core::ffi::c_void,
        sz,
    );
    (*metadata).sz = sz;
    (*metadata).insert_flag = insert_flag;
    return metadata;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_metadata_free")]
pub unsafe extern "C-unwind" fn aom_img_metadata_free(metadata: *mut aom_metadata_t) {
    if !metadata.is_null() {
        if !((*metadata).payload).is_null() {
            free((*metadata).payload as *mut core::ffi::c_void);
        }
        free(metadata as *mut core::ffi::c_void);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_img_metadata_array_alloc"
)]
pub unsafe extern "C-unwind" fn aom_img_metadata_array_alloc(
    sz: usize,
) -> *mut aom_metadata_array_t {
    let arr: *mut aom_metadata_array_t = calloc(
        1 as usize,
        ::core::mem::size_of::<aom_metadata_array_t>() as usize,
    ) as *mut aom_metadata_array_t;
    if arr.is_null() {
        return 0 as *mut aom_metadata_array_t;
    }
    if sz > 0 as usize {
        (*arr).metadata_array = calloc(sz, ::core::mem::size_of::<*mut aom_metadata_t>() as usize)
            as *mut *mut aom_metadata_t;
        if ((*arr).metadata_array).is_null() {
            aom_img_metadata_array_free(arr);
            return 0 as *mut aom_metadata_array_t;
        }
        (*arr).sz = sz;
    }
    return arr;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_img_metadata_array_free"
)]
pub unsafe extern "C-unwind" fn aom_img_metadata_array_free(arr: *mut aom_metadata_array_t) {
    if !arr.is_null() {
        if !((*arr).metadata_array).is_null() {
            let mut i: usize = 0 as usize;
            while i < (*arr).sz {
                aom_img_metadata_free(*((*arr).metadata_array).offset(i as isize));
                i = i.wrapping_add(1);
            }
            free((*arr).metadata_array as *mut core::ffi::c_void);
        }
        free(arr as *mut core::ffi::c_void);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_add_metadata")]
pub unsafe extern "C-unwind" fn aom_img_add_metadata(
    img: *mut aom_image_t,
    type_0: u32,
    data: *const u8,
    sz: usize,
    insert_flag: aom_metadata_insert_flags_t,
) -> i32 {
    if img.is_null() {
        return -1;
    }
    if ((*img).metadata).is_null() {
        (*img).metadata = aom_img_metadata_array_alloc(0 as usize);
        if ((*img).metadata).is_null() {
            return -1;
        }
    }
    if insert_flag as u32 & AOM_MIF_LAYER_SPECIFIC as u32 != 0
        && (type_0 == OBU_METADATA_TYPE_SCALABILITY as i32 as u32
            || type_0 == OBU_METADATA_TYPE_TIMECODE as i32 as u32)
    {
        return -1;
    }
    let metadata: *mut aom_metadata_t = aom_img_metadata_alloc(type_0, data, sz, insert_flag);
    if metadata.is_null() {
        return -1;
    }
    let metadata_array: *mut *mut aom_metadata_t = realloc(
        (*(*img).metadata).metadata_array as *mut core::ffi::c_void,
        ((*(*img).metadata).sz)
            .wrapping_add(1 as usize)
            .wrapping_mul(::core::mem::size_of::<*mut aom_metadata_t>() as usize),
    ) as *mut *mut aom_metadata_t;
    if metadata_array.is_null() {
        aom_img_metadata_free(metadata);
        return -1;
    }
    (*(*img).metadata).metadata_array = metadata_array;
    let fresh0 =
        &raw mut *((*(*img).metadata).metadata_array).offset((*(*img).metadata).sz as isize);
    *fresh0 = metadata;
    (*(*img).metadata).sz = ((*(*img).metadata).sz).wrapping_add(1);
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_img_remove_metadata"
)]
pub unsafe extern "C-unwind" fn aom_img_remove_metadata(img: *mut aom_image_t) {
    if !img.is_null() && !((*img).metadata).is_null() {
        aom_img_metadata_array_free((*img).metadata);
        (*img).metadata = 0 as *mut aom_metadata_array_t;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_get_metadata")]
pub unsafe extern "C-unwind" fn aom_img_get_metadata(
    img: *const aom_image_t,
    index: usize,
) -> *const aom_metadata_t {
    if img.is_null() {
        return 0 as *const aom_metadata_t;
    }
    let array: *const aom_metadata_array_t = (*img).metadata;
    if !array.is_null() && index < (*array).sz {
        return *((*array).metadata_array).offset(index as isize);
    }
    return 0 as *const aom_metadata_t;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_img_num_metadata")]
pub unsafe extern "C-unwind" fn aom_img_num_metadata(img: *const aom_image_t) -> usize {
    if img.is_null() || ((*img).metadata).is_null() {
        return 0 as usize;
    }
    return (*(*img).metadata).sz;
}
