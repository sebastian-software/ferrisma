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
use crate::av1::common::av1_common_int::{
    av1_num_planes, frame_is_intra_only, get_ref_frame, lock_buffer_pool, unlock_buffer_pool,
};
use crate::av1::common::frame_buffers::{
    av1_alloc_internal_frame_buffers, av1_free_internal_frame_buffers, av1_get_frame_buffer,
    av1_release_frame_buffer,
};
use crate::av1::common::thread_common::av1_free_cdef_sync;
use crate::av1::common::tile_common::av1_get_uniform_tile_size;
use crate::av1::decoder::decoder::{
    av1_copy_new_frame_dec, av1_copy_reference_dec, av1_decoder_create, av1_decoder_remove,
    av1_get_frame_to_show, av1_get_raw_frame, av1_receive_compressed_data, av1_set_reference_dec,
    decrease_ref_count,
};
use crate::av1::decoder::grain_synthesis::av1_add_film_grain;
use crate::av1::decoder::types::*;
use crate::platform::c_assert;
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
    use crate::aom::aom_integer::aom_uleb_decode;
    use crate::av1::decoder::obu::core::{
        num_layers_from_operating_point_idc, parse_obu_header_and_size, BitCursor,
    };
    use crate::types::*;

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

    /// Parses stream metadata (dimensions, keyframe/intra-only flags, and
    /// layer counts) from an AV1 OBU or Annex-B packet. Returns `Ok(is_intra_only)`.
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
    pub(super) const fn mi_info_offset(
        mi_row: i32,
        mi_col: i32,
        mi_rows: i32,
        mi_cols: i32,
        mi_stride: i32,
    ) -> Option<usize> {
        if mi_row < 0 || mi_row >= mi_rows || mi_col < 0 || mi_col >= mi_cols {
            None
        } else {
            Some((mi_row * mi_stride + mi_col) as usize)
        }
    }
}

