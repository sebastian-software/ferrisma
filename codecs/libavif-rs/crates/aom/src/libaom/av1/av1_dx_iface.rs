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

use ::core::ffi::{c_char, c_void};
use ::core::mem::size_of;
use ::core::{ptr, slice};

use crate::aom::aom_codec::aom_internal_error;
use crate::aom::aom_image::{aom_img_alloc_with_cb, aom_img_free, aom_img_remove_metadata};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc, aom_memalign};
use crate::aom_util::aom_thread::aom_get_worker_interface;
use crate::av1::av1_iface_common::{image2yuvconfig, yuvconfig2image};
use crate::av1::common::alloccommon::{
    av1_free_cdef_buffers, av1_free_ref_frame_buffers, av1_free_restoration_buffers,
    av1_remove_common,
};
use crate::av1::common::av1_common_int::{get_ref_frame, lock_buffer_pool, unlock_buffer_pool};
use crate::av1::common::frame_buffers::{
    av1_alloc_internal_frame_buffers, av1_free_internal_frame_buffers, av1_get_frame_buffer,
    av1_release_frame_buffer,
};
use crate::av1::common::thread_common::av1_free_cdef_sync;
use crate::av1::decoder::decoder::{
    av1_copy_new_frame_dec, av1_copy_reference_dec, av1_decoder_create, av1_decoder_remove,
    av1_get_frame_to_show, av1_get_raw_frame, av1_receive_compressed_data, av1_set_reference_dec,
    decrease_ref_count,
};
use crate::av1::decoder::grain_synthesis::av1_add_film_grain;
use crate::av1::decoder::types::*;
use crate::platform::pthread_mutexattr_t;
use crate::types::*;

pub const FORCE_HIGHBITDEPTH_DECODING: i32 = 0;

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
    pub ext_priv: *mut c_void,
    pub get_ext_fb_cb: aom_get_frame_buffer_cb_fn_t,
    pub release_ext_fb_cb: aom_release_frame_buffer_cb_fn_t,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct AllocCbParam {
    pub pool: *mut BufferPool,
    pub fb: *mut aom_codec_frame_buffer_t,
}

