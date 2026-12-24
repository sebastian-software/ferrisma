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

// Ported from upstream/aom/av1/av1_dx_iface.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom::aom_image::{aom_img_alloc_with_cb, aom_img_free, aom_img_remove_metadata};
use crate::aom::aom_integer::aom_uleb_decode;
use crate::aom_dsp::bitreader_buffer::{
    aom_rb_read_bit, aom_rb_read_literal, aom_rb_read_unsigned_literal, aom_rb_read_uvlc,
};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::common::alloccommon::{
    av1_free_cdef_buffers, av1_free_ref_frame_buffers, av1_free_restoration_buffers,
    av1_remove_common,
};
use crate::av1::common::frame_buffers::{
    av1_alloc_internal_frame_buffers, av1_free_internal_frame_buffers, av1_get_frame_buffer,
    av1_release_frame_buffer,
};
use crate::av1::common::obu_util::aom_read_obu_header_and_size;
use crate::av1::common::thread_common::av1_free_cdef_sync;
use crate::av1::common::tile_common::av1_get_uniform_tile_size;
use crate::av1::decoder::decodeframe::av1_read_profile;
use crate::av1::decoder::decoder::{
    av1_copy_new_frame_dec, av1_copy_reference_dec, av1_decoder_create, av1_decoder_remove,
    av1_get_frame_to_show, av1_get_raw_frame, av1_receive_compressed_data, av1_set_reference_dec,
};
use crate::av1::decoder::grain_synthesis::av1_add_film_grain;
use crate::av1::decoder::obu::aom_get_num_layers_from_operating_point_idc;
use crate::av1::decoder::types::*;
use crate::platform::pthread_mutexattr_t;
use crate::types::*;
use libc::{memset, snprintf};

