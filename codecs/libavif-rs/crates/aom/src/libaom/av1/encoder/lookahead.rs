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

// Ported from upstream/aom/av1/encoder/lookahead.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom_scale::generic::yv12config::{
    aom_alloc_frame_buffer, aom_copy_metadata_to_frame_buffer, aom_free_frame_buffer,
    aom_realloc_frame_buffer, aom_remove_metadata_from_frame_buffer,
};
use crate::av1::encoder::extend::av1_copy_and_extend_frame;
use crate::av1::encoder::types::*;
use crate::types::*;
use libc::{calloc, free, memset};

#[inline]
extern "C-unwind" fn clamp(value: i32, low: i32, high: i32) -> i32 {
    return if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    };
}
unsafe extern "C-unwind" fn pop(ctx: *mut lookahead_ctx, idx: *mut i32) -> *mut lookahead_entry {
    let mut index: i32 = *idx;
    let buf: *mut lookahead_entry = ((*ctx).buf).offset(index as isize);
    if cfg!(debug_assertions) as i32 != 0 && !(index < (*ctx).max_sz) {
        crate::platform::ferrisma_assert_fail(
            b"index < ctx->max_sz\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/lookahead.c\0" as *const u8 as *const core::ffi::c_char,
            27 as u32,
            (::core::mem::transmute::<[u8; 4], [core::ffi::c_char; 4]>(*b"pop\0")).as_ptr(),
        );
    } else {
    };
    index += 1;
    if index >= (*ctx).max_sz {
        index -= (*ctx).max_sz;
    }
    *idx = index;
    return buf;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_lookahead_destroy")]
pub unsafe extern "C-unwind" fn av1_lookahead_destroy(ctx: *mut lookahead_ctx) {
    if !ctx.is_null() {
        if !((*ctx).buf).is_null() {
            let mut i: i32 = 0;
            i = 0;
            while i < (*ctx).max_sz {
                aom_free_frame_buffer(&raw mut (*((*ctx).buf).offset(i as isize)).img);
                i += 1;
            }
            free((*ctx).buf as *mut core::ffi::c_void);
        }
        free(ctx as *mut core::ffi::c_void);
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_lookahead_init")]
pub unsafe extern "C-unwind" fn av1_lookahead_init(
    width: i32,
    height: i32,
    subsampling_x: i32,
    subsampling_y: i32,
    use_highbitdepth: i32,
    mut depth: i32,
    border_in_pixels: i32,
    byte_alignment: i32,
    num_lap_buffers: i32,
    is_all_intra: bool,
    alloc_pyramid: bool,
) -> *mut lookahead_ctx {
    let current_block: u64;
    let lag_in_frames: i32 = if 1 > depth { 1 } else { depth };
    let max_pre_frames: u8 = (if is_all_intra as i32 != 0 {
        0
    } else {
        MAX_PRE_FRAMES
    }) as u8;
    depth += num_lap_buffers;
    depth = clamp(depth, 1, MAX_TOTAL_BUFFERS);
    depth += max_pre_frames as i32;
    let ctx: *mut lookahead_ctx =
        calloc(1 as usize, ::core::mem::size_of::<lookahead_ctx>() as usize) as *mut lookahead_ctx;
    if !ctx.is_null() {
        (*ctx).max_sz = depth;
        (*ctx).push_frame_count = 0;
        (*ctx).max_pre_frames = max_pre_frames;
        (*ctx).read_ctxs[ENCODE_STAGE as i32 as usize].pop_sz =
            (*ctx).max_sz - (*ctx).max_pre_frames as i32;
        (*ctx).read_ctxs[ENCODE_STAGE as i32 as usize].valid = 1;
        if num_lap_buffers != 0 {
            (*ctx).read_ctxs[LAP_STAGE as i32 as usize].pop_sz = lag_in_frames;
            (*ctx).read_ctxs[LAP_STAGE as i32 as usize].valid = 1;
        }
        (*ctx).buf = calloc(
            depth as usize,
            ::core::mem::size_of::<lookahead_entry>() as usize,
        ) as *mut lookahead_entry;
        if ((*ctx).buf).is_null() {
            current_block = 0;
        } else {
            let mut i: i32 = 0;
            loop {
                if !(i < depth) {
                    current_block = 1;
                    break;
                }
                if aom_realloc_frame_buffer(
                    &raw mut (*((*ctx).buf).offset(i as isize)).img,
                    width,
                    height,
                    subsampling_x,
                    subsampling_y,
                    use_highbitdepth,
                    border_in_pixels,
                    byte_alignment,
                    0 as *mut aom_codec_frame_buffer_t,
                    None,
                    core::ptr::null_mut::<core::ffi::c_void>(),
                    alloc_pyramid,
                    0,
                ) != 0
                {
                    current_block = 0;
                    break;
                }
                i += 1;
            }
        }
        match current_block {
            1 => {}
            _ => {
                av1_lookahead_destroy(ctx);
                return 0 as *mut lookahead_ctx;
            }
        }
    }
    return ctx;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_lookahead_full")]
pub unsafe extern "C-unwind" fn av1_lookahead_full(ctx: *const lookahead_ctx) -> i32 {
    return ((*ctx).read_ctxs[ENCODE_STAGE as i32 as usize].sz
        >= (*ctx).read_ctxs[ENCODE_STAGE as i32 as usize].pop_sz) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_lookahead_push")]
pub unsafe extern "C-unwind" fn av1_lookahead_push(
    ctx: *mut lookahead_ctx,
    src: *const YV12_BUFFER_CONFIG,
    ts_start: i64,
    ts_end: i64,
    use_highbitdepth: i32,
    alloc_pyramid: bool,
    flags: aom_enc_frame_flags_t,
) -> i32 {
    let width: i32 = (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
    let height: i32 = (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
    let uv_width: i32 = (*src).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width;
    let uv_height: i32 = (*src).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height;
    let subsampling_x: i32 = (*src).subsampling_x;
    let subsampling_y: i32 = (*src).subsampling_y;
    let mut larger_dimensions: i32 = 0;
    let mut new_dimensions: i32 = 0;
    if cfg!(debug_assertions) as i32 != 0
        && !((*ctx).read_ctxs[ENCODE_STAGE as i32 as usize].valid == 1)
    {
        crate::platform::ferrisma_assert_fail(
            b"ctx->read_ctxs[ENCODE_STAGE].valid == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/lookahead.c\0" as *const u8 as *const core::ffi::c_char,
            110 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_lookahead_push\0"))
                .as_ptr(),
        );
    } else {
    };
    if (*ctx).read_ctxs[ENCODE_STAGE as i32 as usize].sz + (*ctx).max_pre_frames as i32
        > (*ctx).max_sz
    {
        return 1;
    }
    (*ctx).read_ctxs[ENCODE_STAGE as i32 as usize].sz += 1;
    if (*ctx).read_ctxs[LAP_STAGE as i32 as usize].valid != 0 {
        (*ctx).read_ctxs[LAP_STAGE as i32 as usize].sz += 1;
    }
    let buf: *mut lookahead_entry = pop(ctx, &raw mut (*ctx).write_idx);
    new_dimensions = (width != (*buf).img.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
        || height != (*buf).img.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
        || uv_width != (*buf).img.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width
        || uv_height != (*buf).img.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height)
        as i32;
    larger_dimensions = (width > (*buf).img.c2rust_unnamed_1.c2rust_unnamed.y_crop_width
        || height > (*buf).img.c2rust_unnamed_2.c2rust_unnamed.y_crop_height
        || uv_width > (*buf).img.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width
        || uv_height > (*buf).img.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height)
        as i32;
    if cfg!(debug_assertions) as i32 != 0 && !(larger_dimensions == 0 || new_dimensions != 0) {
        crate::platform::ferrisma_assert_fail(
            b"!larger_dimensions || new_dimensions\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/lookahead.c\0" as *const u8 as *const core::ffi::c_char,
            128 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_lookahead_push\0"))
                .as_ptr(),
        );
    } else {
    };
    if larger_dimensions != 0 {
        let mut new_img: YV12_BUFFER_CONFIG = yv12_buffer_config {
            c2rust_unnamed: yv12_buffer_config_widths {
                c2rust_unnamed: yv12_buffer_config_plane_widths {
                    y_width: 0,
                    uv_width: 0,
                },
            },
            c2rust_unnamed_0: yv12_buffer_config_heights {
                c2rust_unnamed: yv12_buffer_config_plane_heights {
                    y_height: 0,
                    uv_height: 0,
                },
            },
            c2rust_unnamed_1: yv12_buffer_config_crop_widths {
                c2rust_unnamed: yv12_buffer_config_plane_crop_widths {
                    y_crop_width: 0,
                    uv_crop_width: 0,
                },
            },
            c2rust_unnamed_2: yv12_buffer_config_crop_heights {
                c2rust_unnamed: yv12_buffer_config_plane_crop_heights {
                    y_crop_height: 0,
                    uv_crop_height: 0,
                },
            },
            c2rust_unnamed_3: yv12_buffer_config_strides {
                c2rust_unnamed: yv12_buffer_config_plane_strides {
                    y_stride: 0,
                    uv_stride: 0,
                },
            },
            c2rust_unnamed_4: yv12_buffer_config_buffers {
                c2rust_unnamed: yv12_buffer_config_plane_buffers {
                    y_buffer: 0 as *mut u8,
                    u_buffer: 0 as *mut u8,
                    v_buffer: 0 as *mut u8,
                },
            },
            use_external_reference_buffers: 0,
            store_buf_adr: [0 as *mut u8; 3],
            y_pyramid: 0 as *mut image_pyramid,
            corners: 0 as *mut corner_list,
            buffer_alloc: 0 as *mut u8,
            buffer_alloc_sz: 0,
            border: 0,
            frame_size: 0,
            subsampling_x: 0,
            subsampling_y: 0,
            bit_depth: 0,
            color_primaries: AOM_CICP_CP_RESERVED_0,
            transfer_characteristics: AOM_CICP_TC_RESERVED_0,
            matrix_coefficients: AOM_CICP_MC_IDENTITY,
            monochrome: 0,
            chroma_sample_position: AOM_CSP_UNKNOWN,
            color_range: AOM_CR_STUDIO_RANGE,
            render_width: 0,
            render_height: 0,
            corrupted: 0,
            flags: 0,
            metadata: 0 as *mut aom_metadata_array_t,
        };
        memset(
            &raw mut new_img as *mut YV12_BUFFER_CONFIG as *mut core::ffi::c_void,
            0,
            ::core::mem::size_of::<YV12_BUFFER_CONFIG>() as usize,
        );
        if aom_alloc_frame_buffer(
            &raw mut new_img,
            width,
            height,
            subsampling_x,
            subsampling_y,
            use_highbitdepth,
            AOM_BORDER_IN_PIXELS,
            0,
            alloc_pyramid,
            0,
        ) != 0
        {
            return 1;
        }
        aom_free_frame_buffer(&raw mut (*buf).img);
        (*buf).img = new_img;
    } else if new_dimensions != 0 {
        (*buf).img.c2rust_unnamed.c2rust_unnamed.y_width =
            (*src).c2rust_unnamed.c2rust_unnamed.y_width;
        (*buf).img.c2rust_unnamed_0.c2rust_unnamed.y_height =
            (*src).c2rust_unnamed_0.c2rust_unnamed.y_height;
        (*buf).img.c2rust_unnamed.c2rust_unnamed.uv_width =
            (*src).c2rust_unnamed.c2rust_unnamed.uv_width;
        (*buf).img.c2rust_unnamed_0.c2rust_unnamed.uv_height =
            (*src).c2rust_unnamed_0.c2rust_unnamed.uv_height;
        (*buf).img.c2rust_unnamed_1.c2rust_unnamed.y_crop_width =
            (*src).c2rust_unnamed_1.c2rust_unnamed.y_crop_width;
        (*buf).img.c2rust_unnamed_2.c2rust_unnamed.y_crop_height =
            (*src).c2rust_unnamed_2.c2rust_unnamed.y_crop_height;
        (*buf).img.c2rust_unnamed_1.c2rust_unnamed.uv_crop_width =
            (*src).c2rust_unnamed_1.c2rust_unnamed.uv_crop_width;
        (*buf).img.c2rust_unnamed_2.c2rust_unnamed.uv_crop_height =
            (*src).c2rust_unnamed_2.c2rust_unnamed.uv_crop_height;
        (*buf).img.subsampling_x = (*src).subsampling_x;
        (*buf).img.subsampling_y = (*src).subsampling_y;
    }
    av1_copy_and_extend_frame(src, &raw mut (*buf).img);
    (*buf).ts_start = ts_start;
    (*buf).ts_end = ts_end;
    (*buf).display_idx = (*ctx).push_frame_count;
    (*buf).flags = flags;
    (*ctx).push_frame_count += 1;
    aom_remove_metadata_from_frame_buffer(&raw mut (*buf).img);
    if !((*src).metadata).is_null()
        && aom_copy_metadata_to_frame_buffer(&raw mut (*buf).img, (*src).metadata) != 0
    {
        return 1;
    }
    return 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_lookahead_pop")]
pub unsafe extern "C-unwind" fn av1_lookahead_pop(
    ctx: *mut lookahead_ctx,
    drain: i32,
    stage: COMPRESSOR_STAGE,
) -> *mut lookahead_entry {
    let mut buf: *mut lookahead_entry = 0 as *mut lookahead_entry;
    if !ctx.is_null() {
        let read_ctx: *mut read_ctx =
            &raw mut *((*ctx).read_ctxs).as_mut_ptr().offset(stage as isize) as *mut read_ctx;
        if cfg!(debug_assertions) as i32 != 0 && !((*read_ctx).valid == 1) {
            crate::platform::ferrisma_assert_fail(
                b"read_ctx->valid == 1\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/encoder/lookahead.c\0" as *const u8 as *const core::ffi::c_char,
                171 as u32,
                (::core::mem::transmute::<[u8; 18], [core::ffi::c_char; 18]>(
                    *b"av1_lookahead_pop\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*read_ctx).sz != 0 && (drain != 0 || (*read_ctx).sz == (*read_ctx).pop_sz) {
            buf = pop(ctx, &raw mut (*read_ctx).read_idx);
            (*read_ctx).sz -= 1;
        }
    }
    return buf;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_lookahead_peek")]
pub unsafe extern "C-unwind" fn av1_lookahead_peek(
    ctx: *mut lookahead_ctx,
    mut index: i32,
    stage: COMPRESSOR_STAGE,
) -> *mut lookahead_entry {
    let mut buf: *mut lookahead_entry = 0 as *mut lookahead_entry;
    if ctx.is_null() {
        return buf;
    }
    let read_ctx: *mut read_ctx =
        &raw mut *((*ctx).read_ctxs).as_mut_ptr().offset(stage as isize) as *mut read_ctx;
    if cfg!(debug_assertions) as i32 != 0 && !((*read_ctx).valid == 1) {
        crate::platform::ferrisma_assert_fail(
            b"read_ctx->valid == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/lookahead.c\0" as *const u8 as *const core::ffi::c_char,
            188 as u32,
            (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(*b"av1_lookahead_peek\0"))
                .as_ptr(),
        );
    } else {
    };
    if index >= 0 {
        if index < (*read_ctx).sz {
            index += (*read_ctx).read_idx;
            if index >= (*ctx).max_sz {
                index -= (*ctx).max_sz;
            }
            buf = ((*ctx).buf).offset(index as isize);
        }
    } else if index < 0 {
        if -index <= (*ctx).max_pre_frames as i32 {
            index += (*read_ctx).read_idx;
            if index < 0 {
                index += (*ctx).max_sz;
            }
            buf = ((*ctx).buf).offset(index as isize);
        }
    }
    return buf;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_lookahead_depth")]
pub unsafe extern "C-unwind" fn av1_lookahead_depth(
    ctx: *mut lookahead_ctx,
    stage: COMPRESSOR_STAGE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && ctx.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"ctx != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/lookahead.c\0" as *const u8 as *const core::ffi::c_char,
            209 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_lookahead_depth\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let read_ctx: *mut read_ctx =
        &raw mut *((*ctx).read_ctxs).as_mut_ptr().offset(stage as isize) as *mut read_ctx;
    if cfg!(debug_assertions) as i32 != 0 && !((*read_ctx).valid == 1) {
        crate::platform::ferrisma_assert_fail(
            b"read_ctx->valid == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/lookahead.c\0" as *const u8 as *const core::ffi::c_char,
            212 as u32,
            (::core::mem::transmute::<[u8; 20], [core::ffi::c_char; 20]>(
                *b"av1_lookahead_depth\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return (*read_ctx).sz;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_av1_lookahead_pop_sz")]
pub unsafe extern "C-unwind" fn av1_lookahead_pop_sz(
    ctx: *mut lookahead_ctx,
    stage: COMPRESSOR_STAGE,
) -> i32 {
    if cfg!(debug_assertions) as i32 != 0 && ctx.is_null() {
        crate::platform::ferrisma_assert_fail(
            b"ctx != NULL\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/lookahead.c\0" as *const u8 as *const core::ffi::c_char,
            217 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_lookahead_pop_sz\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    let read_ctx: *mut read_ctx =
        &raw mut *((*ctx).read_ctxs).as_mut_ptr().offset(stage as isize) as *mut read_ctx;
    if cfg!(debug_assertions) as i32 != 0 && !((*read_ctx).valid == 1) {
        crate::platform::ferrisma_assert_fail(
            b"read_ctx->valid == 1\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/encoder/lookahead.c\0" as *const u8 as *const core::ffi::c_char,
            220 as u32,
            (::core::mem::transmute::<[u8; 21], [core::ffi::c_char; 21]>(
                *b"av1_lookahead_pop_sz\0",
            ))
            .as_ptr(),
        );
    } else {
    };
    return (*read_ctx).pop_sz;
}