#[forbid(unsafe_code)]
mod core {
    use super::env::{DxEnv, DxOp, DxOut, DxState};
    use super::{aom_codec_alg_priv, FORCE_HIGHBITDEPTH_DECODING};
    use crate::aom::aom_integer::aom_uleb_decode;
    use crate::av1::common::tile_common::uniform_tile_size;
    use crate::av1::decoder::obu::core::{
        num_layers_from_operating_point_idc, parse_obu_header_and_size, BitCursor,
    };
    use crate::av1::decoder::types::AV1Decoder;
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) struct PbiSnap {
        pub(super) need_resync: i32,
        pub(super) ext_tile_debug: bool,
        pub(super) large_scale: bool,
        pub(super) single_tile: bool,
        pub(super) dec_tile_row: i32,
        pub(super) dec_tile_col: i32,
        pub(super) tiles_rows: i32,
        pub(super) tiles_cols: i32,
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) num_planes: i32,
        pub(super) pool_matches: bool,
    }

    pub(super) fn build_dx_state(
        c: &aom_codec_alg_priv,
        has_worker_data: bool,
        pbi: Option<PbiSnap>,
        pool_alive: bool,
    ) -> DxState {
        let (has_pbi, p) = match pbi {
            Some(p) => (true, p),
            None => (
                false,
                PbiSnap {
                    need_resync: 0,
                    ext_tile_debug: false,
                    large_scale: false,
                    single_tile: false,
                    dec_tile_row: 0,
                    dec_tile_col: 0,
                    tiles_rows: 0,
                    tiles_cols: 0,
                    mi_rows: 0,
                    mi_cols: 0,
                    num_planes: 0,
                    pool_matches: false,
                },
            ),
        };
        DxState {
            img_self_allocd: c.img.self_allocd,
            has_worker: !c.frame_worker.is_null(),
            has_worker_data,
            has_pbi,
            has_pool: pool_alive && !c.buffer_pool.is_null(),
            pbi_pool_matches: p.pool_matches && !c.buffer_pool.is_null(),
            has_ext_fb: c.get_ext_fb_cb.is_some() && c.release_ext_fb_cb.is_some(),
            num_grain_bufs: c.num_grain_image_frame_buffers,
            max_grain_bufs: c.grain_image_frame_buffers.len(),
            si_h: c.si.h,
            is_annexb: c.is_annexb != 0,
            need_resync: c.need_resync,
            pbi_need_resync: p.need_resync,
            ext_tile_debug: p.ext_tile_debug,
            large_scale: p.large_scale,
            single_tile: p.single_tile,
            dec_tile_row: p.dec_tile_row,
            dec_tile_col: p.dec_tile_col,
            tiles_rows: p.tiles_rows,
            tiles_cols: p.tiles_cols,
            mi_rows: p.mi_rows,
            mi_cols: p.mi_cols,
            num_planes: p.num_planes,
            img_h: c.img.h,
            img_d_w: c.img.d_w,
            img_d_h: c.img.d_h,
            img_fmt: c.img.fmt,
            img_x_chroma_shift: c.img.x_chroma_shift,
            img_y_chroma_shift: c.img.y_chroma_shift,
            img_stride: c.img.stride,
            img_planes_non_null: [
                !c.img.planes[0].is_null(),
                !c.img.planes[1].is_null(),
                !c.img.planes[2].is_null(),
            ],
        }
    }

    pub(super) fn sync_init_params_to_pbi(p: &mut AV1Decoder, c: &aom_codec_alg_priv) {
        p.allow_lowbitdepth = c.cfg.allow_lowbitdepth as i32;
        p.max_threads = c.cfg.threads as i32;
        p.inv_tile_order = c.invert_tile_order;
        p.common.tiles.large_scale = c.tile_mode;
        p.is_annexb = c.is_annexb as i32;
        p.dec_tile_row = c.decode_tile_row;
        p.dec_tile_col = c.decode_tile_col;
        p.operating_point = c.operating_point;
        p.output_all_layers = c.output_all_layers;
        p.frame_size_limit = c.frame_size_limit;
        p.ext_tile_debug = c.ext_tile_debug;
        p.row_mt = c.row_mt;
        p.is_fwd_kf_present = 0;
        p.is_arf_frame_present = 0;
        p.common.cur_frame = ::core::ptr::null_mut();
        p.common.features.byte_alignment = c.byte_alignment;
        p.skip_loop_filter = c.skip_loop_filter;
        p.skip_film_grain = c.skip_film_grain;
    }

    pub(super) const fn empty_frame_buffer() -> aom_codec_frame_buffer_t {
        aom_codec_frame_buffer_t {
            data: ::core::ptr::null_mut(),
            size: 0,
            priv_0: ::core::ptr::null_mut(),
        }
    }

    pub(super) fn peek_si_for_ctx(
        si: &mut aom_codec_stream_info_t,
        is_annexb: u32,
        frame_bytes: &[u8],
    ) -> aom_codec_err_t {
        si.is_annexb = is_annexb;
        match peek_stream_info(frame_bytes, si) {
            Ok(intra_only) if si.is_kf == 0 && intra_only == 0 => AOM_CODEC_ERROR,
            Ok(_) => AOM_CODEC_OK,
            Err(e) => e,
        }
    }

    pub(super) fn uniform_tile_dims(tiles: &CommonTileParams, mib_size: i32) -> Option<(i32, i32)> {
        let (mut tw, mut th) = (
            ::core::mem::MaybeUninit::new(0),
            ::core::mem::MaybeUninit::new(0),
        );
        if !uniform_tile_size(tiles, mib_size, &mut tw, &mut th) {
            return None;
        }
        // SAFETY-free: both MaybeUninit values were initialized to 0 above.
        let (mut w, mut h) = (0, 0);
        if tiles.uniform_spacing != 0 {
            return Some((tiles.width, tiles.height));
        }
        for i in 0..tiles.cols {
            let tw_sb = tiles.col_start_sb[(i + 1) as usize] - tiles.col_start_sb[i as usize];
            w = tw_sb * mib_size;
        }
        for i in 0..tiles.rows {
            let th_sb = tiles.row_start_sb[(i + 1) as usize] - tiles.row_start_sb[i as usize];
            h = th_sb * mib_size;
        }
        Some((w, h))
    }

    pub(super) fn get_tile_size(pbi: &AV1Decoder, out: &mut u32) -> aom_codec_err_t {
        let Some((tw, th)) = uniform_tile_dims(&pbi.common.tiles, pbi.seq_params.mib_size) else {
            return AOM_CODEC_CORRUPT_FRAME;
        };
        *out = pack_tile_size(tw, th);
        AOM_CODEC_OK
    }

    #[inline]
    pub(super) const fn is_intra_only_type(ft: FRAME_TYPE) -> bool {
        matches!(ft as u32, KEY_FRAME | INTRA_ONLY_FRAME)
    }

    #[inline]
    pub(super) const fn num_planes_of(monochrome: u8) -> i32 {
        if monochrome != 0 {
            1
        } else {
            3
        }
    }

    pub(super) enum DxCoreOp<'b> {
        PrepareInitFields,
        SetStaticErrDetail(&'static ::core::ffi::CStr),
        SyncInitParamsToPbi,
        SyncDecodeParamsToPbi,
        SetNumGrainBufs(usize),
        SetFlushed(i32),
        SetNeedResync(i32),
        ClearPbiError,
        PeekSi(&'b [u8]),
        UniformTileSize,
    }

    pub(super) fn apply_dx_core(
        c: &mut aom_codec_alg_priv,
        pbi: Option<&mut AV1Decoder>,
        op: DxCoreOp<'_>,
    ) -> DxOut {
        match op {
            DxCoreOp::PrepareInitFields => {
                (c.last_show_frame, c.need_resync, c.flushed) = (::core::ptr::null_mut(), 1, 0);
                DxOut::Unit
            }
            DxCoreOp::SetStaticErrDetail(m) => {
                c.base.err_detail = m.as_ptr();
                DxOut::Unit
            }
            DxCoreOp::SyncInitParamsToPbi => {
                sync_init_params_to_pbi(pbi.expect("pbi"), c);
                DxOut::Unit
            }
            DxCoreOp::SyncDecodeParamsToPbi => {
                let p = pbi.expect("pbi");
                p.common.tiles.large_scale = c.tile_mode;
                p.dec_tile_row = c.decode_tile_row;
                p.dec_tile_col = c.decode_tile_col;
                p.ext_tile_debug = c.ext_tile_debug;
                p.row_mt = c.row_mt;
                p.ext_refs = c.ext_refs;
                p.is_annexb = c.is_annexb as i32;
                DxOut::Unit
            }
            DxCoreOp::SetNumGrainBufs(n) => {
                c.num_grain_image_frame_buffers = n;
                DxOut::Unit
            }
            DxCoreOp::SetFlushed(v) => {
                c.flushed = v;
                DxOut::Unit
            }
            DxCoreOp::SetNeedResync(v) => {
                c.need_resync = v;
                DxOut::Unit
            }
            DxCoreOp::ClearPbiError => {
                let p = pbi.expect("pbi");
                (p.error.error_code, p.error.has_detail) = (AOM_CODEC_OK, 0);
                DxOut::Unit
            }
            DxCoreOp::PeekSi(b) => DxOut::Err(peek_si_for_ctx(&mut c.si, c.is_annexb, b)),
            DxCoreOp::UniformTileSize => {
                let p = pbi.expect("pbi");
                DxOut::OptPair(uniform_tile_dims(&p.common.tiles, p.seq_params.mib_size))
            }
        }
    }

    pub(super) fn init_fb_callbacks(
        pool: &mut BufferPool,
        ext: bool,
        get_cb: aom_get_frame_buffer_cb_fn_t,
        rel_cb: aom_release_frame_buffer_cb_fn_t,
        ext_priv: *mut ::core::ffi::c_void,
        default_get: aom_get_frame_buffer_cb_fn_t,
        default_rel: aom_release_frame_buffer_cb_fn_t,
    ) -> bool {
        if ext {
            (pool.get_fb_cb, pool.release_fb_cb, pool.cb_priv) = (get_cb, rel_cb, ext_priv);
            false
        } else {
            (pool.get_fb_cb, pool.release_fb_cb) = (default_get, default_rel);
            true
        }
    }

    pub(super) fn empty_dec_yv12() -> YV12_BUFFER_CONFIG {
        yv12_buffer_config {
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
                    y_buffer: ::core::ptr::null_mut(),
                    u_buffer: ::core::ptr::null_mut(),
                    v_buffer: ::core::ptr::null_mut(),
                },
            },
            use_external_reference_buffers: 0,
            store_buf_adr: [::core::ptr::null_mut(); 3],
            y_pyramid: ::core::ptr::null_mut(),
            corners: ::core::ptr::null_mut(),
            buffer_alloc: ::core::ptr::null_mut(),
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
            metadata: ::core::ptr::null_mut(),
        }
    }

    pub(super) fn init_alg_priv_defaults(
        priv_0: &mut aom_codec_alg_priv,
        init_flags: aom_codec_flags_t,
        cfg: Option<&aom_codec_dec_cfg_t>,
    ) {
        priv_0.base.init_flags = init_flags;
        priv_0.flushed = 0;
        priv_0.cfg.allow_lowbitdepth = u32::from(FORCE_HIGHBITDEPTH_DECODING == 0);
        if let Some(c) = cfg {
            priv_0.cfg = *c;
        }
        priv_0.num_grain_image_frame_buffers = 0;
        priv_0.row_mt = 1;
        priv_0.tile_mode = 0;
        priv_0.decode_tile_row = -1;
        priv_0.decode_tile_col = -1;
        priv_0.frame_size_limit = 0;
    }

    fn parse_timing_info_padded(cursor: &mut BitCursor<'_>) -> Result<(), aom_codec_err_t> {
        let num_units_in_display_tick = cursor.read_unsigned_literal_padded(32);
        let time_scale = cursor.read_unsigned_literal_padded(32);
        if num_units_in_display_tick == 0 || time_scale == 0 {
            return Err(AOM_CODEC_UNSUP_BITSTREAM);
        }
        let equal_picture_interval = cursor.read_bit_padded();
        if equal_picture_interval != 0 {
            let num_ticks_per_picture_minus_1 = cursor.read_uvlc_padded();
            if num_ticks_per_picture_minus_1 == u32::MAX {
                return Err(AOM_CODEC_UNSUP_BITSTREAM);
            }
        }
        Ok(())
    }

    fn parse_decoder_model_info_padded(cursor: &mut BitCursor<'_>) -> i32 {
        let buffer_delay_length_minus_1 = cursor.read_literal_padded(5);
        let _num_units_in_decoding_tick = cursor.read_unsigned_literal_padded(32);
        let _buffer_removal_time_length_minus_1 = cursor.read_literal_padded(5);
        let _frame_presentation_time_length_minus_1 = cursor.read_literal_padded(5);
        buffer_delay_length_minus_1
    }

    fn parse_op_parameters_info_padded(
        cursor: &mut BitCursor<'_>,
        buffer_delay_length_minus_1: i32,
    ) {
        let n = buffer_delay_length_minus_1 + 1;
        let _decoder_buffer_delay = cursor.read_unsigned_literal_padded(n);
        let _encoder_buffer_delay = cursor.read_unsigned_literal_padded(n);
        let _low_delay_mode_flag = cursor.read_bit_padded();
    }

    fn parse_operating_points_padded(
        cursor: &mut BitCursor<'_>,
        is_reduced_header: bool,
        si: &mut aom_codec_stream_info_t,
    ) -> Result<(), aom_codec_err_t> {
        let mut operating_point_idc0 = 0i32;
        if is_reduced_header {
            let _level = cursor.read_literal_padded(LEVEL_BITS);
        } else {
            let mut decoder_model_info_present_flag = 0i32;
            let mut buffer_delay_length_minus_1 = 0i32;
            let timing_info_present_flag = cursor.read_bit_padded();
            if timing_info_present_flag != 0 {
                parse_timing_info_padded(cursor)?;
                decoder_model_info_present_flag = cursor.read_bit_padded();
                if decoder_model_info_present_flag != 0 {
                    buffer_delay_length_minus_1 = parse_decoder_model_info_padded(cursor);
                }
            }
            let initial_display_delay_present_flag = cursor.read_bit_padded();
            let operating_points_cnt_minus_1 =
                cursor.read_literal_padded(OP_POINTS_CNT_MINUS_1_BITS);
            for i in 0..=operating_points_cnt_minus_1 {
                let operating_point_idc = cursor.read_literal_padded(OP_POINTS_IDC_BITS);
                if i == 0 {
                    operating_point_idc0 = operating_point_idc;
                }
                let seq_level_idx = cursor.read_literal_padded(LEVEL_BITS);
                if seq_level_idx > 7 {
                    let _tier = cursor.read_bit_padded();
                }
                if decoder_model_info_present_flag != 0 {
                    let decoder_model_present_for_this_op = cursor.read_bit_padded();
                    if decoder_model_present_for_this_op != 0 {
                        parse_op_parameters_info_padded(cursor, buffer_delay_length_minus_1);
                    }
                }
                if initial_display_delay_present_flag != 0 {
                    let initial_display_delay_present_for_this_op = cursor.read_bit_padded();
                    if initial_display_delay_present_for_this_op != 0 {
                        let _delay = cursor.read_literal_padded(4);
                    }
                }
            }
        }
        let (spatial, temporal) = num_layers_from_operating_point_idc(operating_point_idc0);
        si.number_spatial_layers = spatial;
        si.number_temporal_layers = temporal;
        Ok(())
    }

    pub(super) fn peek_stream_info(
        mut data: &[u8],
        si: &mut aom_codec_stream_info_t,
    ) -> Result<i32, aom_codec_err_t> {
        if data.is_empty() {
            return Err(AOM_CODEC_INVALID_PARAM);
        }
        si.w = 0;
        si.h = 0;
        si.is_kf = 0;
        let is_annexb = si.is_annexb != 0;
        let mut intra_only_flag = 0i32;
        let mut got_sequence_header = false;
        let mut found_keyframe = false;
        let mut reduced_still_picture_hdr = 0u8;

        let (mut obu_header, mut payload_size, mut bytes_read) =
            parse_obu_header_and_size(data, is_annexb)?;
        if obu_header.type_0 == OBU_TEMPORAL_DELIMITER {
            let skip = bytes_read
                .checked_add(payload_size)
                .ok_or(AOM_CODEC_CORRUPT_FRAME)?;
            data = data.get(skip..).ok_or(AOM_CODEC_CORRUPT_FRAME)?;
            (obu_header, payload_size, bytes_read) = parse_obu_header_and_size(data, is_annexb)?;
        }

        loop {
            data = data.get(bytes_read..).ok_or(AOM_CODEC_CORRUPT_FRAME)?;
            if data.len() < payload_size {
                return Err(AOM_CODEC_CORRUPT_FRAME);
            }
            if obu_header.type_0 == OBU_SEQUENCE_HEADER {
                if data.len() < 2 {
                    return Err(AOM_CODEC_CORRUPT_FRAME);
                }
                let mut cursor = BitCursor::new(data);
                let _profile = cursor.read_literal_padded(PROFILE_BITS);
                let still_picture = cursor.read_bit_padded() as u8;
                reduced_still_picture_hdr = cursor.read_bit_padded() as u8;
                if still_picture == 0 && reduced_still_picture_hdr != 0 {
                    return Err(AOM_CODEC_UNSUP_BITSTREAM);
                }
                parse_operating_points_padded(&mut cursor, reduced_still_picture_hdr != 0, si)?;
                let num_bits_width = cursor.read_literal_padded(4) + 1;
                let num_bits_height = cursor.read_literal_padded(4) + 1;
                let max_frame_width = cursor.read_literal_padded(num_bits_width) + 1;
                let max_frame_height = cursor.read_literal_padded(num_bits_height) + 1;
                si.w = max_frame_width as u32;
                si.h = max_frame_height as u32;
                got_sequence_header = true;
            } else if obu_header.type_0 == OBU_FRAME_HEADER || obu_header.type_0 == OBU_FRAME {
                if got_sequence_header && reduced_still_picture_hdr != 0 {
                    found_keyframe = true;
                    break;
                }
                if data.is_empty() {
                    return Err(AOM_CODEC_CORRUPT_FRAME);
                }
                let mut cursor = BitCursor::new(data);
                let show_existing_frame = cursor.read_bit_padded();
                if show_existing_frame == 0 {
                    let frame_type = cursor.read_literal_padded(2) as u32;
                    if frame_type == KEY_FRAME {
                        found_keyframe = true;
                        break;
                    } else if frame_type == INTRA_ONLY_FRAME {
                        intra_only_flag = 1;
                    }
                }
            }

            data = &data[payload_size..];
            if data.is_empty() {
                break;
            }
            (obu_header, payload_size, bytes_read) = parse_obu_header_and_size(data, is_annexb)?;
        }

        if got_sequence_header && found_keyframe {
            si.is_kf = 1;
        }
        Ok(intra_only_flag)
    }

    pub(super) fn parse_annexb_temporal_unit(
        data: &[u8],
    ) -> Result<(usize, usize), aom_codec_err_t> {
        let Some((tu_size, len)) = aom_uleb_decode(data) else {
            return Err(AOM_CODEC_CORRUPT_FRAME);
        };
        let avail = data.len() - len;
        if tu_size > avail as u64 {
            return Err(AOM_CODEC_CORRUPT_FRAME);
        }
        Ok((len, tu_size as usize))
    }

    pub(super) fn parse_annexb_frame_size(data: &[u8]) -> Result<(usize, usize), aom_codec_err_t> {
        let Some((frame_size, len)) = aom_uleb_decode(data) else {
            return Err(AOM_CODEC_CORRUPT_FRAME);
        };
        let avail = data.len() - len;
        if frame_size > avail as u64 {
            return Err(AOM_CODEC_CORRUPT_FRAME);
        }
        Ok((len, frame_size as usize))
    }

    #[inline]
    pub(super) fn skip_zero_bytes(data: &[u8]) -> usize {
        data.iter().position(|&b| b != 0).unwrap_or(data.len())
    }

    #[inline]
    pub(super) const fn should_clear_resync(
        ctx_need_resync: i32,
        pbi_need_resync: i32,
        is_intra_only: bool,
    ) -> bool {
        ctx_need_resync == 1 && pbi_need_resync == 0 && is_intra_only
    }

    #[inline]
    pub(super) const fn even_dimension(d: u32) -> u32 {
        d.wrapping_add(1) & !1
    }

    pub(super) const fn grain_error_detail_bytes(grain_err: aom_codec_err_t) -> &'static [u8] {
        if grain_err == AOM_CODEC_MEM_ERROR {
            b"Failed to allocate film grain buffers\n\0"
        } else {
            b"Grain synthesis failed\n\0"
        }
    }

    pub(super) struct SingleTileCrop {
        pub(super) plane_offsets: [isize; MAX_MB_PLANE as usize],
        pub(super) display_dim: u32,
    }

    pub(super) fn validate_tile_plane_offsets(
        planes_non_null: [bool; MAX_MB_PLANE as usize],
        img_h: u32,
        y_chroma_shift: u32,
        strides: [i32; 3],
        offsets: [isize; MAX_MB_PLANE as usize],
        num_planes: i32,
        is_col: bool,
    ) {
        let count = if num_planes > 1 {
            MAX_MB_PLANE as usize
        } else {
            1
        };
        for p in 0..count {
            assert!(planes_non_null[p], "null image plane");
            let off = offsets[p];
            assert!(off >= 0, "negative tile plane offset");
            let h = if p > 0 {
                u64::from(img_h >> y_chroma_shift)
            } else {
                u64::from(img_h)
            };
            let stride = u64::try_from(strides[p]).expect("non-negative stride");
            let max_bytes = if is_col {
                stride
            } else {
                h.saturating_sub(1)
                    .checked_mul(stride)
                    .expect("plane byte size overflow")
            };
            assert!(
                (off as u64) <= max_bytes,
                "tile plane offset exceeds plane bytes"
            );
        }
    }

    pub(super) fn compute_single_tile_row_crop(
        dec_tile_row: i32,
        tile_rows: i32,
        tile_height: i32,
        mi_rows: i32,
        num_planes: i32,
        y_chroma_shift: u32,
        strides: [i32; 3],
    ) -> SingleTileCrop {
        let tile_row = dec_tile_row.min(tile_rows - 1);
        let mi_row = tile_row * tile_height;
        let mut plane_offsets = [0isize; MAX_MB_PLANE as usize];
        plane_offsets[0] = (mi_row * MI_SIZE * strides[0]) as isize;
        if num_planes > 1 {
            for plane in 1..MAX_MB_PLANE as usize {
                plane_offsets[plane] =
                    (mi_row * (MI_SIZE >> y_chroma_shift) * strides[plane]) as isize;
            }
        }
        let display_dim = (tile_height.min(mi_rows - mi_row) * MI_SIZE) as u32;
        SingleTileCrop {
            plane_offsets,
            display_dim,
        }
    }

    pub(super) fn compute_single_tile_col_crop(
        dec_tile_col: i32,
        tile_cols: i32,
        tile_width: i32,
        mi_cols: i32,
        num_planes: i32,
        x_chroma_shift: u32,
        is_hbd: bool,
    ) -> SingleTileCrop {
        let tile_col = dec_tile_col.min(tile_cols - 1);
        let mi_col = tile_col * tile_width;
        let sample_bytes = if is_hbd { 2 } else { 1 };
        let mut plane_offsets = [0isize; MAX_MB_PLANE as usize];
        plane_offsets[0] = (mi_col * MI_SIZE * sample_bytes) as isize;
        if num_planes > 1 {
            for plane in 1..MAX_MB_PLANE as usize {
                plane_offsets[plane] =
                    (mi_col * (MI_SIZE >> x_chroma_shift) * sample_bytes) as isize;
            }
        }
        let display_dim = (tile_width.min(mi_cols - mi_col) * MI_SIZE) as u32;
        SingleTileCrop {
            plane_offsets,
            display_dim,
        }
    }

    pub(super) const fn compute_frame_flags(
        frame_type: FRAME_TYPE,
        show_frame: i32,
        error_resilient_mode: bool,
    ) -> i32 {
        let mut flags = 0u32;
        match frame_type as u32 {
            KEY_FRAME => {
                flags |= AOM_FRAME_IS_KEY | AOM_FRAME_IS_INTRAONLY;
                if show_frame == 0 {
                    flags |= AOM_FRAME_IS_DELAYED_RANDOM_ACCESS_POINT;
                }
            }
            INTRA_ONLY_FRAME => {
                flags |= AOM_FRAME_IS_INTRAONLY;
            }
            S_FRAME => {
                flags |= AOM_FRAME_IS_SWITCH;
            }
            _ => {}
        }
        if error_resilient_mode {
            flags |= AOM_FRAME_IS_ERROR_RESILIENT;
        }
        flags as i32
    }

    pub(super) fn populate_tile_info(
        tiles: &CommonTileParams,
        num_tile_groups: i32,
        tile_info: &mut aom_tile_info,
    ) {
        let tile_rows = tiles.rows;
        let tile_cols = tiles.cols;
        if tiles.uniform_spacing != 0 {
            tile_info.tile_rows = 1 << tiles.log2_rows;
            tile_info.tile_columns = 1 << tiles.log2_cols;
        } else {
            tile_info.tile_rows = tile_rows;
            tile_info.tile_columns = tile_cols;
        }
        let max_cols = tile_info
            .tile_widths
            .len()
            .min(tiles.col_start_sb.len() - 1);
        for tile_col in 1..=(tile_cols.max(0) as usize).min(max_cols) {
            tile_info.tile_widths[tile_col - 1] =
                tiles.col_start_sb[tile_col] - tiles.col_start_sb[tile_col - 1];
        }
        let max_rows = tile_info
            .tile_heights
            .len()
            .min(tiles.row_start_sb.len() - 1);
        for tile_row in 1..=(tile_rows.max(0) as usize).min(max_rows) {
            tile_info.tile_heights[tile_row - 1] =
                tiles.row_start_sb[tile_row] - tiles.row_start_sb[tile_row - 1];
        }
        tile_info.num_tile_groups = num_tile_groups;
    }

    #[inline]
    pub(super) const fn superblock_size_ctrl(sb_size: BLOCK_SIZE) -> aom_superblock_size_t {
        if sb_size == BLOCK_128X128 {
            AOM_SUPERBLOCK_SIZE_128X128
        } else {
            AOM_SUPERBLOCK_SIZE_64X64
        }
    }

    #[inline]
    pub(super) const fn img_format_from_subsampling(
        subsampling_x: i32,
        subsampling_y: i32,
        use_highbitdepth: i32,
    ) -> aom_img_fmt_t {
        let mut fmt = if subsampling_x == 0 && subsampling_y == 0 {
            AOM_IMG_FMT_I444
        } else if subsampling_x == 1 && subsampling_y == 0 {
            AOM_IMG_FMT_I422
        } else if subsampling_x == 1 && subsampling_y == 1 {
            AOM_IMG_FMT_I420
        } else {
            AOM_IMG_FMT_NONE
        };
        if use_highbitdepth != 0 {
            fmt |= AOM_IMG_FMT_HIGHBITDEPTH as u32;
        }
        fmt
    }

    #[inline]
    pub(super) const fn pack_tile_size(tile_width_mi: i32, tile_height_mi: i32) -> u32 {
        ((tile_width_mi * MI_SIZE << 16) + tile_height_mi * MI_SIZE) as u32
    }

    #[inline]
    pub(super) const fn validate_byte_alignment(byte_alignment: i32) -> bool {
        const LEGACY_BYTE_ALIGNMENT: i32 = 0;
        const MIN_BYTE_ALIGNMENT: i32 = 32;
        const MAX_BYTE_ALIGNMENT: i32 = 1024;
        byte_alignment == LEGACY_BYTE_ALIGNMENT
            || (byte_alignment >= MIN_BYTE_ALIGNMENT
                && byte_alignment <= MAX_BYTE_ALIGNMENT
                && (byte_alignment & (byte_alignment - 1)) == 0)
    }

    #[inline]
    pub(super) const fn validate_tile_coords(row: i32, col: i32) -> Option<(usize, usize)> {
        if row >= 0 && row < MAX_TILE_ROWS && col >= 0 && col < MAX_TILE_COLS {
            Some((row as usize, col as usize))
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn mi_info_offset(
        mi_row: i32,
        mi_col: i32,
        mi_rows: i32,
        mi_cols: i32,
        mi_stride: i32,
    ) -> Option<usize> {
        if mi_row < 0 || mi_row >= mi_rows || mi_col < 0 || mi_col >= mi_cols || mi_stride < 0 {
            return None;
        }
        let off = i64::from(mi_row)
            .checked_mul(i64::from(mi_stride))?
            .checked_add(i64::from(mi_col))?;
        usize::try_from(off).ok()
    }

    pub(super) fn assert_img_has_no_metadata(img_has_meta: bool) {
        c_assert!(
            !img_has_meta,
            c"!img->metadata",
            c"upstream/aom/av1/av1_dx_iface.c",
            802,
            c"move_decoder_metadata_to_img"
        );
    }

    pub(super) fn get_last_ref_updates(pbi: &AV1Decoder, out: &mut i32) -> aom_codec_err_t {
        *out = pbi.common.current_frame.refresh_frame_flags;
        AOM_CODEC_OK
    }

    pub(super) fn get_base_q_idx(pbi: &AV1Decoder, out: &mut i32) -> aom_codec_err_t {
        *out = pbi.common.quant_params.base_qindex;
        AOM_CODEC_OK
    }

    pub(super) fn get_fwd_kf_value(pbi: &AV1Decoder, out: &mut i32) -> aom_codec_err_t {
        *out = pbi.is_fwd_kf_present;
        AOM_CODEC_OK
    }

    pub(super) fn get_altref_present(pbi: &AV1Decoder, out: &mut i32) -> aom_codec_err_t {
        *out = pbi.is_arf_frame_present;
        AOM_CODEC_OK
    }

    pub(super) fn get_show_existing_frame_flag(pbi: &AV1Decoder, out: &mut i32) -> aom_codec_err_t {
        *out = pbi.common.show_existing_frame;
        AOM_CODEC_OK
    }

    pub(super) fn get_show_frame_flag(pbi: &AV1Decoder, out: &mut i32) -> aom_codec_err_t {
        *out = pbi.common.show_frame;
        AOM_CODEC_OK
    }

    pub(super) fn get_order_hint(pbi: &AV1Decoder, out: &mut u32) -> aom_codec_err_t {
        *out = pbi.common.current_frame.order_hint;
        AOM_CODEC_OK
    }

    pub(super) fn get_bit_depth(pbi: &AV1Decoder, out: &mut u32) -> aom_codec_err_t {
        *out = pbi.seq_params.bit_depth;
        AOM_CODEC_OK
    }

    pub(super) fn get_tile_count(pbi: &AV1Decoder, out: &mut u32) -> aom_codec_err_t {
        *out = (pbi.tile_count_minus_1 + 1) as u32;
        AOM_CODEC_OK
    }

    pub(super) fn get_frame_flags(pbi: &AV1Decoder, out: &mut i32) -> aom_codec_err_t {
        *out = compute_frame_flags(
            pbi.common.current_frame.frame_type,
            pbi.common.show_frame,
            pbi.common.features.error_resilient_mode,
        );
        AOM_CODEC_OK
    }

    pub(super) fn get_sb_size(
        pbi: &AV1Decoder,
        out: &mut aom_superblock_size_t,
    ) -> aom_codec_err_t {
        *out = superblock_size_ctrl(pbi.seq_params.sb_size);
        AOM_CODEC_OK
    }

    pub(super) fn get_img_format(pbi: &AV1Decoder, out: &mut aom_img_fmt_t) -> aom_codec_err_t {
        *out = img_format_from_subsampling(
            pbi.seq_params.subsampling_x,
            pbi.seq_params.subsampling_y,
            pbi.seq_params.use_highbitdepth as i32,
        );
        AOM_CODEC_OK
    }

    pub(super) fn get_tile_info(pbi: &AV1Decoder, out: &mut aom_tile_info) -> aom_codec_err_t {
        populate_tile_info(&pbi.common.tiles, pbi.num_tile_groups, out);
        AOM_CODEC_OK
    }

    pub(super) fn get_screen_content_tools_info(
        pbi: &AV1Decoder,
        out: &mut aom_screen_content_tools_info,
    ) -> aom_codec_err_t {
        out.allow_screen_content_tools = pbi.common.features.allow_screen_content_tools as i32;
        out.allow_intrabc = pbi.common.features.allow_intrabc as i32;
        out.force_integer_mv = pbi.common.features.cur_frame_force_integer_mv as i32;
        AOM_CODEC_OK
    }

    pub(super) fn get_still_picture(
        pbi: &AV1Decoder,
        out: &mut aom_still_picture_info,
    ) -> aom_codec_err_t {
        out.is_still_picture = pbi.seq_params.still_picture as i32;
        out.is_reduced_still_picture_hdr = pbi.seq_params.reduced_still_picture_hdr as i32;
        AOM_CODEC_OK
    }

    pub(super) fn get_s_frame_info(
        pbi: &AV1Decoder,
        out: &mut aom_s_frame_info,
    ) -> aom_codec_err_t {
        out.is_s_frame = pbi.sframe_info.is_s_frame;
        out.is_s_frame_at_altref = pbi.sframe_info.is_s_frame_at_altref;
        AOM_CODEC_OK
    }

    pub(super) fn get_frame_size(pbi: &AV1Decoder, out: &mut [i32; 2]) -> aom_codec_err_t {
        *out = [pbi.common.width, pbi.common.height];
        AOM_CODEC_OK
    }

    pub(super) fn get_render_size(pbi: &AV1Decoder, out: &mut [i32; 2]) -> aom_codec_err_t {
        *out = [pbi.common.render_width, pbi.common.render_height];
        AOM_CODEC_OK
    }

    pub(super) fn get_frame_header_info(
        pbi: &AV1Decoder,
        out: &mut aom_tile_data,
    ) -> aom_codec_err_t {
        out.coded_tile_data_size = pbi.obu_size_hdr.size;
        out.coded_tile_data = pbi.obu_size_hdr.data.cast::<::core::ffi::c_void>();
        out.extra_size = pbi.frame_header_size;
        AOM_CODEC_OK
    }

    pub(super) fn get_tile_data(pbi: &AV1Decoder, out: &mut aom_tile_data) -> aom_codec_err_t {
        let Some((r, c)) = validate_tile_coords(pbi.dec_tile_row, pbi.dec_tile_col) else {
            return AOM_CODEC_ERROR;
        };
        let buf = &pbi.tile_buffers[r][c];
        out.coded_tile_data_size = buf.size;
        out.coded_tile_data = buf.data.cast::<::core::ffi::c_void>();
        AOM_CODEC_OK
    }

    pub(super) fn set_fb_fn_core(
        c: &mut aom_codec_alg_priv,
        cb_get: aom_get_frame_buffer_cb_fn_t,
        cb_release: aom_release_frame_buffer_cb_fn_t,
        cb_priv: *mut ::core::ffi::c_void,
    ) -> aom_codec_err_t {
        if cb_get.is_none() || cb_release.is_none() {
            return AOM_CODEC_INVALID_PARAM;
        }
        if !c.frame_worker.is_null() {
            return AOM_CODEC_ERROR;
        }
        c.get_ext_fb_cb = cb_get;
        c.release_ext_fb_cb = cb_release;
        c.ext_priv = cb_priv;
        AOM_CODEC_OK
    }

    pub(super) fn check_alloc_fb(
        fb: &aom_codec_frame_buffer_t,
        size: usize,
        res: i32,
    ) -> *mut ::core::ffi::c_void {
        if res < 0 || fb.data.is_null() || fb.size < size {
            ::core::ptr::null_mut()
        } else {
            fb.data.cast()
        }
    }

    pub(super) fn init_ctx_flow(
        ctx: &mut aom_codec_ctx_t,
        cfg: Option<&aom_codec_dec_cfg_t>,
        alloc_and_init: impl FnOnce(
            aom_codec_flags_t,
            Option<&aom_codec_dec_cfg_t>,
        ) -> (*mut aom_codec_priv_t, *const aom_codec_dec_cfg_t),
    ) -> aom_codec_err_t {
        if ctx.priv_0.is_null() {
            let (priv_0, dec_cfg) = alloc_and_init(ctx.init_flags, cfg);
            if priv_0.is_null() {
                return AOM_CODEC_MEM_ERROR;
            }
            ctx.priv_0 = priv_0;
            if cfg.is_some() {
                ctx.config.dec = dec_cfg;
            }
        }
        AOM_CODEC_OK
    }

    pub(super) fn get_frame_corrupted_core(
        pbi: &AV1Decoder,
        last_show_corrupted: Option<i32>,
        out: &mut i32,
    ) -> aom_codec_err_t {
        if pbi.seen_frame_header != 0 && pbi.num_output_frames == 0 {
            return AOM_CODEC_ERROR;
        }
        if let Some(v) = last_show_corrupted {
            *out = v;
        }
        AOM_CODEC_OK
    }

    pub(super) fn decoder_destroy_body(mut env: DxEnv<'_>) -> aom_codec_err_t {
        let st = env.read_state();
        let n_grain = st.num_grain_bufs.min(st.max_grain_bufs);
        if st.has_worker {
            env.op(DxOp::DestroyWorker);
        }
        if st.has_pool {
            for i in 0..n_grain {
                env.op(DxOp::ReleaseGrainFb(i));
            }
            env.op(DxOp::DestroyPool);
        }
        c_assert!(
            st.img_self_allocd == 0,
            c"!ctx->img.self_allocd",
            c"upstream/aom/av1/av1_dx_iface.c",
            155,
            c"decoder_destroy"
        );
        env.op(DxOp::FreeImgAndCtx);
        AOM_CODEC_OK
    }

    fn init_decoder_body(env: &mut DxEnv<'_>) -> aom_codec_err_t {
        env.op(DxOp::PrepareInitFields);
        let nbufs = (REF_FRAMES + 1 + INTER_REFS_PER_FRAME) as u8;
        match env.init_pool(nbufs) {
            0 => {}
            2 => {
                env.op(DxOp::SetStaticErrDetail(
                    c"Failed to allocate buffer pool mutex",
                ));
                return AOM_CODEC_MEM_ERROR;
            }
            _ => return AOM_CODEC_MEM_ERROR,
        }
        if !env.alloc_worker() {
            env.op(DxOp::DestroyPool);
            env.op(DxOp::SetStaticErrDetail(c"Failed to allocate frame_worker"));
            return AOM_CODEC_MEM_ERROR;
        }
        if !env.alloc_worker_data() {
            env.op(DxOp::DestroyWorker);
            env.op(DxOp::DestroyPool);
            env.op(DxOp::SetStaticErrDetail(
                c"Failed to allocate frame_worker_data",
            ));
            return AOM_CODEC_MEM_ERROR;
        }
        if !matches!(env.op(DxOp::CreateDecoder), DxOut::Bool(true)) {
            env.op(DxOp::DestroyWorker);
            env.op(DxOp::DestroyPool);
            env.op(DxOp::SetStaticErrDetail(
                c"Failed to allocate frame_worker_data->pbi",
            ));
            return AOM_CODEC_MEM_ERROR;
        }
        env.op(DxOp::SyncInitParamsToPbi);
        let has_ext_fb = env.read_state().has_ext_fb;
        env.op(DxOp::InitFrameBufferCallbacks(has_ext_fb));
        AOM_CODEC_OK
    }

    fn release_pending_outputs(env: &mut DxEnv<'_>) {
        let st = env.read_state();
        let n_grain = st.num_grain_bufs.min(st.max_grain_bufs);
        env.op(DxOp::LockPool(true));
        env.op(DxOp::ReleaseOutputFrames);
        env.op(DxOp::LockPool(false));
        for j in 0..n_grain {
            env.op(DxOp::ReleaseGrainFb(j));
        }
        env.op(DxOp::SetNumGrainBufs(0));
    }

    fn decode_one_body(
        env: &mut DxEnv<'_>,
        full_input: &[u8],
        pos: &mut usize,
        frame_size: usize,
    ) -> aom_codec_err_t {
        if env.read_state().si_h == 0 {
            if frame_size == 0 {
                return AOM_CODEC_INVALID_PARAM;
            }
            let Some(frame_bytes) = pos
                .checked_add(frame_size)
                .and_then(|end| full_input.get(*pos..end))
            else {
                return AOM_CODEC_INVALID_PARAM;
            };
            let DxOut::Err(peek_err) = env.op(DxOp::PeekSi(frame_bytes)) else {
                unreachable!();
            };
            if peek_err != AOM_CODEC_OK {
                return peek_err;
            }
        }
        env.op(DxOp::SyncDecodeParamsToPbi);
        let DxOut::ExecuteResult {
            new_pos,
            had_error,
            err_code,
            is_intra_only,
        } = env.op(DxOp::ExecuteFrameWorker {
            offset: *pos,
            size: frame_size,
        })
        else {
            unreachable!();
        };
        *pos = new_pos;
        if had_error {
            return err_code;
        }
        let st = env.read_state();
        if should_clear_resync(st.need_resync, st.pbi_need_resync, is_intra_only) {
            env.op(DxOp::SetNeedResync(0));
        }
        AOM_CODEC_OK
    }

    pub(super) fn decoder_decode_body(
        env: &mut DxEnv<'_>,
        data: Option<&[u8]>,
        raw_null: bool,
        raw_sz: usize,
    ) -> aom_codec_err_t {
        if env.read_state().has_worker {
            release_pending_outputs(env);
        }
        if raw_null && raw_sz == 0 {
            env.op(DxOp::SetFlushed(1));
            return AOM_CODEC_OK;
        }
        let Some(full_input) = data else {
            return AOM_CODEC_INVALID_PARAM;
        };
        if full_input.is_empty() {
            return AOM_CODEC_INVALID_PARAM;
        }
        env.op(DxOp::SetFlushed(0));
        if !env.read_state().has_worker {
            let res = init_decoder_body(env);
            if res != AOM_CODEC_OK {
                return res;
            }
        }
        let is_annexb = env.read_state().is_annexb;
        let (mut pos, end_pos) = if is_annexb {
            match parse_annexb_temporal_unit(full_input) {
                Ok((hdr_len, tu_size)) => (hdr_len, hdr_len + tu_size),
                Err(err) => return err,
            }
        } else {
            (0usize, full_input.len())
        };
        let mut res = AOM_CODEC_OK;
        while pos < end_pos {
            let frame_size = if is_annexb {
                match parse_annexb_frame_size(&full_input[pos..end_pos]) {
                    Ok((hdr_len, sz)) => {
                        pos += hdr_len;
                        sz
                    }
                    Err(err) => return err,
                }
            } else {
                end_pos - pos
            };
            res = decode_one_body(env, full_input, &mut pos, frame_size);
            if res != AOM_CODEC_OK {
                return res;
            }
            if pos < end_pos {
                pos += skip_zero_bytes(&full_input[pos..end_pos]);
            }
        }
        res
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) enum FrameResult {
        None,
        MainImg,
        GrainImg,
    }

    pub(super) fn decoder_get_frame_body(env: &mut DxEnv<'_>, index: &mut usize) -> FrameResult {
        if !env.read_state().has_worker {
            return FrameResult::None;
        }
        env.op(DxOp::ClearPbiError);
        let DxOut::SyncResult {
            ok,
            received_frame,
            is_intra_only,
        } = env.op(DxOp::SyncWorker)
        else {
            unreachable!();
        };
        if !ok {
            env.op(DxOp::SetNeedResync(1));
            return FrameResult::None;
        }
        if received_frame == 1 {
            let st = env.read_state();
            if should_clear_resync(st.need_resync, st.pbi_need_resync, is_intra_only) {
                env.op(DxOp::SetNeedResync(0));
            }
        }
        let DxOut::Bool(got_frame) = env.op(DxOp::FetchRawFrame(*index)) else {
            unreachable!();
        };
        if !got_frame {
            return FrameResult::None;
        }
        if env.read_state().need_resync != 0 {
            return FrameResult::None;
        }
        env.op(DxOp::PopulateMainImage);
        let st = env.read_state();
        if !st.ext_tile_debug && st.large_scale {
            *index = index.wrapping_add(1);
            env.op(DxOp::PopulateTileListImage);
            return FrameResult::MainImg;
        }
        let num_planes = st.num_planes;
        if st.ext_tile_debug && st.single_tile && st.dec_tile_row >= 0 {
            let DxOut::OptPair(dims) = env.op(DxOp::UniformTileSize) else {
                unreachable!();
            };
            let Some((_, tile_height)) = dims else {
                return FrameResult::None;
            };
            env.apply_single_tile_crop(false, tile_height, num_planes);
        }
        if st.ext_tile_debug && st.single_tile && st.dec_tile_col >= 0 {
            let DxOut::OptPair(dims) = env.op(DxOp::UniformTileSize) else {
                unreachable!();
            };
            let Some((tile_width, _)) = dims else {
                return FrameResult::None;
            };
            env.apply_single_tile_crop(true, tile_width, num_planes);
        }
        let DxOut::Bool(apply_grain) = env.op(DxOp::FinalizeMainImageAndCheckGrain) else {
            unreachable!();
        };
        let out = if !apply_grain {
            FrameResult::MainImg
        } else {
            let st = env.read_state();
            let grain_idx = st.num_grain_bufs;
            let w_even = even_dimension(st.img_d_w);
            let h_even = even_dimension(st.img_d_h);
            if grain_idx >= st.max_grain_bufs {
                env.op(DxOp::RecordGrainError(AOM_CODEC_MEM_ERROR));
                return FrameResult::None;
            }
            let DxOut::I32(status) = env.op(DxOp::SynthesizeFilmGrain {
                grain_idx,
                fmt: st.img_fmt,
                w_even,
                h_even,
            }) else {
                unreachable!();
            };
            if status < 0 {
                env.op(DxOp::RecordGrainError(AOM_CODEC_MEM_ERROR));
                return FrameResult::None;
            }
            if status != 0 {
                env.op(DxOp::ReleaseGrainFb(grain_idx));
                let err = if status == AOM_CODEC_MEM_ERROR as i32 {
                    AOM_CODEC_MEM_ERROR
                } else {
                    AOM_CODEC_CORRUPT_FRAME
                };
                env.op(DxOp::RecordGrainError(err));
                return FrameResult::None;
            }
            env.op(DxOp::SetNumGrainBufs(grain_idx + 1));
            FrameResult::GrainImg
        };
        *index = index.wrapping_add(1);
        out
    }
}

mod env {
    use super::core::{
        build_dx_state, empty_frame_buffer, grain_error_detail_bytes, init_fb_callbacks,
        is_intra_only_type, num_planes_of, peek_si_for_ctx, sync_init_params_to_pbi,
        uniform_tile_dims, PbiSnap,
    };
    use super::*;

    #[derive(Clone, Copy)]
    pub(super) struct DxState {
        pub img_self_allocd: i32,
        pub has_worker: bool,
        pub has_worker_data: bool,
        pub has_pbi: bool,
        pub has_pool: bool,
        pub pbi_pool_matches: bool,
        pub has_ext_fb: bool,
        pub num_grain_bufs: usize,
        pub max_grain_bufs: usize,
        pub si_h: u32,
        pub is_annexb: bool,
        pub need_resync: i32,
        pub pbi_need_resync: i32,
        pub ext_tile_debug: bool,
        pub large_scale: bool,
        pub single_tile: bool,
        pub dec_tile_row: i32,
        pub dec_tile_col: i32,
        pub tiles_rows: i32,
        pub tiles_cols: i32,
        pub mi_rows: i32,
        pub mi_cols: i32,
        pub num_planes: i32,
        pub img_h: u32,
        pub img_d_w: u32,
        pub img_d_h: u32,
        pub img_fmt: aom_img_fmt_t,
        pub img_x_chroma_shift: u32,
        pub img_y_chroma_shift: u32,
        pub img_stride: [i32; 3],
        pub img_planes_non_null: [bool; MAX_MB_PLANE as usize],
    }

    pub(super) enum DxOp<'b> {
        PrepareInitFields,
        SetStaticErrDetail(&'static ::core::ffi::CStr),
        SyncInitParamsToPbi,
        SyncDecodeParamsToPbi,
        SetNumGrainBufs(usize),
        SetFlushed(i32),
        SetNeedResync(i32),
        ClearPbiError,
        PeekSi(&'b [u8]),
        DestroyWorker,
        DestroyPool,
        FreeImgAndCtx,
        CreateDecoder,
        InitFrameBufferCallbacks(bool),
        LockPool(bool),
        ReleaseOutputFrames,
        ReleaseGrainFb(usize),
        ExecuteFrameWorker {
            offset: usize,
            size: usize,
        },
        SyncWorker,
        FetchRawFrame(usize),
        PopulateMainImage,
        PopulateTileListImage,
        UniformTileSize,
        FinalizeMainImageAndCheckGrain,
        RecordGrainError(aom_codec_err_t),
        SynthesizeFilmGrain {
            grain_idx: usize,
            fmt: aom_img_fmt_t,
            w_even: u32,
            h_even: u32,
        },
    }

    pub(super) enum DxOut {
        Unit,
        Bool(bool),
        I32(i32),
        Err(aom_codec_err_t),
        OptPair(Option<(i32, i32)>),
        ExecuteResult {
            new_pos: usize,
            had_error: bool,
            err_code: aom_codec_err_t,
            is_intra_only: bool,
        },
        SyncResult {
            ok: bool,
            received_frame: i32,
            is_intra_only: bool,
        },
    }

    struct DxCached {
        sd: *mut YV12_BUFFER_CONFIG,
        grain_params: *mut aom_film_grain_t,
        output_frame_buf: *mut RefCntBuffer,
    }

    impl DxCached {
        const EMPTY: Self = Self {
            sd: ptr::null_mut(),
            grain_params: ptr::null_mut(),
            output_frame_buf: ptr::null_mut(),
        };
    }

    struct DxFlags {
        pool_alive: bool,
        pool_locked: bool,
        main_img_populated: bool,
        tile_row_cropped: bool,
        tile_col_cropped: bool,
    }

    impl DxFlags {
        const fn new(pool_alive: bool) -> Self {
            Self {
                pool_alive,
                pool_locked: false,
                main_img_populated: false,
                tile_row_cropped: false,
                tile_col_cropped: false,
            }
        }
    }

    // SAFETY: caller guarantees `ctx` points to a valid `aom_codec_alg_priv`
    // whose `frame_worker` and `data1`, when non-null, are initialized.
    #[inline]
    pub(super) unsafe fn pbi_of_ctx(ctx: *mut aom_codec_alg_priv) -> Option<*mut AV1Decoder> {
        let w = (*ctx).frame_worker.as_ref()?;
        let fwd = w.data1.cast::<FrameWorkerData>().as_ref()?;
        (!fwd.pbi.is_null()).then_some(fwd.pbi)
    }

    pub(super) fn alloc_alg_priv(
        flags: aom_codec_flags_t,
        cfg: Option<&aom_codec_dec_cfg_t>,
    ) -> (*mut aom_codec_priv_t, *const aom_codec_dec_cfg_t) {
        let p = aom_calloc(1, size_of::<aom_codec_alg_priv>()).cast::<aom_codec_alg_priv>();
        if p.is_null() {
            return (ptr::null_mut(), ptr::null());
        }
        // SAFETY: `p` is a freshly allocated, exclusively owned `aom_codec_alg_priv`.
        unsafe {
            super::core::init_alg_priv_defaults(&mut *p, flags, cfg);
            (p.cast(), &raw const (*p).cfg)
        }
    }

    pub(super) struct DxEnv<'a> {
        ctx: *mut aom_codec_alg_priv,
        data: *const u8,
        data_sz: usize,
        user_priv: *mut c_void,
        cached: DxCached,
        flags: DxFlags,
        _m: ::core::marker::PhantomData<&'a mut aom_codec_alg_priv>,
    }

    impl<'a> DxEnv<'a> {
        // SAFETY: `ctx` must be non-null and point to a valid, exclusively
        // owned `aom_codec_alg_priv` for `'a`, and when `data` is non-null and
        // `data_sz > 0`, `data[..data_sz]` must be readable for `'a`.
        #[inline]
        pub(super) unsafe fn new(
            ctx: *mut aom_codec_alg_priv,
            data: *const u8,
            data_sz: usize,
            user_priv: *mut c_void,
        ) -> Self {
            assert!(!ctx.is_null());
            let (cached, flags) = (DxCached::EMPTY, DxFlags::new(!(*ctx).buffer_pool.is_null()));
            let _m = ::core::marker::PhantomData;
            Self {
                ctx,
                data,
                data_sz,
                user_priv,
                cached,
                flags,
                _m,
            }
        }

        pub(super) fn read_state(&self) -> DxState {
            assert!(!self.ctx.is_null());
            // SAFETY: `self.ctx` is live for `'a`; optional `pbi` is checked
            // via `pbi_of_ctx`, only scalar fields are copied via raw pointers
            // without forming `&AV1Decoder`, and no raw borrow leaves this block.
            let (c, has_wd, pbi) = unsafe {
                let c = &*self.ctx;
                let has_wd = !c.frame_worker.is_null() && !(*c.frame_worker).data1.is_null();
                let pbi = pbi_of_ctx(self.ctx).map(|p| {
                    let (tl, mp) = (&(*p).common.tiles, &(*p).common.mi_params);
                    PbiSnap {
                        need_resync: (*p).need_resync,
                        ext_tile_debug: (*p).ext_tile_debug != 0,
                        large_scale: tl.large_scale != 0,
                        single_tile: tl.single_tile_decoding != 0,
                        dec_tile_row: (*p).dec_tile_row,
                        dec_tile_col: (*p).dec_tile_col,
                        tiles_rows: tl.rows,
                        tiles_cols: tl.cols,
                        mi_rows: mp.mi_rows,
                        mi_cols: mp.mi_cols,
                        num_planes: num_planes_of((*p).seq_params.monochrome),
                        pool_matches: (*p).common.buffer_pool == c.buffer_pool,
                    }
                });
                (c, has_wd, pbi)
            };
            build_dx_state(c, has_wd, pbi, self.flags.pool_alive)
        }

        pub(super) fn init_pool(&mut self, n: u8) -> i32 {
            let st = self.read_state();
            assert!(!self.ctx.is_null() && n > 0 && !self.flags.pool_alive && !st.has_pool);
            assert!(!st.has_pbi, "cannot initialize pool while decoder exists");
            let p = aom_calloc(1, size_of::<BufferPool>()).cast::<BufferPool>();
            if p.is_null() {
                return 1;
            }
            let fbs = aom_calloc(usize::from(n), size_of::<RefCntBuffer>()).cast::<RefCntBuffer>();
            // SAFETY: `self.ctx` is valid, `buffer_pool` was verified null
            // above, and `p`/`fbs` are freshly allocated via `aom_calloc` with
            // rollback on failure.
            let err = unsafe {
                if fbs.is_null() {
                    aom_free(p.cast());
                    1
                } else if crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
                    &raw mut (*p).pool_mutex,
                    ptr::null::<pthread_mutexattr_t>(),
                )) != 0
                {
                    (aom_free(fbs.cast()), aom_free(p.cast()));
                    2
                } else {
                    (
                        (*p).num_frame_bufs,
                        (*p).frame_bufs,
                        (*self.ctx).buffer_pool,
                    ) = (n, fbs, p);
                    0
                }
            };
            if err == 0 {
                self.flags.pool_alive = true;
            }
            err
        }

        pub(super) fn alloc_worker(&mut self) -> bool {
            assert!(!self.ctx.is_null() && !self.read_state().has_worker);
            let w = aom_malloc(size_of::<AVxWorker>()).cast::<AVxWorker>();
            if w.is_null() {
                return false;
            }
            let iface = aom_get_worker_interface();
            // SAFETY: `self.ctx` is valid, `frame_worker` was verified null
            // above, and `w` is a fresh `AVxWorker` initialized via `iface.init`.
            unsafe {
                ((*iface).init).expect("non-null")(w);
                ((*w).thread_name, (*self.ctx).frame_worker) = (c"aom frameworker".as_ptr(), w);
            }
            true
        }

        pub(super) fn alloc_worker_data(&mut self) -> bool {
            let st = self.read_state();
            assert!(!self.ctx.is_null() && st.has_worker && !st.has_worker_data);
            let data = aom_memalign(32, size_of::<FrameWorkerData>());
            if data.is_null() {
                return false;
            }
            // SAFETY: `frame_worker` is non-null with null `data1`; `data` is freshly allocated.
            unsafe {
                ptr::write_bytes(data.cast::<u8>(), 0, size_of::<FrameWorkerData>());
                (*(*self.ctx).frame_worker).data1 = data;
            }
            true
        }

        pub(super) fn apply_single_tile_crop(
            &mut self,
            is_col: bool,
            tile_dim: i32,
            num_planes: i32,
        ) {
            assert!(!self.ctx.is_null() && self.flags.main_img_populated && tile_dim > 0);
            if is_col {
                assert!(!self.flags.tile_col_cropped);
                self.flags.tile_col_cropped = true;
            } else {
                assert!(!self.flags.tile_row_cropped);
                self.flags.tile_row_cropped = true;
            }
            let st = self.read_state();
            let crop = if is_col {
                super::core::compute_single_tile_col_crop(
                    st.dec_tile_col,
                    st.tiles_cols,
                    tile_dim,
                    st.mi_cols,
                    num_planes,
                    st.img_x_chroma_shift,
                    st.img_fmt & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0,
                )
            } else {
                super::core::compute_single_tile_row_crop(
                    st.dec_tile_row,
                    st.tiles_rows,
                    tile_dim,
                    st.mi_rows,
                    num_planes,
                    st.img_y_chroma_shift,
                    st.img_stride,
                )
            };
            super::core::validate_tile_plane_offsets(
                st.img_planes_non_null,
                st.img_h,
                st.img_y_chroma_shift,
                st.img_stride,
                crop.plane_offsets,
                num_planes,
                is_col,
            );
            let n = if num_planes > 1 {
                MAX_MB_PLANE as usize
            } else {
                1
            };
            // SAFETY: `self.ctx` is valid, `img.planes[..n]` were verified
            // non-null, and every offset was validated against `img` bounds
            // above (with each axis cropped at most once per populated frame).
            unsafe {
                let img = &mut (*self.ctx).img;
                for p in 0..n {
                    img.planes[p] = img.planes[p].offset(crop.plane_offsets[p]);
                }
                *(if is_col { &mut img.d_w } else { &mut img.d_h }) = crop.display_dim;
            }
        }

        #[inline]
        fn clear_cached_frame(&mut self) {
            self.cached = DxCached::EMPTY;
            self.flags.main_img_populated = false;
            self.flags.tile_row_cropped = false;
            self.flags.tile_col_cropped = false;
        }

        pub(super) fn op(&mut self, op: DxOp<'_>) -> DxOut {
            use DxOp as O;
            use DxOut as R;
            assert!(!self.ctx.is_null());
            match &op {
                O::ExecuteFrameWorker { offset, size } => {
                    assert!(self.flags.pool_alive, "pool must be alive");
                    assert!(
                        self.read_state().pbi_pool_matches,
                        "decoder buffer_pool must match context buffer_pool"
                    );
                    assert!(
                        !self.data.is_null()
                            && offset.checked_add(*size).is_some_and(|e| e <= self.data_sz)
                    );
                    self.clear_cached_frame();
                }
                O::CreateDecoder | O::InitFrameBufferCallbacks(_) | O::SyncWorker => {
                    assert!(self.flags.pool_alive, "pool must be alive");
                }
                O::DestroyWorker => self.clear_cached_frame(),
                O::DestroyPool | O::FreeImgAndCtx => {
                    assert!(!self.flags.pool_locked, "pool must not be locked");
                    self.flags.pool_alive = false;
                    self.clear_cached_frame();
                }
                O::LockPool(true) => {
                    assert!(self.flags.pool_alive, "pool must be alive");
                    assert!(!self.flags.pool_locked, "pool must not already be locked");
                    self.flags.pool_locked = true;
                }
                O::LockPool(false) => {
                    assert!(self.flags.pool_alive, "pool must be alive");
                    assert!(self.flags.pool_locked, "pool must be locked");
                    self.flags.pool_locked = false;
                }
                O::ReleaseOutputFrames => {
                    assert!(self.flags.pool_alive, "pool must be alive");
                    assert!(self.flags.pool_locked, "pool must be locked");
                    self.clear_cached_frame();
                }
                O::ReleaseGrainFb(j) => {
                    assert!(self.flags.pool_alive, "pool must be alive");
                    assert!(*j < MAX_NUM_SPATIAL_LAYERS as usize);
                }
                O::SetNumGrainBufs(n) => assert!(*n <= MAX_NUM_SPATIAL_LAYERS as usize),
                O::FetchRawFrame(j) => {
                    assert!(self.flags.pool_alive, "pool must be alive");
                    if *j >= MAX_NUM_SPATIAL_LAYERS as usize {
                        return R::Bool(false);
                    }
                }
                O::SynthesizeFilmGrain {
                    grain_idx,
                    fmt,
                    w_even,
                    h_even,
                } => {
                    assert!(self.flags.pool_alive, "pool must be alive");
                    let st = self.read_state();
                    assert!(
                        *w_even > 0
                            && *h_even > 0
                            && *fmt == st.img_fmt
                            && *w_even == super::core::even_dimension(st.img_d_w)
                            && *h_even == super::core::even_dimension(st.img_d_h),
                        "grain synthesis format/dimensions must match context image"
                    );
                    assert!(
                        self.flags.main_img_populated
                            && *grain_idx < MAX_NUM_SPATIAL_LAYERS as usize
                            && !self.cached.grain_params.is_null()
                            && st.has_pool
                            && st.img_planes_non_null[0],
                        "main image must be populated and grain_idx in bounds"
                    );
                }
                O::PopulateMainImage => {
                    assert!(self.flags.pool_alive, "pool must be alive");
                    assert!(!self.cached.sd.is_null(), "frame must be fetched");
                    self.flags.main_img_populated = true;
                    self.flags.tile_row_cropped = false;
                    self.flags.tile_col_cropped = false;
                }
                O::FinalizeMainImageAndCheckGrain => {
                    assert!(self.flags.pool_alive, "pool must be alive");
                    assert!(
                        !self.cached.output_frame_buf.is_null()
                            && !self.cached.grain_params.is_null(),
                        "frame must be fetched"
                    );
                }
                O::PopulateTileListImage => {
                    self.flags.main_img_populated = false;
                    self.flags.tile_row_cropped = false;
                    self.flags.tile_col_cropped = false;
                }
                _ => {}
            }
            use super::core::{apply_dx_core, DxCoreOp as CO};
            enum RawDx<'b> {
                Core(CO<'b>, bool),
                DestroyWorker,
                DestroyPool,
                FreeImgAndCtx,
                CreateDecoder,
                InitFb(bool),
                LockPool(bool),
                ReleaseOutputFrames,
                ReleaseGrainFb(usize),
                ExecWorker(usize, usize),
                SyncWorker,
                FetchRawFrame(usize),
                PopImg(bool),
                FinalizeMain,
                RecordGrainErr(aom_codec_err_t),
                SynthGrain(usize, aom_img_fmt_t, u32, u32),
            }
            let raw = match op {
                O::PrepareInitFields => RawDx::Core(CO::PrepareInitFields, false),
                O::SetStaticErrDetail(m) => RawDx::Core(CO::SetStaticErrDetail(m), false),
                O::SyncInitParamsToPbi => RawDx::Core(CO::SyncInitParamsToPbi, true),
                O::SyncDecodeParamsToPbi => RawDx::Core(CO::SyncDecodeParamsToPbi, true),
                O::SetNumGrainBufs(n) => RawDx::Core(CO::SetNumGrainBufs(n), false),
                O::SetFlushed(v) => RawDx::Core(CO::SetFlushed(v), false),
                O::SetNeedResync(v) => RawDx::Core(CO::SetNeedResync(v), false),
                O::ClearPbiError => RawDx::Core(CO::ClearPbiError, true),
                O::PeekSi(b) => RawDx::Core(CO::PeekSi(b), false),
                O::UniformTileSize => RawDx::Core(CO::UniformTileSize, true),
                O::DestroyWorker => RawDx::DestroyWorker,
                O::DestroyPool => RawDx::DestroyPool,
                O::FreeImgAndCtx => RawDx::FreeImgAndCtx,
                O::CreateDecoder => RawDx::CreateDecoder,
                O::InitFrameBufferCallbacks(ext) => RawDx::InitFb(ext),
                O::LockPool(lk) => RawDx::LockPool(lk),
                O::ReleaseOutputFrames => RawDx::ReleaseOutputFrames,
                O::ReleaseGrainFb(j) => RawDx::ReleaseGrainFb(j),
                O::ExecuteFrameWorker { offset, size } => RawDx::ExecWorker(offset, size),
                O::SyncWorker => RawDx::SyncWorker,
                O::FetchRawFrame(j) => RawDx::FetchRawFrame(j),
                O::PopulateMainImage => RawDx::PopImg(true),
                O::PopulateTileListImage => RawDx::PopImg(false),
                O::FinalizeMainImageAndCheckGrain => RawDx::FinalizeMain,
                O::RecordGrainError(e) => RawDx::RecordGrainErr(e),
                O::SynthesizeFilmGrain { grain_idx, fmt, w_even, h_even } => {
                    RawDx::SynthGrain(grain_idx, fmt, w_even, h_even)
                }
            };
            const POOL_LOCK: [unsafe extern "C-unwind" fn(*mut BufferPool); 2] =
                [unlock_buffer_pool, lock_buffer_pool];
            let (c, wi) = (self.ctx, aom_get_worker_interface());
            let grain_msg = match raw {
                RawDx::RecordGrainErr(err) => grain_error_detail_bytes(err),
                _ => &[],
            };
            let get_def: aom_get_frame_buffer_cb_fn_t = Some(av1_get_frame_buffer);
            let rel_def: aom_release_frame_buffer_cb_fn_t = Some(av1_release_frame_buffer);
            let alloc_cb: aom_alloc_img_data_cb_fn_t = Some(alloc_with_get_frame_buffer_cb);
            let init_fb_err = c"Failed to initialize internal frame buffers".as_ptr();
            let g_fbs = c
                .wrapping_byte_add(::core::mem::offset_of!(aom_codec_alg_priv, grain_image_frame_buffers))
                .cast::<aom_codec_frame_buffer_t>();
            let img_p = c
                .wrapping_byte_add(::core::mem::offset_of!(aom_codec_alg_priv, img))
                .cast::<aom_image_t>();
            let gimg_p = c
                .wrapping_byte_add(::core::mem::offset_of!(aom_codec_alg_priv, image_with_grain))
                .cast::<aom_image_t>();
            // SAFETY: `DxEnv::new` guarantees `self.ctx` and input range are
            // valid; pool lifetime, lock state, indices, and offsets were
            // validated above; self-pointers on `pbi` are re-derived right after
            // `apply_dx_core`; and no whole-struct borrow crosses FFI or worker calls.
            unsafe {
                match raw {
                    RawDx::Core(co, need_pbi) => {
                        let p = need_pbi.then(|| pbi_of_ctx(c).expect("pbi"));
                        let tr = p.is_some_and(|p| (*c).base.err_detail == (&raw const (*p).error.detail).cast());
                        let out = apply_dx_core(&mut *c, p.map(|p| &mut *p), co);
                        if let Some(p) = p {
                            ((*p).common.seq_params, (*p).common.error) = (&raw mut (*p).seq_params, &raw mut (*p).error);
                            if !(*p).thread_data.is_null() { (*(*p).thread_data).td = &raw mut (*p).td; }
                            if tr { (*c).base.err_detail = (&raw mut (*p).error.detail).cast::<c_char>().cast_const(); }
                        }
                        out
                    }
                    RawDx::DestroyWorker => {
                        if !(*c).frame_worker.is_null() {
                            ((*wi).end).unwrap()((*c).frame_worker);
                            if let Some(p) = pbi_of_ctx(c) {
                                let cm = &raw mut (*p).common;
                                aom_free((*cm).tpl_mvs.cast());
                                (*cm).tpl_mvs = ptr::null_mut();
                                av1_remove_common(cm);
                                av1_free_cdef_buffers(cm, &raw mut (*p).cdef_worker, &raw mut (*p).cdef_sync);
                                av1_free_cdef_sync(&raw mut (*p).cdef_sync);
                                av1_free_restoration_buffers(cm);
                                av1_decoder_remove(p);
                            }
                            aom_free((*(*c).frame_worker).data1);
                            aom_free((*c).frame_worker.cast());
                            (*c).frame_worker = ptr::null_mut();
                        }
                        R::Unit
                    }
                    RawDx::DestroyPool => {
                        if let Some(p) = (*c).buffer_pool.as_mut() {
                            av1_free_ref_frame_buffers(p);
                            av1_free_internal_frame_buffers(&raw mut p.int_frame_buffers);
                            crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(&raw mut p.pool_mutex));
                            aom_free((p as *mut BufferPool).cast());
                            (*c).buffer_pool = ptr::null_mut();
                        }
                        R::Unit
                    }
                    RawDx::FreeImgAndCtx => {
                        aom_img_free(img_p);
                        aom_free(c.cast());
                        self.ctx = ptr::null_mut();
                        R::Unit
                    }
                    RawDx::CreateDecoder => {
                        let (w, pool) = ((*c).frame_worker, (*c).buffer_pool);
                        assert!(!w.is_null() && !(*w).data1.is_null() && !pool.is_null());
                        let fwd = (*w).data1.cast::<FrameWorkerData>();
                        assert!((*fwd).pbi.is_null());
                        let pbi = av1_decoder_create(pool);
                        if !pbi.is_null() {
                            ((*fwd).pbi, (*w).hook) = (pbi, Some(frame_worker_hook as _));
                        }
                        R::Bool(!pbi.is_null())
                    }
                    RawDx::InitFb(ext) => {
                        let (pbi, pool) = (pbi_of_ctx(c).expect("pbi"), (*c).buffer_pool.as_mut().expect("pool"));
                        if init_fb_callbacks(pool, ext, (*c).get_ext_fb_cb, (*c).release_ext_fb_cb, (*c).ext_priv, get_def, rel_def) {
                            let ib = &raw mut pool.int_frame_buffers;
                            if av1_alloc_internal_frame_buffers(ib) != 0 {
                                aom_internal_error(&raw mut (*pbi).error, AOM_CODEC_MEM_ERROR, init_fb_err);
                            }
                            pool.cb_priv = ib.cast();
                        }
                        R::Unit
                    }
                    RawDx::LockPool(lk) => {
                        assert!(!(*c).buffer_pool.is_null());
                        POOL_LOCK[usize::from(lk)]((*c).buffer_pool);
                        R::Unit
                    }
                    RawDx::ReleaseOutputFrames => {
                        let (pbi, pool) = (pbi_of_ctx(c).expect("pbi"), (*c).buffer_pool);
                        assert!(!pool.is_null());
                        for j in 0..(*pbi).num_output_frames.min(MAX_NUM_SPATIAL_LAYERS as usize) {
                            decrease_ref_count((*pbi).output_frames[j], pool);
                            (*pbi).output_frames[j] = ptr::null_mut();
                        }
                        (*pbi).num_output_frames = 0;
                        R::Unit
                    }
                    RawDx::ReleaseGrainFb(j) => {
                        let (p, fb) = ((*c).buffer_pool.as_mut().expect("pool"), g_fbs.add(j));
                        (p.release_fb_cb).unwrap()(p.cb_priv, fb);
                        *fb = empty_frame_buffer();
                        R::Unit
                    }
                    RawDx::ExecWorker(off, sz) => {
                        let (pbi, w) = (pbi_of_ctx(c).expect("pbi"), (*c).frame_worker);
                        let fwd = (*w).data1.cast::<FrameWorkerData>();
                        ((*fwd).data, (*fwd).data_size, (*fwd).user_priv) = (self.data.add(off), sz, self.user_priv);
                        ((*fwd).received_frame, (*w).had_error) = (1, 0);
                        ((*wi).execute).unwrap()(w);
                        let np = if (*fwd).data_end >= self.data { (*fwd).data_end.offset_from(self.data) as usize } else { off };
                        let he = (*w).had_error != 0;
                        let ec = if he { update_error_state(c, &raw mut (*pbi).error) } else { AOM_CODEC_OK };
                        let io = !he && is_intra_only_type((*pbi).common.current_frame.frame_type);
                        R::ExecuteResult { new_pos: np, had_error: he, err_code: ec, is_intra_only: io }
                    }
                    RawDx::SyncWorker => {
                        let (pbi, w) = (pbi_of_ctx(c).expect("pbi"), (*c).frame_worker);
                        let (fwd, ok) = ((*w).data1.cast::<FrameWorkerData>(), ((*wi).sync).unwrap()(w) != 0);
                        let rf = (*fwd).received_frame;
                        if !ok || rf == 1 {
                            (*fwd).received_frame = 0;
                        }
                        let io = ok && rf == 1 && is_intra_only_type((*pbi).common.current_frame.frame_type);
                        R::SyncResult { ok, received_frame: rf, is_intra_only: io }
                    }
                    RawDx::FetchRawFrame(idx) => {
                        let (pbi, mut sd, mut gp) = (pbi_of_ctx(c).expect("pbi"), ptr::null_mut(), ptr::null_mut());
                        let ok = av1_get_raw_frame(pbi, idx, &raw mut sd, &raw mut gp) == 0;
                        if ok {
                            let of = (*pbi).output_frames[idx];
                            (self.cached.sd, self.cached.grain_params) = (sd, gp);
                            (self.cached.output_frame_buf, (*c).last_show_frame) = (of, of);
                        }
                        R::Bool(ok)
                    }
                    RawDx::PopImg(main) => {
                        let pbi = pbi_of_ctx(c).expect("pbi");
                        aom_img_remove_metadata(img_p);
                        let (src, up) = if main {
                            (self.cached.sd, (*(*(*c).frame_worker).data1.cast::<FrameWorkerData>()).user_priv)
                        } else {
                            (&raw mut (*pbi).tile_list_outbuf, ptr::null_mut())
                        };
                        yuvconfig2image(img_p, src, up);
                        if !(*pbi).metadata.is_null() {
                            super::core::assert_img_has_no_metadata(!(*img_p).metadata.is_null());
                            ((*img_p).metadata, (*pbi).metadata) = ((*pbi).metadata, ptr::null_mut());
                        }
                        R::Unit
                    }
                    RawDx::FinalizeMain => {
                        let (pbi, fb, gp) = (pbi_of_ctx(c).expect("pbi"), self.cached.output_frame_buf, self.cached.grain_params);
                        ((*c).img.fb_priv, (*c).img.temporal_id, (*c).img.spatial_id) = ((*fb).raw_frame_buffer.priv_0, (*fb).temporal_id, (*fb).spatial_id);
                        if (*pbi).skip_film_grain != 0 {
                            (*gp).apply_grain = 0;
                        }
                        R::Bool((*gp).apply_grain != 0)
                    }
                    RawDx::RecordGrainErr(err) => {
                        let pbi = pbi_of_ctx(c).expect("pbi");
                        ((*pbi).error.error_code, (*pbi).error.has_detail) = (err, 1);
                        ptr::copy_nonoverlapping(grain_msg.as_ptr().cast::<c_char>(), (&raw mut (*pbi).error.detail).cast::<c_char>(), grain_msg.len());
                        R::Unit
                    }
                    RawDx::SynthGrain(gi, fmt, w, h) => {
                        let fb = g_fbs.add(gi);
                        let mut par = AllocCbParam { pool: (*c).buffer_pool, fb };
                        if aom_img_alloc_with_cb(gimg_p, fmt, w, h, 16, alloc_cb, (&raw mut par).cast()).is_null() {
                            return R::I32(-1);
                        }
                        ((*gimg_p).user_priv, (*gimg_p).fb_priv) = ((*c).img.user_priv, (*fb).priv_0);
                        R::I32(av1_add_film_grain(self.cached.grain_params, img_p, gimg_p))
                    }
                }
            }
        }
    }

    // SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv`
    // and `arg` is null or points to the type matching `kind` (`*mut av1_ref_frame_t`
    // for 0..=2, `*mut aom_image_t` for 3..=4).
    pub(super) unsafe fn ctrl_frame_op(
        ctx: *mut aom_codec_alg_priv,
        kind: u8,
        arg: *mut c_void,
    ) -> aom_codec_err_t {
        if arg.is_null() {
            return AOM_CODEC_INVALID_PARAM;
        }
        let Some(pbi) = pbi_of_ctx(ctx) else {
            return AOM_CODEC_ERROR;
        };
        let mut sd = super::core::empty_dec_yv12();
        match kind {
            0 | 1 => {
                let f = arg.cast::<av1_ref_frame_t>();
                image2yuvconfig(&raw const (*f).img, &raw mut sd);
                if kind == 1 {
                    return av1_copy_reference_dec(pbi, (*f).idx, &raw mut sd);
                }
                let err = (*pbi).common.error;
                let ok = crate::jump::scope((&raw mut (*err).jmp).cast(), || {
                    (*err).setjmp = 1;
                    av1_set_reference_dec(
                        &raw mut (*pbi).common,
                        (*f).idx,
                        (*f).use_external_ref,
                        &raw mut sd,
                    );
                });
                (*err).setjmp = 0;
                if ok.is_some() {
                    AOM_CODEC_OK
                } else {
                    (*err).error_code
                }
            }
            2 => {
                let f = arg.cast::<av1_ref_frame_t>();
                let fb = get_ref_frame(&raw mut (*pbi).common, (*f).idx);
                if fb.is_null() {
                    return AOM_CODEC_ERROR;
                }
                yuvconfig2image(&raw mut (*f).img, fb, ptr::null_mut());
                AOM_CODEC_OK
            }
            _ => {
                let img = arg.cast::<aom_image_t>();
                if av1_get_frame_to_show(pbi, &raw mut sd) != 0 {
                    return AOM_CODEC_ERROR;
                }
                if kind == 3 {
                    yuvconfig2image(img, &raw const sd, ptr::null_mut());
                    AOM_CODEC_OK
                } else {
                    let mut dst = super::core::empty_dec_yv12();
                    image2yuvconfig(img, &raw mut dst);
                    av1_copy_new_frame_dec(&raw mut (*pbi).common, &raw mut sd, &raw mut dst)
                }
            }
        }
    }

    // SAFETY: caller guarantees `ctx` and `error` point to live structs, and
    // `error` outlives any read of `(*ctx).base.err_detail`.
    pub(super) unsafe fn update_error_state(
        ctx: *mut aom_codec_alg_priv,
        error: *mut aom_internal_error_info,
    ) -> aom_codec_err_t {
        let code = (*error).error_code;
        if code != AOM_CODEC_OK {
            // Derive via `&raw mut` so subsequent raw writes to `error.detail`
            // keep Stacked/Tree Borrows provenance valid.
            (*ctx).base.err_detail = if (*error).has_detail != 0 {
                (&raw mut (*error).detail).cast::<c_char>().cast_const()
            } else {
                ptr::null()
            };
        }
        code
    }
}