#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_alg_priv {
    pub base: aom_codec_priv_t,
    pub cfg: aom_codec_dec_cfg_t,
    pub si: aom_codec_stream_info_t,
    pub img: aom_image_t,
    pub img_avail: i32,
    pub flushed: i32,
    pub invert_tile_order: i32,
    pub last_show_frame: *mut RefCntBuffer,
    pub byte_alignment: i32,
    pub skip_loop_filter: i32,
    pub skip_film_grain: i32,
    pub decode_tile_row: i32,
    pub decode_tile_col: i32,
    pub tile_mode: u32,
    pub ext_tile_debug: u32,
    pub row_mt: u32,
    pub ext_refs: EXTERNAL_REFERENCES,
    pub is_annexb: u32,
    pub operating_point: i32,
    pub output_all_layers: i32,
    pub frame_size_limit: u32,
    pub frame_worker: *mut AVxWorker,
    pub image_with_grain: aom_image_t,
    pub grain_image_frame_buffers: [aom_codec_frame_buffer_t; 4],
    pub num_grain_image_frame_buffers: usize,
    pub need_resync: i32,
    pub buffer_pool: *mut BufferPool,
    pub ext_priv: *mut core::ffi::c_void,
    pub get_ext_fb_cb: aom_get_frame_buffer_cb_fn_t,
    pub release_ext_fb_cb: aom_release_frame_buffer_cb_fn_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AllocCbParam {
    pub pool: *mut BufferPool,
    pub fb: *mut aom_codec_frame_buffer_t,
}
unsafe extern "C-unwind" fn lock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
        &raw mut (*pool).pool_mutex,
    ));
}
unsafe extern "C-unwind" fn unlock_buffer_pool(pool: *mut BufferPool) {
    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
        &raw mut (*pool).pool_mutex,
    ));
}
#[inline]
unsafe extern "C-unwind" fn get_ref_frame(
    cm: *mut AV1_COMMON,
    index: i32,
) -> *mut YV12_BUFFER_CONFIG {
    if index < 0 || index >= REF_FRAMES as i32 {
        return 0 as *mut YV12_BUFFER_CONFIG;
    }
    if ((*cm).ref_frame_map[index as usize]).is_null() {
        return 0 as *mut YV12_BUFFER_CONFIG;
    }
    return &raw mut (**((*cm).ref_frame_map).as_mut_ptr().offset(index as isize)).buf;
}
#[inline]
unsafe extern "C-unwind" fn frame_is_intra_only(cm: *const AV1_COMMON) -> i32 {
    return ((*cm).current_frame.frame_type as i32 == KEY_FRAME as i32
        || (*cm).current_frame.frame_type as i32 == INTRA_ONLY_FRAME as i32) as i32;
}
#[inline]
unsafe extern "C-unwind" fn av1_num_planes(cm: *const AV1_COMMON) -> i32 {
    return if (*(*cm).seq_params).monochrome as i32 != 0 {
        1
    } else {
        MAX_MB_PLANE
    };
}
#[inline]
unsafe extern "C-unwind" fn decrease_ref_count(buf: *mut RefCntBuffer, pool: *mut BufferPool) {
    if !buf.is_null() {
        (*buf).ref_count -= 1;
        if cfg!(debug_assertions) as i32 != 0 && !((*buf).ref_count >= 0) {
            crate::platform::ferrisma_assert_fail(
                b"buf->ref_count >= 0\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/decoder/decoder.h\0" as *const u8 as *const core::ffi::c_char,
                473 as u32,
                (::core::mem::transmute::<[u8; 19], [core::ffi::c_char; 19]>(
                    *b"decrease_ref_count\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        if (*buf).ref_count == 0 && !((*buf).raw_frame_buffer.data).is_null() {
            ((*pool).release_fb_cb).expect("non-null function pointer")(
                (*pool).cb_priv,
                &raw mut (*buf).raw_frame_buffer,
            );
            (*buf).raw_frame_buffer.data = 0 as *mut u8;
            (*buf).raw_frame_buffer.size = 0 as usize;
            (*buf).raw_frame_buffer.priv_0 = core::ptr::null_mut::<core::ffi::c_void>();
        }
    }
}
#[inline]
unsafe extern "C-unwind" fn yuvconfig2image(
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
#[inline]
unsafe extern "C-unwind" fn image2yuvconfig(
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
unsafe extern "C-unwind" fn decoder_init(ctx: *mut aom_codec_ctx_t) -> aom_codec_err_t {
    if ((*ctx).priv_0).is_null() {
        let priv_0: *mut aom_codec_alg_priv = aom_calloc(
            1 as usize,
            ::core::mem::size_of::<aom_codec_alg_priv>() as usize,
        ) as *mut aom_codec_alg_priv;
        if priv_0.is_null() {
            return AOM_CODEC_MEM_ERROR;
        }
        (*ctx).priv_0 = priv_0 as *mut aom_codec_priv_t;
        (*(*ctx).priv_0).init_flags = (*ctx).init_flags;
        (*priv_0).flushed = 0;
        (*priv_0).cfg.allow_lowbitdepth = (FORCE_HIGHBITDEPTH_DECODING == 0) as i32 as u32;
        if !((*ctx).config.dec).is_null() {
            (*priv_0).cfg = *(*ctx).config.dec as aom_codec_dec_cfg_t;
            (*ctx).config.dec = &raw mut (*priv_0).cfg;
        }
        (*priv_0).num_grain_image_frame_buffers = 0 as usize;
        (*priv_0).row_mt = 1 as u32;
        (*priv_0).tile_mode = 0 as u32;
        (*priv_0).decode_tile_row = -1;
        (*priv_0).decode_tile_col = -1;
        (*priv_0).frame_size_limit = 0 as u32;
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn decoder_destroy(ctx: *mut aom_codec_alg_priv_t) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if !((*ctx).frame_worker).is_null() {
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        ((*aom_get_worker_interface()).end).expect("non-null function pointer")(worker);
        let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
        if !frame_worker_data.is_null() && !((*frame_worker_data).pbi).is_null() {
            let pbi: *mut AV1Decoder = (*frame_worker_data).pbi as *mut AV1Decoder;
            aom_free((*pbi).common.tpl_mvs as *mut core::ffi::c_void);
            (*pbi).common.tpl_mvs = 0 as *mut TPL_MV_REF;
            av1_remove_common(&raw mut (*pbi).common);
            av1_free_cdef_buffers(
                &raw mut (*pbi).common,
                &raw mut (*pbi).cdef_worker,
                &raw mut (*pbi).cdef_sync,
            );
            av1_free_cdef_sync(&raw mut (*pbi).cdef_sync);
            av1_free_restoration_buffers(&raw mut (*pbi).common);
            av1_decoder_remove(pbi as *mut AV1Decoder);
        }
        aom_free(frame_worker_data as *mut core::ffi::c_void);
    }
    if !((*ctx).buffer_pool).is_null() {
        let mut i: usize = 0 as usize;
        while i < (*ctx).num_grain_image_frame_buffers {
            ((*(*ctx).buffer_pool).release_fb_cb).expect("non-null function pointer")(
                (*(*ctx).buffer_pool).cb_priv,
                &raw mut *((*ctx).grain_image_frame_buffers)
                    .as_mut_ptr()
                    .offset(i as isize),
            );
            i = i.wrapping_add(1);
        }
        av1_free_ref_frame_buffers((*ctx).buffer_pool as *mut BufferPool);
        av1_free_internal_frame_buffers(&raw mut (*(*ctx).buffer_pool).int_frame_buffers);
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
            &raw mut (*(*ctx).buffer_pool).pool_mutex,
        ));
    }
    aom_free((*ctx).frame_worker as *mut core::ffi::c_void);
    aom_free((*ctx).buffer_pool as *mut core::ffi::c_void);
    if cfg!(debug_assertions) as i32 != 0 && (*ctx).img.self_allocd != 0 {
        crate::platform::ferrisma_assert_fail(
            b"!ctx->img.self_allocd\0" as *const u8 as *const core::ffi::c_char,
            b"upstream/aom/av1/av1_dx_iface.c\0" as *const u8 as *const core::ffi::c_char,
            155 as u32,
            (::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"decoder_destroy\0"))
                .as_ptr(),
        );
    } else {
    };
    aom_img_free(&raw mut (*ctx).img);
    aom_free(ctx as *mut core::ffi::c_void);
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn parse_timing_info(rb: *mut aom_read_bit_buffer) -> aom_codec_err_t {
    let num_units_in_display_tick: u32 = aom_rb_read_unsigned_literal(rb, 32) as u32;
    let time_scale: u32 = aom_rb_read_unsigned_literal(rb, 32) as u32;
    if num_units_in_display_tick == 0 as u32 || time_scale == 0 as u32 {
        return AOM_CODEC_UNSUP_BITSTREAM;
    }
    let equal_picture_interval: u8 = aom_rb_read_bit(rb) as u8;
    if equal_picture_interval != 0 {
        let num_ticks_per_picture_minus_1: u32 = aom_rb_read_uvlc(rb) as u32;
        if num_ticks_per_picture_minus_1 == u32::MAX as u32 {
            return AOM_CODEC_UNSUP_BITSTREAM;
        }
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn parse_decoder_model_info(
    rb: *mut aom_read_bit_buffer,
    buffer_delay_length_minus_1: *mut i32,
) -> aom_codec_err_t {
    *buffer_delay_length_minus_1 = aom_rb_read_literal(rb, 5);
    let num_units_in_decoding_tick: u32 = aom_rb_read_unsigned_literal(rb, 32) as u32;
    let buffer_removal_time_length_minus_1: u8 = aom_rb_read_literal(rb, 5) as u8;
    let frame_presentation_time_length_minus_1: u8 = aom_rb_read_literal(rb, 5) as u8;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn parse_op_parameters_info(
    rb: *mut aom_read_bit_buffer,
    buffer_delay_length_minus_1: i32,
) -> aom_codec_err_t {
    let n: i32 = buffer_delay_length_minus_1 + 1;
    let decoder_buffer_delay: u32 = aom_rb_read_unsigned_literal(rb, n) as u32;
    let encoder_buffer_delay: u32 = aom_rb_read_unsigned_literal(rb, n) as u32;
    let low_delay_mode_flag: u8 = aom_rb_read_bit(rb) as u8;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn parse_operating_points(
    rb: *mut aom_read_bit_buffer,
    is_reduced_header: i32,
    si: *mut aom_codec_stream_info_t,
) -> aom_codec_err_t {
    let mut operating_point_idc0: i32 = 0;
    if is_reduced_header != 0 {
        aom_rb_read_literal(rb, LEVEL_BITS);
    } else {
        let mut decoder_model_info_present_flag: u8 = 0 as u8;
        let mut buffer_delay_length_minus_1: i32 = 0;
        let mut status: aom_codec_err_t = AOM_CODEC_OK;
        let timing_info_present_flag: u8 = aom_rb_read_bit(rb) as u8;
        if timing_info_present_flag != 0 {
            status = parse_timing_info(rb);
            if status as u32 != AOM_CODEC_OK as i32 as u32 {
                return status;
            }
            decoder_model_info_present_flag = aom_rb_read_bit(rb) as u8;
            if decoder_model_info_present_flag != 0 {
                status = parse_decoder_model_info(rb, &raw mut buffer_delay_length_minus_1);
                if status as u32 != AOM_CODEC_OK as i32 as u32 {
                    return status;
                }
            }
        }
        let initial_display_delay_present_flag: u8 = aom_rb_read_bit(rb) as u8;
        let operating_points_cnt_minus_1: u8 =
            aom_rb_read_literal(rb, OP_POINTS_CNT_MINUS_1_BITS) as u8;
        let mut i: i32 = 0;
        while i < operating_points_cnt_minus_1 as i32 + 1 {
            let mut operating_point_idc: i32 = 0;
            operating_point_idc = aom_rb_read_literal(rb, OP_POINTS_IDC_BITS);
            if i == 0 {
                operating_point_idc0 = operating_point_idc;
            }
            let seq_level_idx: i32 = aom_rb_read_literal(rb, LEVEL_BITS);
            if seq_level_idx > 7 {
                aom_rb_read_bit(rb);
            }
            if decoder_model_info_present_flag != 0 {
                let decoder_model_present_for_this_op: u8 = aom_rb_read_bit(rb) as u8;
                if decoder_model_present_for_this_op != 0 {
                    status = parse_op_parameters_info(rb, buffer_delay_length_minus_1);
                    if status as u32 != AOM_CODEC_OK as i32 as u32 {
                        return status;
                    }
                }
            }
            if initial_display_delay_present_flag != 0 {
                let initial_display_delay_present_for_this_op: u8 = aom_rb_read_bit(rb) as u8;
                if initial_display_delay_present_for_this_op != 0 {
                    aom_rb_read_literal(rb, 4);
                }
            }
            i += 1;
        }
    }
    return aom_get_num_layers_from_operating_point_idc(
        operating_point_idc0,
        &raw mut (*si).number_spatial_layers,
        &raw mut (*si).number_temporal_layers,
    );
}
unsafe extern "C-unwind" fn decoder_peek_si_internal(
    mut data: *const u8,
    mut data_sz: usize,
    si: *mut aom_codec_stream_info_t,
    is_intra_only: *mut i32,
) -> aom_codec_err_t {
    let mut intra_only_flag: i32 = 0;
    let mut got_sequence_header: i32 = 0;
    let mut found_keyframe: i32 = 0;
    if data.offset(data_sz as isize) <= data || data_sz < 1 as usize {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*si).w = 0 as u32;
    (*si).h = 0 as u32;
    (*si).is_kf = 0 as u32;
    let mut obu_header: ObuHeader = ObuHeader {
        size: 0,
        type_0: 0 as OBU_TYPE,
        has_size_field: 0,
        has_extension: 0,
        temporal_layer_id: 0,
        spatial_layer_id: 0,
    };
    memset(
        &raw mut obu_header as *mut ObuHeader as *mut core::ffi::c_void,
        0,
        ::core::mem::size_of::<ObuHeader>() as usize,
    );
    let mut payload_size: usize = 0 as usize;
    let mut bytes_read: usize = 0 as usize;
    let mut reduced_still_picture_hdr: u8 = 0 as u8;
    let mut status: aom_codec_err_t = aom_read_obu_header_and_size(
        data,
        data_sz,
        (*si).is_annexb as i32,
        &raw mut obu_header,
        &raw mut payload_size,
        &raw mut bytes_read,
    );
    if status as u32 != AOM_CODEC_OK as i32 as u32 {
        return status;
    }
    if obu_header.type_0 as i32 == OBU_TEMPORAL_DELIMITER as i32 {
        if data_sz < bytes_read.wrapping_add(payload_size) {
            return AOM_CODEC_CORRUPT_FRAME;
        }
        data = data.offset(bytes_read.wrapping_add(payload_size) as isize);
        data_sz = data_sz.wrapping_sub(bytes_read.wrapping_add(payload_size));
        status = aom_read_obu_header_and_size(
            data,
            data_sz,
            (*si).is_annexb as i32,
            &raw mut obu_header,
            &raw mut payload_size,
            &raw mut bytes_read,
        );
        if status as u32 != AOM_CODEC_OK as i32 as u32 {
            return status;
        }
    }
    loop {
        data = data.offset(bytes_read as isize);
        data_sz = data_sz.wrapping_sub(bytes_read);
        if data_sz < payload_size {
            return AOM_CODEC_CORRUPT_FRAME;
        }
        if obu_header.type_0 as i32 == OBU_SEQUENCE_HEADER as i32 {
            if data_sz < 2 as usize {
                return AOM_CODEC_CORRUPT_FRAME;
            }
            let mut rb: aom_read_bit_buffer = {
                let init = aom_read_bit_buffer {
                    bit_buffer: data,
                    bit_buffer_end: data.offset(data_sz as isize),
                    bit_offset: 0 as u32,
                    error_handler_data: core::ptr::null_mut::<core::ffi::c_void>(),
                    error_handler: None,
                };
                init
            };
            av1_read_profile(&raw mut rb);
            let still_picture: u8 = aom_rb_read_bit(&raw mut rb) as u8;
            reduced_still_picture_hdr = aom_rb_read_bit(&raw mut rb) as u8;
            if still_picture == 0 && reduced_still_picture_hdr as i32 != 0 {
                return AOM_CODEC_UNSUP_BITSTREAM;
            }
            status = parse_operating_points(&raw mut rb, reduced_still_picture_hdr as i32, si);
            if status as u32 != AOM_CODEC_OK as i32 as u32 {
                return status;
            }
            let num_bits_width: i32 = aom_rb_read_literal(&raw mut rb, 4) + 1;
            let num_bits_height: i32 = aom_rb_read_literal(&raw mut rb, 4) + 1;
            let max_frame_width: i32 = aom_rb_read_literal(&raw mut rb, num_bits_width) + 1;
            let max_frame_height: i32 = aom_rb_read_literal(&raw mut rb, num_bits_height) + 1;
            (*si).w = max_frame_width as u32;
            (*si).h = max_frame_height as u32;
            got_sequence_header = 1;
        } else if obu_header.type_0 as i32 == OBU_FRAME_HEADER as i32
            || obu_header.type_0 as i32 == OBU_FRAME as i32
        {
            if got_sequence_header != 0 && reduced_still_picture_hdr as i32 != 0 {
                found_keyframe = 1;
                break;
            } else {
                if data_sz < 1 as usize {
                    return AOM_CODEC_CORRUPT_FRAME;
                }
                let mut rb_0: aom_read_bit_buffer = {
                    let init = aom_read_bit_buffer {
                        bit_buffer: data,
                        bit_buffer_end: data.offset(data_sz as isize),
                        bit_offset: 0 as u32,
                        error_handler_data: core::ptr::null_mut::<core::ffi::c_void>(),
                        error_handler: None,
                    };
                    init
                };
                let show_existing_frame: i32 = aom_rb_read_bit(&raw mut rb_0) as i32;
                if show_existing_frame == 0 {
                    let frame_type: FRAME_TYPE =
                        aom_rb_read_literal(&raw mut rb_0, 2) as FRAME_TYPE;
                    if frame_type as i32 == KEY_FRAME as i32 {
                        found_keyframe = 1;
                        break;
                    } else if frame_type as i32 == INTRA_ONLY_FRAME as i32 {
                        intra_only_flag = 1;
                    }
                }
            }
        }
        data = data.offset(payload_size as isize);
        data_sz = data_sz.wrapping_sub(payload_size);
        if data_sz == 0 as usize {
            break;
        }
        status = aom_read_obu_header_and_size(
            data,
            data_sz,
            (*si).is_annexb as i32,
            &raw mut obu_header,
            &raw mut payload_size,
            &raw mut bytes_read,
        );
        if status as u32 != AOM_CODEC_OK as i32 as u32 {
            return status;
        }
    }
    if got_sequence_header != 0 && found_keyframe != 0 {
        (*si).is_kf = 1 as u32;
    }
    if !is_intra_only.is_null() {
        *is_intra_only = intra_only_flag;
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn decoder_peek_si(
    data: *const u8,
    data_sz: usize,
    si: *mut aom_codec_stream_info_t,
) -> aom_codec_err_t {
    return decoder_peek_si_internal(data, data_sz, si, 0 as *mut i32);
}
unsafe extern "C-unwind" fn decoder_get_si(
    ctx: *mut aom_codec_alg_priv_t,
    si: *mut aom_codec_stream_info_t,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    *si = (*ctx).si;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn set_error_detail(
    ctx: *mut aom_codec_alg_priv,
    error: *const core::ffi::c_char,
) {
    (*ctx).base.err_detail = error;
}
unsafe extern "C-unwind" fn update_error_state(
    ctx: *mut aom_codec_alg_priv,
    error: *const aom_internal_error_info,
) -> aom_codec_err_t {
    if (*error).error_code as u64 != 0 {
        set_error_detail(
            ctx,
            if (*error).has_detail != 0 {
                ((*error).detail).as_ptr()
            } else {
                0 as *const core::ffi::c_char
            },
        );
    }
    return (*error).error_code;
}
unsafe extern "C-unwind" fn init_buffer_callbacks(ctx: *mut aom_codec_alg_priv) {
    let worker: *mut AVxWorker = (*ctx).frame_worker;
    let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
    let pbi: *mut AV1Decoder = (*frame_worker_data).pbi as *mut AV1Decoder;
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let pool: *mut BufferPool = (*cm).buffer_pool;
    (*cm).cur_frame = 0 as *mut RefCntBuffer;
    (*cm).features.byte_alignment = (*ctx).byte_alignment;
    (*pbi).skip_loop_filter = (*ctx).skip_loop_filter;
    (*pbi).skip_film_grain = (*ctx).skip_film_grain;
    if ((*ctx).get_ext_fb_cb).is_some() && ((*ctx).release_ext_fb_cb).is_some() {
        (*pool).get_fb_cb = (*ctx).get_ext_fb_cb;
        (*pool).release_fb_cb = (*ctx).release_ext_fb_cb;
        (*pool).cb_priv = (*ctx).ext_priv;
    } else {
        (*pool).get_fb_cb = Some(av1_get_frame_buffer);
        (*pool).release_fb_cb = Some(av1_release_frame_buffer);
        if av1_alloc_internal_frame_buffers(&raw mut (*pool).int_frame_buffers) != 0 {
            aom_internal_error(
                &raw mut (*pbi).error as *mut aom_internal_error_info,
                AOM_CODEC_MEM_ERROR,
                b"Failed to initialize internal frame buffers\0" as *const u8
                    as *const core::ffi::c_char,
            );
        }
        (*pool).cb_priv = &raw mut (*pool).int_frame_buffers as *mut InternalFrameBufferList
            as *mut core::ffi::c_void;
    };
}
unsafe extern "C-unwind" fn frame_worker_hook(
    arg1: *mut core::ffi::c_void,
    arg2: *mut core::ffi::c_void,
) -> i32 {
    let frame_worker_data: *mut FrameWorkerData = arg1 as *mut FrameWorkerData;
    let mut data: *const u8 = (*frame_worker_data).data;
    let result: i32 = av1_receive_compressed_data(
        (*frame_worker_data).pbi,
        (*frame_worker_data).data_size,
        &raw mut data,
    );
    (*frame_worker_data).data_end = data;
    if result != 0 {
        (*(*frame_worker_data).pbi).need_resync = 1;
    }
    return (result == 0) as i32;
}
unsafe extern "C-unwind" fn init_decoder(ctx: *mut aom_codec_alg_priv) -> aom_codec_err_t {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    (*ctx).last_show_frame = 0 as *mut RefCntBuffer;
    (*ctx).need_resync = 1;
    (*ctx).flushed = 0;
    (*ctx).buffer_pool =
        aom_calloc(1 as usize, ::core::mem::size_of::<BufferPool>() as usize) as *mut BufferPool;
    if ((*ctx).buffer_pool).is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    (*(*ctx).buffer_pool).num_frame_bufs =
        (REF_FRAMES as i32 + 1 + INTER_REFS_PER_FRAME as i32) as u8;
    (*(*ctx).buffer_pool).frame_bufs = aom_calloc(
        (*(*ctx).buffer_pool).num_frame_bufs as usize,
        ::core::mem::size_of::<RefCntBuffer>() as usize,
    ) as *mut RefCntBuffer;
    if ((*(*ctx).buffer_pool).frame_bufs).is_null() {
        (*(*ctx).buffer_pool).num_frame_bufs = 0 as u8;
        aom_free((*ctx).buffer_pool as *mut core::ffi::c_void);
        (*ctx).buffer_pool = 0 as *mut BufferPool;
        return AOM_CODEC_MEM_ERROR;
    }
    if crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
        &raw mut (*(*ctx).buffer_pool).pool_mutex,
        0 as *const pthread_mutexattr_t,
    )) != 0
    {
        aom_free((*(*ctx).buffer_pool).frame_bufs as *mut core::ffi::c_void);
        (*(*ctx).buffer_pool).frame_bufs = 0 as *mut RefCntBuffer;
        (*(*ctx).buffer_pool).num_frame_bufs = 0 as u8;
        aom_free((*ctx).buffer_pool as *mut core::ffi::c_void);
        (*ctx).buffer_pool = 0 as *mut BufferPool;
        set_error_detail(
            ctx,
            b"Failed to allocate buffer pool mutex\0" as *const u8 as *const core::ffi::c_char,
        );
        return AOM_CODEC_MEM_ERROR;
    }
    (*ctx).frame_worker =
        aom_malloc(::core::mem::size_of::<AVxWorker>() as usize) as *mut AVxWorker;
    if ((*ctx).frame_worker).is_null() {
        set_error_detail(
            ctx,
            b"Failed to allocate frame_worker\0" as *const u8 as *const core::ffi::c_char,
        );
        return AOM_CODEC_MEM_ERROR;
    }
    let worker: *mut AVxWorker = (*ctx).frame_worker;
    ((*winterface).init).expect("non-null function pointer")(worker);
    (*worker).thread_name = b"aom frameworker\0" as *const u8 as *const core::ffi::c_char;
    (*worker).data1 = aom_memalign(
        32 as usize,
        ::core::mem::size_of::<FrameWorkerData>() as usize,
    );
    if ((*worker).data1).is_null() {
        ((*winterface).end).expect("non-null function pointer")(worker);
        aom_free(worker as *mut core::ffi::c_void);
        (*ctx).frame_worker = 0 as *mut AVxWorker;
        set_error_detail(
            ctx,
            b"Failed to allocate frame_worker_data\0" as *const u8 as *const core::ffi::c_char,
        );
        return AOM_CODEC_MEM_ERROR;
    }
    let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
    (*frame_worker_data).pbi = av1_decoder_create((*ctx).buffer_pool);
    if ((*frame_worker_data).pbi).is_null() {
        ((*winterface).end).expect("non-null function pointer")(worker);
        aom_free(frame_worker_data as *mut core::ffi::c_void);
        aom_free(worker as *mut core::ffi::c_void);
        (*ctx).frame_worker = 0 as *mut AVxWorker;
        set_error_detail(
            ctx,
            b"Failed to allocate frame_worker_data->pbi\0" as *const u8 as *const core::ffi::c_char,
        );
        return AOM_CODEC_MEM_ERROR;
    }
    (*frame_worker_data).frame_context_ready = 0;
    (*frame_worker_data).received_frame = 0;
    (*(*frame_worker_data).pbi).allow_lowbitdepth = (*ctx).cfg.allow_lowbitdepth as i32;
    (*(*frame_worker_data).pbi).max_threads = (*ctx).cfg.threads as i32;
    (*(*frame_worker_data).pbi).inv_tile_order = (*ctx).invert_tile_order;
    (*(*frame_worker_data).pbi).common.tiles.large_scale = (*ctx).tile_mode;
    (*(*frame_worker_data).pbi).is_annexb = (*ctx).is_annexb as i32;
    (*(*frame_worker_data).pbi).dec_tile_row = (*ctx).decode_tile_row;
    (*(*frame_worker_data).pbi).dec_tile_col = (*ctx).decode_tile_col;
    (*(*frame_worker_data).pbi).operating_point = (*ctx).operating_point;
    (*(*frame_worker_data).pbi).output_all_layers = (*ctx).output_all_layers;
    (*(*frame_worker_data).pbi).frame_size_limit = (*ctx).frame_size_limit;
    (*(*frame_worker_data).pbi).ext_tile_debug = (*ctx).ext_tile_debug;
    (*(*frame_worker_data).pbi).row_mt = (*ctx).row_mt;
    (*(*frame_worker_data).pbi).is_fwd_kf_present = 0;
    (*(*frame_worker_data).pbi).is_arf_frame_present = 0;
    (*worker).hook = Some(frame_worker_hook);
    init_buffer_callbacks(ctx);
    return AOM_CODEC_OK;
}
#[inline]
unsafe extern "C-unwind" fn check_resync(ctx: *mut aom_codec_alg_priv, pbi: *const AV1Decoder) {
    if (*ctx).need_resync == 1
        && (*pbi).need_resync == 0
        && frame_is_intra_only(&(*pbi).common) != 0
    {
        (*ctx).need_resync = 0;
    }
}
unsafe extern "C-unwind" fn decode_one(
    ctx: *mut aom_codec_alg_priv,
    data: *mut *const u8,
    data_sz: usize,
    user_priv: *mut core::ffi::c_void,
) -> aom_codec_err_t {
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    if (*ctx).si.h == 0 {
        let mut is_intra_only: i32 = 0;
        (*ctx).si.is_annexb = (*ctx).is_annexb;
        let res: aom_codec_err_t =
            decoder_peek_si_internal(*data, data_sz, &raw mut (*ctx).si, &raw mut is_intra_only)
                as aom_codec_err_t;
        if res as u32 != AOM_CODEC_OK as i32 as u32 {
            return res;
        }
        if (*ctx).si.is_kf == 0 && is_intra_only == 0 {
            return AOM_CODEC_ERROR;
        }
    }
    let worker: *mut AVxWorker = (*ctx).frame_worker;
    let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
    (*frame_worker_data).data = *data;
    (*frame_worker_data).data_size = data_sz;
    (*frame_worker_data).user_priv = user_priv;
    (*frame_worker_data).received_frame = 1;
    (*(*frame_worker_data).pbi).common.tiles.large_scale = (*ctx).tile_mode;
    (*(*frame_worker_data).pbi).dec_tile_row = (*ctx).decode_tile_row;
    (*(*frame_worker_data).pbi).dec_tile_col = (*ctx).decode_tile_col;
    (*(*frame_worker_data).pbi).ext_tile_debug = (*ctx).ext_tile_debug;
    (*(*frame_worker_data).pbi).row_mt = (*ctx).row_mt;
    (*(*frame_worker_data).pbi).ext_refs = (*ctx).ext_refs;
    (*(*frame_worker_data).pbi).is_annexb = (*ctx).is_annexb as i32;
    (*worker).had_error = 0;
    ((*winterface).execute).expect("non-null function pointer")(worker);
    *data = (*frame_worker_data).data_end;
    if (*worker).had_error != 0 {
        return update_error_state(ctx, &raw mut (*(*frame_worker_data).pbi).error);
    }
    check_resync(ctx, (*frame_worker_data).pbi);
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn release_pending_output_frames(ctx: *mut aom_codec_alg_priv) {
    if !((*ctx).frame_worker).is_null() {
        let pool: *mut BufferPool = (*ctx).buffer_pool;
        lock_buffer_pool(pool);
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
        let pbi: *mut AV1Decoder = (*frame_worker_data).pbi;
        let mut j: usize = 0 as usize;
        while j < (*pbi).num_output_frames {
            decrease_ref_count((*pbi).output_frames[j as usize], pool);
            j = j.wrapping_add(1);
        }
        (*pbi).num_output_frames = 0 as usize;
        unlock_buffer_pool(pool);
        let mut j_0: usize = 0 as usize;
        while j_0 < (*ctx).num_grain_image_frame_buffers {
            ((*pool).release_fb_cb).expect("non-null function pointer")(
                (*pool).cb_priv,
                &raw mut *((*ctx).grain_image_frame_buffers)
                    .as_mut_ptr()
                    .offset(j_0 as isize),
            );
            (*ctx).grain_image_frame_buffers[j_0 as usize].data = 0 as *mut u8;
            (*ctx).grain_image_frame_buffers[j_0 as usize].size = 0 as usize;
            (*ctx).grain_image_frame_buffers[j_0 as usize].priv_0 =
                core::ptr::null_mut::<core::ffi::c_void>();
            j_0 = j_0.wrapping_add(1);
        }
        (*ctx).num_grain_image_frame_buffers = 0 as usize;
    }
}
unsafe extern "C-unwind" fn decoder_inspect(
    ctx: *mut aom_codec_alg_priv_t,
    data: *const u8,
    data_sz: usize,
    user_priv: *mut core::ffi::c_void,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    release_pending_output_frames(ctx);
    if data.is_null() && data_sz == 0 as usize {
        (*ctx).flushed = 1;
        return AOM_CODEC_OK;
    }
    if data.is_null() || data_sz == 0 as usize {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ctx).flushed = 0;
    let mut data_start: *const u8 = data;
    let mut data_end: *const u8 = data.offset(data_sz as isize);
    let mut frame_size: u64 = 0;
    if (*ctx).is_annexb != 0 {
        let mut length_of_size: usize = 0;
        let mut temporal_unit_size: u64 = 0;
        if aom_uleb_decode(
            data_start,
            data_sz,
            &raw mut temporal_unit_size,
            &raw mut length_of_size,
        ) != 0
        {
            return AOM_CODEC_CORRUPT_FRAME;
        }
        data_start = data_start.offset(length_of_size as isize);
        if temporal_unit_size > data_end.offset_from(data_start) as isize as usize as u64 {
            return AOM_CODEC_CORRUPT_FRAME;
        }
        data_end = data_start.offset(temporal_unit_size as isize);
        if aom_uleb_decode(
            data_start,
            data_end.offset_from(data_start) as isize as usize,
            &raw mut frame_size,
            &raw mut length_of_size,
        ) != 0
        {
            return AOM_CODEC_CORRUPT_FRAME;
        }
        data_start = data_start.offset(length_of_size as isize);
        if frame_size > data_end.offset_from(data_start) as isize as usize as u64 {
            return AOM_CODEC_CORRUPT_FRAME;
        }
    } else {
        frame_size = data_end.offset_from(data_start) as isize as u64;
    }
    if ((*ctx).frame_worker).is_null() {
        res = init_decoder(ctx);
        if res as u32 != AOM_CODEC_OK as i32 as u32 {
            return res;
        }
    }
    let frame_worker_data: *mut FrameWorkerData =
        (*(*ctx).frame_worker).data1 as *mut FrameWorkerData;
    let pbi: *mut AV1Decoder = (*frame_worker_data).pbi as *mut AV1Decoder;
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    res = av1_receive_compressed_data(
        (*frame_worker_data).pbi,
        frame_size as usize,
        &raw mut data_start,
    ) as aom_codec_err_t;
    check_resync(ctx, (*frame_worker_data).pbi);
    if (*(*ctx).frame_worker).had_error != 0 {
        return update_error_state(ctx, &raw mut (*(*frame_worker_data).pbi).error);
    }
    while data_start < data_end {
        let marker: u8 = *data_start.offset(0);
        if marker != 0 {
            break;
        }
        data_start = data_start.offset(1);
    }
    let data2: *mut Av1DecodeReturn = user_priv as *mut Av1DecodeReturn;
    (*data2).idx = -1;
    if !((*cm).cur_frame).is_null() {
        let mut i: i32 = 0;
        while i < REF_FRAMES as i32 {
            if (*cm).ref_frame_map[i as usize] == (*cm).cur_frame {
                (*data2).idx = i;
            }
            i += 1;
        }
    }
    (*data2).buf = data_start as *const u8;
    (*data2).show_existing = (*cm).show_existing_frame;
    return res;
}
unsafe extern "C-unwind" fn decoder_decode(
    ctx: *mut aom_codec_alg_priv_t,
    data: *const u8,
    data_sz: usize,
    user_priv: *mut core::ffi::c_void,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    release_pending_output_frames(ctx);
    if data.is_null() && data_sz == 0 as usize {
        (*ctx).flushed = 1;
        return AOM_CODEC_OK;
    }
    if data.is_null() || data_sz == 0 as usize {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ctx).flushed = 0;
    if ((*ctx).frame_worker).is_null() {
        res = init_decoder(ctx);
        if res as u32 != AOM_CODEC_OK as i32 as u32 {
            return res;
        }
    }
    let mut data_start: *const u8 = data;
    let mut data_end: *const u8 = data.offset(data_sz as isize);
    if (*ctx).is_annexb != 0 {
        let mut length_of_size: usize = 0;
        let mut temporal_unit_size: u64 = 0;
        if aom_uleb_decode(
            data_start,
            data_sz,
            &raw mut temporal_unit_size,
            &raw mut length_of_size,
        ) != 0
        {
            return AOM_CODEC_CORRUPT_FRAME;
        }
        data_start = data_start.offset(length_of_size as isize);
        if temporal_unit_size > data_end.offset_from(data_start) as isize as usize as u64 {
            return AOM_CODEC_CORRUPT_FRAME;
        }
        data_end = data_start.offset(temporal_unit_size as isize);
    }
    while data_start < data_end {
        let mut frame_size: u64 = 0;
        if (*ctx).is_annexb != 0 {
            let mut length_of_size_0: usize = 0;
            if aom_uleb_decode(
                data_start,
                data_end.offset_from(data_start) as isize as usize,
                &raw mut frame_size,
                &raw mut length_of_size_0,
            ) != 0
            {
                return AOM_CODEC_CORRUPT_FRAME;
            }
            data_start = data_start.offset(length_of_size_0 as isize);
            if frame_size > data_end.offset_from(data_start) as isize as usize as u64 {
                return AOM_CODEC_CORRUPT_FRAME;
            }
        } else {
            frame_size = data_end.offset_from(data_start) as isize as u64;
        }
        res = decode_one(ctx, &raw mut data_start, frame_size as usize, user_priv);
        if res as u32 != AOM_CODEC_OK as i32 as u32 {
            return res;
        }
        while data_start < data_end {
            let marker: u8 = *data_start.offset(0);
            if marker != 0 {
                break;
            }
            data_start = data_start.offset(1);
        }
    }
    return res;
}
unsafe extern "C-unwind" fn AllocWithGetFrameBufferCb(
    priv_0: *mut core::ffi::c_void,
    size: usize,
) -> *mut core::ffi::c_void {
    let param: *mut AllocCbParam = priv_0 as *mut AllocCbParam;
    if ((*(*param).pool).get_fb_cb).expect("non-null function pointer")(
        (*(*param).pool).cb_priv,
        size,
        (*param).fb,
    ) < 0
    {
        return core::ptr::null_mut::<core::ffi::c_void>();
    }
    if ((*(*param).fb).data).is_null() || (*(*param).fb).size < size {
        return core::ptr::null_mut::<core::ffi::c_void>();
    }
    return (*(*param).fb).data as *mut core::ffi::c_void;
}
unsafe extern "C-unwind" fn add_grain_if_needed(
    ctx: *mut aom_codec_alg_priv,
    img: *mut aom_image_t,
    grain_img: *mut aom_image_t,
    grain_params: *mut aom_film_grain_t,
) -> *mut aom_image_t {
    if (*grain_params).apply_grain == 0 {
        return img;
    }
    let w_even: i32 = (((*img).d_w).wrapping_add(((1 as u32) << 1 as i32).wrapping_sub(1 as u32))
        & !((1 as u32) << 1 as i32).wrapping_sub(1 as u32)) as i32;
    let h_even: i32 = (((*img).d_h).wrapping_add(((1 as u32) << 1 as i32).wrapping_sub(1 as u32))
        & !((1 as u32) << 1 as i32).wrapping_sub(1 as u32)) as i32;
    let pool: *mut BufferPool = (*ctx).buffer_pool;
    let fb: *mut aom_codec_frame_buffer_t = &raw mut *((*ctx).grain_image_frame_buffers)
        .as_mut_ptr()
        .offset((*ctx).num_grain_image_frame_buffers as isize)
        as *mut aom_codec_frame_buffer_t;
    let mut param: AllocCbParam = AllocCbParam {
        pool: 0 as *mut BufferPool,
        fb: 0 as *mut aom_codec_frame_buffer_t,
    };
    param.pool = pool;
    param.fb = fb;
    if (aom_img_alloc_with_cb(
        grain_img,
        (*img).fmt,
        w_even as u32,
        h_even as u32,
        16 as u32,
        Some(AllocWithGetFrameBufferCb),
        &raw mut param as *mut AllocCbParam as *mut core::ffi::c_void,
    ))
    .is_null()
    {
        return 0 as *mut aom_image_t;
    }
    (*grain_img).user_priv = (*img).user_priv;
    (*grain_img).fb_priv = (*fb).priv_0;
    if av1_add_film_grain(grain_params, img, grain_img) != 0 {
        ((*pool).release_fb_cb).expect("non-null function pointer")((*pool).cb_priv, fb);
        return 0 as *mut aom_image_t;
    }
    (*ctx).num_grain_image_frame_buffers = ((*ctx).num_grain_image_frame_buffers).wrapping_add(1);
    return grain_img;
}
unsafe extern "C-unwind" fn move_decoder_metadata_to_img(
    pbi: *mut AV1Decoder,
    img: *mut aom_image_t,
) {
    if !((*pbi).metadata).is_null() && !img.is_null() {
        if cfg!(debug_assertions) as i32 != 0 && !((*img).metadata).is_null() {
            crate::platform::ferrisma_assert_fail(
                b"!img->metadata\0" as *const u8 as *const core::ffi::c_char,
                b"upstream/aom/av1/av1_dx_iface.c\0" as *const u8 as *const core::ffi::c_char,
                802 as u32,
                (::core::mem::transmute::<[u8; 29], [core::ffi::c_char; 29]>(
                    *b"move_decoder_metadata_to_img\0",
                ))
                .as_ptr(),
            );
        } else {
        };
        (*img).metadata = (*pbi).metadata;
        (*pbi).metadata = 0 as *mut aom_metadata_array_t;
    }
}
unsafe extern "C-unwind" fn decoder_get_frame(
    ctx: *mut aom_codec_alg_priv_t,
    iter: *mut aom_codec_iter_t,
) -> *mut aom_image_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mut img: *mut aom_image_t = 0 as *mut aom_image_t;
    if iter.is_null() {
        return 0 as *mut aom_image_t;
    }
    let index: *mut usize = iter as *mut usize;
    if ((*ctx).frame_worker).is_null() {
        return 0 as *mut aom_image_t;
    }
    let winterface: *const AVxWorkerInterface =
        aom_get_worker_interface() as *const AVxWorkerInterface;
    let worker: *mut AVxWorker = (*ctx).frame_worker;
    let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
    let pbi: *mut AV1Decoder = (*frame_worker_data).pbi as *mut AV1Decoder;
    (*pbi).error.error_code = AOM_CODEC_OK;
    (*pbi).error.has_detail = 0;
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let tiles: *mut CommonTileParams = &raw mut (*cm).tiles;
    if ((*winterface).sync).expect("non-null function pointer")(worker) == 0 {
        (*frame_worker_data).received_frame = 0;
        (*ctx).need_resync = 1;
        return 0 as *mut aom_image_t;
    }
    if (*frame_worker_data).received_frame == 1 {
        (*frame_worker_data).received_frame = 0;
        check_resync(ctx, (*frame_worker_data).pbi);
    }
    let mut sd: *mut YV12_BUFFER_CONFIG = 0 as *mut YV12_BUFFER_CONFIG;
    let mut grain_params: *mut aom_film_grain_t = 0 as *mut aom_film_grain_t;
    if av1_get_raw_frame(
        (*frame_worker_data).pbi as *mut AV1Decoder,
        *index,
        &raw mut sd,
        &raw mut grain_params,
    ) != 0
    {
        return 0 as *mut aom_image_t;
    }
    let output_frame_buf: *mut RefCntBuffer = (*pbi).output_frames[*index as usize];
    (*ctx).last_show_frame = output_frame_buf;
    if (*ctx).need_resync != 0 {
        return 0 as *mut aom_image_t;
    }
    aom_img_remove_metadata(&raw mut (*ctx).img);
    yuvconfig2image(&raw mut (*ctx).img, sd, (*frame_worker_data).user_priv);
    move_decoder_metadata_to_img(pbi, &raw mut (*ctx).img);
    if (*pbi).ext_tile_debug == 0 && (*tiles).large_scale != 0 {
        *index = (*index).wrapping_add(1 as usize);
        aom_img_remove_metadata(&raw mut (*ctx).img);
        yuvconfig2image(
            &raw mut (*ctx).img,
            &raw mut (*pbi).tile_list_outbuf,
            core::ptr::null_mut::<core::ffi::c_void>(),
        );
        move_decoder_metadata_to_img(pbi, &raw mut (*ctx).img);
        img = &raw mut (*ctx).img;
        return img;
    }
    let num_planes: i32 = av1_num_planes(cm) as i32;
    if (*pbi).ext_tile_debug != 0 && (*tiles).single_tile_decoding != 0 && (*pbi).dec_tile_row >= 0
    {
        let mut tile_width: i32 = 0;
        let mut tile_height: i32 = 0;
        if !av1_get_uniform_tile_size(cm, &raw mut tile_width, &raw mut tile_height) {
            return 0 as *mut aom_image_t;
        }
        let tile_row: i32 = if (*pbi).dec_tile_row < (*tiles).rows - 1 {
            (*pbi).dec_tile_row
        } else {
            (*tiles).rows - 1
        };
        let mi_row: i32 = tile_row * tile_height;
        let ssy: i32 = (*ctx).img.y_chroma_shift as i32;
        let mut plane: i32 = 0;
        (*ctx).img.planes[0] =
            ((*ctx).img.planes[0]).offset((mi_row * MI_SIZE * (*ctx).img.stride[0]) as isize);
        if num_planes > 1 {
            plane = 1;
            while plane < MAX_MB_PLANE {
                (*ctx).img.planes[plane as usize] = ((*ctx).img.planes[plane as usize]).offset(
                    (mi_row * (MI_SIZE >> ssy) * (*ctx).img.stride[plane as usize]) as isize,
                );
                plane += 1;
            }
        }
        (*ctx).img.d_h = ((if tile_height < (*cm).mi_params.mi_rows - mi_row {
            tile_height
        } else {
            (*cm).mi_params.mi_rows - mi_row
        }) * MI_SIZE) as u32;
    }
    if (*pbi).ext_tile_debug != 0 && (*tiles).single_tile_decoding != 0 && (*pbi).dec_tile_col >= 0
    {
        let mut tile_width_0: i32 = 0;
        let mut tile_height_0: i32 = 0;
        if !av1_get_uniform_tile_size(cm, &raw mut tile_width_0, &raw mut tile_height_0) {
            return 0 as *mut aom_image_t;
        }
        let tile_col: i32 = if (*pbi).dec_tile_col < (*tiles).cols - 1 {
            (*pbi).dec_tile_col
        } else {
            (*tiles).cols - 1
        };
        let mi_col: i32 = tile_col * tile_width_0;
        let ssx: i32 = (*ctx).img.x_chroma_shift as i32;
        let is_hbd: i32 = if (*ctx).img.fmt as u32 & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0 {
            1
        } else {
            0
        };
        let mut plane_0: i32 = 0;
        (*ctx).img.planes[0] =
            ((*ctx).img.planes[0]).offset((mi_col * MI_SIZE * (1 + is_hbd)) as isize);
        if num_planes > 1 {
            plane_0 = 1;
            while plane_0 < MAX_MB_PLANE {
                (*ctx).img.planes[plane_0 as usize] = ((*ctx).img.planes[plane_0 as usize])
                    .offset((mi_col * (MI_SIZE >> ssx) * (1 + is_hbd)) as isize);
                plane_0 += 1;
            }
        }
        (*ctx).img.d_w = ((if tile_width_0 < (*cm).mi_params.mi_cols - mi_col {
            tile_width_0
        } else {
            (*cm).mi_params.mi_cols - mi_col
        }) * MI_SIZE) as u32;
    }
    (*ctx).img.fb_priv = (*output_frame_buf).raw_frame_buffer.priv_0;
    img = &raw mut (*ctx).img;
    (*img).temporal_id = (*output_frame_buf).temporal_id;
    (*img).spatial_id = (*output_frame_buf).spatial_id;
    if (*pbi).skip_film_grain != 0 {
        (*grain_params).apply_grain = 0;
    }
    let res: *mut aom_image_t =
        add_grain_if_needed(ctx, img, &raw mut (*ctx).image_with_grain, grain_params);
    if res.is_null() {
        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
        (*pbi).error.has_detail = 1;
        snprintf(
            ((*pbi).error.detail).as_mut_ptr(),
            ::core::mem::size_of::<[core::ffi::c_char; 200]>() as usize,
            b"Grain synthesis failed\n\0" as *const u8 as *const core::ffi::c_char,
        );
        return res;
    }
    *index = (*index).wrapping_add(1 as usize);
    return res;
}
unsafe extern "C-unwind" fn decoder_set_fb_fn(
    ctx: *mut aom_codec_alg_priv_t,
    cb_get: aom_get_frame_buffer_cb_fn_t,
    cb_release: aom_release_frame_buffer_cb_fn_t,
    cb_priv: *mut core::ffi::c_void,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if cb_get.is_none() || cb_release.is_none() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if !((*ctx).frame_worker).is_null() {
        return AOM_CODEC_ERROR;
    }
    (*ctx).get_ext_fb_cb = cb_get;
    (*ctx).release_ext_fb_cb = cb_release;
    (*ctx).ext_priv = cb_priv;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let data: *mut av1_ref_frame_t = args.next_arg::<*mut av1_ref_frame_t>();
    if !data.is_null() {
        let frame: *mut av1_ref_frame_t = data;
        let mut sd: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        if worker.is_null() {
            return AOM_CODEC_ERROR;
        }
        let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
        image2yuvconfig(&raw mut (*frame).img, &raw mut sd);
        let error: *mut aom_internal_error_info = (*(*frame_worker_data).pbi).common.error;
        loop {
            match crate::jump::scope((((*error).jmp).as_mut_ptr()).cast(), || {
                (*error).setjmp = 1;
                av1_set_reference_dec(
                    &raw mut (*(*frame_worker_data).pbi).common,
                    (*frame).idx,
                    (*frame).use_external_ref,
                    &raw mut sd,
                );
                (*error).setjmp = 0;
                return AOM_CODEC_OK;
            }) {
                Some(value) => return value,
                None => {
                    (*error).setjmp = 0;
                    return (*error).error_code;
                }
            }
        }
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_copy_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let frame: *const av1_ref_frame_t = args.next_arg::<*mut av1_ref_frame_t>();
    if !frame.is_null() {
        let mut sd: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        if worker.is_null() {
            return AOM_CODEC_ERROR;
        }
        let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
        image2yuvconfig(&(*frame).img, &raw mut sd);
        return av1_copy_reference_dec((*frame_worker_data).pbi, (*frame).idx, &raw mut sd);
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_get_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let data: *mut av1_ref_frame_t = args.next_arg::<*mut av1_ref_frame_t>();
    if !data.is_null() {
        let mut fb: *mut YV12_BUFFER_CONFIG = 0 as *mut YV12_BUFFER_CONFIG;
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        if worker.is_null() {
            return AOM_CODEC_ERROR;
        }
        let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
        fb = get_ref_frame(&raw mut (*(*frame_worker_data).pbi).common, (*data).idx);
        if fb.is_null() {
            return AOM_CODEC_ERROR;
        }
        yuvconfig2image(
            &raw mut (*data).img,
            fb,
            core::ptr::null_mut::<core::ffi::c_void>(),
        );
        return AOM_CODEC_OK;
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_get_new_frame_image(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let new_img: *mut aom_image_t = args.next_arg::<*mut aom_image_t>();
    if !new_img.is_null() {
        let mut new_frame: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        if worker.is_null() {
            return AOM_CODEC_ERROR;
        }
        let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
        if av1_get_frame_to_show((*frame_worker_data).pbi, &raw mut new_frame) == 0 {
            yuvconfig2image(
                new_img,
                &raw mut new_frame,
                core::ptr::null_mut::<core::ffi::c_void>(),
            );
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_copy_new_frame_image(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let img: *mut aom_image_t = args.next_arg::<*mut aom_image_t>();
    if !img.is_null() {
        let mut new_frame: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        if worker.is_null() {
            return AOM_CODEC_ERROR;
        }
        let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
        if av1_get_frame_to_show((*frame_worker_data).pbi, &raw mut new_frame) == 0 {
            let mut sd: YV12_BUFFER_CONFIG = yv12_buffer_config {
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
            image2yuvconfig(img, &raw mut sd);
            return av1_copy_new_frame_dec(
                &raw mut (*(*frame_worker_data).pbi).common,
                &raw mut new_frame,
                &raw mut sd,
            );
        } else {
            return AOM_CODEC_ERROR;
        }
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_get_last_ref_updates(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let update_info: *mut i32 = args.next_arg::<*mut i32>();
    if !update_info.is_null() {
        if !((*ctx).frame_worker).is_null() {
            let worker: *mut AVxWorker = (*ctx).frame_worker;
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            *update_info = (*(*frame_worker_data).pbi)
                .common
                .current_frame
                .refresh_frame_flags;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_last_quantizer(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).frame_worker).is_null() {
        return AOM_CODEC_ERROR;
    }
    *arg = (*(*((*(*ctx).frame_worker).data1 as *mut FrameWorkerData)).pbi)
        .common
        .quant_params
        .base_qindex;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_fwd_kf_value(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).frame_worker).is_null() {
        return AOM_CODEC_ERROR;
    }
    *arg = (*(*((*(*ctx).frame_worker).data1 as *mut FrameWorkerData)).pbi).is_fwd_kf_present;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_altref_present(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).frame_worker).is_null() {
        return AOM_CODEC_ERROR;
    }
    *arg = (*(*((*(*ctx).frame_worker).data1 as *mut FrameWorkerData)).pbi).is_arf_frame_present;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_frame_flags(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).frame_worker).is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi: *mut AV1Decoder =
        (*((*(*ctx).frame_worker).data1 as *mut FrameWorkerData)).pbi as *mut AV1Decoder;
    *arg = 0;
    match (*pbi).common.current_frame.frame_type as i32 {
        0 => {
            *arg = (*arg as u32 | AOM_FRAME_IS_KEY) as i32;
            *arg = (*arg as u32 | AOM_FRAME_IS_INTRAONLY) as i32;
            if (*pbi).common.show_frame == 0 {
                *arg = (*arg as u32 | AOM_FRAME_IS_DELAYED_RANDOM_ACCESS_POINT) as i32;
            }
        }
        2 => {
            *arg = (*arg as u32 | AOM_FRAME_IS_INTRAONLY) as i32;
        }
        3 => {
            *arg = (*arg as u32 | AOM_FRAME_IS_SWITCH) as i32;
        }
        _ => {}
    }
    if (*pbi).common.features.error_resilient_mode {
        *arg = (*arg as u32 | AOM_FRAME_IS_ERROR_RESILIENT) as i32;
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_tile_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let tile_info: *mut aom_tile_info = args.next_arg::<*mut aom_tile_info>();
    if !tile_info.is_null() {
        if !((*ctx).frame_worker).is_null() {
            let worker: *mut AVxWorker = (*ctx).frame_worker;
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let pbi: *const AV1Decoder = (*frame_worker_data).pbi;
            let tiles: *const CommonTileParams = &(*pbi).common.tiles;
            let tile_rows: i32 = (*tiles).rows;
            let tile_cols: i32 = (*tiles).cols;
            if (*tiles).uniform_spacing != 0 {
                (*tile_info).tile_rows = 1 << (*tiles).log2_rows;
                (*tile_info).tile_columns = 1 << (*tiles).log2_cols;
            } else {
                (*tile_info).tile_rows = tile_rows;
                (*tile_info).tile_columns = tile_cols;
            }
            let mut tile_col: i32 = 1;
            while tile_col <= tile_cols {
                (*tile_info).tile_widths[(tile_col - 1) as usize] = (*tiles).col_start_sb
                    [tile_col as usize]
                    - (*tiles).col_start_sb[(tile_col - 1) as usize];
                tile_col += 1;
            }
            let mut tile_row: i32 = 1;
            while tile_row <= tile_rows {
                (*tile_info).tile_heights[(tile_row - 1) as usize] = (*tiles).row_start_sb
                    [tile_row as usize]
                    - (*tiles).row_start_sb[(tile_row - 1) as usize];
                tile_row += 1;
            }
            (*tile_info).num_tile_groups = (*pbi).num_tile_groups;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_screen_content_tools_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let sc_info: *mut aom_screen_content_tools_info =
        args.next_arg::<*mut aom_screen_content_tools_info>();
    if !sc_info.is_null() {
        if !((*ctx).frame_worker).is_null() {
            let worker: *mut AVxWorker = (*ctx).frame_worker;
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let pbi: *const AV1Decoder = (*frame_worker_data).pbi;
            (*sc_info).allow_screen_content_tools =
                (*pbi).common.features.allow_screen_content_tools as i32;
            (*sc_info).allow_intrabc = (*pbi).common.features.allow_intrabc as i32;
            (*sc_info).force_integer_mv = (*pbi).common.features.cur_frame_force_integer_mv as i32;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_still_picture(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let still_picture_info: *mut aom_still_picture_info =
        args.next_arg::<*mut aom_still_picture_info>();
    if !still_picture_info.is_null() {
        if !((*ctx).frame_worker).is_null() {
            let worker: *mut AVxWorker = (*ctx).frame_worker;
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let pbi: *const AV1Decoder = (*frame_worker_data).pbi;
            (*still_picture_info).is_still_picture = (*pbi).seq_params.still_picture as i32;
            (*still_picture_info).is_reduced_still_picture_hdr =
                (*pbi).seq_params.reduced_still_picture_hdr as i32;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_sb_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let sb_size: *mut aom_superblock_size_t = args.next_arg::<*mut aom_superblock_size_t>();
    if !sb_size.is_null() {
        if !((*ctx).frame_worker).is_null() {
            let worker: *mut AVxWorker = (*ctx).frame_worker;
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let pbi: *const AV1Decoder = (*frame_worker_data).pbi;
            if (*pbi).seq_params.sb_size as i32 == BLOCK_128X128 as i32 {
                *sb_size = AOM_SUPERBLOCK_SIZE_128X128;
            } else {
                *sb_size = AOM_SUPERBLOCK_SIZE_64X64;
            }
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_show_existing_frame_flag(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).frame_worker).is_null() {
        return AOM_CODEC_ERROR;
    }
    *arg = (*(*((*(*ctx).frame_worker).data1 as *mut FrameWorkerData)).pbi)
        .common
        .show_existing_frame;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_s_frame_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let s_frame_info: *mut aom_s_frame_info = args.next_arg::<*mut aom_s_frame_info>();
    if !s_frame_info.is_null() {
        if !((*ctx).frame_worker).is_null() {
            let worker: *mut AVxWorker = (*ctx).frame_worker;
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let pbi: *const AV1Decoder = (*frame_worker_data).pbi;
            (*s_frame_info).is_s_frame = (*pbi).sframe_info.is_s_frame;
            (*s_frame_info).is_s_frame_at_altref = (*pbi).sframe_info.is_s_frame_at_altref;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_frame_corrupted(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let corrupted: *mut i32 = args.next_arg::<*mut i32>();
    if !corrupted.is_null() {
        if !((*ctx).frame_worker).is_null() {
            let worker: *mut AVxWorker = (*ctx).frame_worker;
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let pbi: *mut AV1Decoder = (*frame_worker_data).pbi as *mut AV1Decoder;
            if (*pbi).seen_frame_header != 0 && (*pbi).num_output_frames == 0 as usize {
                return AOM_CODEC_ERROR;
            }
            if !((*ctx).last_show_frame).is_null() {
                *corrupted = (*(*ctx).last_show_frame).buf.corrupted;
            }
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_frame_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let frame_size: *mut i32 = args.next_arg::<*mut i32>();
    if !frame_size.is_null() {
        if !((*ctx).frame_worker).is_null() {
            let worker: *mut AVxWorker = (*ctx).frame_worker;
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let cm: *const AV1_COMMON = &raw mut (*(*frame_worker_data).pbi).common;
            *frame_size.offset(0) = (*cm).width;
            *frame_size.offset(1) = (*cm).height;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_frame_header_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let frame_header_info: *mut aom_tile_data = args.next_arg::<*mut aom_tile_data>();
    if !frame_header_info.is_null() {
        if !((*ctx).frame_worker).is_null() {
            let worker: *mut AVxWorker = (*ctx).frame_worker;
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let pbi: *const AV1Decoder = (*frame_worker_data).pbi;
            (*frame_header_info).coded_tile_data_size = (*pbi).obu_size_hdr.size;
            (*frame_header_info).coded_tile_data =
                (*pbi).obu_size_hdr.data as *const core::ffi::c_void;
            (*frame_header_info).extra_size = (*pbi).frame_header_size;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_tile_data(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let tile_data: *mut aom_tile_data = args.next_arg::<*mut aom_tile_data>();
    if !tile_data.is_null() {
        if !((*ctx).frame_worker).is_null() {
            let worker: *mut AVxWorker = (*ctx).frame_worker;
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let pbi: *const AV1Decoder = (*frame_worker_data).pbi;
            if (*pbi).dec_tile_row < 0
                || (*pbi).dec_tile_row >= MAX_TILE_ROWS
                || (*pbi).dec_tile_col < 0
                || (*pbi).dec_tile_col >= MAX_TILE_COLS
            {
                return AOM_CODEC_ERROR;
            }
            (*tile_data).coded_tile_data_size = (*pbi).tile_buffers[(*pbi).dec_tile_row as usize]
                [(*pbi).dec_tile_col as usize]
                .size;
            (*tile_data).coded_tile_data = (*pbi).tile_buffers[(*pbi).dec_tile_row as usize]
                [(*pbi).dec_tile_col as usize]
                .data as *const core::ffi::c_void;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_set_ext_ref_ptr(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let data: *mut av1_ext_ref_frame_t = args.next_arg::<*mut av1_ext_ref_frame_t>();
    if !data.is_null() {
        let ext_frames: *mut av1_ext_ref_frame_t = data;
        (*ctx).ext_refs.num = (*ext_frames).num;
        let mut i: i32 = 0;
        while i < (*ctx).ext_refs.num {
            let fresh0 = (*ext_frames).img;
            (*ext_frames).img = ((*ext_frames).img).offset(1);
            image2yuvconfig(
                fresh0,
                &raw mut *((*ctx).ext_refs.refs).as_mut_ptr().offset(i as isize),
            );
            i += 1;
        }
        return AOM_CODEC_OK;
    } else {
        return AOM_CODEC_INVALID_PARAM;
    };
}
unsafe extern "C-unwind" fn ctrl_get_render_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let render_size: *mut i32 = args.next_arg::<*mut i32>();
    if !render_size.is_null() {
        if !((*ctx).frame_worker).is_null() {
            let worker: *mut AVxWorker = (*ctx).frame_worker;
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let cm: *const AV1_COMMON = &raw mut (*(*frame_worker_data).pbi).common;
            *render_size.offset(0) = (*cm).render_width;
            *render_size.offset(1) = (*cm).render_height;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_bit_depth(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let bit_depth: *mut u32 = args.next_arg::<*mut u32>();
    let worker: *mut AVxWorker = (*ctx).frame_worker;
    if !bit_depth.is_null() {
        if !worker.is_null() {
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let cm: *const AV1_COMMON = &raw mut (*(*frame_worker_data).pbi).common;
            *bit_depth = (*(*cm).seq_params).bit_depth as u32;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn get_img_format(
    subsampling_x: i32,
    subsampling_y: i32,
    use_highbitdepth: i32,
) -> aom_img_fmt_t {
    let mut fmt: aom_img_fmt_t = AOM_IMG_FMT_NONE;
    if subsampling_x == 0 && subsampling_y == 0 {
        fmt = AOM_IMG_FMT_I444;
    } else if subsampling_x == 1 && subsampling_y == 0 {
        fmt = AOM_IMG_FMT_I422;
    } else if subsampling_x == 1 && subsampling_y == 1 {
        fmt = AOM_IMG_FMT_I420;
    }
    if use_highbitdepth != 0 {
        fmt = ::core::mem::transmute::<u32, aom_img_fmt_t>(
            fmt as u32 | AOM_IMG_FMT_HIGHBITDEPTH as u32,
        );
    }
    return fmt;
}
unsafe extern "C-unwind" fn ctrl_get_img_format(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let img_fmt: *mut aom_img_fmt_t = args.next_arg::<*mut aom_img_fmt_t>();
    let worker: *mut AVxWorker = (*ctx).frame_worker;
    if !img_fmt.is_null() {
        if !worker.is_null() {
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let cm: *const AV1_COMMON = &raw mut (*(*frame_worker_data).pbi).common;
            *img_fmt = get_img_format(
                (*(*cm).seq_params).subsampling_x,
                (*(*cm).seq_params).subsampling_y,
                (*(*cm).seq_params).use_highbitdepth as i32,
            );
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_tile_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let tile_size: *mut u32 = args.next_arg::<*mut u32>();
    let worker: *mut AVxWorker = (*ctx).frame_worker;
    if !tile_size.is_null() {
        if !worker.is_null() {
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            let cm: *const AV1_COMMON = &raw mut (*(*frame_worker_data).pbi).common;
            let mut tile_width: i32 = 0;
            let mut tile_height: i32 = 0;
            if !av1_get_uniform_tile_size(
                cm as *const AV1Common,
                &raw mut tile_width,
                &raw mut tile_height,
            ) {
                return AOM_CODEC_CORRUPT_FRAME;
            }
            *tile_size = ((tile_width * MI_SIZE << 16) + tile_height * MI_SIZE) as u32;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_tile_count(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let tile_count: *mut u32 = args.next_arg::<*mut u32>();
    if !tile_count.is_null() {
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        if !worker.is_null() {
            let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
            *tile_count = ((*(*frame_worker_data).pbi).tile_count_minus_1 + 1) as u32;
            return AOM_CODEC_OK;
        } else {
            return AOM_CODEC_ERROR;
        }
    }
    return AOM_CODEC_INVALID_PARAM;
}
unsafe extern "C-unwind" fn ctrl_get_base_q_idx(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).frame_worker).is_null() {
        return AOM_CODEC_ERROR;
    }
    let frame_worker_data: *mut FrameWorkerData =
        (*(*ctx).frame_worker).data1 as *mut FrameWorkerData;
    *arg = (*(*frame_worker_data).pbi).common.quant_params.base_qindex;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_show_frame_flag(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut i32 = args.next_arg::<*mut i32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).frame_worker).is_null() {
        return AOM_CODEC_ERROR;
    }
    let frame_worker_data: *mut FrameWorkerData =
        (*(*ctx).frame_worker).data1 as *mut FrameWorkerData;
    *arg = (*(*frame_worker_data).pbi).common.show_frame;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_order_hint(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let arg: *mut u32 = args.next_arg::<*mut u32>();
    if arg.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).frame_worker).is_null() {
        return AOM_CODEC_ERROR;
    }
    let frame_worker_data: *mut FrameWorkerData =
        (*(*ctx).frame_worker).data1 as *mut FrameWorkerData;
    *arg = (*(*frame_worker_data).pbi).common.current_frame.order_hint;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_get_mi_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mi_row: i32 = args.next_arg::<i32>();
    let mi_col: i32 = args.next_arg::<i32>();
    let mi: *mut MB_MODE_INFO = args.next_arg::<*mut MB_MODE_INFO>();
    if mi.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if ((*ctx).frame_worker).is_null() {
        return AOM_CODEC_ERROR;
    }
    let frame_worker_data: *mut FrameWorkerData =
        (*(*ctx).frame_worker).data1 as *mut FrameWorkerData;
    if frame_worker_data.is_null() {
        return AOM_CODEC_ERROR;
    }
    let cm: *mut AV1_COMMON = &raw mut (*(*frame_worker_data).pbi).common;
    let mi_rows: i32 = (*cm).mi_params.mi_rows;
    let mi_cols: i32 = (*cm).mi_params.mi_cols;
    let mi_stride: i32 = (*cm).mi_params.mi_stride;
    let offset: i32 = mi_row * mi_stride + mi_col;
    if mi_row < 0 || mi_row >= mi_rows || mi_col < 0 || mi_col >= mi_cols {
        return AOM_CODEC_INVALID_PARAM;
    }
    *mi = **((*cm).mi_params.mi_grid_base).offset(offset as isize);
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_invert_tile_order(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).invert_tile_order = args.next_arg::<i32>();
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_byte_alignment(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let legacy_byte_alignment: i32 = 0;
    let min_byte_alignment: i32 = 32;
    let max_byte_alignment: i32 = 1024;
    let byte_alignment: i32 = args.next_arg::<i32>();
    if byte_alignment != legacy_byte_alignment
        && (byte_alignment < min_byte_alignment
            || byte_alignment > max_byte_alignment
            || byte_alignment & byte_alignment - 1 != 0)
    {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ctx).byte_alignment = byte_alignment;
    if !((*ctx).frame_worker).is_null() {
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
        (*(*frame_worker_data).pbi).common.features.byte_alignment = byte_alignment;
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_skip_loop_filter(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).skip_loop_filter = args.next_arg::<i32>();
    if !((*ctx).frame_worker).is_null() {
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
        (*(*frame_worker_data).pbi).skip_loop_filter = (*ctx).skip_loop_filter;
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_skip_film_grain(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).skip_film_grain = args.next_arg::<i32>();
    if !((*ctx).frame_worker).is_null() {
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        let frame_worker_data: *mut FrameWorkerData = (*worker).data1 as *mut FrameWorkerData;
        (*(*frame_worker_data).pbi).skip_film_grain = (*ctx).skip_film_grain;
    }
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_frame_size_limit(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).frame_size_limit = args.next_arg::<u32>();
    return AOM_CODEC_OK;
}
extern "C-unwind" fn ctrl_get_accounting(
    ctx: *mut aom_codec_alg_priv_t,
    args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    return AOM_CODEC_INCAPABLE;
}
unsafe extern "C-unwind" fn ctrl_set_decode_tile_row(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).decode_tile_row = args.next_arg::<i32>();
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_decode_tile_col(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).decode_tile_col = args.next_arg::<i32>();
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_tile_mode(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).tile_mode = args.next_arg::<u32>();
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_is_annexb(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).is_annexb = args.next_arg::<u32>();
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_operating_point(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).operating_point = args.next_arg::<i32>();
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_output_all_layers(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).output_all_layers = args.next_arg::<i32>();
    return AOM_CODEC_OK;
}
extern "C-unwind" fn ctrl_set_inspection_callback(
    ctx: *mut aom_codec_alg_priv_t,
    args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    return AOM_CODEC_INCAPABLE;
}
unsafe extern "C-unwind" fn ctrl_ext_tile_debug(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).ext_tile_debug = args.next_arg::<i32>() as u32;
    return AOM_CODEC_OK;
}
unsafe extern "C-unwind" fn ctrl_set_row_mt(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    (*ctx).row_mt = args.next_arg::<u32>();
    return AOM_CODEC_OK;
}
static decoder_ctrl_maps: [aom_codec_ctrl_fn_map_t; 46] = [
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_COPY_REFERENCE as i32,
            fn_0: Some(ctrl_copy_reference),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_SET_REFERENCE as i32,
            fn_0: Some(ctrl_set_reference),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_INVERT_TILE_DECODE_ORDER as i32,
            fn_0: Some(ctrl_set_invert_tile_order),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_SET_BYTE_ALIGNMENT as i32,
            fn_0: Some(ctrl_set_byte_alignment),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_SET_SKIP_LOOP_FILTER as i32,
            fn_0: Some(ctrl_set_skip_loop_filter),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_SET_DECODE_TILE_ROW as i32,
            fn_0: Some(ctrl_set_decode_tile_row),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_SET_DECODE_TILE_COL as i32,
            fn_0: Some(ctrl_set_decode_tile_col),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_SET_TILE_MODE as i32,
            fn_0: Some(ctrl_set_tile_mode),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_SET_IS_ANNEXB as i32,
            fn_0: Some(ctrl_set_is_annexb),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_SET_OPERATING_POINT as i32,
            fn_0: Some(ctrl_set_operating_point),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_SET_OUTPUT_ALL_LAYERS as i32,
            fn_0: Some(ctrl_set_output_all_layers),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_SET_INSPECTION_CALLBACK as i32,
            fn_0: Some(ctrl_set_inspection_callback),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_EXT_TILE_DEBUG as i32,
            fn_0: Some(ctrl_ext_tile_debug),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_SET_ROW_MT as i32,
            fn_0: Some(ctrl_set_row_mt),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_SET_EXT_REF_PTR as i32,
            fn_0: Some(ctrl_set_ext_ref_ptr),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_SET_SKIP_FILM_GRAIN as i32,
            fn_0: Some(ctrl_set_skip_film_grain),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_SET_FRAME_SIZE_LIMIT as i32,
            fn_0: Some(ctrl_set_frame_size_limit),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_FRAME_CORRUPTED as i32,
            fn_0: Some(ctrl_get_frame_corrupted),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_LAST_QUANTIZER as i32,
            fn_0: Some(ctrl_get_last_quantizer),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_LAST_REF_UPDATES as i32,
            fn_0: Some(ctrl_get_last_ref_updates),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_GET_BIT_DEPTH as i32,
            fn_0: Some(ctrl_get_bit_depth),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_GET_IMG_FORMAT as i32,
            fn_0: Some(ctrl_get_img_format),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_GET_TILE_SIZE as i32,
            fn_0: Some(ctrl_get_tile_size),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_GET_TILE_COUNT as i32,
            fn_0: Some(ctrl_get_tile_count),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_GET_DISPLAY_SIZE as i32,
            fn_0: Some(ctrl_get_render_size),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_GET_FRAME_SIZE as i32,
            fn_0: Some(ctrl_get_frame_size),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_GET_ACCOUNTING as i32,
            fn_0: Some(ctrl_get_accounting),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_GET_NEW_FRAME_IMAGE as i32,
            fn_0: Some(ctrl_get_new_frame_image),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_COPY_NEW_FRAME_IMAGE as i32,
            fn_0: Some(ctrl_copy_new_frame_image),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1_GET_REFERENCE as i32,
            fn_0: Some(ctrl_get_reference),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_GET_FRAME_HEADER_INFO as i32,
            fn_0: Some(ctrl_get_frame_header_info),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_GET_TILE_DATA as i32,
            fn_0: Some(ctrl_get_tile_data),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_FWD_KF_PRESENT as i32,
            fn_0: Some(ctrl_get_fwd_kf_value),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_ALTREF_PRESENT as i32,
            fn_0: Some(ctrl_get_altref_present),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_FRAME_FLAGS as i32,
            fn_0: Some(ctrl_get_frame_flags),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_TILE_INFO as i32,
            fn_0: Some(ctrl_get_tile_info),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_SCREEN_CONTENT_TOOLS_INFO as i32,
            fn_0: Some(ctrl_get_screen_content_tools_info),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_STILL_PICTURE as i32,
            fn_0: Some(ctrl_get_still_picture),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_SB_SIZE as i32,
            fn_0: Some(ctrl_get_sb_size),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_SHOW_EXISTING_FRAME_FLAG as i32,
            fn_0: Some(ctrl_get_show_existing_frame_flag),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_S_FRAME_INFO as i32,
            fn_0: Some(ctrl_get_s_frame_info),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_SHOW_FRAME_FLAG as i32,
            fn_0: Some(ctrl_get_show_frame_flag),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_BASE_Q_IDX as i32,
            fn_0: Some(ctrl_get_base_q_idx),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AOMD_GET_ORDER_HINT as i32,
            fn_0: Some(ctrl_get_order_hint),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: AV1D_GET_MI_INFO as i32,
            fn_0: Some(ctrl_get_mi_info),
        };
        init
    },
    {
        let init = aom_codec_ctrl_fn_map {
            ctrl_id: 0,
            fn_0: None,
        };
        init
    },
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_av1_dx_algo")]
pub static mut aom_codec_av1_dx_algo: aom_codec_iface_t = {
    let init = aom_codec_iface {
        name: b"AOMedia Project AV1 Decoder v3.15.2\0" as *const u8 as *const core::ffi::c_char,
        abi_version: AOM_CODEC_INTERNAL_ABI_VERSION,
        caps: (AOM_CODEC_CAP_DECODER | AOM_CODEC_CAP_EXTERNAL_FRAME_BUFFER) as aom_codec_caps_t,
        init: Some(decoder_init),
        destroy: Some(decoder_destroy),
        ctrl_maps: core::ptr::addr_of!(decoder_ctrl_maps).cast::<aom_codec_ctrl_fn_map_t>(),
        dec: {
            let init = aom_codec_dec_iface {
                peek_si: Some(decoder_peek_si),
                get_si: Some(decoder_get_si),
                decode: Some(decoder_decode),
                get_frame: Some(decoder_get_frame),
                set_fb_fn: Some(decoder_set_fb_fn),
            };
            init
        },
        enc: {
            let init = aom_codec_enc_iface {
                cfg_count: 0,
                cfgs: 0 as *const aom_codec_enc_cfg_t,
                encode: None,
                get_cx_data: None,
                cfg_set: None,
                get_glob_hdrs: None,
                get_preview: None,
            };
            init
        },
        set_option: None,
    };
    init
};
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_aom_codec_av1_inspect_algo"
)]
pub static mut aom_codec_av1_inspect_algo: aom_codec_iface_t = {
    let init = aom_codec_iface {
        name: b"AOMedia Project AV1 Decoder Inspector v3.15.2\0" as *const u8
            as *const core::ffi::c_char,
        abi_version: AOM_CODEC_INTERNAL_ABI_VERSION,
        caps: (AOM_CODEC_CAP_DECODER | AOM_CODEC_CAP_EXTERNAL_FRAME_BUFFER) as aom_codec_caps_t,
        init: Some(decoder_init),
        destroy: Some(decoder_destroy),
        ctrl_maps: core::ptr::addr_of!(decoder_ctrl_maps).cast::<aom_codec_ctrl_fn_map_t>(),
        dec: {
            let init = aom_codec_dec_iface {
                peek_si: Some(decoder_peek_si),
                get_si: Some(decoder_get_si),
                decode: Some(decoder_inspect),
                get_frame: Some(decoder_get_frame),
                set_fb_fn: Some(decoder_set_fb_fn),
            };
            init
        },
        enc: {
            let init = aom_codec_enc_iface {
                cfg_count: 0,
                cfgs: 0 as *const aom_codec_enc_cfg_t,
                encode: None,
                get_cx_data: None,
                cfg_set: None,
                get_glob_hdrs: None,
                get_preview: None,
            };
            init
        },
        set_option: None,
    };
    init
};
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_aom_codec_av1_dx")]
pub extern "C-unwind" fn aom_codec_av1_dx() -> *const aom_codec_iface_t {
    return &raw const aom_codec_av1_dx_algo;
}
pub const FORCE_HIGHBITDEPTH_DECODING: i32 = 0;