// SAFETY: caller guarantees `ctx` points to a valid `aom_codec_ctx_t` whose
// `config.dec`, if non-null, points to a valid `aom_codec_dec_cfg_t`.
unsafe extern "C-unwind" fn decoder_init(ctx: *mut aom_codec_ctx_t) -> aom_codec_err_t {
    if (*ctx).priv_0.is_null() {
        let priv_0 = aom_calloc(1, size_of::<aom_codec_alg_priv>()).cast::<aom_codec_alg_priv>();
        if priv_0.is_null() {
            return AOM_CODEC_MEM_ERROR;
        }
        (*ctx).priv_0 = priv_0.cast::<aom_codec_priv_t>();
        (*(*ctx).priv_0).init_flags = (*ctx).init_flags;
        (*priv_0).flushed = 0;
        (*priv_0).cfg.allow_lowbitdepth = u32::from(FORCE_HIGHBITDEPTH_DECODING == 0);
        if !(*ctx).config.dec.is_null() {
            (*priv_0).cfg = *(*ctx).config.dec;
            (*ctx).config.dec = &raw mut (*priv_0).cfg;
        }
        (*priv_0).num_grain_image_frame_buffers = 0;
        (*priv_0).row_mt = 1;
        (*priv_0).tile_mode = 0;
        (*priv_0).decode_tile_row = -1;
        (*priv_0).decode_tile_col = -1;
        (*priv_0).frame_size_limit = 0;
    }
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ctx` is an exclusively owned `aom_codec_alg_priv`
// allocated by `decoder_init`.
unsafe extern "C-unwind" fn decoder_destroy(ctx: *mut aom_codec_alg_priv_t) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if !(*ctx).frame_worker.is_null() {
        let worker: *mut AVxWorker = (*ctx).frame_worker;
        ((*aom_get_worker_interface()).end).expect("non-null function pointer")(worker);
        let frame_worker_data = (*worker).data1.cast::<FrameWorkerData>();
        if !frame_worker_data.is_null() && !(*frame_worker_data).pbi.is_null() {
            let pbi: *mut AV1Decoder = (*frame_worker_data).pbi;
            aom_free((*pbi).common.tpl_mvs.cast::<c_void>());
            (*pbi).common.tpl_mvs = ptr::null_mut();
            av1_remove_common(&raw mut (*pbi).common);
            av1_free_cdef_buffers(
                &raw mut (*pbi).common,
                &raw mut (*pbi).cdef_worker,
                &raw mut (*pbi).cdef_sync,
            );
            av1_free_cdef_sync(&raw mut (*pbi).cdef_sync);
            av1_free_restoration_buffers(&raw mut (*pbi).common);
            av1_decoder_remove(pbi);
        }
        aom_free(frame_worker_data.cast::<c_void>());
    }
    if !(*ctx).buffer_pool.is_null() {
        let pool = (*ctx).buffer_pool;
        let grain_fbs =
            (&raw mut (*ctx).grain_image_frame_buffers).cast::<aom_codec_frame_buffer_t>();
        for i in 0..(*ctx).num_grain_image_frame_buffers {
            ((*pool).release_fb_cb).expect("non-null function pointer")(
                (*pool).cb_priv,
                grain_fbs.add(i),
            );
        }
        av1_free_ref_frame_buffers(pool);
        av1_free_internal_frame_buffers(&raw mut (*pool).int_frame_buffers);
        crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
            &raw mut (*pool).pool_mutex,
        ));
    }
    aom_free((*ctx).frame_worker.cast::<c_void>());
    aom_free((*ctx).buffer_pool.cast::<c_void>());
    c_assert!(
        (*ctx).img.self_allocd == 0,
        c"!ctx->img.self_allocd",
        c"upstream/aom/av1/av1_dx_iface.c",
        155,
        c"decoder_destroy"
    );
    aom_img_free(&raw mut (*ctx).img);
    aom_free(ctx.cast::<c_void>());
    AOM_CODEC_OK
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
    let bytes = slice::from_raw_parts(data, data_sz);
    match core::peek_stream_info(bytes, &mut *si) {
        Ok(_) => AOM_CODEC_OK,
        Err(err) => err,
    }
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `si` is valid for writes.
unsafe extern "C-unwind" fn decoder_get_si(
    ctx: *mut aom_codec_alg_priv_t,
    si: *mut aom_codec_stream_info_t,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    *si = (*ctx).si;
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ctx` and `error` point to live structs, and
// `error` outlives any read of `(*ctx).base.err_detail`.
unsafe fn update_error_state(
    ctx: *mut aom_codec_alg_priv,
    error: *mut aom_internal_error_info,
) -> aom_codec_err_t {
    let code = (*error).error_code;
    if code != AOM_CODEC_OK {
        // Derive `err_detail` via `&raw mut` cast to `*const c_char` (never
        // `.detail.as_ptr()` or `&raw const` on a local) so subsequent raw
        // writes to `error.detail` keep Stacked/Tree Borrows provenance valid.
        (*ctx).base.err_detail = if (*error).has_detail != 0 {
            (&raw mut (*error).detail).cast::<c_char>().cast_const()
        } else {
            ptr::null()
        };
    }
    code
}

// SAFETY: caller guarantees `arg1` points to a valid `FrameWorkerData` whose
// `pbi` is initialized and `data[..data_size]` is readable.
unsafe extern "C-unwind" fn frame_worker_hook(arg1: *mut c_void, _arg2: *mut c_void) -> i32 {
    let frame_worker_data = arg1.cast::<FrameWorkerData>();
    let mut data: *const u8 = (*frame_worker_data).data;
    let result = av1_receive_compressed_data(
        (*frame_worker_data).pbi,
        (*frame_worker_data).data_size,
        &raw mut data,
    );
    (*frame_worker_data).data_end = data;
    if result != 0 {
        (*(*frame_worker_data).pbi).need_resync = 1;
    }
    i32::from(result == 0)
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` with
// `(*ctx).frame_worker.is_null()` and `(*ctx).buffer_pool.is_null()`.
unsafe fn init_decoder(ctx: *mut aom_codec_alg_priv) -> aom_codec_err_t {
    let winterface = aom_get_worker_interface();
    (*ctx).last_show_frame = ptr::null_mut();
    (*ctx).need_resync = 1;
    (*ctx).flushed = 0;

    let pool = aom_calloc(1, size_of::<BufferPool>()).cast::<BufferPool>();
    if pool.is_null() {
        return AOM_CODEC_MEM_ERROR;
    }
    (*ctx).buffer_pool = pool;
    (*pool).num_frame_bufs = (REF_FRAMES + 1 + INTER_REFS_PER_FRAME) as u8;
    (*pool).frame_bufs = aom_calloc((*pool).num_frame_bufs as usize, size_of::<RefCntBuffer>())
        .cast::<RefCntBuffer>();
    if (*pool).frame_bufs.is_null() {
        (*pool).num_frame_bufs = 0;
        aom_free(pool.cast::<c_void>());
        (*ctx).buffer_pool = ptr::null_mut();
        return AOM_CODEC_MEM_ERROR;
    }
    if crate::platform::sync_op(crate::platform::SyncOp::MutexInit(
        &raw mut (*pool).pool_mutex,
        ptr::null::<pthread_mutexattr_t>(),
    )) != 0
    {
        aom_free((*pool).frame_bufs.cast::<c_void>());
        (*pool).frame_bufs = ptr::null_mut();
        (*pool).num_frame_bufs = 0;
        aom_free(pool.cast::<c_void>());
        (*ctx).buffer_pool = ptr::null_mut();
        (*ctx).base.err_detail = c"Failed to allocate buffer pool mutex".as_ptr();
        return AOM_CODEC_MEM_ERROR;
    }

    let rollback_pool = |ctx: *mut aom_codec_alg_priv| {
        let pool = (*ctx).buffer_pool;
        if !pool.is_null() {
            crate::platform::sync_op(crate::platform::SyncOp::MutexDestroy(
                &raw mut (*pool).pool_mutex,
            ));
            aom_free((*pool).frame_bufs.cast::<c_void>());
            aom_free(pool.cast::<c_void>());
            (*ctx).buffer_pool = ptr::null_mut();
        }
    };

    let worker = aom_malloc(size_of::<AVxWorker>()).cast::<AVxWorker>();
    if worker.is_null() {
        rollback_pool(ctx);
        (*ctx).base.err_detail = c"Failed to allocate frame_worker".as_ptr();
        return AOM_CODEC_MEM_ERROR;
    }
    (*ctx).frame_worker = worker;
    ((*winterface).init).expect("non-null function pointer")(worker);
    (*worker).thread_name = c"aom frameworker".as_ptr();
    (*worker).data1 = aom_memalign(32, size_of::<FrameWorkerData>());
    if (*worker).data1.is_null() {
        ((*winterface).end).expect("non-null function pointer")(worker);
        aom_free(worker.cast::<c_void>());
        (*ctx).frame_worker = ptr::null_mut();
        rollback_pool(ctx);
        (*ctx).base.err_detail = c"Failed to allocate frame_worker_data".as_ptr();
        return AOM_CODEC_MEM_ERROR;
    }
    let frame_worker_data = (*worker).data1.cast::<FrameWorkerData>();
    ptr::write_bytes(
        frame_worker_data.cast::<u8>(),
        0,
        size_of::<FrameWorkerData>(),
    );
    let pbi = av1_decoder_create(pool);
    if pbi.is_null() {
        ((*winterface).end).expect("non-null function pointer")(worker);
        aom_free(frame_worker_data.cast::<c_void>());
        aom_free(worker.cast::<c_void>());
        (*ctx).frame_worker = ptr::null_mut();
        rollback_pool(ctx);
        (*ctx).base.err_detail = c"Failed to allocate frame_worker_data->pbi".as_ptr();
        return AOM_CODEC_MEM_ERROR;
    }
    (*frame_worker_data).pbi = pbi;
    (*frame_worker_data).frame_context_ready = 0;
    (*frame_worker_data).received_frame = 0;
    (*pbi).allow_lowbitdepth = (*ctx).cfg.allow_lowbitdepth as i32;
    (*pbi).max_threads = (*ctx).cfg.threads as i32;
    (*pbi).inv_tile_order = (*ctx).invert_tile_order;
    (*pbi).common.tiles.large_scale = (*ctx).tile_mode;
    (*pbi).is_annexb = (*ctx).is_annexb as i32;
    (*pbi).dec_tile_row = (*ctx).decode_tile_row;
    (*pbi).dec_tile_col = (*ctx).decode_tile_col;
    (*pbi).operating_point = (*ctx).operating_point;
    (*pbi).output_all_layers = (*ctx).output_all_layers;
    (*pbi).frame_size_limit = (*ctx).frame_size_limit;
    (*pbi).ext_tile_debug = (*ctx).ext_tile_debug;
    (*pbi).row_mt = (*ctx).row_mt;
    (*pbi).is_fwd_kf_present = 0;
    (*pbi).is_arf_frame_present = 0;
    (*worker).hook = Some(frame_worker_hook);

    // Initialize buffer callbacks.
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    (*cm).cur_frame = ptr::null_mut();
    (*cm).features.byte_alignment = (*ctx).byte_alignment;
    (*pbi).skip_loop_filter = (*ctx).skip_loop_filter;
    (*pbi).skip_film_grain = (*ctx).skip_film_grain;
    if (*ctx).get_ext_fb_cb.is_some() && (*ctx).release_ext_fb_cb.is_some() {
        (*pool).get_fb_cb = (*ctx).get_ext_fb_cb;
        (*pool).release_fb_cb = (*ctx).release_ext_fb_cb;
        (*pool).cb_priv = (*ctx).ext_priv;
    } else {
        (*pool).get_fb_cb = Some(av1_get_frame_buffer);
        (*pool).release_fb_cb = Some(av1_release_frame_buffer);
        if av1_alloc_internal_frame_buffers(&raw mut (*pool).int_frame_buffers) != 0 {
            aom_internal_error(
                &raw mut (*pbi).error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to initialize internal frame buffers".as_ptr(),
            );
        }
        (*pool).cb_priv = (&raw mut (*pool).int_frame_buffers).cast::<c_void>();
    }
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ctx` has an initialized `frame_worker` and `data`
// points to a readable pointer covering `data_sz` bytes.
unsafe fn decode_one(
    ctx: *mut aom_codec_alg_priv,
    data: *mut *const u8,
    data_sz: usize,
    user_priv: *mut c_void,
) -> aom_codec_err_t {
    let winterface = aom_get_worker_interface();
    if (*ctx).si.h == 0 {
        if (*data).is_null() || data_sz == 0 {
            return AOM_CODEC_INVALID_PARAM;
        }
        (*ctx).si.is_annexb = (*ctx).is_annexb;
        let bytes = slice::from_raw_parts(*data, data_sz);
        let is_intra_only = match core::peek_stream_info(bytes, &mut (*ctx).si) {
            Ok(intra_only) => intra_only,
            Err(res) => return res,
        };
        if (*ctx).si.is_kf == 0 && is_intra_only == 0 {
            return AOM_CODEC_ERROR;
        }
    }
    let worker = (*ctx).frame_worker;
    let frame_worker_data = (*worker).data1.cast::<FrameWorkerData>();
    let pbi = (*frame_worker_data).pbi;
    (*frame_worker_data).data = *data;
    (*frame_worker_data).data_size = data_sz;
    (*frame_worker_data).user_priv = user_priv;
    (*frame_worker_data).received_frame = 1;
    (*pbi).common.tiles.large_scale = (*ctx).tile_mode;
    (*pbi).dec_tile_row = (*ctx).decode_tile_row;
    (*pbi).dec_tile_col = (*ctx).decode_tile_col;
    (*pbi).ext_tile_debug = (*ctx).ext_tile_debug;
    (*pbi).row_mt = (*ctx).row_mt;
    (*pbi).ext_refs = (*ctx).ext_refs;
    (*pbi).is_annexb = (*ctx).is_annexb as i32;
    (*worker).had_error = 0;
    ((*winterface).execute).expect("non-null function pointer")(worker);
    *data = (*frame_worker_data).data_end;
    if (*worker).had_error != 0 {
        return update_error_state(ctx, &raw mut (*pbi).error);
    }
    if core::should_clear_resync(
        (*ctx).need_resync,
        (*pbi).need_resync,
        frame_is_intra_only(&raw const (*pbi).common) != 0,
    ) {
        (*ctx).need_resync = 0;
    }
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// when `data` is non-null with `data_sz > 0`, `data[..data_sz]` is readable.
unsafe extern "C-unwind" fn decoder_decode(
    ctx: *mut aom_codec_alg_priv_t,
    data: *const u8,
    data_sz: usize,
    user_priv: *mut c_void,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    // Release any pending output frames and grain buffers from the prior call.
    if !(*ctx).frame_worker.is_null() {
        let pool = (*ctx).buffer_pool;
        lock_buffer_pool(pool);
        let worker = (*ctx).frame_worker;
        let pbi = (*(*worker).data1.cast::<FrameWorkerData>()).pbi;
        for j in 0..(*pbi).num_output_frames {
            decrease_ref_count((*pbi).output_frames[j], pool);
        }
        (*pbi).num_output_frames = 0;
        unlock_buffer_pool(pool);
        let grain_fbs =
            (&raw mut (*ctx).grain_image_frame_buffers).cast::<aom_codec_frame_buffer_t>();
        for j in 0..(*ctx).num_grain_image_frame_buffers {
            let fb = grain_fbs.add(j);
            ((*pool).release_fb_cb).expect("non-null function pointer")((*pool).cb_priv, fb);
            (*fb).data = ptr::null_mut();
            (*fb).size = 0;
            (*fb).priv_0 = ptr::null_mut();
        }
        (*ctx).num_grain_image_frame_buffers = 0;
    }

    if data.is_null() && data_sz == 0 {
        (*ctx).flushed = 1;
        return AOM_CODEC_OK;
    }
    if data.is_null() || data_sz == 0 {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ctx).flushed = 0;
    if (*ctx).frame_worker.is_null() {
        let res = init_decoder(ctx);
        if res != AOM_CODEC_OK {
            return res;
        }
    }

    let full_input = slice::from_raw_parts(data, data_sz);
    let (mut pos, end_pos) = if (*ctx).is_annexb != 0 {
        match core::parse_annexb_temporal_unit(full_input) {
            Ok((hdr_len, tu_size)) => (hdr_len, hdr_len + tu_size),
            Err(err) => return err,
        }
    } else {
        (0usize, data_sz)
    };

    let mut res: aom_codec_err_t = AOM_CODEC_OK;
    while pos < end_pos {
        let frame_size = if (*ctx).is_annexb != 0 {
            match core::parse_annexb_frame_size(&full_input[pos..end_pos]) {
                Ok((hdr_len, sz)) => {
                    pos += hdr_len;
                    sz
                }
                Err(err) => return err,
            }
        } else {
            end_pos - pos
        };
        let mut frame_ptr = data.add(pos);
        res = decode_one(ctx, &raw mut frame_ptr, frame_size, user_priv);
        if res != AOM_CODEC_OK {
            return res;
        }
        pos = frame_ptr.offset_from(data) as usize;
        if pos < end_pos {
            pos += core::skip_zero_bytes(&full_input[pos..end_pos]);
        }
    }
    res
}

// SAFETY: caller guarantees `priv_0` points to a valid `AllocCbParam` with
// live `pool` and `fb` pointers.
unsafe extern "C-unwind" fn alloc_with_get_frame_buffer_cb(
    priv_0: *mut c_void,
    size: usize,
) -> *mut c_void {
    let param = priv_0.cast::<AllocCbParam>();
    let pool = (*param).pool;
    let fb = (*param).fb;
    if ((*pool).get_fb_cb).expect("non-null function pointer")((*pool).cb_priv, size, fb) < 0 {
        return ptr::null_mut();
    }
    if (*fb).data.is_null() || (*fb).size < size {
        return ptr::null_mut();
    }
    (*fb).data.cast::<c_void>()
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// `iter` is null or points to a valid `aom_codec_iter_t` cursor.
unsafe extern "C-unwind" fn decoder_get_frame(
    ctx: *mut aom_codec_alg_priv_t,
    iter: *mut aom_codec_iter_t,
) -> *mut aom_image_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if iter.is_null() || (*ctx).frame_worker.is_null() {
        return ptr::null_mut();
    }
    let index = iter.cast::<usize>();
    let winterface = aom_get_worker_interface();
    let worker = (*ctx).frame_worker;
    let frame_worker_data = (*worker).data1.cast::<FrameWorkerData>();
    let pbi = (*frame_worker_data).pbi;
    (*pbi).error.error_code = AOM_CODEC_OK;
    (*pbi).error.has_detail = 0;
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let tiles: *mut CommonTileParams = &raw mut (*cm).tiles;
    if ((*winterface).sync).expect("non-null function pointer")(worker) == 0 {
        (*frame_worker_data).received_frame = 0;
        (*ctx).need_resync = 1;
        return ptr::null_mut();
    }
    if (*frame_worker_data).received_frame == 1 {
        (*frame_worker_data).received_frame = 0;
        if core::should_clear_resync(
            (*ctx).need_resync,
            (*pbi).need_resync,
            frame_is_intra_only(cm) != 0,
        ) {
            (*ctx).need_resync = 0;
        }
    }
    let mut sd: *mut YV12_BUFFER_CONFIG = ptr::null_mut();
    let mut grain_params: *mut aom_film_grain_t = ptr::null_mut();
    if av1_get_raw_frame(pbi, *index, &raw mut sd, &raw mut grain_params) != 0 {
        return ptr::null_mut();
    }
    let output_frame_buf: *mut RefCntBuffer = (*pbi).output_frames[*index];
    (*ctx).last_show_frame = output_frame_buf;
    if (*ctx).need_resync != 0 {
        return ptr::null_mut();
    }
    let move_metadata = |pbi: *mut AV1Decoder, img: *mut aom_image_t| {
        if !(*pbi).metadata.is_null() && !img.is_null() {
            c_assert!(
                (*img).metadata.is_null(),
                c"!img->metadata",
                c"upstream/aom/av1/av1_dx_iface.c",
                802,
                c"move_decoder_metadata_to_img"
            );
            (*img).metadata = (*pbi).metadata;
            (*pbi).metadata = ptr::null_mut();
        }
    };
    aom_img_remove_metadata(&raw mut (*ctx).img);
    yuvconfig2image(&raw mut (*ctx).img, sd, (*frame_worker_data).user_priv);
    move_metadata(pbi, &raw mut (*ctx).img);
    if (*pbi).ext_tile_debug == 0 && (*tiles).large_scale != 0 {
        *index = (*index).wrapping_add(1);
        aom_img_remove_metadata(&raw mut (*ctx).img);
        yuvconfig2image(
            &raw mut (*ctx).img,
            &raw mut (*pbi).tile_list_outbuf,
            ptr::null_mut(),
        );
        move_metadata(pbi, &raw mut (*ctx).img);
        return &raw mut (*ctx).img;
    }

    let num_planes = av1_num_planes(cm);
    if (*pbi).ext_tile_debug != 0 && (*tiles).single_tile_decoding != 0 && (*pbi).dec_tile_row >= 0
    {
        let mut tile_width = 0i32;
        let mut tile_height = 0i32;
        if !av1_get_uniform_tile_size(cm, &raw mut tile_width, &raw mut tile_height) {
            return ptr::null_mut();
        }
        let crop = core::compute_single_tile_row_crop(
            (*pbi).dec_tile_row,
            (*tiles).rows,
            tile_height,
            (*cm).mi_params.mi_rows,
            num_planes,
            (*ctx).img.y_chroma_shift,
            (*ctx).img.stride,
        );
        (*ctx).img.planes[0] = (*ctx).img.planes[0].offset(crop.plane_offsets[0]);
        if num_planes > 1 {
            for plane in 1..MAX_MB_PLANE as usize {
                (*ctx).img.planes[plane] =
                    (*ctx).img.planes[plane].offset(crop.plane_offsets[plane]);
            }
        }
        (*ctx).img.d_h = crop.display_dim;
    }
    if (*pbi).ext_tile_debug != 0 && (*tiles).single_tile_decoding != 0 && (*pbi).dec_tile_col >= 0
    {
        let mut tile_width = 0i32;
        let mut tile_height = 0i32;
        if !av1_get_uniform_tile_size(cm, &raw mut tile_width, &raw mut tile_height) {
            return ptr::null_mut();
        }
        let crop = core::compute_single_tile_col_crop(
            (*pbi).dec_tile_col,
            (*tiles).cols,
            tile_width,
            (*cm).mi_params.mi_cols,
            num_planes,
            (*ctx).img.x_chroma_shift,
            (*ctx).img.fmt & AOM_IMG_FMT_HIGHBITDEPTH as u32 != 0,
        );
        (*ctx).img.planes[0] = (*ctx).img.planes[0].offset(crop.plane_offsets[0]);
        if num_planes > 1 {
            for plane in 1..MAX_MB_PLANE as usize {
                (*ctx).img.planes[plane] =
                    (*ctx).img.planes[plane].offset(crop.plane_offsets[plane]);
            }
        }
        (*ctx).img.d_w = crop.display_dim;
    }

    (*ctx).img.fb_priv = (*output_frame_buf).raw_frame_buffer.priv_0;
    let img: *mut aom_image_t = &raw mut (*ctx).img;
    (*img).temporal_id = (*output_frame_buf).temporal_id;
    (*img).spatial_id = (*output_frame_buf).spatial_id;
    if (*pbi).skip_film_grain != 0 {
        (*grain_params).apply_grain = 0;
    }

    let res: *mut aom_image_t = if (*grain_params).apply_grain == 0 {
        img
    } else {
        let record_grain_err = |pbi: *mut AV1Decoder, grain_err: aom_codec_err_t| {
            (*pbi).error.error_code = grain_err;
            (*pbi).error.has_detail = 1;
            let msg = core::grain_error_detail_bytes(grain_err);
            ptr::copy_nonoverlapping(
                msg.as_ptr().cast::<c_char>(),
                (&raw mut (*pbi).error.detail).cast::<c_char>(),
                msg.len(),
            );
        };
        let grain_idx = (*ctx).num_grain_image_frame_buffers;
        if grain_idx >= (*ctx).grain_image_frame_buffers.len() {
            record_grain_err(pbi, AOM_CODEC_MEM_ERROR);
            return ptr::null_mut();
        }
        let w_even = core::even_dimension((*img).d_w);
        let h_even = core::even_dimension((*img).d_h);
        let pool = (*ctx).buffer_pool;
        let fb = (&raw mut (*ctx).grain_image_frame_buffers)
            .cast::<aom_codec_frame_buffer_t>()
            .add(grain_idx);
        let mut param = AllocCbParam { pool, fb };
        let grain_img: *mut aom_image_t = &raw mut (*ctx).image_with_grain;
        if aom_img_alloc_with_cb(
            grain_img,
            (*img).fmt,
            w_even,
            h_even,
            16,
            Some(alloc_with_get_frame_buffer_cb),
            (&raw mut param).cast::<c_void>(),
        )
        .is_null()
        {
            record_grain_err(pbi, AOM_CODEC_MEM_ERROR);
            return ptr::null_mut();
        }
        (*grain_img).user_priv = (*img).user_priv;
        (*grain_img).fb_priv = (*fb).priv_0;
        let grain_status = av1_add_film_grain(grain_params, img, grain_img);
        if grain_status != 0 {
            ((*pool).release_fb_cb).expect("non-null function pointer")((*pool).cb_priv, fb);
            let grain_err = if grain_status == AOM_CODEC_MEM_ERROR as i32 {
                AOM_CODEC_MEM_ERROR
            } else {
                AOM_CODEC_CORRUPT_FRAME
            };
            record_grain_err(pbi, grain_err);
            return ptr::null_mut();
        }
        (*ctx).num_grain_image_frame_buffers = grain_idx + 1;
        grain_img
    };

    *index = (*index).wrapping_add(1);
    res
}

// SAFETY: caller guarantees `ctx` is an initialized `aom_codec_alg_priv` and
// callbacks, when `Some`, are valid to invoke with `cb_priv`.
unsafe extern "C-unwind" fn decoder_set_fb_fn(
    ctx: *mut aom_codec_alg_priv_t,
    cb_get: aom_get_frame_buffer_cb_fn_t,
    cb_release: aom_release_frame_buffer_cb_fn_t,
    cb_priv: *mut c_void,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    if cb_get.is_none() || cb_release.is_none() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if !(*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    (*ctx).get_ext_fb_cb = cb_get;
    (*ctx).release_ext_fb_cb = cb_release;
    (*ctx).ext_priv = cb_priv;
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut av1_ref_frame_t`.
unsafe extern "C-unwind" fn ctrl_set_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let frame = args.next_arg::<*mut av1_ref_frame_t>();
    if frame.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let worker = (*ctx).frame_worker;
    if worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*worker).data1.cast::<FrameWorkerData>()).pbi;
    let mut sd = core::empty_dec_yv12();
    image2yuvconfig(&raw const (*frame).img, &raw mut sd);
    let error: *mut aom_internal_error_info = (*pbi).common.error;
    match crate::jump::scope((&raw mut (*error).jmp).cast(), || {
        (*error).setjmp = 1;
        av1_set_reference_dec(
            &raw mut (*pbi).common,
            (*frame).idx,
            (*frame).use_external_ref,
            &raw mut sd,
        );
        (*error).setjmp = 0;
        AOM_CODEC_OK
    }) {
        Some(value) => value,
        None => {
            (*error).setjmp = 0;
            (*error).error_code
        }
    }
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut av1_ref_frame_t`.
unsafe extern "C-unwind" fn ctrl_copy_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let frame: *const av1_ref_frame_t = args.next_arg::<*mut av1_ref_frame_t>();
    if frame.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let worker = (*ctx).frame_worker;
    if worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*worker).data1.cast::<FrameWorkerData>()).pbi;
    let mut sd = core::empty_dec_yv12();
    image2yuvconfig(&raw const (*frame).img, &raw mut sd);
    av1_copy_reference_dec(pbi, (*frame).idx, &raw mut sd)
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut av1_ref_frame_t`.
unsafe extern "C-unwind" fn ctrl_get_reference(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let data = args.next_arg::<*mut av1_ref_frame_t>();
    if data.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let worker = (*ctx).frame_worker;
    if worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*worker).data1.cast::<FrameWorkerData>()).pbi;
    let fb = get_ref_frame(&raw mut (*pbi).common, (*data).idx);
    if fb.is_null() {
        return AOM_CODEC_ERROR;
    }
    yuvconfig2image(&raw mut (*data).img, fb, ptr::null_mut());
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut aom_image_t`.
unsafe extern "C-unwind" fn ctrl_get_new_frame_image(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let new_img = args.next_arg::<*mut aom_image_t>();
    if new_img.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let worker = (*ctx).frame_worker;
    if worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*worker).data1.cast::<FrameWorkerData>()).pbi;
    let mut new_frame = core::empty_dec_yv12();
    if av1_get_frame_to_show(pbi, &raw mut new_frame) == 0 {
        yuvconfig2image(new_img, &raw const new_frame, ptr::null_mut());
        AOM_CODEC_OK
    } else {
        AOM_CODEC_ERROR
    }
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut aom_image_t`.
unsafe extern "C-unwind" fn ctrl_copy_new_frame_image(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let img = args.next_arg::<*mut aom_image_t>();
    if img.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let worker = (*ctx).frame_worker;
    if worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*worker).data1.cast::<FrameWorkerData>()).pbi;
    let mut new_frame = core::empty_dec_yv12();
    if av1_get_frame_to_show(pbi, &raw mut new_frame) == 0 {
        let mut sd = core::empty_dec_yv12();
        image2yuvconfig(img, &raw mut sd);
        av1_copy_new_frame_dec(&raw mut (*pbi).common, &raw mut new_frame, &raw mut sd)
    } else {
        AOM_CODEC_ERROR
    }
}

macro_rules! dec_set_ctx_ctrl {
    ($fn_name:ident, $arg_ty:ty, $field:ident $(as $cast_ty:ty)?) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
        // `aom_codec_control` and `args` supplies a `$arg_ty` parameter.
        unsafe extern "C-unwind" fn $fn_name(
            ctx: *mut aom_codec_alg_priv_t,
            mut args: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let ctx: *mut aom_codec_alg_priv = ctx.cast();
            (*ctx).$field = args.next_arg::<$arg_ty>() $(as $cast_ty)?;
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
            let ctx: *mut aom_codec_alg_priv = ctx.cast();
            let val = args.next_arg::<i32>();
            (*ctx).$field = val;
            if !(*ctx).frame_worker.is_null() {
                let pbi = (*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi;
                (*pbi).$field = val;
            }
            AOM_CODEC_OK
        }
    };
}

dec_set_pbi_ctrl!(ctrl_set_skip_loop_filter, skip_loop_filter);
dec_set_pbi_ctrl!(ctrl_set_skip_film_grain, skip_film_grain);

macro_rules! dec_get_pbi_ctrl {
    ($fn_name:ident, $out_ty:ty, |$pbi:ident| $expr:expr) => {
        // SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
        // `aom_codec_control` and `args` supplies `*mut $out_ty`.
        unsafe extern "C-unwind" fn $fn_name(
            ctx: *mut aom_codec_alg_priv_t,
            mut args: ::core::ffi::VaList<'_>,
        ) -> aom_codec_err_t {
            let ctx: *mut aom_codec_alg_priv = ctx.cast();
            let out = args.next_arg::<*mut $out_ty>();
            if out.is_null() {
                return AOM_CODEC_INVALID_PARAM;
            }
            if (*ctx).frame_worker.is_null() {
                return AOM_CODEC_ERROR;
            }
            let $pbi: *const AV1Decoder =
                (*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi;
            *out = $expr;
            AOM_CODEC_OK
        }
    };
}

dec_get_pbi_ctrl!(ctrl_get_last_ref_updates, i32, |pbi| (*pbi)
    .common
    .current_frame
    .refresh_frame_flags);
dec_get_pbi_ctrl!(ctrl_get_last_quantizer, i32, |pbi| (*pbi)
    .common
    .quant_params
    .base_qindex);
dec_get_pbi_ctrl!(ctrl_get_base_q_idx, i32, |pbi| (*pbi)
    .common
    .quant_params
    .base_qindex);
dec_get_pbi_ctrl!(ctrl_get_fwd_kf_value, i32, |pbi| (*pbi).is_fwd_kf_present);
dec_get_pbi_ctrl!(ctrl_get_altref_present, i32, |pbi| (*pbi)
    .is_arf_frame_present);
dec_get_pbi_ctrl!(ctrl_get_show_existing_frame_flag, i32, |pbi| (*pbi)
    .common
    .show_existing_frame);
dec_get_pbi_ctrl!(ctrl_get_show_frame_flag, i32, |pbi| (*pbi)
    .common
    .show_frame);
dec_get_pbi_ctrl!(ctrl_get_order_hint, u32, |pbi| (*pbi)
    .common
    .current_frame
    .order_hint);
dec_get_pbi_ctrl!(ctrl_get_bit_depth, u32, |pbi| (*(*pbi).common.seq_params)
    .bit_depth);
dec_get_pbi_ctrl!(
    ctrl_get_tile_count,
    u32,
    |pbi| ((*pbi).tile_count_minus_1 + 1) as u32
);
dec_get_pbi_ctrl!(ctrl_get_frame_flags, i32, |pbi| {
    core::compute_frame_flags(
        (*pbi).common.current_frame.frame_type,
        (*pbi).common.show_frame,
        (*pbi).common.features.error_resilient_mode,
    )
});
dec_get_pbi_ctrl!(ctrl_get_sb_size, aom_superblock_size_t, |pbi| {
    core::superblock_size_ctrl((*pbi).seq_params.sb_size)
});
dec_get_pbi_ctrl!(ctrl_get_img_format, aom_img_fmt_t, |pbi| {
    let seq = (*pbi).common.seq_params;
    core::img_format_from_subsampling(
        (*seq).subsampling_x,
        (*seq).subsampling_y,
        (*seq).use_highbitdepth as i32,
    )
});

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut aom_tile_info`.
unsafe extern "C-unwind" fn ctrl_get_tile_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let tile_info = args.next_arg::<*mut aom_tile_info>();
    if tile_info.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi;
    core::populate_tile_info(
        &(*pbi).common.tiles,
        (*pbi).num_tile_groups,
        &mut *tile_info,
    );
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut aom_screen_content_tools_info`.
unsafe extern "C-unwind" fn ctrl_get_screen_content_tools_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let sc_info = args.next_arg::<*mut aom_screen_content_tools_info>();
    if sc_info.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi;
    (*sc_info).allow_screen_content_tools =
        (*pbi).common.features.allow_screen_content_tools as i32;
    (*sc_info).allow_intrabc = (*pbi).common.features.allow_intrabc as i32;
    (*sc_info).force_integer_mv = (*pbi).common.features.cur_frame_force_integer_mv as i32;
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut aom_still_picture_info`.
unsafe extern "C-unwind" fn ctrl_get_still_picture(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let info = args.next_arg::<*mut aom_still_picture_info>();
    if info.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi;
    (*info).is_still_picture = (*pbi).seq_params.still_picture as i32;
    (*info).is_reduced_still_picture_hdr = (*pbi).seq_params.reduced_still_picture_hdr as i32;
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut aom_s_frame_info`.
unsafe extern "C-unwind" fn ctrl_get_s_frame_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let info = args.next_arg::<*mut aom_s_frame_info>();
    if info.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi;
    (*info).is_s_frame = (*pbi).sframe_info.is_s_frame;
    (*info).is_s_frame_at_altref = (*pbi).sframe_info.is_s_frame_at_altref;
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut i32`.
unsafe extern "C-unwind" fn ctrl_get_frame_corrupted(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let corrupted = args.next_arg::<*mut i32>();
    if corrupted.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi;
    if (*pbi).seen_frame_header != 0 && (*pbi).num_output_frames == 0 {
        return AOM_CODEC_ERROR;
    }
    if !(*ctx).last_show_frame.is_null() {
        *corrupted = (*(*ctx).last_show_frame).buf.corrupted;
    }
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut i32` pointing to 2 writable `i32`s.
unsafe extern "C-unwind" fn ctrl_get_frame_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let frame_size = args.next_arg::<*mut i32>();
    if frame_size.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let cm = &raw const (*(*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi).common;
    *frame_size = (*cm).width;
    *frame_size.add(1) = (*cm).height;
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut aom_tile_data`.
unsafe extern "C-unwind" fn ctrl_get_frame_header_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let info = args.next_arg::<*mut aom_tile_data>();
    if info.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi;
    (*info).coded_tile_data_size = (*pbi).obu_size_hdr.size;
    (*info).coded_tile_data = (*pbi).obu_size_hdr.data.cast::<c_void>();
    (*info).extra_size = (*pbi).frame_header_size;
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut aom_tile_data`.
unsafe extern "C-unwind" fn ctrl_get_tile_data(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let tile_data = args.next_arg::<*mut aom_tile_data>();
    if tile_data.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let pbi = (*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi;
    let Some((row, col)) = core::validate_tile_coords((*pbi).dec_tile_row, (*pbi).dec_tile_col)
    else {
        return AOM_CODEC_ERROR;
    };
    let buf = &raw const (*pbi).tile_buffers[row][col];
    (*tile_data).coded_tile_data_size = (*buf).size;
    (*tile_data).coded_tile_data = (*buf).data.cast::<c_void>();
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut av1_ext_ref_frame_t` whose
// `img` array contains at least `num` readable `aom_image_t` entries.
unsafe extern "C-unwind" fn ctrl_set_ext_ref_ptr(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let ext_frames = args.next_arg::<*mut av1_ext_ref_frame_t>();
    if ext_frames.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let num = (*ext_frames).num;
    if num > MAX_EXTERNAL_REFERENCES {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ctx).ext_refs.num = num;
    let refs_base = (&raw mut (*ctx).ext_refs.refs).cast::<YV12_BUFFER_CONFIG>();
    for i in 0..num.max(0) as usize {
        let img = (*ext_frames).img;
        (*ext_frames).img = img.add(1);
        image2yuvconfig(img, refs_base.add(i));
    }
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut i32` pointing to 2 writable `i32`s.
unsafe extern "C-unwind" fn ctrl_get_render_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let render_size = args.next_arg::<*mut i32>();
    if render_size.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let cm = &raw const (*(*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi).common;
    *render_size = (*cm).render_width;
    *render_size.add(1) = (*cm).render_height;
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `*mut u32`.
unsafe extern "C-unwind" fn ctrl_get_tile_size(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let tile_size = args.next_arg::<*mut u32>();
    if tile_size.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let cm = &raw const (*(*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi).common;
    let mut tile_width = 0i32;
    let mut tile_height = 0i32;
    if !av1_get_uniform_tile_size(cm, &raw mut tile_width, &raw mut tile_height) {
        return AOM_CODEC_CORRUPT_FRAME;
    }
    *tile_size = core::pack_tile_size(tile_width, tile_height);
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies `(i32, i32, *mut MB_MODE_INFO)`.
unsafe extern "C-unwind" fn ctrl_get_mi_info(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let mi_row = args.next_arg::<i32>();
    let mi_col = args.next_arg::<i32>();
    let mi = args.next_arg::<*mut MB_MODE_INFO>();
    if mi.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    if (*ctx).frame_worker.is_null() {
        return AOM_CODEC_ERROR;
    }
    let frame_worker_data = (*(*ctx).frame_worker).data1.cast::<FrameWorkerData>();
    if frame_worker_data.is_null() {
        return AOM_CODEC_ERROR;
    }
    let cm = &raw const (*(*frame_worker_data).pbi).common;
    let Some(offset) = core::mi_info_offset(
        mi_row,
        mi_col,
        (*cm).mi_params.mi_rows,
        (*cm).mi_params.mi_cols,
        (*cm).mi_params.mi_stride,
    ) else {
        return AOM_CODEC_INVALID_PARAM;
    };
    *mi = **(*cm).mi_params.mi_grid_base.add(offset);
    AOM_CODEC_OK
}

// SAFETY: `ctx` is an initialized `aom_codec_alg_priv` passed by
// `aom_codec_control` and `args` supplies an `i32` byte alignment.
unsafe extern "C-unwind" fn ctrl_set_byte_alignment(
    ctx: *mut aom_codec_alg_priv_t,
    mut args: ::core::ffi::VaList<'_>,
) -> aom_codec_err_t {
    let ctx: *mut aom_codec_alg_priv = ctx.cast();
    let byte_alignment = args.next_arg::<i32>();
    if !core::validate_byte_alignment(byte_alignment) {
        return AOM_CODEC_INVALID_PARAM;
    }
    (*ctx).byte_alignment = byte_alignment;
    if !(*ctx).frame_worker.is_null() {
        let pbi = (*(*(*ctx).frame_worker).data1.cast::<FrameWorkerData>()).pbi;
        (*pbi).common.features.byte_alignment = byte_alignment;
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
        // Minimal reduced still-picture sequence header + frame OBU:
        // OBU_SEQUENCE_HEADER (type=1, has_size=1): 0x0a, size=4
        //   profile=0 (000), still=1, reduced=1, level=0 (00000) -> 10 bits: 00011000_00
        //   num_bits_width-1=7 (0111 -> 8 bits), num_bits_height-1=7 (0111 -> 8 bits)
        //   max_frame_width-1=63 (00111111 -> 64), max_frame_height-1=31 (00011111 -> 32)
        // Bitstream bytes (34 bits -> 5 bytes):
        //   byte0: 00011000 = 0x18
        //   byte1: 00_0111_01 = 0x1d
        //   byte2: 11_001111 = 0xcf
        //   byte3: 11_000111 = 0xc7
        //   byte4: 11_000000 = 0xc0
        // OBU_FRAME (type=6, has_size=1): 0x32, size=1, payload=0x00
        let stream = [0x0au8, 0x05, 0x18, 0x1d, 0xcf, 0xc7, 0xc0, 0x32, 0x01, 0x00];
        let mut si = zeroed_si();
        let intra_only = core::peek_stream_info(&stream, &mut si).expect("valid stream");
        assert_eq!(si.w, 64);
        assert_eq!(si.h, 32);
        assert_eq!(si.is_kf, 1);
        assert_eq!(si.number_spatial_layers, 1);
        assert_eq!(si.number_temporal_layers, 1);
        assert_eq!(intra_only, 0);

        // With leading temporal delimiter OBU (type=2, has_size=1, size=0 -> 0x12, 0x00).
        let mut with_td = vec![0x12u8, 0x00];
        with_td.extend_from_slice(&stream);
        let mut si_td = zeroed_si();
        core::peek_stream_info(&with_td, &mut si_td).expect("valid stream with TD");
        assert_eq!((si_td.w, si_td.h, si_td.is_kf), (64, 32, 1));

        // Empty and truncated inputs return clean errors.
        let mut si_err = zeroed_si();
        assert_eq!(
            core::peek_stream_info(&[], &mut si_err),
            Err(AOM_CODEC_INVALID_PARAM)
        );
        assert_eq!(
            core::peek_stream_info(&[0x0a, 0x10, 0x18], &mut si_err),
            Err(AOM_CODEC_CORRUPT_FRAME)
        );
        // Invalid: still_picture=0, reduced_still_picture_hdr=1.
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

            // Exercise setter and invalid-parameter controls under Miri.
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

            // Verify `update_error_state` preserves Stacked/Tree Borrows provenance
            // across subsequent raw writes to `error.detail` (PR #812 regression).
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
                update_error_state(priv_ptr, err_info),
                AOM_CODEC_CORRUPT_FRAME
            );
            let first = CStr::from_ptr((*priv_ptr).base.err_detail)
                .to_str()
                .expect("utf8");
            assert_eq!(first, "Grain synthesis failed\n");

            // Mutate `err_info.detail` via raw pointer after `err_detail` was stored,
            // then re-read through `(*priv_ptr).base.err_detail`.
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
}