// SAFETY: caller guarantees `ctx` points to a valid `aom_codec_ctx_t` whose
// `config.dec`, if non-null, points to a valid `aom_codec_dec_cfg_t`.
unsafe extern "C-unwind" fn decoder_init(ctx: *mut aom_codec_ctx_t) -> aom_codec_err_t {
    core::init_ctx_flow(&mut *ctx, (*ctx).config.dec.as_ref(), env::alloc_alg_priv)
}

// SAFETY: caller guarantees `ctx` is an exclusively owned `aom_codec_alg_priv`
// allocated by `decoder_init`.
unsafe extern "C-unwind" fn decoder_destroy(ctx: *mut aom_codec_alg_priv_t) -> aom_codec_err_t {
    core::decoder_destroy_body(env::DxEnv::new(ctx.cast(), ptr::null(), 0, ptr::null_mut()))
}

// SAFETY: caller guarantees `data` points to `data_sz` readable bytes when
// `data_sz > 0`, and `si` points to a valid initialized `aom_codec_stream_info_t`.
unsafe extern "C-unwind" fn decoder_peek_si(
    data: *const u8,
    data_sz: usize,
    si: *mut aom_codec_stream_info_t,
) -> aom_codec_err_t {
    if data.is_null() || data_sz == 0 || si.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    core::peek_stream_info(slice::from_raw_parts(data, data_sz), &mut *si)
        .map_or_else(|e| e, |_| AOM_CODEC_OK)
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `si` is valid for writes.
unsafe extern "C-unwind" fn decoder_get_si(
    ctx: *mut aom_codec_alg_priv_t,
    si: *mut aom_codec_stream_info_t,
) -> aom_codec_err_t {
    *si = (*ctx.cast::<aom_codec_alg_priv>()).si;
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `arg1` points to a valid `FrameWorkerData` whose
// `pbi` is initialized and `data[..data_size]` is readable.
unsafe extern "C-unwind" fn frame_worker_hook(arg1: *mut c_void, _arg2: *mut c_void) -> i32 {
    let fwd = arg1.cast::<FrameWorkerData>();
    let mut data = (*fwd).data;
    let res = av1_receive_compressed_data((*fwd).pbi, (*fwd).data_size, &raw mut data);
    (*fwd).data_end = data;
    if res != 0 {
        (*(*fwd).pbi).need_resync = 1;
    }
    i32::from(res == 0)
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// when `data` is non-null with `data_sz > 0`, `data[..data_sz]` is readable.
unsafe extern "C-unwind" fn decoder_decode(
    ctx: *mut aom_codec_alg_priv_t,
    data: *const u8,
    data_sz: usize,
    user_priv: *mut c_void,
) -> aom_codec_err_t {
    let mut env = env::DxEnv::new(ctx.cast(), data, data_sz, user_priv);
    let input = (!data.is_null() && data_sz > 0).then(|| slice::from_raw_parts(data, data_sz));
    core::decoder_decode_body(&mut env, input, data.is_null(), data_sz)
}

// SAFETY: caller guarantees `priv_0` points to a valid `AllocCbParam` with
// live `pool` and `fb` pointers.
unsafe extern "C-unwind" fn alloc_with_get_frame_buffer_cb(
    priv_0: *mut c_void,
    size: usize,
) -> *mut c_void {
    let p = &*priv_0.cast::<AllocCbParam>();
    let res = ((*p.pool).get_fb_cb).expect("non-null")((*p.pool).cb_priv, size, p.fb);
    core::check_alloc_fb(&*p.fb, size, res)
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `iter` is null or points to a valid `aom_codec_iter_t` cursor.
unsafe extern "C-unwind" fn decoder_get_frame(
    ctx: *mut aom_codec_alg_priv_t,
    iter: *mut aom_codec_iter_t,
) -> *mut aom_image_t {
    let Some(index) = iter.cast::<usize>().as_mut() else {
        return ptr::null_mut();
    };
    let c: *mut aom_codec_alg_priv = ctx.cast();
    match core::decoder_get_frame_body(
        &mut env::DxEnv::new(c, ptr::null(), 0, ptr::null_mut()),
        index,
    ) {
        core::FrameResult::None => ptr::null_mut(),
        core::FrameResult::MainImg => &raw mut (*c).img,
        core::FrameResult::GrainImg => &raw mut (*c).image_with_grain,
    }
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// callbacks, when `Some`, are valid to invoke with `cb_priv`.
unsafe extern "C-unwind" fn decoder_set_fb_fn(
    ctx: *mut aom_codec_alg_priv_t,
    cb_get: aom_get_frame_buffer_cb_fn_t,
    cb_release: aom_release_frame_buffer_cb_fn_t,
    cb_priv: *mut c_void,
) -> aom_codec_err_t {
    core::set_fb_fn_core(&mut *ctx.cast(), cb_get, cb_release, cb_priv)
}

macro_rules! dec_frame_ctrl {
    ($fn_name:ident, $arg_ty:ty, $kind:literal) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
        // `aom_codec_control` and `args` supplies `*mut $arg_ty`.
        unsafe extern "C-unwind" fn $fn_name(
            ctx: *mut aom_codec_alg_priv_t,
            mut args: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            env::ctrl_frame_op(ctx.cast(), $kind, args.next_arg::<*mut $arg_ty>().cast())
        }
    };
}

dec_frame_ctrl!(ctrl_set_reference, av1_ref_frame_t, 0);
dec_frame_ctrl!(ctrl_copy_reference, av1_ref_frame_t, 1);
dec_frame_ctrl!(ctrl_get_reference, av1_ref_frame_t, 2);
dec_frame_ctrl!(ctrl_get_new_frame_image, aom_image_t, 3);
dec_frame_ctrl!(ctrl_copy_new_frame_image, aom_image_t, 4);

macro_rules! dec_set_ctx_ctrl {
    ($fn_name:ident, $arg_ty:ty, $field:ident $(as $cast_ty:ty)?) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
        // `aom_codec_control` and `args` supplies a `$arg_ty` parameter.
        unsafe extern "C-unwind" fn $fn_name(
            ctx: *mut aom_codec_alg_priv_t,
            mut args: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            (*ctx.cast::<aom_codec_alg_priv>()).$field = args.next_arg::<$arg_ty>() $(as $cast_ty)?;
            AOM_CODEC_OK
        }
    };
}

dec_set_ctx_ctrl!(ctrl_set_invert_tile_order, i32, invert_tile_order);
dec_set_ctx_ctrl!(ctrl_set_frame_size_limit, u32, frame_size_limit);
dec_set_ctx_ctrl!(ctrl_set_decode_tile_row, i32, decode_tile_row);
dec_set_ctx_ctrl!(ctrl_set_decode_tile_col, i32, decode_tile_col);
dec_set_ctx_ctrl!(ctrl_set_tile_mode, u32, tile_mode);
dec_set_ctx_ctrl!(ctrl_set_is_annexb, u32, is_annexb);
dec_set_ctx_ctrl!(ctrl_set_operating_point, i32, operating_point);
dec_set_ctx_ctrl!(ctrl_set_output_all_layers, i32, output_all_layers);
dec_set_ctx_ctrl!(ctrl_ext_tile_debug, i32, ext_tile_debug as u32);
dec_set_ctx_ctrl!(ctrl_set_row_mt, u32, row_mt);

macro_rules! dec_set_pbi_ctrl {
    ($fn_name:ident, $field:ident) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
        // `aom_codec_control` and `args` supplies an `i32` parameter.
        unsafe extern "C-unwind" fn $fn_name(
            ctx: *mut aom_codec_alg_priv_t,
            mut args: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let val = args.next_arg::<i32>();
            (*ctx.cast::<aom_codec_alg_priv>()).$field = val;
            if let Some(pbi) = env::pbi_of_ctx(ctx.cast()) {
                (*pbi).$field = val;
            }
            AOM_CODEC_OK
        }
    };
}

dec_set_pbi_ctrl!(ctrl_set_skip_loop_filter, skip_loop_filter);
dec_set_pbi_ctrl!(ctrl_set_skip_film_grain, skip_film_grain);

macro_rules! dec_get_pbi_ctrl {
    ($fn_name:ident, $arg_ty:ty, $out_ty:ty, $getter:path) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
        // `aom_codec_control` and `args` supplies `*mut $arg_ty` valid for `$out_ty`.
        unsafe extern "C-unwind" fn $fn_name(
            ctx: *mut aom_codec_alg_priv_t,
            mut args: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let Some(out) = args.next_arg::<*mut $arg_ty>().cast::<$out_ty>().as_mut() else {
                return AOM_CODEC_INVALID_PARAM;
            };
            let Some(pbi) = env::pbi_of_ctx(ctx.cast()) else {
                return AOM_CODEC_ERROR;
            };
            $getter(&*pbi, out)
        }
    };
}

dec_get_pbi_ctrl!(
    ctrl_get_last_ref_updates,
    i32,
    i32,
    core::get_last_ref_updates
);
dec_get_pbi_ctrl!(ctrl_get_last_quantizer, i32, i32, core::get_base_q_idx);
dec_get_pbi_ctrl!(ctrl_get_base_q_idx, i32, i32, core::get_base_q_idx);
dec_get_pbi_ctrl!(ctrl_get_fwd_kf_value, i32, i32, core::get_fwd_kf_value);
dec_get_pbi_ctrl!(ctrl_get_altref_present, i32, i32, core::get_altref_present);
dec_get_pbi_ctrl!(
    ctrl_get_show_existing_frame_flag,
    i32,
    i32,
    core::get_show_existing_frame_flag
);
dec_get_pbi_ctrl!(
    ctrl_get_show_frame_flag,
    i32,
    i32,
    core::get_show_frame_flag
);
dec_get_pbi_ctrl!(ctrl_get_order_hint, u32, u32, core::get_order_hint);
dec_get_pbi_ctrl!(ctrl_get_bit_depth, u32, u32, core::get_bit_depth);
dec_get_pbi_ctrl!(ctrl_get_tile_count, u32, u32, core::get_tile_count);
dec_get_pbi_ctrl!(ctrl_get_frame_flags, i32, i32, core::get_frame_flags);
dec_get_pbi_ctrl!(
    ctrl_get_sb_size,
    aom_superblock_size_t,
    aom_superblock_size_t,
    core::get_sb_size
);
dec_get_pbi_ctrl!(
    ctrl_get_img_format,
    aom_img_fmt_t,
    aom_img_fmt_t,
    core::get_img_format
);
dec_get_pbi_ctrl!(
    ctrl_get_tile_info,
    aom_tile_info,
    aom_tile_info,
    core::get_tile_info
);
dec_get_pbi_ctrl!(
    ctrl_get_screen_content_tools_info,
    aom_screen_content_tools_info,
    aom_screen_content_tools_info,
    core::get_screen_content_tools_info
);
dec_get_pbi_ctrl!(
    ctrl_get_still_picture,
    aom_still_picture_info,
    aom_still_picture_info,
    core::get_still_picture
);
dec_get_pbi_ctrl!(
    ctrl_get_s_frame_info,
    aom_s_frame_info,
    aom_s_frame_info,
    core::get_s_frame_info
);
dec_get_pbi_ctrl!(ctrl_get_frame_size, i32, [i32; 2], core::get_frame_size);
dec_get_pbi_ctrl!(ctrl_get_render_size, i32, [i32; 2], core::get_render_size);
dec_get_pbi_ctrl!(
    ctrl_get_frame_header_info,
    aom_tile_data,
    aom_tile_data,
    core::get_frame_header_info
);
dec_get_pbi_ctrl!(
    ctrl_get_tile_data,
    aom_tile_data,
    aom_tile_data,
    core::get_tile_data
);

dec_get_pbi_ctrl!(ctrl_get_tile_size, u32, u32, core::get_tile_size);

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut i32`.
unsafe extern "C-unwind" fn ctrl_get_frame_corrupted(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let Some(out) = args.next_arg::<*mut i32>().as_mut() else {
        return AOM_CODEC_INVALID_PARAM;
    };
    let c: *mut aom_codec_alg_priv = ctx.cast();
    let Some(pbi) = env::pbi_of_ctx(c) else {
        return AOM_CODEC_ERROR;
    };
    core::get_frame_corrupted_core(
        &*pbi,
        (*c).last_show_frame.as_ref().map(|f| f.buf.corrupted),
        out,
    )
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut av1_ext_ref_frame_t` whose
// `img` array contains at least `num` readable `aom_image_t` entries.
unsafe extern "C-unwind" fn ctrl_set_ext_ref_ptr(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let c: *mut aom_codec_alg_priv = ctx.cast();
    let ext = args.next_arg::<*mut av1_ext_ref_frame_t>();
    if ext.is_null() || (*ext).num > MAX_EXTERNAL_REFERENCES {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*c).ext_refs.num = (*ext).num;
    let refs = (&raw mut (*c).ext_refs.refs).cast::<YV12_BUFFER_CONFIG>();
    for i in 0..(*ext).num.max(0) as usize {
        let img = (*ext).img;
        (*ext).img = img.add(1);
        image2yuvconfig(img, refs.add(i));
    }
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `(i32, i32, *mut MB_MODE_INFO)`.
unsafe extern "C-unwind" fn ctrl_get_mi_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let (r, c, mi) = (
        args.next_arg::<i32>(),
        args.next_arg::<i32>(),
        args.next_arg::<*mut MB_MODE_INFO>(),
    );
    if mi.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let Some(pbi) = env::pbi_of_ctx(ctx.cast()) else {
        return AOM_CODEC_ERROR;
    };
    let mp = &(*pbi).common.mi_params;
    let Some(off) = core::mi_info_offset(r, c, mp.mi_rows, mp.mi_cols, mp.mi_stride) else {
        return AOM_CODEC_INVALID_PARAM;
    };
    *mi = **mp.mi_grid_base.add(off);
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies an `i32` byte alignment.
unsafe extern "C-unwind" fn ctrl_set_byte_alignment(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ba = args.next_arg::<i32>();
    if !core::validate_byte_alignment(ba) {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ctx.cast::<aom_codec_alg_priv>()).byte_alignment = ba;
    if let Some(pbi) = env::pbi_of_ctx(ctx.cast()) {
        (*pbi).common.features.byte_alignment = ba;
    }
    AOM_CODEC_OK
}

extern "C-unwind" fn ctrl_get_accounting(
    _ctx: *mut aom_codec_alg_priv_t,
    _args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    AOM_CODEC_INCAPABLE
}

extern "C-unwind" fn ctrl_set_inspection_callback(
    _ctx: *mut aom_codec_alg_priv_t,
    _args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    AOM_CODEC_INCAPABLE
}

static DECODER_CTRL_MAPS: [aom_codec_ctrl_fn_map_t; 46] = [
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_COPY_REFERENCE as i32,
        fn_0: Some(ctrl_copy_reference),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_SET_REFERENCE as i32,
        fn_0: Some(ctrl_set_reference),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_INVERT_TILE_DECODE_ORDER as i32,
        fn_0: Some(ctrl_set_invert_tile_order),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_SET_BYTE_ALIGNMENT as i32,
        fn_0: Some(ctrl_set_byte_alignment),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_SET_SKIP_LOOP_FILTER as i32,
        fn_0: Some(ctrl_set_skip_loop_filter),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_SET_DECODE_TILE_ROW as i32,
        fn_0: Some(ctrl_set_decode_tile_row),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_SET_DECODE_TILE_COL as i32,
        fn_0: Some(ctrl_set_decode_tile_col),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_SET_TILE_MODE as i32,
        fn_0: Some(ctrl_set_tile_mode),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_SET_IS_ANNEXB as i32,
        fn_0: Some(ctrl_set_is_annexb),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_SET_OPERATING_POINT as i32,
        fn_0: Some(ctrl_set_operating_point),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_SET_OUTPUT_ALL_LAYERS as i32,
        fn_0: Some(ctrl_set_output_all_layers),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_SET_INSPECTION_CALLBACK as i32,
        fn_0: Some(ctrl_set_inspection_callback),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_EXT_TILE_DEBUG as i32,
        fn_0: Some(ctrl_ext_tile_debug),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_SET_ROW_MT as i32,
        fn_0: Some(ctrl_set_row_mt),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_SET_EXT_REF_PTR as i32,
        fn_0: Some(ctrl_set_ext_ref_ptr),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_SET_SKIP_FILM_GRAIN as i32,
        fn_0: Some(ctrl_set_skip_film_grain),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_SET_FRAME_SIZE_LIMIT as i32,
        fn_0: Some(ctrl_set_frame_size_limit),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_FRAME_CORRUPTED as i32,
        fn_0: Some(ctrl_get_frame_corrupted),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_LAST_QUANTIZER as i32,
        fn_0: Some(ctrl_get_last_quantizer),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_LAST_REF_UPDATES as i32,
        fn_0: Some(ctrl_get_last_ref_updates),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_GET_BIT_DEPTH as i32,
        fn_0: Some(ctrl_get_bit_depth),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_GET_IMG_FORMAT as i32,
        fn_0: Some(ctrl_get_img_format),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_GET_TILE_SIZE as i32,
        fn_0: Some(ctrl_get_tile_size),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_GET_TILE_COUNT as i32,
        fn_0: Some(ctrl_get_tile_count),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_GET_DISPLAY_SIZE as i32,
        fn_0: Some(ctrl_get_render_size),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_GET_FRAME_SIZE as i32,
        fn_0: Some(ctrl_get_frame_size),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_GET_ACCOUNTING as i32,
        fn_0: Some(ctrl_get_accounting),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_GET_NEW_FRAME_IMAGE as i32,
        fn_0: Some(ctrl_get_new_frame_image),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_COPY_NEW_FRAME_IMAGE as i32,
        fn_0: Some(ctrl_copy_new_frame_image),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1_GET_REFERENCE as i32,
        fn_0: Some(ctrl_get_reference),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_GET_FRAME_HEADER_INFO as i32,
        fn_0: Some(ctrl_get_frame_header_info),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_GET_TILE_DATA as i32,
        fn_0: Some(ctrl_get_tile_data),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_FWD_KF_PRESENT as i32,
        fn_0: Some(ctrl_get_fwd_kf_value),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_ALTREF_PRESENT as i32,
        fn_0: Some(ctrl_get_altref_present),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_FRAME_FLAGS as i32,
        fn_0: Some(ctrl_get_frame_flags),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_TILE_INFO as i32,
        fn_0: Some(ctrl_get_tile_info),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_SCREEN_CONTENT_TOOLS_INFO as i32,
        fn_0: Some(ctrl_get_screen_content_tools_info),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_STILL_PICTURE as i32,
        fn_0: Some(ctrl_get_still_picture),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_SB_SIZE as i32,
        fn_0: Some(ctrl_get_sb_size),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_SHOW_EXISTING_FRAME_FLAG as i32,
        fn_0: Some(ctrl_get_show_existing_frame_flag),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_S_FRAME_INFO as i32,
        fn_0: Some(ctrl_get_s_frame_info),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_SHOW_FRAME_FLAG as i32,
        fn_0: Some(ctrl_get_show_frame_flag),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_BASE_Q_IDX as i32,
        fn_0: Some(ctrl_get_base_q_idx),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AOMD_GET_ORDER_HINT as i32,
        fn_0: Some(ctrl_get_order_hint),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: AV1D_GET_MI_INFO as i32,
        fn_0: Some(ctrl_get_mi_info),
    },
    aom_codec_ctrl_fn_map {
        ctrl_id: 0,
        fn_0: None,
    },
];

struct SyncDecIface(aom_codec_iface_t);

// SAFETY: `AOM_CODEC_AV1_DX_ALGO` is an immutable static dispatch table
// containing only static string/table pointers and function pointers.
unsafe impl Sync for SyncDecIface {}

static AOM_CODEC_AV1_DX_ALGO: SyncDecIface = SyncDecIface(aom_codec_iface {
    name: c"AOMedia Project AV1 Decoder v3.15.2".as_ptr(),
    abi_version: AOM_CODEC_INTERNAL_ABI_VERSION,
    caps: (AOM_CODEC_CAP_DECODER | AOM_CODEC_CAP_EXTERNAL_FRAME_BUFFER) as aom_codec_caps_t,
    init: Some(decoder_init),
    destroy: Some(decoder_destroy),
    ctrl_maps: DECODER_CTRL_MAPS.as_ptr(),
    dec: aom_codec_dec_iface {
        peek_si: Some(decoder_peek_si),
        get_si: Some(decoder_get_si),
        decode: Some(decoder_decode),
        get_frame: Some(decoder_get_frame),
        set_fb_fn: Some(decoder_set_fb_fn),
    },
    enc: aom_codec_enc_iface {
        cfg_count: 0,
        cfgs: ptr::null(),
        encode: None,
        get_cx_data: None,
        cfg_set: None,
        get_glob_hdrs: None,
        get_preview: None,
    },
    set_option: None,
});

pub extern "C-unwind" fn aom_codec_av1_dx() -> *const aom_codec_iface_t {
    &raw const AOM_CODEC_AV1_DX_ALGO.0
}

#[cfg(test)]
mod tests {
    use ::core::ffi::CStr;

    use super::*;
    use crate::aom::aom_codec::aom_codec_control;

    fn zeroed_si() -> aom_codec_stream_info_t {
        aom_codec_stream_info_t {
            w: 0,
            h: 0,
            is_kf: 0,
            number_spatial_layers: 0,
            number_temporal_layers: 0,
            is_annexb: 0,
        }
    }

    #[test]
    fn peek_stream_info_valid_reduced_still_and_corrupt_inputs() {
        let stream = [0x0au8, 0x05, 0x18, 0x1d, 0xcf, 0xc7, 0xc0, 0x32, 0x01, 0x00];
        let mut si = zeroed_si();
        let intra_only = core::peek_stream_info(&stream, &mut si).expect("valid stream");
        assert_eq!(si.w, 64);
        assert_eq!(si.h, 32);
        assert_eq!(si.is_kf, 1);
        assert_eq!(si.number_spatial_layers, 1);
        assert_eq!(si.number_temporal_layers, 1);
        assert_eq!(intra_only, 0);

        let mut with_td = vec![0x12u8, 0x00];
        with_td.extend_from_slice(&stream);
        let mut si_td = zeroed_si();
        core::peek_stream_info(&with_td, &mut si_td).expect("valid stream with TD");
        assert_eq!((si_td.w, si_td.h, si_td.is_kf), (64, 32, 1));

        let mut si_err = zeroed_si();
        assert_eq!(
            core::peek_stream_info(&[], &mut si_err),
            Err(AOM_CODEC_INVALID_PARAM)
        );
        assert_eq!(
            core::peek_stream_info(&[0x0a, 0x10, 0x18], &mut si_err),
            Err(AOM_CODEC_CORRUPT_FRAME)
        );
        assert_eq!(
            core::peek_stream_info(&[0x0a, 0x02, 0x08, 0x00], &mut si_err),
            Err(AOM_CODEC_UNSUP_BITSTREAM)
        );
    }

    #[test]
    fn controls_validation_and_format_helpers() {
        assert!(core::validate_byte_alignment(0));
        assert!(core::validate_byte_alignment(32));
        assert!(core::validate_byte_alignment(64));
        assert!(core::validate_byte_alignment(1024));
        assert!(!core::validate_byte_alignment(16));
        assert!(!core::validate_byte_alignment(48));
        assert!(!core::validate_byte_alignment(2048));
        assert!(!core::validate_byte_alignment(-32));

        assert_eq!(core::img_format_from_subsampling(0, 0, 0), AOM_IMG_FMT_I444);
        assert_eq!(core::img_format_from_subsampling(1, 0, 0), AOM_IMG_FMT_I422);
        assert_eq!(core::img_format_from_subsampling(1, 1, 0), AOM_IMG_FMT_I420);
        assert_eq!(
            core::img_format_from_subsampling(1, 1, 1),
            AOM_IMG_FMT_I420 | AOM_IMG_FMT_HIGHBITDEPTH as u32
        );
        assert_eq!(core::img_format_from_subsampling(0, 1, 0), AOM_IMG_FMT_NONE);

        assert_eq!(
            core::compute_frame_flags(KEY_FRAME as FRAME_TYPE, 0, true),
            (AOM_FRAME_IS_KEY
                | AOM_FRAME_IS_INTRAONLY
                | AOM_FRAME_IS_DELAYED_RANDOM_ACCESS_POINT
                | AOM_FRAME_IS_ERROR_RESILIENT) as i32
        );
        assert_eq!(
            core::compute_frame_flags(INTRA_ONLY_FRAME as FRAME_TYPE, 1, false),
            AOM_FRAME_IS_INTRAONLY as i32
        );
        assert_eq!(
            core::compute_frame_flags(S_FRAME as FRAME_TYPE, 1, false),
            AOM_FRAME_IS_SWITCH as i32
        );
        assert_eq!(
            core::superblock_size_ctrl(BLOCK_128X128),
            AOM_SUPERBLOCK_SIZE_128X128
        );
        assert_eq!(
            core::superblock_size_ctrl(BLOCK_64X64),
            AOM_SUPERBLOCK_SIZE_64X64
        );
        assert_eq!(core::validate_tile_coords(0, 0), Some((0, 0)));
        assert_eq!(core::validate_tile_coords(-1, 0), None);
        assert_eq!(core::validate_tile_coords(MAX_TILE_ROWS, 0), None);
        assert_eq!(core::mi_info_offset(1, 2, 4, 4, 8), Some(10));
        assert_eq!(core::mi_info_offset(4, 0, 4, 4, 8), None);
        assert_eq!(core::skip_zero_bytes(&[0, 0, 5, 0]), 2);
        assert_eq!(core::skip_zero_bytes(&[0, 0]), 2);
    }

    #[test]
    fn decoder_controls_and_err_detail_provenance_under_miri() {
        let iface = aom_codec_av1_dx();
        let cfg = aom_codec_dec_cfg_t {
            threads: 1,
            w: 0,
            h: 0,
            allow_lowbitdepth: 1,
        };
        let mut ctx = aom_codec_ctx_t {
            name: ptr::null(),
            iface,
            err: AOM_CODEC_OK,
            err_detail: ptr::null(),
            init_flags: 0,
            config: aom_codec_ctx_config {
                dec: &raw const cfg,
            },
            priv_0: ptr::null_mut(),
        };

        // SAFETY: `ctx` is initialized by `decoder_init` and destroyed before return.
        unsafe {
            assert_eq!(decoder_init(&raw mut ctx), AOM_CODEC_OK);
            let priv_ptr = ctx.priv_0.cast::<aom_codec_alg_priv>();

            assert_eq!(
                aom_codec_control(&raw mut ctx, AV1_SET_BYTE_ALIGNMENT as i32, 64i32),
                AOM_CODEC_OK
            );
            assert_eq!((*priv_ptr).byte_alignment, 64);
            assert_eq!(
                aom_codec_control(&raw mut ctx, AV1_SET_BYTE_ALIGNMENT as i32, 48i32),
                AOM_CODEC_INVALID_PARAM
            );
            assert_eq!(
                aom_codec_control(&raw mut ctx, AV1D_SET_OPERATING_POINT as i32, 2i32),
                AOM_CODEC_OK
            );
            assert_eq!((*priv_ptr).operating_point, 2);
            assert_eq!(
                aom_codec_control(&raw mut ctx, AV1D_SET_OUTPUT_ALL_LAYERS as i32, 1i32),
                AOM_CODEC_OK
            );
            assert_eq!((*priv_ptr).output_all_layers, 1);
            assert_eq!(
                aom_codec_control(&raw mut ctx, AV1_GET_ACCOUNTING as i32),
                AOM_CODEC_INCAPABLE
            );
            assert_eq!(
                aom_codec_control(&raw mut ctx, AV1_SET_INSPECTION_CALLBACK as i32),
                AOM_CODEC_INCAPABLE
            );

            let err_info = aom_calloc(1, size_of::<aom_internal_error_info>())
                .cast::<aom_internal_error_info>();
            assert!(!err_info.is_null());
            (*err_info).error_code = AOM_CODEC_CORRUPT_FRAME;
            (*err_info).has_detail = 1;
            let msg = core::grain_error_detail_bytes(AOM_CODEC_CORRUPT_FRAME);
            ptr::copy_nonoverlapping(
                msg.as_ptr().cast::<c_char>(),
                (&raw mut (*err_info).detail).cast::<c_char>(),
                msg.len(),
            );
            assert_eq!(
                env::update_error_state(priv_ptr, err_info),
                AOM_CODEC_CORRUPT_FRAME
            );
            let first = CStr::from_ptr((*priv_ptr).base.err_detail)
                .to_str()
                .expect("utf8");
            assert_eq!(first, "Grain synthesis failed\n");

            let detail_mut = (&raw mut (*err_info).detail).cast::<c_char>();
            detail_mut.write(b'X' as c_char);
            let mutated = CStr::from_ptr((*priv_ptr).base.err_detail)
                .to_str()
                .expect("utf8");
            assert!(mutated.starts_with('X'));
            aom_free(err_info.cast::<c_void>());

            assert_eq!(decoder_destroy(ctx.priv_0.cast()), AOM_CODEC_OK);
        }
    }

    #[test]
    #[should_panic]
    fn dx_env_rejects_null_ctx() {
        // SAFETY: intentionally passing null to verify the central non-null guard.
        unsafe {
            let _ = env::DxEnv::new(ptr::null_mut(), ptr::null(), 0, ptr::null_mut());
        }
    }

    fn boxed_zeroed<T>() -> Box<T> {
        let layout = ::std::alloc::Layout::new::<T>();
        // SAFETY: `T` is a plain C struct valid when all-zero; `layout` is non-zero sized.
        unsafe {
            let ptr = ::std::alloc::alloc_zeroed(layout).cast::<T>();
            assert!(!ptr.is_null());
            Box::from_raw(ptr)
        }
    }

    #[test]
    #[should_panic]
    fn dx_env_rejects_out_of_bounds_execute_slice() {
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let buf = [1u8, 2, 3, 4];
        // SAFETY: `priv_box` and `buf` are valid local allocations.
        let mut env = unsafe {
            env::DxEnv::new(&raw mut *priv_box, buf.as_ptr(), buf.len(), ptr::null_mut())
        };
        let _ = env.op(env::DxOp::ExecuteFrameWorker {
            offset: 2,
            size: usize::MAX,
        });
    }

    #[test]
    #[should_panic]
    fn dx_env_rejects_out_of_bounds_grain_fb_index() {
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        // SAFETY: `priv_box` is a valid local allocation.
        let mut env =
            unsafe { env::DxEnv::new(&raw mut *priv_box, ptr::null(), 0, ptr::null_mut()) };
        let _ = env.op(env::DxOp::ReleaseGrainFb(MAX_NUM_SPATIAL_LAYERS as usize));
    }

    #[test]
    #[should_panic]
    fn dx_env_rejects_alloc_worker_data_before_worker() {
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        // SAFETY: `priv_box` is a valid local allocation.
        let mut env =
            unsafe { env::DxEnv::new(&raw mut *priv_box, ptr::null(), 0, ptr::null_mut()) };
        let _ = env.alloc_worker_data();
    }

    #[test]
    #[should_panic]
    fn dx_env_rejects_zero_pool_size() {
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        // SAFETY: `priv_box` is a valid local allocation.
        let mut env =
            unsafe { env::DxEnv::new(&raw mut *priv_box, ptr::null(), 0, ptr::null_mut()) };
        let _ = env.init_pool(0);
    }

    #[test]
    #[should_panic]
    fn dx_env_rejects_single_tile_crop_before_populate() {
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        // SAFETY: `priv_box` is a valid local allocation.
        let mut env =
            unsafe { env::DxEnv::new(&raw mut *priv_box, ptr::null(), 0, ptr::null_mut()) };
        env.apply_single_tile_crop(false, 4, 3);
    }

    #[test]
    fn dx_env_fetch_raw_frame_returns_false_past_spatial_layer_limit() {
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        // SAFETY: `priv_box` is a valid local allocation.
        let mut env =
            unsafe { env::DxEnv::new(&raw mut *priv_box, ptr::null(), 0, ptr::null_mut()) };
        assert_eq!(env.init_pool(4), 0);
        assert!(matches!(
            env.op(env::DxOp::FetchRawFrame(MAX_NUM_SPATIAL_LAYERS as usize)),
            env::DxOut::Bool(false)
        ));
        assert!(matches!(
            env.op(env::DxOp::FetchRawFrame(usize::MAX)),
            env::DxOut::Bool(false)
        ));
        env.op(env::DxOp::DestroyPool);
    }

    #[test]
    #[should_panic(expected = "pool must be alive")]
    fn dx_env_rejects_fetch_raw_frame_after_destroy_pool() {
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        // SAFETY: `priv_box` is a valid exclusively owned allocation.
        let mut env =
            unsafe { env::DxEnv::new(&raw mut *priv_box, ptr::null(), 0, ptr::null_mut()) };
        assert_eq!(env.init_pool(4), 0);
        env.op(env::DxOp::DestroyPool);
        let _ = env.op(env::DxOp::FetchRawFrame(0));
    }

    #[test]
    #[should_panic(expected = "pool must be alive")]
    fn dx_env_rejects_populate_main_image_after_destroy_pool() {
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        // SAFETY: `priv_box` is a valid exclusively owned allocation.
        let mut env =
            unsafe { env::DxEnv::new(&raw mut *priv_box, ptr::null(), 0, ptr::null_mut()) };
        assert_eq!(env.init_pool(4), 0);
        env.op(env::DxOp::DestroyPool);
        let _ = env.op(env::DxOp::PopulateMainImage);
    }

    #[test]
    #[should_panic(expected = "pool must be alive")]
    fn dx_env_rejects_finalize_main_image_after_destroy_pool() {
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        // SAFETY: `priv_box` is a valid exclusively owned allocation.
        let mut env =
            unsafe { env::DxEnv::new(&raw mut *priv_box, ptr::null(), 0, ptr::null_mut()) };
        assert_eq!(env.init_pool(4), 0);
        env.op(env::DxOp::DestroyPool);
        let _ = env.op(env::DxOp::FinalizeMainImageAndCheckGrain);
    }

    #[test]
    #[should_panic(expected = "cannot initialize pool while decoder exists")]
    fn dx_env_rejects_reinit_pool_with_live_decoder() {
        struct Cleanup(*mut aom_codec_alg_priv);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                // SAFETY: `self.0` points to the live test `priv_box`; detach
                // the test-owned `pbi` before tearing down worker and pool so
                // Miri stays leak-free without mismatched frees.
                unsafe {
                    let w = (*self.0).frame_worker;
                    if !w.is_null() && !(*w).data1.is_null() {
                        (*(*w).data1.cast::<FrameWorkerData>()).pbi = ptr::null_mut();
                    }
                    let mut env = env::DxEnv::new(self.0, ptr::null(), 0, ptr::null_mut());
                    env.op(env::DxOp::DestroyWorker);
                    env.op(env::DxOp::DestroyPool);
                }
            }
        }
        let mut pbi_box: Box<AV1Decoder> = boxed_zeroed();
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let priv_ptr = &raw mut *priv_box;
        let _guard = Cleanup(priv_ptr);
        // SAFETY: `priv_box` and `pbi_box` are exclusively owned for this test.
        let mut env = unsafe { env::DxEnv::new(priv_ptr, ptr::null(), 0, ptr::null_mut()) };
        assert_eq!(env.init_pool(4), 0);
        assert!(env.alloc_worker());
        assert!(env.alloc_worker_data());
        // SAFETY: worker and `data1` were just allocated above.
        unsafe {
            pbi_box.common.buffer_pool = (*priv_ptr).buffer_pool;
            (*(*(*priv_ptr).frame_worker).data1.cast::<FrameWorkerData>()).pbi = &raw mut *pbi_box;
        }
        env.op(env::DxOp::DestroyPool);
        let _ = env.init_pool(16);
    }

    #[test]
    #[should_panic(expected = "decoder buffer_pool must match context buffer_pool")]
    fn dx_env_rejects_execute_with_mismatched_pbi_pool() {
        struct Cleanup(*mut aom_codec_alg_priv);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                // SAFETY: `self.0` points to the live test `priv_box`; detach
                // the test-owned `pbi` before tearing down worker and pool.
                unsafe {
                    let w = (*self.0).frame_worker;
                    if !w.is_null() && !(*w).data1.is_null() {
                        (*(*w).data1.cast::<FrameWorkerData>()).pbi = ptr::null_mut();
                    }
                    let mut env = env::DxEnv::new(self.0, ptr::null(), 0, ptr::null_mut());
                    env.op(env::DxOp::DestroyWorker);
                    env.op(env::DxOp::DestroyPool);
                }
            }
        }
        let mut pbi_box: Box<AV1Decoder> = boxed_zeroed();
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let buf = [1u8, 2, 3, 4];
        let priv_ptr = &raw mut *priv_box;
        let _guard = Cleanup(priv_ptr);
        // SAFETY: `priv_box`, `pbi_box`, and `buf` are exclusively owned for this test.
        let mut env =
            unsafe { env::DxEnv::new(priv_ptr, buf.as_ptr(), buf.len(), ptr::null_mut()) };
        assert_eq!(env.init_pool(4), 0);
        assert!(env.alloc_worker());
        assert!(env.alloc_worker_data());
        // SAFETY: worker and `data1` were just allocated above; `pbi_box.common.buffer_pool`
        // remains null (mismatched from `(*priv_ptr).buffer_pool`).
        unsafe {
            (*(*(*priv_ptr).frame_worker).data1.cast::<FrameWorkerData>()).pbi = &raw mut *pbi_box;
        }
        let _ = env.op(env::DxOp::ExecuteFrameWorker { offset: 0, size: 1 });
    }

    #[test]
    #[should_panic(expected = "grain synthesis format/dimensions must match context image")]
    fn dx_env_rejects_synthesize_film_grain_dimension_mismatch() {
        struct PoolGuard(*mut aom_codec_alg_priv);
        impl Drop for PoolGuard {
            fn drop(&mut self) {
                // SAFETY: `self.0` points to the live test `priv_box`.
                unsafe {
                    let mut env = env::DxEnv::new(self.0, ptr::null(), 0, ptr::null_mut());
                    env.op(env::DxOp::DestroyPool);
                }
            }
        }
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        priv_box.img.fmt = AOM_IMG_FMT_I420;
        priv_box.img.d_w = 64;
        priv_box.img.d_h = 64;
        let priv_ptr = &raw mut *priv_box;
        let _guard = PoolGuard(priv_ptr);
        // SAFETY: `priv_box` is exclusively owned for this test.
        let mut env = unsafe { env::DxEnv::new(priv_ptr, ptr::null(), 0, ptr::null_mut()) };
        assert_eq!(env.init_pool(4), 0);
        let _ = env.op(env::DxOp::SynthesizeFilmGrain {
            grain_idx: 0,
            fmt: AOM_IMG_FMT_I420,
            w_even: 2,
            h_even: 2,
        });
    }

    #[test]
    #[should_panic(expected = "pool must be alive")]
    fn dx_env_rejects_execute_after_destroy_pool() {
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let buf = [1u8, 2, 3, 4];
        // SAFETY: `priv_box` and `buf` are valid exclusively owned allocations.
        let mut env = unsafe {
            env::DxEnv::new(&raw mut *priv_box, buf.as_ptr(), buf.len(), ptr::null_mut())
        };
        assert_eq!(env.init_pool(4), 0);
        env.op(env::DxOp::DestroyPool);
        let _ = env.op(env::DxOp::ExecuteFrameWorker { offset: 0, size: 1 });
    }

    #[test]
    #[should_panic(expected = "pool must be locked")]
    fn dx_env_rejects_unlock_without_lock() {
        struct PoolGuard(*mut aom_codec_alg_priv);
        impl Drop for PoolGuard {
            fn drop(&mut self) {
                // SAFETY: `self.0` points to the live test `priv_box` whose pool
                // must be destroyed during unwind to keep Miri leak-free.
                unsafe {
                    let mut env = env::DxEnv::new(self.0, ptr::null(), 0, ptr::null_mut());
                    env.op(env::DxOp::DestroyPool);
                }
            }
        }
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let priv_ptr = &raw mut *priv_box;
        let _guard = PoolGuard(priv_ptr);
        // SAFETY: `priv_box` is exclusively owned for this test; `priv_ptr`
        // is derived once so `_guard`'s unwind cleanup preserves SB/TB provenance.
        let mut env = unsafe { env::DxEnv::new(priv_ptr, ptr::null(), 0, ptr::null_mut()) };
        assert_eq!(env.init_pool(4), 0);
        let _ = env.op(env::DxOp::LockPool(false));
    }

    #[test]
    fn dx_mi_info_offset_handles_overflow_and_pool_lifecycle_under_miri() {
        assert_eq!(core::mi_info_offset(i32::MAX - 1, 0, i32::MAX, 1, -1), None);
        assert_eq!(core::mi_info_offset(-1, 0, 4, 4, 8), None);
        assert_eq!(core::mi_info_offset(0, -1, 4, 4, 8), None);

        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        // SAFETY: `priv_box` is exclusively owned for this test.
        let mut env =
            unsafe { env::DxEnv::new(&raw mut *priv_box, ptr::null(), 0, ptr::null_mut()) };
        assert_eq!(env.init_pool(4), 0);
        assert!(env.alloc_worker());
        assert!(env.alloc_worker_data());
        env.op(env::DxOp::DestroyWorker);
        env.op(env::DxOp::DestroyPool);
        assert!(priv_box.frame_worker.is_null());
        assert!(priv_box.buffer_pool.is_null());
    }

    struct DxFixtureCleanup(*mut aom_codec_alg_priv);
    impl Drop for DxFixtureCleanup {
        fn drop(&mut self) {
            // SAFETY: `self.0` points to the live test `priv_box`; detach the
            // test-owned `pbi` before tearing down worker and pool so Miri
            // stays leak-free without mismatched frees.
            unsafe {
                let w = (*self.0).frame_worker;
                if !w.is_null() && !(*w).data1.is_null() {
                    (*(*w).data1.cast::<FrameWorkerData>()).pbi = ptr::null_mut();
                }
                let mut env = env::DxEnv::new(self.0, ptr::null(), 0, ptr::null_mut());
                env.op(env::DxOp::DestroyWorker);
                env.op(env::DxOp::DestroyPool);
            }
        }
    }

    unsafe extern "C-unwind" fn dx_test_noop_hook(arg1: *mut c_void, _arg2: *mut c_void) -> i32 {
        let fwd = arg1.cast::<FrameWorkerData>();
        (*fwd).data_end = (*fwd).data.add((*fwd).data_size);
        1
    }

    fn init_dx_fixture(
        priv_ptr: *mut aom_codec_alg_priv,
        pbi_ptr: *mut AV1Decoder,
        ref_ptr: *mut RefCntBuffer,
        data: &[u8],
    ) -> env::DxEnv<'static> {
        // SAFETY: callers own `priv_ptr`, `pbi_ptr`, `ref_ptr`, and `data`
        // for the full duration of the returned `DxEnv` and clean up via
        // `DxFixtureCleanup`.
        unsafe {
            let mut env = env::DxEnv::new(priv_ptr, data.as_ptr(), data.len(), ptr::null_mut());
            assert_eq!(env.init_pool(4), 0);
            assert!(env.alloc_worker());
            assert!(env.alloc_worker_data());
            (*ref_ptr).ref_count = 2;
            (*ref_ptr).temporal_id = 3;
            (*ref_ptr).spatial_id = 2;
            (*ref_ptr).film_grain_params.apply_grain = 1;
            (*ref_ptr).buf.c2rust_unnamed.c2rust_unnamed.y_width = 64;
            (*ref_ptr).buf.c2rust_unnamed_0.c2rust_unnamed.y_height = 64;
            (*ref_ptr).buf.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = 64;
            (*ref_ptr).buf.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = 64;
            (*ref_ptr).buf.subsampling_x = 1;
            (*ref_ptr).buf.subsampling_y = 1;
            (*ref_ptr).buf.bit_depth = 8;
            (*pbi_ptr).common.buffer_pool = (*priv_ptr).buffer_pool;
            (*pbi_ptr).output_frames[0] = ref_ptr;
            (*pbi_ptr).num_output_frames = 1;
            let w = (*priv_ptr).frame_worker;
            (*w).hook = Some(dx_test_noop_hook);
            (*(*w).data1.cast::<FrameWorkerData>()).pbi = pbi_ptr;
            env
        }
    }

    #[test]
    fn dx_env_finalize_main_image_aliased_grain_params_under_miri() {
        let data = [1u8, 2, 3, 4];
        let mut ref_box: Box<RefCntBuffer> = boxed_zeroed();
        let mut pbi_box: Box<AV1Decoder> = boxed_zeroed();
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let priv_ptr = &raw mut *priv_box;
        let pbi_ptr = &raw mut *pbi_box;
        let ref_ptr = &raw mut *ref_box;
        let _guard = DxFixtureCleanup(priv_ptr);
        let mut env = init_dx_fixture(priv_ptr, pbi_ptr, ref_ptr, &data);

        assert!(matches!(
            env.op(env::DxOp::FetchRawFrame(0)),
            env::DxOut::Bool(true)
        ));
        env.op(env::DxOp::PopulateMainImage);
        assert!(matches!(
            env.op(env::DxOp::FinalizeMainImageAndCheckGrain),
            env::DxOut::Bool(true)
        ));
        // SAFETY: `priv_ptr` and `pbi_ptr` are exclusively owned for this test.
        unsafe {
            assert_eq!((*priv_ptr).img.temporal_id, 3);
            assert_eq!((*priv_ptr).img.spatial_id, 2);
            (*pbi_ptr).skip_film_grain = 1;
        }
        assert!(matches!(
            env.op(env::DxOp::FinalizeMainImageAndCheckGrain),
            env::DxOut::Bool(false)
        ));
        // SAFETY: `ref_ptr` is exclusively owned for this test.
        unsafe {
            assert_eq!((*ref_ptr).film_grain_params.apply_grain, 0);
        }
    }

    #[test]
    #[should_panic(expected = "main image must be populated")]
    fn dx_env_rejects_synthesize_grain_after_execute_frame_worker() {
        let data = [1u8, 2, 3, 4];
        let mut ref_box: Box<RefCntBuffer> = boxed_zeroed();
        let mut pbi_box: Box<AV1Decoder> = boxed_zeroed();
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let priv_ptr = &raw mut *priv_box;
        let _guard = DxFixtureCleanup(priv_ptr);
        let mut env = init_dx_fixture(priv_ptr, &raw mut *pbi_box, &raw mut *ref_box, &data);

        assert!(matches!(
            env.op(env::DxOp::FetchRawFrame(0)),
            env::DxOut::Bool(true)
        ));
        env.op(env::DxOp::PopulateMainImage);
        let st = env.read_state();
        let _ = env.op(env::DxOp::ExecuteFrameWorker { offset: 0, size: 1 });
        let _ = env.op(env::DxOp::SynthesizeFilmGrain {
            grain_idx: 0,
            fmt: st.img_fmt,
            w_even: core::even_dimension(st.img_d_w),
            h_even: core::even_dimension(st.img_d_h),
        });
    }

    #[test]
    #[should_panic(expected = "frame must be fetched")]
    fn dx_env_rejects_populate_after_execute_frame_worker() {
        let data = [1u8, 2, 3, 4];
        let mut ref_box: Box<RefCntBuffer> = boxed_zeroed();
        let mut pbi_box: Box<AV1Decoder> = boxed_zeroed();
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let priv_ptr = &raw mut *priv_box;
        let _guard = DxFixtureCleanup(priv_ptr);
        let mut env = init_dx_fixture(priv_ptr, &raw mut *pbi_box, &raw mut *ref_box, &data);

        assert!(matches!(
            env.op(env::DxOp::FetchRawFrame(0)),
            env::DxOut::Bool(true)
        ));
        let _ = env.op(env::DxOp::ExecuteFrameWorker { offset: 0, size: 1 });
        env.op(env::DxOp::PopulateMainImage);
    }

    #[test]
    #[should_panic(expected = "frame must be fetched")]
    fn dx_env_rejects_finalize_after_execute_frame_worker() {
        let data = [1u8, 2, 3, 4];
        let mut ref_box: Box<RefCntBuffer> = boxed_zeroed();
        let mut pbi_box: Box<AV1Decoder> = boxed_zeroed();
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let priv_ptr = &raw mut *priv_box;
        let _guard = DxFixtureCleanup(priv_ptr);
        let mut env = init_dx_fixture(priv_ptr, &raw mut *pbi_box, &raw mut *ref_box, &data);

        assert!(matches!(
            env.op(env::DxOp::FetchRawFrame(0)),
            env::DxOut::Bool(true)
        ));
        let _ = env.op(env::DxOp::ExecuteFrameWorker { offset: 0, size: 1 });
        let _ = env.op(env::DxOp::FinalizeMainImageAndCheckGrain);
    }

    #[test]
    #[should_panic(expected = "main image must be populated")]
    fn dx_env_rejects_synthesize_grain_after_release_output_frame() {
        let data = [1u8, 2, 3, 4];
        let mut ref_box: Box<RefCntBuffer> = boxed_zeroed();
        let mut pbi_box: Box<AV1Decoder> = boxed_zeroed();
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let priv_ptr = &raw mut *priv_box;
        let _guard = DxFixtureCleanup(priv_ptr);
        let mut env = init_dx_fixture(priv_ptr, &raw mut *pbi_box, &raw mut *ref_box, &data);

        assert!(matches!(
            env.op(env::DxOp::FetchRawFrame(0)),
            env::DxOut::Bool(true)
        ));
        env.op(env::DxOp::PopulateMainImage);
        let st = env.read_state();
        env.op(env::DxOp::LockPool(true));
        env.op(env::DxOp::ReleaseOutputFrames);
        env.op(env::DxOp::LockPool(false));
        let _ = env.op(env::DxOp::SynthesizeFilmGrain {
            grain_idx: 0,
            fmt: st.img_fmt,
            w_even: core::even_dimension(st.img_d_w),
            h_even: core::even_dimension(st.img_d_h),
        });
    }

    #[test]
    #[should_panic(expected = "frame must be fetched")]
    fn dx_env_rejects_populate_after_release_output_frame() {
        let data = [1u8, 2, 3, 4];
        let mut ref_box: Box<RefCntBuffer> = boxed_zeroed();
        let mut pbi_box: Box<AV1Decoder> = boxed_zeroed();
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let priv_ptr = &raw mut *priv_box;
        let _guard = DxFixtureCleanup(priv_ptr);
        let mut env = init_dx_fixture(priv_ptr, &raw mut *pbi_box, &raw mut *ref_box, &data);

        assert!(matches!(
            env.op(env::DxOp::FetchRawFrame(0)),
            env::DxOut::Bool(true)
        ));
        env.op(env::DxOp::LockPool(true));
        env.op(env::DxOp::ReleaseOutputFrames);
        env.op(env::DxOp::LockPool(false));
        env.op(env::DxOp::PopulateMainImage);
    }

    #[test]
    #[should_panic(expected = "frame must be fetched")]
    fn dx_env_rejects_finalize_after_release_output_frame() {
        let data = [1u8, 2, 3, 4];
        let mut ref_box: Box<RefCntBuffer> = boxed_zeroed();
        let mut pbi_box: Box<AV1Decoder> = boxed_zeroed();
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let priv_ptr = &raw mut *priv_box;
        let _guard = DxFixtureCleanup(priv_ptr);
        let mut env = init_dx_fixture(priv_ptr, &raw mut *pbi_box, &raw mut *ref_box, &data);

        assert!(matches!(
            env.op(env::DxOp::FetchRawFrame(0)),
            env::DxOut::Bool(true)
        ));
        env.op(env::DxOp::LockPool(true));
        env.op(env::DxOp::ReleaseOutputFrames);
        env.op(env::DxOp::LockPool(false));
        let _ = env.op(env::DxOp::FinalizeMainImageAndCheckGrain);
    }

    #[test]
    fn dx_env_fetch_raw_frame_returns_false_after_release_output_frames() {
        let data = [1u8, 2, 3, 4];
        let mut ref_box: Box<RefCntBuffer> = boxed_zeroed();
        let mut pbi_box: Box<AV1Decoder> = boxed_zeroed();
        let mut priv_box: Box<aom_codec_alg_priv> = boxed_zeroed();
        let priv_ptr = &raw mut *priv_box;
        let pbi_ptr = &raw mut *pbi_box;
        let ref_ptr = &raw mut *ref_box;
        let _guard = DxFixtureCleanup(priv_ptr);
        let mut env = init_dx_fixture(priv_ptr, pbi_ptr, ref_ptr, &data);

        assert!(matches!(
            env.op(env::DxOp::FetchRawFrame(0)),
            env::DxOut::Bool(true)
        ));
        env.op(env::DxOp::LockPool(true));
        env.op(env::DxOp::ReleaseOutputFrames);
        env.op(env::DxOp::LockPool(false));
        assert!(matches!(
            env.op(env::DxOp::FetchRawFrame(0)),
            env::DxOut::Bool(false)
        ));
        // SAFETY: `pbi_ptr` and `ref_ptr` are exclusively owned for this test.
        unsafe {
            assert_eq!((*pbi_ptr).num_output_frames, 0);
            assert!((*pbi_ptr).output_frames[0].is_null());
            assert_eq!((*ref_ptr).ref_count, 1);
        }
    }
}
