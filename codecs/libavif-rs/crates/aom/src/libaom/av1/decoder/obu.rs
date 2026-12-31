/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/decoder/obu.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use ::core::ffi::c_void;
use ::core::mem::{size_of, MaybeUninit};
use ::core::{ptr, slice};

use crate::aom::aom_codec::aom_internal_error;
use crate::aom::aom_image::{
    aom_img_metadata_alloc, aom_img_metadata_array_alloc, aom_img_metadata_free,
};
use crate::aom_dsp::bitreader_buffer::{aom_rb_bytes_read, aom_rb_read_bit};
use crate::aom_scale::generic::yv12config::aom_alloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::{
    aom_yv12_partial_copy_u_c, aom_yv12_partial_copy_v_c, aom_yv12_partial_copy_y_c,
};
use crate::av1::common::av1_common_int::av1_num_planes;
use crate::av1::common::tile_common::av1_get_uniform_tile_size;
use crate::av1::decoder::decodeframe::{
    av1_check_trailing_bits, av1_decode_frame_headers_and_setup, av1_decode_tg_tiles_and_wrapup,
    av1_init_read_bit_buffer, av1_read_color_config, av1_read_sequence_header,
    av1_set_single_tile_decoding_mode,
};
use crate::av1::decoder::decoder::av1_set_reference_dec;
use crate::av1::decoder::types::*;
use crate::platform::c_assert;
use crate::types::*;
use libc::realloc;

pub const CONFIG_MAX_DECODE_PROFILE: i32 = 2;
pub const CONFIG_NORMAL_TILE_MODE: i32 = 0;

#[forbid(unsafe_code)]
pub(crate) mod core {
    use ::core::mem::MaybeUninit;

    use super::CONFIG_MAX_DECODE_PROFILE;
    use crate::aom::aom_integer::aom_uleb_decode;
    use crate::av1::common::av1_common_int::is_valid_seq_level_idx;
    use crate::av1::common::timing::av1_max_level_bitrate;
    use crate::platform::c_assert;
    use crate::types::*;

    // Verify `are_seq_headers_consistent` covers the exact 360-byte prefix
    // up to `SequenceHeader::op_params` checked by upstream `memcmp`.
    const _: () = assert!(::core::mem::offset_of!(SequenceHeader, op_params) == 360);

    /// Safe bit reader over a byte slice supporting both checked (OBU decode)
    /// and zero-padded (stream-info peek) reads.
    pub(crate) struct BitCursor<'a> {
        buf: &'a [u8],
        bit_offset: u32,
    }

    impl<'a> BitCursor<'a> {
        #[inline]
        pub(crate) const fn new(buf: &'a [u8]) -> Self {
            Self { buf, bit_offset: 0 }
        }

        #[inline]
        pub(crate) const fn with_offset(buf: &'a [u8], bit_offset: u32) -> Self {
            Self { buf, bit_offset }
        }

        #[inline]
        pub(crate) const fn bit_offset(&self) -> u32 {
            self.bit_offset
        }

        #[inline]
        pub(crate) fn read_bit_checked(&mut self) -> Result<i32, ()> {
            let off = self.bit_offset;
            let p = (off >> 3) as usize;
            let q = 7 - (off & 7) as i32;
            if p < self.buf.len() {
                let bit = (self.buf[p] as i32 >> q) & 1;
                self.bit_offset = off.wrapping_add(1);
                Ok(bit)
            } else {
                Err(())
            }
        }

        #[inline]
        pub(crate) fn read_literal_checked(&mut self, bits: i32) -> Result<i32, ()> {
            c_assert!(
                bits <= 31,
                c"bits <= 31",
                c"upstream/aom/aom_dsp/bitreader_buffer.c",
                40,
                c"aom_rb_read_literal"
            );
            let mut value = 0i32;
            let mut bit = bits - 1;
            while bit >= 0 {
                value |= self.read_bit_checked()? << bit;
                bit -= 1;
            }
            Ok(value)
        }

        #[inline]
        pub(crate) fn read_unsigned_literal_checked(&mut self, bits: i32) -> Result<u32, ()> {
            c_assert!(
                bits <= 32,
                c"bits <= 32",
                c"upstream/aom/aom_dsp/bitreader_buffer.c",
                48,
                c"aom_rb_read_unsigned_literal"
            );
            let mut value = 0u32;
            let mut bit = bits - 1;
            while bit >= 0 {
                value |= (self.read_bit_checked()? as u32) << bit;
                bit -= 1;
            }
            Ok(value)
        }

        #[inline]
        pub(crate) fn read_uvlc_checked(&mut self) -> Result<u32, ()> {
            let mut leading_zeros = 0i32;
            while leading_zeros < 32 && self.read_bit_checked()? == 0 {
                leading_zeros += 1;
            }
            if leading_zeros == 32 {
                return Ok(u32::MAX);
            }
            let base = (1u32 << leading_zeros).wrapping_sub(1);
            let value = self.read_literal_checked(leading_zeros)? as u32;
            Ok(base.wrapping_add(value))
        }

        #[inline]
        pub(crate) fn read_bit_padded(&mut self) -> i32 {
            let off = self.bit_offset;
            let p = (off >> 3) as usize;
            let q = 7 - (off & 7) as i32;
            if p < self.buf.len() {
                let bit = (self.buf[p] as i32 >> q) & 1;
                self.bit_offset = off.wrapping_add(1);
                bit
            } else {
                0
            }
        }

        #[inline]
        pub(crate) fn read_literal_padded(&mut self, bits: i32) -> i32 {
            c_assert!(
                bits <= 31,
                c"bits <= 31",
                c"upstream/aom/aom_dsp/bitreader_buffer.c",
                40,
                c"aom_rb_read_literal"
            );
            let mut value = 0i32;
            let mut bit = bits - 1;
            while bit >= 0 {
                value |= self.read_bit_padded() << bit;
                bit -= 1;
            }
            value
        }

        #[inline]
        pub(crate) fn read_unsigned_literal_padded(&mut self, bits: i32) -> u32 {
            c_assert!(
                bits <= 32,
                c"bits <= 32",
                c"upstream/aom/aom_dsp/bitreader_buffer.c",
                48,
                c"aom_rb_read_unsigned_literal"
            );
            let mut value = 0u32;
            let mut bit = bits - 1;
            while bit >= 0 {
                value |= (self.read_bit_padded() as u32) << bit;
                bit -= 1;
            }
            value
        }

        #[inline]
        pub(crate) fn read_uvlc_padded(&mut self) -> u32 {
            let mut leading_zeros = 0i32;
            while leading_zeros < 32 && self.read_bit_padded() == 0 {
                leading_zeros += 1;
            }
            if leading_zeros == 32 {
                return u32::MAX;
            }
            let base = (1u32 << leading_zeros).wrapping_sub(1);
            let value = self.read_literal_padded(leading_zeros) as u32;
            base.wrapping_add(value)
        }

        #[inline]
        pub(crate) fn byte_alignment_checked(&mut self) -> Result<(), ObuError> {
            while self.bit_offset & 7 != 0 {
                let bit = self
                    .read_bit_checked()
                    .map_err(|()| ObuError::TruncatedPacket)?;
                if bit != 0 {
                    return Err(ObuError::NonZeroByteAlignment);
                }
            }
            Ok(())
        }

        #[inline]
        pub(crate) fn check_trailing_bits(&mut self) -> Result<(), ObuError> {
            let bits_before_alignment = (8 - (self.bit_offset % 8)) as i32;
            let trailing = self
                .read_literal_checked(bits_before_alignment)
                .map_err(|()| ObuError::TruncatedPacket)?;
            if trailing != (1 << (bits_before_alignment - 1)) {
                return Err(ObuError::CodeOnly(AOM_CODEC_CORRUPT_FRAME));
            }
            Ok(())
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum ObuError {
        CodeOnly(aom_codec_err_t),
        TruncatedPacket,
        NonZeroByteAlignment,
        InvalidTimingZero,
        InvalidTimingMaxTicks,
        UndefinedSeqLevel { level: i32, index: i32 },
        UnsupportedProfileLevelTier,
        ExcessInitialDisplayDelay,
        TileStartAndEndPresentInFrameObu,
        TileGroupStartMismatch { start: i32, expected: i32 },
        TileGroupEndBeforeStart { end: i32, start: i32 },
        TileGroupEndOutOfRange { end: i32, num_tiles: i32 },
        ItutT35MissingCountryCode,
        ItutT35MissingCountryCodeExt,
        ItutT35MissingTrailingBits,
        ItutT35BadTrailingByte(u8),
        HdrCllBadSize,
        HdrMdcvBadSize,
    }

    pub(crate) fn parse_obu_header_and_size(
        data: &[u8],
        is_annexb: bool,
    ) -> Result<(ObuHeader, usize, usize), aom_codec_err_t> {
        let mut length_field_size_obu = 0usize;
        let mut obu_size = 0usize;
        if is_annexb {
            let Some((u_obu_size, len)) = aom_uleb_decode(data) else {
                return Err(AOM_CODEC_CORRUPT_FRAME);
            };
            if u_obu_size > u32::MAX as u64 {
                return Err(AOM_CODEC_CORRUPT_FRAME);
            }
            obu_size = u_obu_size as usize;
            length_field_size_obu = len;
        }
        let hdr_data = data
            .get(length_field_size_obu..)
            .ok_or(AOM_CODEC_CORRUPT_FRAME)?;
        let Some(&b0) = hdr_data.first() else {
            return Err(AOM_CODEC_CORRUPT_FRAME);
        };
        if (b0 >> 7) & 1 != 0 {
            return Err(AOM_CODEC_CORRUPT_FRAME);
        }
        let type_0 = ((b0 >> 3) & 0x0f) as OBU_TYPE;
        let has_extension = ((b0 >> 2) & 1) as i32;
        let has_size_field = ((b0 >> 1) & 1) as i32;
        if has_size_field == 0 && !is_annexb {
            return Err(AOM_CODEC_UNSUP_BITSTREAM);
        }
        let (size, temporal_layer_id, spatial_layer_id) = if has_extension != 0 {
            let Some(&b1) = hdr_data.get(1) else {
                return Err(AOM_CODEC_CORRUPT_FRAME);
            };
            (2usize, ((b1 >> 5) & 0x07) as i32, ((b1 >> 3) & 0x03) as i32)
        } else {
            (1usize, 0, 0)
        };
        let header = ObuHeader {
            size,
            type_0,
            has_size_field,
            has_extension,
            temporal_layer_id,
            spatial_layer_id,
        };
        let (payload_size, length_field_size_payload) = if has_size_field == 0 {
            if obu_size < header.size {
                return Err(AOM_CODEC_CORRUPT_FRAME);
            }
            (obu_size - header.size, 0usize)
        } else {
            let size_slice = hdr_data.get(header.size..).ok_or(AOM_CODEC_CORRUPT_FRAME)?;
            let Some((u_payload_size, len)) = aom_uleb_decode(size_slice) else {
                return Err(AOM_CODEC_CORRUPT_FRAME);
            };
            if u_payload_size > u32::MAX as u64 {
                return Err(AOM_CODEC_CORRUPT_FRAME);
            }
            (u_payload_size as usize, len)
        };
        let bytes_read = length_field_size_obu
            .wrapping_add(header.size)
            .wrapping_add(length_field_size_payload);
        Ok((header, payload_size, bytes_read))
    }

    pub(crate) fn num_layers_from_operating_point_idc(operating_point_idc: i32) -> (u32, u32) {
        if operating_point_idc == 0 {
            return (1, 1);
        }
        let mut spatial = 0u32;
        for j in 0..MAX_NUM_SPATIAL_LAYERS {
            spatial = spatial
                .wrapping_add(((operating_point_idc >> (j + MAX_NUM_TEMPORAL_LAYERS)) & 1) as u32);
        }
        let mut temporal = 0u32;
        for j in 0..MAX_NUM_TEMPORAL_LAYERS {
            temporal = temporal.wrapping_add(((operating_point_idc >> j) & 1) as u32);
        }
        (spatial, temporal)
    }

    #[inline]
    pub(super) const fn is_obu_in_current_operating_point(
        current_operating_point: i32,
        header: &ObuHeader,
    ) -> bool {
        if current_operating_point == 0 || header.has_extension == 0 {
            return true;
        }
        let t_ok = ((current_operating_point as u32).wrapping_shr(header.temporal_layer_id as u32)
            & 1)
            != 0;
        let s_ok = ((current_operating_point as u32)
            .wrapping_shr((header.spatial_layer_id + 8) as u32)
            & 1)
            != 0;
        t_ok && s_ok
    }

    pub(super) fn are_seq_headers_consistent(old: &SequenceHeader, new: &SequenceHeader) -> bool {
        old.num_bits_width == new.num_bits_width
            && old.num_bits_height == new.num_bits_height
            && old.max_frame_width == new.max_frame_width
            && old.max_frame_height == new.max_frame_height
            && old.frame_id_numbers_present_flag == new.frame_id_numbers_present_flag
            && old.frame_id_length == new.frame_id_length
            && old.delta_frame_id_length == new.delta_frame_id_length
            && old.sb_size == new.sb_size
            && old.mib_size == new.mib_size
            && old.mib_size_log2 == new.mib_size_log2
            && old.order_hint_info.enable_order_hint == new.order_hint_info.enable_order_hint
            && old.order_hint_info.order_hint_bits_minus_1
                == new.order_hint_info.order_hint_bits_minus_1
            && old.order_hint_info.enable_dist_wtd_comp == new.order_hint_info.enable_dist_wtd_comp
            && old.order_hint_info.enable_ref_frame_mvs == new.order_hint_info.enable_ref_frame_mvs
            && old.force_screen_content_tools == new.force_screen_content_tools
            && old.still_picture == new.still_picture
            && old.reduced_still_picture_hdr == new.reduced_still_picture_hdr
            && old.force_integer_mv == new.force_integer_mv
            && old.enable_filter_intra == new.enable_filter_intra
            && old.enable_intra_edge_filter == new.enable_intra_edge_filter
            && old.enable_interintra_compound == new.enable_interintra_compound
            && old.enable_masked_compound == new.enable_masked_compound
            && old.enable_dual_filter == new.enable_dual_filter
            && old.enable_warped_motion == new.enable_warped_motion
            && old.enable_superres == new.enable_superres
            && old.enable_cdef == new.enable_cdef
            && old.enable_restoration == new.enable_restoration
            && old.profile == new.profile
            && old.bit_depth == new.bit_depth
            && old.use_highbitdepth == new.use_highbitdepth
            && old.monochrome == new.monochrome
            && old.color_primaries == new.color_primaries
            && old.transfer_characteristics == new.transfer_characteristics
            && old.matrix_coefficients == new.matrix_coefficients
            && old.color_range == new.color_range
            && old.subsampling_x == new.subsampling_x
            && old.subsampling_y == new.subsampling_y
            && old.chroma_sample_position == new.chroma_sample_position
            && old.separate_uv_delta_q == new.separate_uv_delta_q
            && old.film_grain_params_present == new.film_grain_params_present
            && old.operating_points_cnt_minus_1 == new.operating_points_cnt_minus_1
            && old.operating_point_idc == new.operating_point_idc
            && old.has_nonzero_operating_point_idc == new.has_nonzero_operating_point_idc
            && old.timing_info_present == new.timing_info_present
            && old.timing_info.num_units_in_display_tick
                == new.timing_info.num_units_in_display_tick
            && old.timing_info.time_scale == new.timing_info.time_scale
            && old.timing_info.equal_picture_interval == new.timing_info.equal_picture_interval
            && old.timing_info.num_ticks_per_picture == new.timing_info.num_ticks_per_picture
            && old.decoder_model_info_present_flag == new.decoder_model_info_present_flag
            && old.decoder_model_info.num_units_in_decoding_tick
                == new.decoder_model_info.num_units_in_decoding_tick
            && old.decoder_model_info.encoder_decoder_buffer_delay_length
                == new.decoder_model_info.encoder_decoder_buffer_delay_length
            && old.decoder_model_info.buffer_removal_time_length
                == new.decoder_model_info.buffer_removal_time_length
            && old.decoder_model_info.frame_presentation_time_length
                == new.decoder_model_info.frame_presentation_time_length
            && old.display_model_info_present_flag == new.display_model_info_present_flag
            && old.seq_level_idx == new.seq_level_idx
            && old.tier == new.tier
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct SeqHeaderPrefixOutcome {
        pub(super) current_operating_point: i32,
        pub(super) number_spatial_layers: u32,
        pub(super) number_temporal_layers: u32,
    }

    pub(super) fn parse_sequence_header_prefix(
        cursor: &mut BitCursor<'_>,
        seq_params: &mut SequenceHeader,
        requested_operating_point: i32,
    ) -> Result<SeqHeaderPrefixOutcome, ObuError> {
        seq_params.profile = cursor
            .read_literal_checked(PROFILE_BITS)
            .map_err(|()| ObuError::TruncatedPacket)?
            as BITSTREAM_PROFILE;
        if seq_params.profile as i32 > CONFIG_MAX_DECODE_PROFILE {
            return Err(ObuError::CodeOnly(AOM_CODEC_UNSUP_BITSTREAM));
        }
        seq_params.still_picture = cursor
            .read_bit_checked()
            .map_err(|()| ObuError::TruncatedPacket)? as u8;
        seq_params.reduced_still_picture_hdr = cursor
            .read_bit_checked()
            .map_err(|()| ObuError::TruncatedPacket)?
            as u8;
        if seq_params.still_picture == 0 && seq_params.reduced_still_picture_hdr != 0 {
            return Err(ObuError::CodeOnly(AOM_CODEC_UNSUP_BITSTREAM));
        }
        if seq_params.reduced_still_picture_hdr != 0 {
            seq_params.timing_info_present = 0;
            seq_params.decoder_model_info_present_flag = 0;
            seq_params.display_model_info_present_flag = 0;
            seq_params.operating_points_cnt_minus_1 = 0;
            seq_params.operating_point_idc[0] = 0;
            seq_params.has_nonzero_operating_point_idc = false;
            let level = cursor
                .read_literal_checked(LEVEL_BITS)
                .map_err(|()| ObuError::TruncatedPacket)? as AV1_LEVEL;
            seq_params.seq_level_idx[0] = level;
            if is_valid_seq_level_idx(level) == 0 {
                return Err(ObuError::UndefinedSeqLevel {
                    level: level as i32,
                    index: 0,
                });
            }
            seq_params.tier[0] = 0;
            seq_params.op_params[0].decoder_model_param_present_flag = 0;
            seq_params.op_params[0].display_model_param_present_flag = 0;
        } else {
            seq_params.timing_info_present = cursor
                .read_bit_checked()
                .map_err(|()| ObuError::TruncatedPacket)?;
            if seq_params.timing_info_present != 0 {
                let num_units = cursor
                    .read_unsigned_literal_checked(32)
                    .map_err(|()| ObuError::TruncatedPacket)?;
                let time_scale = cursor
                    .read_unsigned_literal_checked(32)
                    .map_err(|()| ObuError::TruncatedPacket)?;
                seq_params.timing_info.num_units_in_display_tick = num_units;
                seq_params.timing_info.time_scale = time_scale;
                if num_units == 0 || time_scale == 0 {
                    return Err(ObuError::InvalidTimingZero);
                }
                let equal_interval = cursor
                    .read_bit_checked()
                    .map_err(|()| ObuError::TruncatedPacket)?;
                seq_params.timing_info.equal_picture_interval = equal_interval;
                if equal_interval != 0 {
                    let ticks_minus_1 = cursor
                        .read_uvlc_checked()
                        .map_err(|()| ObuError::TruncatedPacket)?;
                    if ticks_minus_1 == u32::MAX {
                        return Err(ObuError::InvalidTimingMaxTicks);
                    }
                    seq_params.timing_info.num_ticks_per_picture = ticks_minus_1.wrapping_add(1);
                }
                seq_params.decoder_model_info_present_flag = cursor
                    .read_bit_checked()
                    .map_err(|()| ObuError::TruncatedPacket)?
                    as u8;
                if seq_params.decoder_model_info_present_flag != 0 {
                    seq_params
                        .decoder_model_info
                        .encoder_decoder_buffer_delay_length = cursor
                        .read_literal_checked(5)
                        .map_err(|()| ObuError::TruncatedPacket)?
                        + 1;
                    seq_params.decoder_model_info.num_units_in_decoding_tick = cursor
                        .read_unsigned_literal_checked(32)
                        .map_err(|()| ObuError::TruncatedPacket)?;
                    seq_params.decoder_model_info.buffer_removal_time_length = cursor
                        .read_literal_checked(5)
                        .map_err(|()| ObuError::TruncatedPacket)?
                        + 1;
                    seq_params.decoder_model_info.frame_presentation_time_length = cursor
                        .read_literal_checked(5)
                        .map_err(|()| ObuError::TruncatedPacket)?
                        + 1;
                }
            } else {
                seq_params.decoder_model_info_present_flag = 0;
            }
            seq_params.display_model_info_present_flag = cursor
                .read_bit_checked()
                .map_err(|()| ObuError::TruncatedPacket)?
                as u8;
            seq_params.operating_points_cnt_minus_1 = cursor
                .read_literal_checked(OP_POINTS_CNT_MINUS_1_BITS)
                .map_err(|()| ObuError::TruncatedPacket)?;
            seq_params.has_nonzero_operating_point_idc = false;
            let op_count = (seq_params.operating_points_cnt_minus_1 + 1) as usize;
            for i in 0..op_count {
                let idc = cursor
                    .read_literal_checked(OP_POINTS_IDC_BITS)
                    .map_err(|()| ObuError::TruncatedPacket)?;
                seq_params.operating_point_idc[i] = idc;
                if idc != 0 {
                    seq_params.has_nonzero_operating_point_idc = true;
                }
                let level = cursor
                    .read_literal_checked(LEVEL_BITS)
                    .map_err(|()| ObuError::TruncatedPacket)?
                    as AV1_LEVEL;
                seq_params.seq_level_idx[i] = level;
                if is_valid_seq_level_idx(level) == 0 {
                    return Err(ObuError::UndefinedSeqLevel {
                        level: level as i32,
                        index: i as i32,
                    });
                }
                if level as i32 >= SEQ_LEVEL_4_0 as i32 {
                    seq_params.tier[i] = cursor
                        .read_bit_checked()
                        .map_err(|()| ObuError::TruncatedPacket)?
                        as u8;
                } else {
                    seq_params.tier[i] = 0;
                }
                if seq_params.decoder_model_info_present_flag != 0 {
                    let param_present = cursor
                        .read_bit_checked()
                        .map_err(|()| ObuError::TruncatedPacket)?;
                    seq_params.op_params[i].decoder_model_param_present_flag = param_present;
                    if param_present != 0 {
                        let delay_len = seq_params
                            .decoder_model_info
                            .encoder_decoder_buffer_delay_length;
                        seq_params.op_params[i].decoder_buffer_delay = cursor
                            .read_unsigned_literal_checked(delay_len)
                            .map_err(|()| ObuError::TruncatedPacket)?;
                        seq_params.op_params[i].encoder_buffer_delay = cursor
                            .read_unsigned_literal_checked(delay_len)
                            .map_err(|()| ObuError::TruncatedPacket)?;
                        seq_params.op_params[i].low_delay_mode_flag = cursor
                            .read_bit_checked()
                            .map_err(|()| ObuError::TruncatedPacket)?;
                    }
                } else {
                    seq_params.op_params[i].decoder_model_param_present_flag = 0;
                }
                if seq_params.timing_info_present != 0
                    && (seq_params.timing_info.equal_picture_interval != 0
                        || seq_params.op_params[i].decoder_model_param_present_flag != 0)
                {
                    let bitrate = av1_max_level_bitrate(
                        seq_params.profile,
                        level as i32,
                        seq_params.tier[i] as i32,
                    );
                    seq_params.op_params[i].bitrate = bitrate;
                    if bitrate == 0 {
                        return Err(ObuError::UnsupportedProfileLevelTier);
                    }
                    seq_params.op_params[i].buffer_size = bitrate;
                }
                if seq_params.timing_info_present != 0
                    && seq_params.timing_info.equal_picture_interval != 0
                    && seq_params.op_params[i].decoder_model_param_present_flag == 0
                {
                    seq_params.op_params[i].decoder_buffer_delay = 70000;
                    seq_params.op_params[i].encoder_buffer_delay = 20000;
                    seq_params.op_params[i].low_delay_mode_flag = 0;
                }
                if seq_params.display_model_info_present_flag != 0 {
                    let display_present = cursor
                        .read_bit_checked()
                        .map_err(|()| ObuError::TruncatedPacket)?;
                    seq_params.op_params[i].display_model_param_present_flag = display_present;
                    if display_present != 0 {
                        let delay = cursor
                            .read_literal_checked(4)
                            .map_err(|()| ObuError::TruncatedPacket)?
                            + 1;
                        seq_params.op_params[i].initial_display_delay = delay;
                        if delay > 10 {
                            return Err(ObuError::ExcessInitialDisplayDelay);
                        }
                    } else {
                        seq_params.op_params[i].initial_display_delay = 10;
                    }
                } else {
                    seq_params.op_params[i].display_model_param_present_flag = 0;
                    seq_params.op_params[i].initial_display_delay = 10;
                }
            }
        }
        let operating_point = if requested_operating_point < 0
            || requested_operating_point > seq_params.operating_points_cnt_minus_1
        {
            0
        } else {
            requested_operating_point
        };
        let current_operating_point = seq_params.operating_point_idc[operating_point as usize];
        let (number_spatial_layers, number_temporal_layers) =
            num_layers_from_operating_point_idc(current_operating_point);
        Ok(SeqHeaderPrefixOutcome {
            current_operating_point,
            number_spatial_layers,
            number_temporal_layers,
        })
    }

    #[inline]
    pub(super) const fn is_supported_subsampling(subsampling_x: i32, subsampling_y: i32) -> bool {
        matches!((subsampling_x, subsampling_y), (0, 0) | (1, 1) | (1, 0))
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct TileGroupHeaderInfo {
        pub(super) start_tile: i32,
        pub(super) end_tile: i32,
        pub(super) next_start_tile: i32,
        pub(super) header_size: u32,
        pub(super) is_last_tg: bool,
    }

    pub(super) fn parse_tile_group_header(
        cursor: &mut BitCursor<'_>,
        large_scale: u32,
        tile_rows: i32,
        tile_cols: i32,
        log2_rows: i32,
        log2_cols: i32,
        expected_next_start_tile: i32,
        tile_start_implicit: bool,
    ) -> Result<TileGroupHeaderInfo, ObuError> {
        let saved_bit_offset = cursor.bit_offset();
        let num_tiles = tile_rows * tile_cols;
        let mut tile_start_and_end_present_flag = 0;
        if large_scale == 0 && num_tiles > 1 {
            tile_start_and_end_present_flag = cursor
                .read_bit_checked()
                .map_err(|()| ObuError::TruncatedPacket)?;
            if tile_start_implicit && tile_start_and_end_present_flag != 0 {
                return Err(ObuError::TileStartAndEndPresentInFrameObu);
            }
        }
        let (start_tile, end_tile) =
            if large_scale != 0 || num_tiles == 1 || tile_start_and_end_present_flag == 0 {
                (0, num_tiles - 1)
            } else {
                let tile_bits = log2_rows + log2_cols;
                let s = cursor
                    .read_literal_checked(tile_bits)
                    .map_err(|()| ObuError::TruncatedPacket)?;
                let e = cursor
                    .read_literal_checked(tile_bits)
                    .map_err(|()| ObuError::TruncatedPacket)?;
                (s, e)
            };
        if start_tile != expected_next_start_tile {
            return Err(ObuError::TileGroupStartMismatch {
                start: start_tile,
                expected: expected_next_start_tile,
            });
        }
        if start_tile > end_tile {
            return Err(ObuError::TileGroupEndBeforeStart {
                end: end_tile,
                start: start_tile,
            });
        }
        if end_tile >= num_tiles {
            return Err(ObuError::TileGroupEndOutOfRange {
                end: end_tile,
                num_tiles,
            });
        }
        let next_start_tile = if end_tile == num_tiles - 1 {
            0
        } else {
            end_tile + 1
        };
        let header_size = cursor
            .bit_offset()
            .wrapping_sub(saved_bit_offset)
            .wrapping_add(7)
            >> 3;
        cursor.byte_alignment_checked()?;
        Ok(TileGroupHeaderInfo {
            start_tile,
            end_tile,
            next_start_tile,
            header_size,
            is_last_tg: end_tile == num_tiles - 1,
        })
    }

    /// Reads and stores tile-list header fields incrementally before validating
    /// bounds, matching upstream `obu.c:498-515`.
    pub(super) fn read_tile_list_header_fields(
        cursor: &mut BitCursor<'_>,
        out_w_tiles_minus_1: &mut i32,
        out_h_tiles_minus_1: &mut i32,
        tile_count_minus_1: &mut i32,
    ) -> Result<(), ObuError> {
        *out_w_tiles_minus_1 = cursor
            .read_literal_checked(8)
            .map_err(|()| ObuError::TruncatedPacket)?;
        *out_h_tiles_minus_1 = cursor
            .read_literal_checked(8)
            .map_err(|()| ObuError::TruncatedPacket)?;
        *tile_count_minus_1 = cursor
            .read_literal_checked(16)
            .map_err(|()| ObuError::TruncatedPacket)?;
        if *tile_count_minus_1 + 1 > (*out_w_tiles_minus_1 + 1) * (*out_h_tiles_minus_1 + 1)
            || *tile_count_minus_1 > MAX_TILES - 1
        {
            return Err(ObuError::CodeOnly(AOM_CODEC_CORRUPT_FRAME));
        }
        Ok(())
    }

    pub(super) fn read_tile_list_ref_idx(cursor: &mut BitCursor<'_>) -> Result<i32, ObuError> {
        let ref_idx = cursor
            .read_literal_checked(8)
            .map_err(|()| ObuError::TruncatedPacket)?;
        if ref_idx >= MAX_EXTERNAL_REFERENCES {
            return Err(ObuError::CodeOnly(AOM_CODEC_CORRUPT_FRAME));
        }
        Ok(ref_idx)
    }

    /// Reads and stores `dec_tile_row` and `dec_tile_col` incrementally before
    /// checking them against `tile_rows` and `tile_cols`, matching `obu.c:544-550`.
    pub(super) fn read_tile_list_coords(
        cursor: &mut BitCursor<'_>,
        dec_tile_row: &mut i32,
        dec_tile_col: &mut i32,
        tile_rows: i32,
        tile_cols: i32,
    ) -> Result<(), ObuError> {
        *dec_tile_row = cursor
            .read_literal_checked(8)
            .map_err(|()| ObuError::TruncatedPacket)?;
        *dec_tile_col = cursor
            .read_literal_checked(8)
            .map_err(|()| ObuError::TruncatedPacket)?;
        if *dec_tile_row < 0
            || *dec_tile_col < 0
            || *dec_tile_row >= tile_rows
            || *dec_tile_col >= tile_cols
        {
            return Err(ObuError::CodeOnly(AOM_CODEC_CORRUPT_FRAME));
        }
        Ok(())
    }

    pub(super) fn read_tile_list_coded_size(cursor: &mut BitCursor<'_>) -> Result<u32, ObuError> {
        let size_minus_1 = cursor
            .read_literal_checked(16)
            .map_err(|()| ObuError::TruncatedPacket)?;
        Ok((size_minus_1 + 1) as u32)
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct TileCopyRect {
        pub(super) hstart1: i32,
        pub(super) hend1: i32,
        pub(super) vstart1: i32,
        pub(super) vend1: i32,
        pub(super) hstart2: i32,
        pub(super) vstart2: i32,
    }

    pub(super) const fn tile_list_copy_rect(
        tile_idx: i32,
        out_w_tiles_minus_1: i32,
        dec_tile_row: i32,
        dec_tile_col: i32,
        tile_width_in_pixels: i32,
        tile_height_in_pixels: i32,
        ssx: i32,
        ssy: i32,
        plane: i32,
    ) -> TileCopyRect {
        let tr = tile_idx / (out_w_tiles_minus_1 + 1);
        let tc = tile_idx % (out_w_tiles_minus_1 + 1);
        let shift_x = if plane > 0 { ssx } else { 0 };
        let shift_y = if plane > 0 { ssy } else { 0 };
        let h = tile_height_in_pixels >> shift_y;
        let w = tile_width_in_pixels >> shift_x;
        let vstart1 = dec_tile_row * h;
        let hstart1 = dec_tile_col * w;
        TileCopyRect {
            hstart1,
            hend1: hstart1 + w,
            vstart1,
            vend1: vstart1 + h,
            hstart2: tc * w,
            vstart2: tr * h,
        }
    }

    pub(super) fn copy_hbd_tile_rows_to_lbd(
        src: &[u16],
        src_stride: usize,
        dst: &mut [MaybeUninit<u8>],
        dst_stride: usize,
        width: usize,
        height: usize,
    ) {
        for row in 0..height {
            let srow = &src[row * src_stride..row * src_stride + width];
            let drow = &mut dst[row * dst_stride..row * dst_stride + width];
            for (d, &s) in drow.iter_mut().zip(srow.iter()) {
                d.write(s as u8);
            }
        }
    }

    #[inline]
    pub(super) fn last_nonzero_byte_index(data: &[u8]) -> Option<usize> {
        data.iter().rposition(|&b| b != 0)
    }

    #[inline]
    pub(super) fn last_nonzero_byte(data: &[u8]) -> u8 {
        last_nonzero_byte_index(data).map_or(0, |idx| data[idx])
    }

    #[inline]
    pub(super) fn validate_padding_obu(data: &[u8]) -> Result<usize, aom_codec_err_t> {
        if !data.is_empty() && last_nonzero_byte(data) != 0x80 {
            return Err(AOM_CODEC_CORRUPT_FRAME);
        }
        Ok(data.len())
    }

    #[inline]
    pub(super) fn validate_obu_trailing_zeros(payload: &[u8], decoded_payload_size: usize) -> bool {
        decoded_payload_size <= payload.len()
            && payload[decoded_payload_size..].iter().all(|&b| b == 0)
    }

    #[inline]
    pub(super) fn validate_redundant_frame_header(payload: &[u8], prev_header: &[u8]) -> bool {
        prev_header.len() <= payload.len() && payload[..prev_header.len()] == *prev_header
    }

    fn parse_scalability_structure(cursor: &mut BitCursor<'_>) -> Result<(), ObuError> {
        let spatial_layers_cnt_minus_1 = cursor
            .read_literal_checked(2)
            .map_err(|()| ObuError::TruncatedPacket)?;
        let spatial_layer_dimensions_present_flag = cursor
            .read_bit_checked()
            .map_err(|()| ObuError::TruncatedPacket)?;
        let spatial_layer_description_present_flag = cursor
            .read_bit_checked()
            .map_err(|()| ObuError::TruncatedPacket)?;
        let temporal_group_description_present_flag = cursor
            .read_bit_checked()
            .map_err(|()| ObuError::TruncatedPacket)?;
        let _reserved = cursor
            .read_literal_checked(3)
            .map_err(|()| ObuError::TruncatedPacket)?;
        if spatial_layer_dimensions_present_flag != 0 {
            for _ in 0..=spatial_layers_cnt_minus_1 {
                let _w = cursor
                    .read_literal_checked(16)
                    .map_err(|()| ObuError::TruncatedPacket)?;
                let _h = cursor
                    .read_literal_checked(16)
                    .map_err(|()| ObuError::TruncatedPacket)?;
            }
        }
        if spatial_layer_description_present_flag != 0 {
            for _ in 0..=spatial_layers_cnt_minus_1 {
                let _d = cursor
                    .read_literal_checked(8)
                    .map_err(|()| ObuError::TruncatedPacket)?;
            }
        }
        if temporal_group_description_present_flag != 0 {
            let temporal_group_size = cursor
                .read_literal_checked(8)
                .map_err(|()| ObuError::TruncatedPacket)?;
            for _ in 0..temporal_group_size {
                let _tid = cursor
                    .read_literal_checked(3)
                    .map_err(|()| ObuError::TruncatedPacket)?;
                let _u = cursor
                    .read_bit_checked()
                    .map_err(|()| ObuError::TruncatedPacket)?;
                let _s = cursor
                    .read_bit_checked()
                    .map_err(|()| ObuError::TruncatedPacket)?;
                let temporal_group_ref_cnt = cursor
                    .read_literal_checked(3)
                    .map_err(|()| ObuError::TruncatedPacket)?;
                for _ in 0..temporal_group_ref_cnt {
                    let _r = cursor
                        .read_literal_checked(8)
                        .map_err(|()| ObuError::TruncatedPacket)?;
                }
            }
        }
        Ok(())
    }

    fn parse_metadata_timecode(cursor: &mut BitCursor<'_>) -> Result<(), ObuError> {
        let _counting_type = cursor
            .read_literal_checked(5)
            .map_err(|()| ObuError::TruncatedPacket)?;
        let full_timestamp_flag = cursor
            .read_bit_checked()
            .map_err(|()| ObuError::TruncatedPacket)?;
        let _discontinuity = cursor
            .read_bit_checked()
            .map_err(|()| ObuError::TruncatedPacket)?;
        let _cnt_dropped = cursor
            .read_bit_checked()
            .map_err(|()| ObuError::TruncatedPacket)?;
        let _n_frames = cursor
            .read_literal_checked(9)
            .map_err(|()| ObuError::TruncatedPacket)?;
        if full_timestamp_flag != 0 {
            let _s = cursor
                .read_literal_checked(6)
                .map_err(|()| ObuError::TruncatedPacket)?;
            let _m = cursor
                .read_literal_checked(6)
                .map_err(|()| ObuError::TruncatedPacket)?;
            let _h = cursor
                .read_literal_checked(5)
                .map_err(|()| ObuError::TruncatedPacket)?;
        } else {
            let seconds_flag = cursor
                .read_bit_checked()
                .map_err(|()| ObuError::TruncatedPacket)?;
            if seconds_flag != 0 {
                let _s = cursor
                    .read_literal_checked(6)
                    .map_err(|()| ObuError::TruncatedPacket)?;
                let minutes_flag = cursor
                    .read_bit_checked()
                    .map_err(|()| ObuError::TruncatedPacket)?;
                if minutes_flag != 0 {
                    let _m = cursor
                        .read_literal_checked(6)
                        .map_err(|()| ObuError::TruncatedPacket)?;
                    let hours_flag = cursor
                        .read_bit_checked()
                        .map_err(|()| ObuError::TruncatedPacket)?;
                    if hours_flag != 0 {
                        let _h = cursor
                            .read_literal_checked(5)
                            .map_err(|()| ObuError::TruncatedPacket)?;
                    }
                }
            }
        }
        let time_offset_length = cursor
            .read_literal_checked(5)
            .map_err(|()| ObuError::TruncatedPacket)?;
        if time_offset_length != 0 {
            let _offset = cursor
                .read_literal_checked(time_offset_length)
                .map_err(|()| ObuError::TruncatedPacket)?;
        }
        Ok(())
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum ParsedMetadata<'a> {
        Ignored(usize),
        Attach {
            metadata_type: OBU_METADATA_TYPE,
            payload: &'a [u8],
            insert_flag: aom_metadata_insert_flags_t,
            trailing_valid: bool,
            consumed: usize,
        },
    }

    pub(super) fn parse_metadata_obu<'a>(
        data: &'a [u8],
        has_obu_extension_header: bool,
    ) -> Result<ParsedMetadata<'a>, ObuError> {
        let Some((type_value, type_length)) = aom_uleb_decode(data) else {
            return Err(ObuError::CodeOnly(AOM_CODEC_CORRUPT_FRAME));
        };
        let rest = &data[type_length..];
        let metadata_type = type_value as OBU_METADATA_TYPE;
        if metadata_type == 0 || metadata_type >= 6 {
            if last_nonzero_byte(rest) == 0 {
                return Err(ObuError::CodeOnly(AOM_CODEC_CORRUPT_FRAME));
            }
            return Ok(ParsedMetadata::Ignored(data.len()));
        }
        if metadata_type == OBU_METADATA_TYPE_ITUT_T35 {
            if rest.is_empty() {
                return Err(ObuError::ItutT35MissingCountryCode);
            }
            let country_code_size = if rest[0] == 0xff {
                if rest.len() == 1 {
                    return Err(ObuError::ItutT35MissingCountryCodeExt);
                }
                2usize
            } else {
                1usize
            };
            let Some(end_index) = last_nonzero_byte_index(rest) else {
                return Err(ObuError::ItutT35MissingTrailingBits);
            };
            if end_index < country_code_size {
                return Err(ObuError::ItutT35MissingTrailingBits);
            }
            if rest[end_index] != 0x80 {
                return Err(ObuError::ItutT35BadTrailingByte(rest[end_index]));
            }
            let insert_flag = if has_obu_extension_header {
                AOM_MIF_ANY_FRAME_LAYER_SPECIFIC
            } else {
                AOM_MIF_ANY_FRAME
            };
            return Ok(ParsedMetadata::Attach {
                metadata_type: OBU_METADATA_TYPE_ITUT_T35,
                payload: &rest[..end_index],
                insert_flag,
                trailing_valid: true,
                consumed: data.len(),
            });
        }
        if metadata_type == OBU_METADATA_TYPE_HDR_CLL {
            const HDR_CLL_SIZE: usize = 4;
            if rest.len() < HDR_CLL_SIZE {
                return Err(ObuError::HdrCllBadSize);
            }
            let trailing_valid = last_nonzero_byte(&rest[HDR_CLL_SIZE..]) == 0x80;
            return Ok(ParsedMetadata::Attach {
                metadata_type: OBU_METADATA_TYPE_HDR_CLL,
                payload: &rest[..HDR_CLL_SIZE],
                insert_flag: AOM_MIF_ANY_FRAME,
                trailing_valid,
                consumed: data.len(),
            });
        }
        if metadata_type == OBU_METADATA_TYPE_HDR_MDCV {
            const HDR_MDCV_SIZE: usize = 24;
            if rest.len() < HDR_MDCV_SIZE {
                return Err(ObuError::HdrMdcvBadSize);
            }
            let trailing_valid = last_nonzero_byte(&rest[HDR_MDCV_SIZE..]) == 0x80;
            return Ok(ParsedMetadata::Attach {
                metadata_type: OBU_METADATA_TYPE_HDR_MDCV,
                payload: &rest[..HDR_MDCV_SIZE],
                insert_flag: AOM_MIF_ANY_FRAME,
                trailing_valid,
                consumed: data.len(),
            });
        }
        let mut cursor = BitCursor::new(rest);
        if metadata_type == OBU_METADATA_TYPE_SCALABILITY {
            let scalability_mode_idc = cursor
                .read_literal_checked(8)
                .map_err(|()| ObuError::TruncatedPacket)?;
            if scalability_mode_idc == SCALABILITY_SS as i32 {
                parse_scalability_structure(&mut cursor)?;
            }
        } else {
            c_assert!(
                metadata_type == OBU_METADATA_TYPE_TIMECODE,
                c"metadata_type == OBU_METADATA_TYPE_TIMECODE",
                c"upstream/aom/av1/decoder/obu.c",
                835,
                c"read_metadata"
            );
            parse_metadata_timecode(&mut cursor)?;
        }
        cursor.check_trailing_bits()?;
        c_assert!(
            cursor.bit_offset() & 7 == 0,
            c"(rb.bit_offset & 7) == 0",
            c"upstream/aom/av1/decoder/obu.c",
            842,
            c"read_metadata"
        );
        Ok(ParsedMetadata::Ignored(
            type_length.wrapping_add((cursor.bit_offset() >> 3) as usize),
        ))
    }
}

// SAFETY: caller guarantees `number_spatial_layers` and `number_temporal_layers`
// are either null (which returns `AOM_CODEC_INVALID_PARAM`) or valid writable
// `u32` pointers.
pub unsafe extern "C-unwind" fn aom_get_num_layers_from_operating_point_idc(
    operating_point_idc: i32,
    number_spatial_layers: *mut u32,
    number_temporal_layers: *mut u32,
) -> aom_codec_err_t {
    if number_spatial_layers.is_null() || number_temporal_layers.is_null() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let (spatial, temporal) = core::num_layers_from_operating_point_idc(operating_point_idc);
    *number_spatial_layers = spatial;
    *number_temporal_layers = temporal;
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `error_info` points to a valid
// `aom_internal_error_info` whose `jmp` slot is armed when `setjmp != 0`.
unsafe fn report_obu_error(error_info: *mut aom_internal_error_info, err: core::ObuError) {
    use core::ObuError;
    match err {
        ObuError::CodeOnly(code) => {
            (*error_info).error_code = code;
        }
        ObuError::TruncatedPacket => {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"Truncated packet".as_ptr(),
            );
        }
        ObuError::NonZeroByteAlignment => {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"byte_alignment() is not all 0 bits".as_ptr(),
            );
        }
        ObuError::InvalidTimingZero => {
            aom_internal_error(
                error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                c"num_units_in_display_tick and time_scale must be greater than 0.".as_ptr(),
            );
        }
        ObuError::InvalidTimingMaxTicks => {
            aom_internal_error(
                error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                c"num_ticks_per_picture_minus_1 cannot be (1 << 32) - 1.".as_ptr(),
            );
        }
        ObuError::UndefinedSeqLevel { level, index } => {
            aom_internal_error(
                error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                c"Value %d of seq_level_idx[%d] is not yet defined".as_ptr(),
                level,
                index,
            );
        }
        ObuError::UnsupportedProfileLevelTier => {
            aom_internal_error(
                error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                c"AV1 does not support this combination of profile, level, and tier.".as_ptr(),
            );
        }
        ObuError::ExcessInitialDisplayDelay => {
            aom_internal_error(
                error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                c"AV1 does not support more than 10 decoded frames delay".as_ptr(),
            );
        }
        ObuError::TileStartAndEndPresentInFrameObu => {
            aom_internal_error(
                error_info,
                AOM_CODEC_UNSUP_BITSTREAM,
                c"For OBU_FRAME type obu tile_start_and_end_present_flag must be 0".as_ptr(),
            );
        }
        ObuError::TileGroupStartMismatch { start, expected } => {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"tg_start (%d) must be equal to %d".as_ptr(),
                start,
                expected,
            );
        }
        ObuError::TileGroupEndBeforeStart { end, start } => {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"tg_end (%d) must be greater than or equal to tg_start (%d)".as_ptr(),
                end,
                start,
            );
        }
        ObuError::TileGroupEndOutOfRange { end, num_tiles } => {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"tg_end (%d) must be less than NumTiles (%d)".as_ptr(),
                end,
                num_tiles,
            );
        }
        ObuError::ItutT35MissingCountryCode => {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"itu_t_t35_country_code is missing".as_ptr(),
            );
        }
        ObuError::ItutT35MissingCountryCodeExt => {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"itu_t_t35_country_code_extension_byte is missing".as_ptr(),
            );
        }
        ObuError::ItutT35MissingTrailingBits => {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"No trailing bits found in ITU-T T.35 metadata OBU".as_ptr(),
            );
        }
        ObuError::ItutT35BadTrailingByte(byte) => {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"The last nonzero byte of the ITU-T T.35 metadata OBU is 0x%02x, should be 0x80."
                    .as_ptr(),
                byte as i32,
            );
        }
        ObuError::HdrCllBadSize => {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"Incorrect HDR CLL metadata payload size".as_ptr(),
            );
        }
        ObuError::HdrMdcvBadSize => {
            aom_internal_error(
                error_info,
                AOM_CODEC_CORRUPT_FRAME,
                c"Incorrect HDR MDCV metadata payload size".as_ptr(),
            );
        }
    }
}

// SAFETY: caller guarantees `pbi` is an initialized `AV1Decoder` with
// `pbi->error.setjmp != 0`, `rb` was initialized over `payload` by
// `av1_init_read_bit_buffer`, and `payload` matches `rb.bit_buffer..rb.bit_buffer_end`.
unsafe fn read_sequence_header_obu(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
    payload: &[u8],
) -> u32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let saved_bit_offset = (*rb).bit_offset;
    c_assert!(
        (*rb).error_handler.is_some(),
        c"rb->error_handler",
        c"upstream/aom/av1/decoder/obu.c",
        110,
        c"read_sequence_header_obu"
    );
    let mut sh: SequenceHeader = *(*cm).seq_params;
    let mut cursor = core::BitCursor::with_offset(payload, saved_bit_offset);
    let outcome =
        match core::parse_sequence_header_prefix(&mut cursor, &mut sh, (*pbi).operating_point) {
            Ok(outcome) => outcome,
            Err(err) => {
                report_obu_error(&raw mut (*pbi).error, err);
                return 0;
            }
        };
    (*rb).bit_offset = cursor.bit_offset();
    (*pbi).current_operating_point = outcome.current_operating_point;
    (*pbi).number_spatial_layers = outcome.number_spatial_layers;
    (*pbi).number_temporal_layers = outcome.number_temporal_layers;
    av1_read_sequence_header(cm, rb, &raw mut sh);
    av1_read_color_config(
        rb,
        (*pbi).allow_lowbitdepth,
        &raw mut sh,
        &raw mut (*pbi).error,
    );
    if !core::is_supported_subsampling(sh.subsampling_x, sh.subsampling_y) {
        aom_internal_error(
            &raw mut (*pbi).error,
            AOM_CODEC_UNSUP_BITSTREAM,
            c"Only 4:4:4, 4:2:2 and 4:2:0 are currently supported, %d %d subsampling is not supported.\n"
                .as_ptr(),
            sh.subsampling_x,
            sh.subsampling_y,
        );
    }
    sh.film_grain_params_present = aom_rb_read_bit(rb) as u8;
    if av1_check_trailing_bits(pbi, rb) != 0 {
        return 0;
    }
    if (*pbi).sequence_header_ready != 0
        && !core::are_seq_headers_consistent(&*(*cm).seq_params, &sh)
    {
        (*pbi).sequence_header_changed = 1;
    }
    *(*cm).seq_params = sh;
    (*pbi).sequence_header_ready = 1;
    (*rb)
        .bit_offset
        .wrapping_sub(saved_bit_offset)
        .wrapping_add(7)
        >> 3
}

// SAFETY: caller guarantees `pbi` is an initialized `AV1Decoder` with
// `pbi->error.setjmp != 0`.
unsafe fn alloc_read_metadata(
    pbi: *mut AV1Decoder,
    metadata_type: OBU_METADATA_TYPE,
    payload: &[u8],
    insert_flag: aom_metadata_insert_flags_t,
) {
    if (*pbi).metadata.is_null() {
        (*pbi).metadata = aom_img_metadata_array_alloc(0);
        if (*pbi).metadata.is_null() {
            aom_internal_error(
                &raw mut (*pbi).error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate metadata array".as_ptr(),
            );
        }
    }
    let metadata = aom_img_metadata_alloc(
        metadata_type as u32,
        payload.as_ptr(),
        payload.len(),
        insert_flag,
    );
    if metadata.is_null() {
        aom_internal_error(
            &raw mut (*pbi).error,
            AOM_CODEC_MEM_ERROR,
            c"Error allocating metadata".as_ptr(),
        );
    }
    let arr = (*pbi).metadata;
    let new_bytes = (*arr)
        .sz
        .checked_add(1)
        .and_then(|n| n.checked_mul(size_of::<*mut aom_metadata_t>()));
    let metadata_array = match new_bytes {
        Some(bytes) => {
            realloc((*arr).metadata_array.cast::<c_void>(), bytes).cast::<*mut aom_metadata_t>()
        }
        None => ptr::null_mut(),
    };
    if metadata_array.is_null() {
        aom_img_metadata_free(metadata);
        aom_internal_error(
            &raw mut (*pbi).error,
            AOM_CODEC_MEM_ERROR,
            c"Error growing metadata array".as_ptr(),
        );
    }
    (*arr).metadata_array = metadata_array;
    *(*arr).metadata_array.add((*arr).sz) = metadata;
    (*arr).sz = (*arr).sz.wrapping_add(1);
}

// SAFETY: caller guarantees `src` is a valid high-bit-depth `YV12_BUFFER_CONFIG`
// whose plane allocation provenance was exposed (for example via
// `aom_alloc_frame_buffer`, which stores halved plane addresses via
// `without_provenance_mut`), `dst` is a valid 8-bit `YV12_BUFFER_CONFIG`, and
// `rect` lies within both buffers' allocated plane regions for `plane`.
unsafe fn copy_hbd_yv12_tile_to_lbd(
    src: *const YV12_BUFFER_CONFIG,
    dst: *mut YV12_BUFFER_CONFIG,
    rect: core::TileCopyRect,
    plane: i32,
) {
    c_assert!(
        (*src).flags & YV12_FLAG_HIGHBITDEPTH != 0,
        c"src->flags & YV12_FLAG_HIGHBITDEPTH",
        c"upstream/aom/av1/decoder/obu.c",
        412,
        c"yv12_tile_copy"
    );
    c_assert!(
        (*dst).flags & YV12_FLAG_HIGHBITDEPTH == 0,
        c"!(dst->flags & YV12_FLAG_HIGHBITDEPTH)",
        c"upstream/aom/av1/decoder/obu.c",
        413,
        c"yv12_tile_copy"
    );
    let src_stride = if plane > 0 {
        (*src).c2rust_unnamed_3.strides[1]
    } else {
        (*src).c2rust_unnamed_3.strides[0]
    } as usize;
    let dst_stride = if plane > 0 {
        (*dst).c2rust_unnamed_3.strides[1]
    } else {
        (*dst).c2rust_unnamed_3.strides[0]
    } as usize;
    let width = (rect.hend1 - rect.hstart1) as usize;
    let height = (rect.vend1 - rect.vstart1) as usize;
    if width > 0 && height > 0 {
        // Recover the exposed provenance of the HBD frame allocation (halved
        // addresses are stored with `without_provenance_mut` in `yv12config.rs`).
        let src_base = ptr::with_exposed_provenance::<u16>(
            (*src).c2rust_unnamed_4.buffers[plane as usize].addr() << 1,
        );
        let src_start =
            src_base.offset(rect.vstart1 as isize * src_stride as isize + rect.hstart1 as isize);
        let dst_start = (*dst).c2rust_unnamed_4.buffers[plane as usize]
            .offset(rect.vstart2 as isize * dst_stride as isize + rect.hstart2 as isize)
            .cast::<MaybeUninit<u8>>();
        let src_len = (height - 1) * src_stride + width;
        let dst_len = (height - 1) * dst_stride + width;
        core::copy_hbd_tile_rows_to_lbd(
            slice::from_raw_parts(src_start, src_len),
            src_stride,
            slice::from_raw_parts_mut(dst_start, dst_len),
            dst_stride,
            width,
            height,
        );
    }
}

// SAFETY: caller guarantees `pbi` is an initialized `AV1Decoder` with
// `pbi->error.setjmp != 0`, `data..data_end` matches `payload`, and
// `p_data_end` / `frame_decoding_finished` are valid writable pointers.
unsafe fn read_and_decode_one_tile_list(
    pbi: *mut AV1Decoder,
    rb: *mut aom_read_bit_buffer,
    payload: &[u8],
    data_base: *const u8,
    data_end: *const u8,
    p_data_end: *mut *const u8,
    frame_decoding_finished: *mut i32,
) -> u32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let num_tiles = (*cm).tiles.cols * (*cm).tiles.rows;
    let start_tile = 0;
    let end_tile = num_tiles - 1;
    let mut cursor = core::BitCursor::with_offset(payload, (*rb).bit_offset);
    let mut out_w_tiles_minus_1 = (*pbi).output_frame_width_in_tiles_minus_1;
    let mut out_h_tiles_minus_1 = (*pbi).output_frame_height_in_tiles_minus_1;
    let mut tile_count_minus_1 = (*pbi).tile_count_minus_1;
    let hdr_res = core::read_tile_list_header_fields(
        &mut cursor,
        &mut out_w_tiles_minus_1,
        &mut out_h_tiles_minus_1,
        &mut tile_count_minus_1,
    );
    (*rb).bit_offset = cursor.bit_offset();
    (*pbi).output_frame_width_in_tiles_minus_1 = out_w_tiles_minus_1;
    (*pbi).output_frame_height_in_tiles_minus_1 = out_h_tiles_minus_1;
    (*pbi).tile_count_minus_1 = tile_count_minus_1;
    if let Err(err) = hdr_res {
        report_obu_error(&raw mut (*pbi).error, err);
        return 0;
    }

    let mut tile_width = 0i32;
    let mut tile_height = 0i32;
    if !av1_get_uniform_tile_size(cm, &raw mut tile_width, &raw mut tile_height) {
        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
        return 0;
    }
    let tile_width_in_pixels = tile_width * MI_SIZE;
    let tile_height_in_pixels = tile_height * MI_SIZE;
    let output_frame_width = (out_w_tiles_minus_1 + 1) * tile_width_in_pixels;
    let output_frame_height = (out_h_tiles_minus_1 + 1) * tile_height_in_pixels;
    let seq = (*cm).seq_params;
    if aom_alloc_frame_buffer(
        &raw mut (*pbi).tile_list_outbuf,
        output_frame_width,
        output_frame_height,
        (*seq).subsampling_x,
        (*seq).subsampling_y,
        ((*seq).use_highbitdepth != 0 && (*seq).bit_depth > AOM_BITS_8) as i32,
        0,
        (*cm).features.byte_alignment,
        false,
        0,
    ) != 0
    {
        aom_internal_error(
            &raw mut (*pbi).error,
            AOM_CODEC_MEM_ERROR,
            c"Failed to allocate the tile list output buffer".as_ptr(),
        );
    }

    const TILE_LIST_INFO_BYTES: usize = 4;
    const TILE_INFO_BYTES: usize = 5;
    let mut tile_list_payload_size: u32 = TILE_LIST_INFO_BYTES as u32;
    let mut offset = TILE_LIST_INFO_BYTES;

    for tile_idx in 0..=tile_count_minus_1 {
        (*rb).bit_offset = 0;
        (*rb).bit_buffer = data_base.add(offset);
        let rem = payload.get(offset..).unwrap_or(&[]);
        let mut entry_cursor = core::BitCursor::new(rem);

        let ref_idx = match core::read_tile_list_ref_idx(&mut entry_cursor) {
            Ok(idx) => {
                (*rb).bit_offset = entry_cursor.bit_offset();
                idx
            }
            Err(err) => {
                (*rb).bit_offset = entry_cursor.bit_offset();
                report_obu_error(&raw mut (*pbi).error, err);
                return 0;
            }
        };
        let ext_ref = (&raw mut (*pbi).ext_refs.refs)
            .cast::<YV12_BUFFER_CONFIG>()
            .add(ref_idx as usize);
        av1_set_reference_dec(cm, (*cm).remapped_ref_idx[0], 1, ext_ref);

        let mut dec_tile_row = (*pbi).dec_tile_row;
        let mut dec_tile_col = (*pbi).dec_tile_col;
        let coord_res = core::read_tile_list_coords(
            &mut entry_cursor,
            &mut dec_tile_row,
            &mut dec_tile_col,
            (*cm).tiles.rows,
            (*cm).tiles.cols,
        );
        (*rb).bit_offset = entry_cursor.bit_offset();
        (*pbi).dec_tile_row = dec_tile_row;
        (*pbi).dec_tile_col = dec_tile_col;
        if let Err(err) = coord_res {
            report_obu_error(&raw mut (*pbi).error, err);
            return 0;
        }

        let coded_tile_data_size = match core::read_tile_list_coded_size(&mut entry_cursor) {
            Ok(sz) => {
                (*rb).bit_offset = entry_cursor.bit_offset();
                sz
            }
            Err(err) => {
                (*rb).bit_offset = entry_cursor.bit_offset();
                report_obu_error(&raw mut (*pbi).error, err);
                return 0;
            }
        };
        (*pbi).coded_tile_data_size = coded_tile_data_size;

        offset += TILE_INFO_BYTES;
        if payload.len().saturating_sub(offset) < coded_tile_data_size as usize {
            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
            return 0;
        }
        let tile_ptr = data_base.add(offset);
        av1_decode_tg_tiles_and_wrapup(
            pbi,
            tile_ptr,
            tile_ptr.add(coded_tile_data_size as usize),
            p_data_end,
            start_tile,
            end_tile,
            0,
        );
        let tile_payload_size = (*p_data_end).offset_from(tile_ptr) as usize;
        tile_list_payload_size = tile_list_payload_size
            .wrapping_add((TILE_INFO_BYTES as u32).wrapping_add(tile_payload_size as u32));
        c_assert!(
            *p_data_end <= data_end,
            c"data <= data_end",
            c"upstream/aom/av1/decoder/obu.c",
            573,
            c"read_and_decode_one_tile_list"
        );
        offset = (*p_data_end).offset_from(data_base) as usize;

        let num_planes = av1_num_planes(cm);
        let cur_frame: *mut YV12_BUFFER_CONFIG = &raw mut (*(*cm).cur_frame).buf;
        let out_buf: *mut YV12_BUFFER_CONFIG = &raw mut (*pbi).tile_list_outbuf;
        let is_hbd_8bit = (*seq).use_highbitdepth != 0 && (*seq).bit_depth == AOM_BITS_8;
        for plane in 0..num_planes {
            let rect = core::tile_list_copy_rect(
                tile_idx,
                out_w_tiles_minus_1,
                dec_tile_row,
                dec_tile_col,
                tile_width_in_pixels,
                tile_height_in_pixels,
                (*seq).subsampling_x,
                (*seq).subsampling_y,
                plane,
            );
            if is_hbd_8bit {
                copy_hbd_yv12_tile_to_lbd(cur_frame, out_buf, rect, plane);
            } else {
                match plane {
                    0 => aom_yv12_partial_copy_y_c(
                        cur_frame,
                        rect.hstart1,
                        rect.hend1,
                        rect.vstart1,
                        rect.vend1,
                        out_buf,
                        rect.hstart2,
                        rect.vstart2,
                    ),
                    1 => aom_yv12_partial_copy_u_c(
                        cur_frame,
                        rect.hstart1,
                        rect.hend1,
                        rect.vstart1,
                        rect.vend1,
                        out_buf,
                        rect.hstart2,
                        rect.vstart2,
                    ),
                    2 => aom_yv12_partial_copy_v_c(
                        cur_frame,
                        rect.hstart1,
                        rect.hend1,
                        rect.vstart1,
                        rect.vend1,
                        out_buf,
                        rect.hstart2,
                        rect.vstart2,
                    ),
                    _ => c_assert!(
                        false,
                        c"0",
                        c"upstream/aom/av1/decoder/obu.c",
                        474,
                        c"copy_decoded_tile_to_tile_list_buffer"
                    ),
                }
            }
        }
    }
    *frame_decoding_finished = 1;
    tile_list_payload_size
}

// SAFETY: caller guarantees `pbi` is an initialized `AV1Decoder` with
// `pbi->error.setjmp != 0`, `data..data_end` (when `data <= data_end`) is a
// readable byte range, and `p_data_end` is valid for writes.
pub unsafe extern "C-unwind" fn aom_decode_frame_from_obus(
    pbi: *mut AV1Decoder,
    data: *const u8,
    data_end: *const u8,
    p_data_end: *mut *const u8,
) -> i32 {
    let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
    let mut frame_decoding_finished: i32 = 0;
    let mut is_first_tg_obu_received: i32 = 1;
    let mut frame_header_slice: &[u8] = &[];
    let mut frame_header_size: u32 = 0;
    c_assert!(
        (*pbi).error.setjmp != 0,
        c"pbi->error.setjmp",
        c"upstream/aom/av1/decoder/obu.c",
        889,
        c"aom_decode_frame_from_obus"
    );
    (*pbi).seen_frame_header = 0;
    (*pbi).next_start_tile = 0;
    (*pbi).num_tile_groups = 0;
    if data_end < data {
        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
        return -1;
    }
    let total_len = data_end.offset_from(data) as usize;
    let input: &[u8] = if total_len == 0 {
        &[]
    } else {
        slice::from_raw_parts(data, total_len)
    };
    if (*cm).tiles.large_scale == 0 {
        (*pbi).camera_frame_header_ready = 0;
    }

    let mut pos: usize = 0;
    while frame_decoding_finished == 0 && (*pbi).error.error_code == AOM_CODEC_OK {
        let remaining = &input[pos..];
        if remaining.is_empty() && (*pbi).seen_frame_header == 0 {
            *p_data_end = data.add(pos);
            (*pbi).error.error_code = AOM_CODEC_OK;
            break;
        }
        let (obu_header, payload_size, bytes_read) =
            match core::parse_obu_header_and_size(remaining, (*pbi).is_annexb != 0) {
                Ok(parsed) => parsed,
                Err(status) => {
                    (*pbi).error.error_code = status;
                    return -1;
                }
            };
        (*pbi).obu_size_hdr.data = data.add(pos + obu_header.size);
        (*pbi).obu_size_hdr.size = bytes_read.wrapping_sub(obu_header.size);
        pos += bytes_read;
        let Some(payload) = pos
            .checked_add(payload_size)
            .and_then(|end| input.get(pos..end))
        else {
            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
            return -1;
        };
        let payload_ptr = data.add(pos);
        let payload_end_ptr = payload_ptr.add(payload_size);

        (*cm).temporal_layer_id = obu_header.temporal_layer_id;
        (*cm).spatial_layer_id = obu_header.spatial_layer_id;
        if obu_header.type_0 != OBU_TEMPORAL_DELIMITER
            && obu_header.type_0 != OBU_SEQUENCE_HEADER
            && !core::is_obu_in_current_operating_point((*pbi).current_operating_point, &obu_header)
        {
            pos += payload_size;
            continue;
        }

        let mut rb = aom_read_bit_buffer {
            bit_buffer: ptr::null(),
            bit_buffer_end: ptr::null(),
            bit_offset: 0,
            error_handler_data: ptr::null_mut(),
            error_handler: None,
        };
        av1_init_read_bit_buffer(pbi, &raw mut rb, payload_ptr, payload_end_ptr);

        let mut decoded_payload_size: usize = 0;
        let mut obu_payload_offset: usize = 0;
        let mut decode_tile_group = false;

        match obu_header.type_0 {
            OBU_TEMPORAL_DELIMITER => {
                decoded_payload_size = 0;
                if (*pbi).seen_frame_header != 0 {
                    (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                    return -1;
                }
            }
            OBU_SEQUENCE_HEADER => {
                decoded_payload_size = read_sequence_header_obu(pbi, &raw mut rb, payload) as usize;
                if (*pbi).error.error_code != AOM_CODEC_OK {
                    return -1;
                }
                if (*pbi).sequence_header_changed != 0 && (*pbi).seen_frame_header != 0 {
                    (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                    return -1;
                }
            }
            OBU_FRAME_HEADER | OBU_REDUNDANT_FRAME_HEADER | OBU_FRAME => {
                if obu_header.type_0 == OBU_REDUNDANT_FRAME_HEADER {
                    if (*pbi).seen_frame_header == 0 {
                        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                        return -1;
                    }
                } else if (*pbi).seen_frame_header != 0 {
                    (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                    return -1;
                }
                if (*pbi).seen_frame_header == 0
                    || ((*cm).tiles.large_scale != 0
                        && (*pbi).camera_frame_header_ready == 0
                        && obu_header.type_0 != OBU_REDUNDANT_FRAME_HEADER)
                {
                    let hdr_size = av1_decode_frame_headers_and_setup(
                        pbi,
                        &raw mut rb,
                        (obu_header.type_0 != OBU_FRAME) as i32,
                    );
                    if (*cm).show_existing_frame != 0 {
                        *p_data_end = payload_ptr.add(hdr_size as usize);
                    }
                    frame_header_size = hdr_size;
                    frame_header_slice = payload.get(..hdr_size as usize).unwrap_or(&[]);
                    (*pbi).seen_frame_header = 1;
                    if (*pbi).ext_tile_debug == 0 && (*cm).tiles.large_scale != 0 {
                        (*pbi).camera_frame_header_ready = 1;
                    }
                } else {
                    if frame_header_size as usize > payload_size
                        || !core::validate_redundant_frame_header(payload, frame_header_slice)
                    {
                        (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                        return -1;
                    }
                    c_assert!(
                        rb.bit_offset == 0,
                        c"rb.bit_offset == 0",
                        c"upstream/aom/av1/decoder/obu.c",
                        1007,
                        c"aom_decode_frame_from_obus"
                    );
                    rb.bit_offset = 8u32.wrapping_mul(frame_header_size);
                }
                decoded_payload_size = frame_header_size as usize;
                (*pbi).frame_header_size = frame_header_size as usize;
                (*(*cm).cur_frame).temporal_id = obu_header.temporal_layer_id;
                (*(*cm).cur_frame).spatial_id = obu_header.spatial_layer_id;
                if (*cm).show_existing_frame != 0 {
                    if obu_header.type_0 == OBU_FRAME {
                        (*pbi).error.error_code = AOM_CODEC_UNSUP_BITSTREAM;
                        return -1;
                    }
                    frame_decoding_finished = 1;
                    (*pbi).seen_frame_header = 0;
                    if (*cm).show_frame != 0
                        && (*(*cm).seq_params).order_hint_info.enable_order_hint == 0
                    {
                        (*cm).current_frame.frame_number =
                            (*cm).current_frame.frame_number.wrapping_add(1);
                    }
                } else if (*pbi).ext_tile_debug == 0 && (*pbi).camera_frame_header_ready != 0 {
                    frame_decoding_finished = 1;
                    decoded_payload_size = payload_size;
                    *p_data_end = data_end;
                } else if obu_header.type_0 == OBU_FRAME {
                    obu_payload_offset = frame_header_size as usize;
                    let mut align_cursor = core::BitCursor::with_offset(payload, rb.bit_offset);
                    if let Err(err) = align_cursor.byte_alignment_checked() {
                        report_obu_error(&raw mut (*pbi).error, err);
                    }
                    rb.bit_offset = align_cursor.bit_offset();
                    decode_tile_group = true;
                }
            }
            OBU_TILE_GROUP => {
                decode_tile_group = true;
            }
            OBU_METADATA => {
                match core::parse_metadata_obu(payload, obu_header.has_extension != 0) {
                    Ok(core::ParsedMetadata::Ignored(consumed)) => {
                        decoded_payload_size = consumed;
                    }
                    Ok(core::ParsedMetadata::Attach {
                        metadata_type,
                        payload: meta_payload,
                        insert_flag,
                        trailing_valid,
                        consumed,
                    }) => {
                        alloc_read_metadata(pbi, metadata_type, meta_payload, insert_flag);
                        if !trailing_valid {
                            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                            return -1;
                        }
                        decoded_payload_size = consumed;
                    }
                    Err(err) => {
                        report_obu_error(&raw mut (*pbi).error, err);
                        return -1;
                    }
                }
                if (*pbi).error.error_code != AOM_CODEC_OK {
                    return -1;
                }
            }
            OBU_TILE_LIST => {
                if (*pbi).camera_frame_header_ready == 0 {
                    (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                    return -1;
                }
                (*cm).tiles.large_scale = 1;
                av1_set_single_tile_decoding_mode(cm);
                decoded_payload_size = read_and_decode_one_tile_list(
                    pbi,
                    &raw mut rb,
                    payload,
                    payload_ptr,
                    payload_end_ptr,
                    p_data_end,
                    &raw mut frame_decoding_finished,
                ) as usize;
                if (*pbi).error.error_code != AOM_CODEC_OK {
                    return -1;
                }
            }
            OBU_PADDING => match core::validate_padding_obu(payload) {
                Ok(consumed) => decoded_payload_size = consumed,
                Err(code) => {
                    (*pbi).error.error_code = code;
                    return -1;
                }
            },
            _ => {
                if !payload.is_empty() && core::last_nonzero_byte(payload) == 0 {
                    (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                    return -1;
                }
                decoded_payload_size = payload_size;
            }
        }

        if decode_tile_group {
            if (*pbi).seen_frame_header == 0 || obu_payload_offset > payload_size {
                (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
                return -1;
            }
            c_assert!(
                rb.bit_offset & 7 == 0,
                c"(rb->bit_offset & 7) == 0",
                c"upstream/aom/av1/decoder/obu.c",
                357,
                c"read_one_tile_group_obu"
            );
            c_assert!(
                rb.bit_buffer.add(aom_rb_bytes_read(&rb)) == payload_ptr.add(obu_payload_offset),
                c"rb->bit_buffer + aom_rb_bytes_read(rb) == data",
                c"upstream/aom/av1/decoder/obu.c",
                358,
                c"read_one_tile_group_obu"
            );
            let mut tg_cursor = core::BitCursor::with_offset(payload, rb.bit_offset);
            let tg_info = match core::parse_tile_group_header(
                &mut tg_cursor,
                (*cm).tiles.large_scale,
                (*cm).tiles.rows,
                (*cm).tiles.cols,
                (*cm).tiles.log2_rows,
                (*cm).tiles.log2_cols,
                (*pbi).next_start_tile,
                obu_header.type_0 == OBU_FRAME,
            ) {
                Ok(info) => info,
                Err(err) => {
                    report_obu_error(&raw mut (*pbi).error, err);
                    return -1;
                }
            };
            rb.bit_offset = tg_cursor.bit_offset();
            (*pbi).next_start_tile = tg_info.next_start_tile;
            let tg_data = payload_ptr.add(obu_payload_offset + tg_info.header_size as usize);
            av1_decode_tg_tiles_and_wrapup(
                pbi,
                tg_data,
                payload_end_ptr,
                p_data_end,
                tg_info.start_tile,
                tg_info.end_tile,
                is_first_tg_obu_received,
            );
            let tg_payload_size = (*p_data_end).offset_from(tg_data) as u32;
            frame_decoding_finished = i32::from(tg_info.is_last_tg);
            decoded_payload_size = decoded_payload_size
                .wrapping_add(tg_info.header_size.wrapping_add(tg_payload_size) as usize);
            is_first_tg_obu_received = 0;
            if frame_decoding_finished != 0 {
                (*pbi).seen_frame_header = 0;
                (*pbi).next_start_tile = 0;
            }
            (*pbi).num_tile_groups += 1;
        }

        if !core::validate_obu_trailing_zeros(payload, decoded_payload_size) {
            (*pbi).error.error_code = AOM_CODEC_CORRUPT_FRAME;
            return -1;
        }
        pos += payload_size;
    }

    if (*pbi).error.error_code != AOM_CODEC_OK {
        return -1;
    }
    frame_decoding_finished
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::av1::common::obu_util::aom_read_obu_header_and_size;

    #[test]
    fn parse_obu_header_matches_upstream_util_and_rejects_malformed() {
        // Non-annexb OBU_SEQUENCE_HEADER with size field = 3 bytes payload.
        let valid = [0x0au8, 0x03, 0xaa, 0xbb, 0xcc];
        let (hdr, payload_sz, bytes_read) =
            core::parse_obu_header_and_size(&valid, false).expect("valid OBU");
        assert_eq!(hdr.type_0, OBU_SEQUENCE_HEADER);
        assert_eq!(hdr.size, 1);
        assert_eq!(hdr.has_size_field, 1);
        assert_eq!(hdr.has_extension, 0);
        assert_eq!(payload_sz, 3);
        assert_eq!(bytes_read, 2);

        // Cross-check exact parity with `aom_read_obu_header_and_size`.
        let mut util_hdr: ObuHeader = ObuHeader {
            size: 0,
            type_0: 0,
            has_size_field: 0,
            has_extension: 0,
            temporal_layer_id: 0,
            spatial_layer_id: 0,
        };
        let mut util_payload = 0usize;
        let mut util_read = 0usize;
        assert_eq!(
            aom_read_obu_header_and_size(
                &valid,
                false,
                &mut util_hdr,
                &mut util_payload,
                &mut util_read
            ),
            AOM_CODEC_OK
        );
        assert_eq!(util_hdr.type_0, hdr.type_0);
        assert_eq!(util_hdr.size, hdr.size);
        assert_eq!(util_payload, payload_sz);
        assert_eq!(util_read, bytes_read);

        // Extension header with temporal=5, spatial=2.
        // Byte 0: forbidden=0, type=6 (OBU_FRAME), ext=1, has_size=1, res=0 -> 0b0_0110_110 = 0x36
        // Byte 1: temporal=5 (101), spatial=2 (10), res=000 -> 0b101_10_000 = 0xb0
        let ext_obu = [0x36u8, 0xb0, 0x01, 0x42];
        let (ehdr, epayload, eread) =
            core::parse_obu_header_and_size(&ext_obu, false).expect("valid ext OBU");
        assert_eq!(ehdr.type_0, OBU_FRAME);
        assert_eq!(ehdr.size, 2);
        assert_eq!(ehdr.has_extension, 1);
        assert_eq!(ehdr.temporal_layer_id, 5);
        assert_eq!(ehdr.spatial_layer_id, 2);
        assert_eq!(epayload, 1);
        assert_eq!(eread, 3);

        // Annex-B without size field: obu_size=4, header(1 byte, type=2, no size) -> payload=3.
        let annexb = [0x04u8, 0x10, 0x01, 0x02, 0x03];
        let (ahdr, apayload, aread) =
            core::parse_obu_header_and_size(&annexb, true).expect("valid annexb");
        assert_eq!(ahdr.type_0, OBU_TEMPORAL_DELIMITER);
        assert_eq!(ahdr.has_size_field, 0);
        assert_eq!(apayload, 3);
        assert_eq!(aread, 2);

        // Malformed cases: empty, forbidden bit set, missing size field in non-annexb,
        // truncated extension header, truncated ULEB size, annexb obu_size < header.size.
        assert_eq!(
            core::parse_obu_header_and_size(&[], false).err(),
            Some(AOM_CODEC_CORRUPT_FRAME)
        );
        assert_eq!(
            core::parse_obu_header_and_size(&[0x8a, 0x00], false).err(),
            Some(AOM_CODEC_CORRUPT_FRAME)
        );
        assert_eq!(
            core::parse_obu_header_and_size(&[0x08], false).err(),
            Some(AOM_CODEC_UNSUP_BITSTREAM)
        );
        assert_eq!(
            core::parse_obu_header_and_size(&[0x36], false).err(),
            Some(AOM_CODEC_CORRUPT_FRAME)
        );
        assert_eq!(
            core::parse_obu_header_and_size(&[0x0a, 0x80], false).err(),
            Some(AOM_CODEC_CORRUPT_FRAME)
        );
        assert_eq!(
            core::parse_obu_header_and_size(&[0x01, 0x34, 0x00], true).err(),
            Some(AOM_CODEC_CORRUPT_FRAME)
        );
    }

    #[test]
    fn operating_point_layers_and_filtering() {
        assert_eq!(core::num_layers_from_operating_point_idc(0), (1, 1));
        // Spatial layers 0 and 2 (bits 8, 10), temporal layers 0, 1, 2 (bits 0, 1, 2).
        let idc = (1 << 8) | (1 << 10) | 0b111;
        assert_eq!(core::num_layers_from_operating_point_idc(idc), (2, 3));

        let hdr_in = ObuHeader {
            size: 2,
            type_0: OBU_FRAME,
            has_size_field: 1,
            has_extension: 1,
            temporal_layer_id: 2,
            spatial_layer_id: 2,
        };
        let hdr_out = ObuHeader {
            spatial_layer_id: 1,
            ..hdr_in
        };
        assert!(core::is_obu_in_current_operating_point(idc, &hdr_in));
        assert!(!core::is_obu_in_current_operating_point(idc, &hdr_out));
        assert!(core::is_obu_in_current_operating_point(0, &hdr_out));

        // Null pointer validation on the C shim.
        let mut s = 0u32;
        let mut t = 0u32;
        // SAFETY: passing null and valid local pointers to test parameter validation.
        unsafe {
            assert_eq!(
                aom_get_num_layers_from_operating_point_idc(idc, ptr::null_mut(), &raw mut t),
                AOM_CODEC_INVALID_PARAM
            );
            assert_eq!(
                aom_get_num_layers_from_operating_point_idc(idc, &raw mut s, &raw mut t),
                AOM_CODEC_OK
            );
        }
        assert_eq!((s, t), (2, 3));
    }

    #[test]
    fn metadata_and_padding_parsing_valid_and_corrupt() {
        // Padding OBU: empty or ends in 0x80 (+ optional zeros).
        assert_eq!(core::validate_padding_obu(&[]), Ok(0));
        assert_eq!(core::validate_padding_obu(&[0x12, 0x80, 0x00]), Ok(3));
        assert_eq!(
            core::validate_padding_obu(&[0x00, 0x00]),
            Err(AOM_CODEC_CORRUPT_FRAME)
        );
        assert_eq!(
            core::validate_padding_obu(&[0x81]),
            Err(AOM_CODEC_CORRUPT_FRAME)
        );

        // ITU-T T.35 valid (country code 0xb5 + payload + 0x80 trailing byte).
        let t35 = [
            OBU_METADATA_TYPE_ITUT_T35 as u8,
            0xb5,
            0x00,
            0x3c,
            0x80,
            0x00,
        ];
        let parsed = core::parse_metadata_obu(&t35, false).expect("valid T.35");
        assert_eq!(
            parsed,
            core::ParsedMetadata::Attach {
                metadata_type: OBU_METADATA_TYPE_ITUT_T35,
                payload: &[0xb5, 0x00, 0x3c],
                insert_flag: AOM_MIF_ANY_FRAME,
                trailing_valid: true,
                consumed: t35.len(),
            }
        );
        // ITU-T T.35 truncated / bad trailing byte.
        assert_eq!(
            core::parse_metadata_obu(&[OBU_METADATA_TYPE_ITUT_T35 as u8], false),
            Err(core::ObuError::ItutT35MissingCountryCode)
        );
        assert_eq!(
            core::parse_metadata_obu(&[OBU_METADATA_TYPE_ITUT_T35 as u8, 0xff], false),
            Err(core::ObuError::ItutT35MissingCountryCodeExt)
        );
        assert_eq!(
            core::parse_metadata_obu(&[OBU_METADATA_TYPE_ITUT_T35 as u8, 0xb5, 0x40], false),
            Err(core::ObuError::ItutT35BadTrailingByte(0x40))
        );

        // HDR CLL valid (4 bytes + 0x80) and short (3 bytes).
        let cll = [
            OBU_METADATA_TYPE_HDR_CLL as u8,
            0x03,
            0xe8,
            0x01,
            0x90,
            0x80,
        ];
        assert_eq!(
            core::parse_metadata_obu(&cll, false),
            Ok(core::ParsedMetadata::Attach {
                metadata_type: OBU_METADATA_TYPE_HDR_CLL,
                payload: &[0x03, 0xe8, 0x01, 0x90],
                insert_flag: AOM_MIF_ANY_FRAME,
                trailing_valid: true,
                consumed: cll.len(),
            })
        );
        assert_eq!(
            core::parse_metadata_obu(&[OBU_METADATA_TYPE_HDR_CLL as u8, 1, 2, 3], false),
            Err(core::ObuError::HdrCllBadSize)
        );

        // HDR MDCV short (< 24 bytes).
        assert_eq!(
            core::parse_metadata_obu(&[OBU_METADATA_TYPE_HDR_MDCV as u8, 0, 1], false),
            Err(core::ObuError::HdrMdcvBadSize)
        );

        // Unknown metadata type (>= 6) with nonzero trailing byte vs all zeros.
        assert_eq!(
            core::parse_metadata_obu(&[7, 0x80], false),
            Ok(core::ParsedMetadata::Ignored(2))
        );
        assert_eq!(
            core::parse_metadata_obu(&[7, 0x00], false),
            Err(core::ObuError::CodeOnly(AOM_CODEC_CORRUPT_FRAME))
        );

        // Scalability metadata (non-SS mode 0 + trailing 0x80).
        assert_eq!(
            core::parse_metadata_obu(&[OBU_METADATA_TYPE_SCALABILITY as u8, 0x00, 0x80], false),
            Ok(core::ParsedMetadata::Ignored(3))
        );
        // Truncated scalability metadata.
        assert_eq!(
            core::parse_metadata_obu(&[OBU_METADATA_TYPE_SCALABILITY as u8], false),
            Err(core::ObuError::TruncatedPacket)
        );
    }

    #[test]
    fn sequence_header_prefix_and_tile_group_header_parsing() {
        // Reduced still picture header: profile=0 (000), still=1 (1), reduced=1 (1),
        // level=0 (00000) -> 0b0001_1000 = 0x18, 0b0000_0000 = 0x00.
        // SAFETY: `SequenceHeader` is a plain C struct valid zeroed.
        let mut sh: SequenceHeader = unsafe { ::core::mem::zeroed() };
        let mut cursor = core::BitCursor::new(&[0x18u8, 0x00]);
        let res = core::parse_sequence_header_prefix(&mut cursor, &mut sh, 0)
            .expect("valid reduced still seq header prefix");
        assert_eq!(sh.profile, PROFILE_0 as BITSTREAM_PROFILE);
        assert_eq!(sh.still_picture, 1);
        assert_eq!(sh.reduced_still_picture_hdr, 1);
        assert_eq!(res.number_spatial_layers, 1);
        assert_eq!(res.number_temporal_layers, 1);
        assert_eq!(cursor.bit_offset(), 10);

        // Invalid: still_picture=0 with reduced_still_picture_hdr=1 -> UNSUP_BITSTREAM.
        let mut cursor_bad = core::BitCursor::new(&[0x08u8, 0x00]);
        assert_eq!(
            core::parse_sequence_header_prefix(&mut cursor_bad, &mut sh, 0),
            Err(core::ObuError::CodeOnly(AOM_CODEC_UNSUP_BITSTREAM))
        );

        // Consistency check compares the full pre-op_params prefix safely.
        let mut sh2 = sh;
        assert!(core::are_seq_headers_consistent(&sh, &sh2));
        sh2.tier[0] = 1;
        assert!(!core::are_seq_headers_consistent(&sh, &sh2));

        // Tile group header: 2x2 tiles (log2_rows=1, log2_cols=1 -> tile_bits=2),
        // tile_start_and_end_present=1, start=0 (00), end=1 (01), align zeros (000)
        // -> 0b1_00_01_000 = 0x88.
        let mut tg_cursor = core::BitCursor::new(&[0x88u8]);
        let tg = core::parse_tile_group_header(&mut tg_cursor, 0, 2, 2, 1, 1, 0, false)
            .expect("valid tile group");
        assert_eq!(tg.start_tile, 0);
        assert_eq!(tg.end_tile, 1);
        assert_eq!(tg.next_start_tile, 2);
        assert_eq!(tg.header_size, 1);
        assert!(!tg.is_last_tg);

        // OBU_FRAME with tile_start_and_end_present=1 must fail with UNSUP_BITSTREAM.
        let mut tg_bad = core::BitCursor::new(&[0x88u8]);
        assert_eq!(
            core::parse_tile_group_header(&mut tg_bad, 0, 2, 2, 1, 1, 0, true),
            Err(core::ObuError::TileStartAndEndPresentInFrameObu)
        );
    }

    #[test]
    fn copy_hbd_tile_rows_to_lbd_writes_uninit_dst() {
        let src: [u16; 12] = [
            0x0101, 0x0202, 0x0303, 0x9999, 0x0404, 0x0505, 0x0606, 0x8888, 0x0707, 0x0808, 0x0909,
            0x7777,
        ];
        let mut dst = [MaybeUninit::<u8>::uninit(); 15];
        core::copy_hbd_tile_rows_to_lbd(&src, 4, &mut dst, 5, 3, 3);
        // SAFETY: rows 0..3 cols 0..3 were initialized by `copy_hbd_tile_rows_to_lbd`.
        unsafe {
            assert_eq!(
                [
                    dst[0].assume_init(),
                    dst[1].assume_init(),
                    dst[2].assume_init()
                ],
                [1, 2, 3]
            );
            assert_eq!(
                [
                    dst[5].assume_init(),
                    dst[6].assume_init(),
                    dst[7].assume_init()
                ],
                [4, 5, 6]
            );
            assert_eq!(
                [
                    dst[10].assume_init(),
                    dst[11].assume_init(),
                    dst[12].assume_init()
                ],
                [7, 8, 9]
            );
        }
    }

    #[test]
    fn copy_hbd_yv12_tile_to_lbd_recovers_exposed_provenance_under_miri() {
        use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;

        // SAFETY: `YV12_BUFFER_CONFIG` is a plain C struct valid zeroed and
        // initialized by `aom_alloc_frame_buffer` / released by `aom_free_frame_buffer`.
        unsafe {
            let mut src: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
            let mut dst: YV12_BUFFER_CONFIG = ::core::mem::zeroed();
            assert_eq!(
                aom_alloc_frame_buffer(&raw mut src, 32, 32, 1, 1, 1, 0, 0, false, 0),
                0
            );
            assert_eq!(
                aom_alloc_frame_buffer(&raw mut dst, 32, 32, 1, 1, 0, 0, 0, false, 0),
                0
            );

            // Populate Y, U, V planes in the real HBD allocation (whose halved
            // addresses were stored with `without_provenance_mut` after exposing
            // provenance in `yv12config.rs`).
            for plane in 0..3i32 {
                let is_uv = usize::from(plane > 0);
                let w = if is_uv == 0 { 32usize } else { 16usize };
                let h = if is_uv == 0 { 32usize } else { 16usize };
                let stride = src.c2rust_unnamed_3.strides[is_uv] as usize;
                let base = ptr::with_exposed_provenance_mut::<u16>(
                    src.c2rust_unnamed_4.buffers[plane as usize].addr() << 1,
                );
                for r in 0..h {
                    for c in 0..w {
                        base.add(r * stride + c).write(
                            ((plane as u16) << 8)
                                | ((r * 7 + c * 3 + plane as usize) as u16 & 0xff),
                        );
                    }
                }
            }

            // Copy a non-zero tile slice into a non-zero destination offset on all 3 planes.
            for plane in 0..3i32 {
                let rect = core::tile_list_copy_rect(1, 1, 1, 0, 16, 16, 1, 1, plane);
                copy_hbd_yv12_tile_to_lbd(&raw const src, &raw mut dst, rect, plane);

                let is_uv = usize::from(plane > 0);
                let dst_stride = dst.c2rust_unnamed_3.strides[is_uv] as usize;
                let dst_base = dst.c2rust_unnamed_4.buffers[plane as usize];
                let tile_w = (rect.hend1 - rect.hstart1) as usize;
                let tile_h = (rect.vend1 - rect.vstart1) as usize;
                for r in 0..tile_h {
                    for c in 0..tile_w {
                        let got = *dst_base.add(
                            (rect.vstart2 as usize + r) * dst_stride + (rect.hstart2 as usize + c),
                        );
                        let expected = (((rect.vstart1 as usize + r) * 7
                            + (rect.hstart1 as usize + c) * 3
                            + plane as usize)
                            & 0xff) as u8;
                        assert_eq!(got, expected, "plane={plane} r={r} c={c}");
                    }
                }
            }

            aom_free_frame_buffer(&raw mut src);
            aom_free_frame_buffer(&raw mut dst);
        }
    }

    #[test]
    fn malformed_tile_list_stores_fields_before_validation_under_miri() {
        use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
        use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;

        // SAFETY: `AV1Decoder` (32-byte aligned) and `RefCntBuffer` are
        // allocated, zero-initialized, and freed strictly within this test.
        unsafe {
            let pbi = aom_memalign(32, size_of::<AV1Decoder>()).cast::<AV1Decoder>();
            assert!(!pbi.is_null());
            ptr::write_bytes(pbi.cast::<u8>(), 0, size_of::<AV1Decoder>());
            let ref_buf = aom_calloc(1, size_of::<RefCntBuffer>()).cast::<RefCntBuffer>();
            assert!(!ref_buf.is_null());
            let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
            (*cm).seq_params = &raw mut (*pbi).seq_params;
            (*cm).error = &raw mut (*pbi).error;
            (*(*cm).seq_params).subsampling_x = 1;
            (*(*cm).seq_params).subsampling_y = 1;
            (*(*cm).seq_params).bit_depth = AOM_BITS_8;
            (*cm).tiles.uniform_spacing = 1;
            (*cm).tiles.width = 4; // 16 px
            (*cm).tiles.height = 4; // 16 px
            (*cm).tiles.rows = 2;
            (*cm).tiles.cols = 2;

            let run_tile_list = |pbi: *mut AV1Decoder, payload: &[u8]| -> Option<u32> {
                (*pbi).error.error_code = AOM_CODEC_OK;
                (*pbi).error.has_detail = 0;
                let mut rb = aom_read_bit_buffer {
                    bit_buffer: payload.as_ptr(),
                    bit_buffer_end: payload.as_ptr().add(payload.len()),
                    bit_offset: 0,
                    error_handler_data: ptr::null_mut(),
                    error_handler: None,
                };
                let mut p_data_end: *const u8 = ptr::null();
                let mut finished = 0i32;
                let res = crate::jump::scope((&raw mut (*pbi).error.jmp).cast(), || {
                    (*pbi).error.setjmp = 1;
                    let sz = read_and_decode_one_tile_list(
                        pbi,
                        &raw mut rb,
                        payload,
                        payload.as_ptr(),
                        payload.as_ptr().add(payload.len()),
                        &raw mut p_data_end,
                        &raw mut finished,
                    );
                    (*pbi).error.setjmp = 0;
                    sz
                });
                (*pbi).error.setjmp = 0;
                res
            };

            // 1) Malformed header: `tile_count_minus_1` (5) exceeds (0+1)*(0+1) = 1.
            // Must store header fields BEFORE returning `AOM_CODEC_CORRUPT_FRAME`.
            let bad_hdr = [0u8, 0, 0, 5];
            assert_eq!(run_tile_list(pbi, &bad_hdr), Some(0));
            assert_eq!((*pbi).error.error_code, AOM_CODEC_CORRUPT_FRAME);
            assert_eq!((*pbi).output_frame_width_in_tiles_minus_1, 0);
            assert_eq!((*pbi).output_frame_height_in_tiles_minus_1, 0);
            assert_eq!((*pbi).tile_count_minus_1, 5);

            // Set up a valid reference frame buffer and matching external reference.
            assert_eq!(
                aom_alloc_frame_buffer(&raw mut (*ref_buf).buf, 32, 32, 1, 1, 0, 0, 0, false, 0),
                0
            );
            (*cm).ref_frame_map[0] = ref_buf;
            (*cm).remapped_ref_idx[0] = 0;
            (*pbi).ext_refs.refs[0] = (*ref_buf).buf;

            // 2) Valid reference + bad row: `dec_tile_row` (7) and `dec_tile_col` (1)
            // must BOTH be stored before returning `AOM_CODEC_CORRUPT_FRAME`.
            let bad_row = [0u8, 0, 0, 0, 0, 7, 1, 0, 0];
            assert_eq!(run_tile_list(pbi, &bad_row), Some(0));
            assert_eq!((*pbi).error.error_code, AOM_CODEC_CORRUPT_FRAME);
            assert_eq!((*pbi).dec_tile_row, 7);
            assert_eq!((*pbi).dec_tile_col, 1);

            // 3) Valid reference + bad column: `dec_tile_row` (1) and `dec_tile_col` (8)
            // must BOTH be stored before returning `AOM_CODEC_CORRUPT_FRAME`.
            let bad_col = [0u8, 0, 0, 0, 0, 1, 8, 0, 0];
            assert_eq!(run_tile_list(pbi, &bad_col), Some(0));
            assert_eq!((*pbi).error.error_code, AOM_CODEC_CORRUPT_FRAME);
            assert_eq!((*pbi).dec_tile_row, 1);
            assert_eq!((*pbi).dec_tile_col, 8);

            aom_free_frame_buffer(&raw mut (*pbi).tile_list_outbuf);
            aom_free_frame_buffer(&raw mut (*ref_buf).buf);
            aom_free(ref_buf.cast::<c_void>());
            aom_free(pbi.cast::<c_void>());
        }
    }

    // `av1_set_reference_dec` reports errors through `aom_internal_error` ->
    // foreign `vsnprintf`, which Miri cannot execute on macOS.
    #[cfg(not(miri))]
    #[test]
    fn malformed_tile_list_unset_reference_precedes_coord_check() {
        use ::core::ffi::{c_char, CStr};

        use crate::aom_mem::aom_mem::{aom_free, aom_memalign};
        use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;

        // SAFETY: `AV1Decoder` (32-byte aligned) is allocated, zeroed, and
        // cleaned up strictly within this test.
        unsafe {
            let pbi = aom_memalign(32, size_of::<AV1Decoder>()).cast::<AV1Decoder>();
            assert!(!pbi.is_null());
            ptr::write_bytes(pbi.cast::<u8>(), 0, size_of::<AV1Decoder>());
            let cm: *mut AV1_COMMON = &raw mut (*pbi).common;
            (*cm).seq_params = &raw mut (*pbi).seq_params;
            (*cm).error = &raw mut (*pbi).error;
            (*(*cm).seq_params).subsampling_x = 1;
            (*(*cm).seq_params).subsampling_y = 1;
            (*(*cm).seq_params).bit_depth = AOM_BITS_8;
            (*cm).tiles.uniform_spacing = 1;
            (*cm).tiles.width = 4;
            (*cm).tiles.height = 4;
            (*cm).tiles.rows = 2;
            (*cm).tiles.cols = 2;
            (*cm).remapped_ref_idx[0] = INVALID_IDX;
            (*pbi).dec_tile_row = -1;
            (*pbi).dec_tile_col = -1;

            // Header: out_w=0, out_h=0, tile_count_minus_1=0; entry: ref=0, row=9, col=3, size=0.
            let payload = [0u8, 0, 0, 0, 0, 9, 3, 0, 0];
            let mut rb = aom_read_bit_buffer {
                bit_buffer: payload.as_ptr(),
                bit_buffer_end: payload.as_ptr().add(payload.len()),
                bit_offset: 0,
                error_handler_data: ptr::null_mut(),
                error_handler: None,
            };
            let mut p_data_end: *const u8 = ptr::null();
            let mut finished = 0i32;
            let res = crate::jump::scope((&raw mut (*pbi).error.jmp).cast(), || {
                (*pbi).error.setjmp = 1;
                let sz = read_and_decode_one_tile_list(
                    pbi,
                    &raw mut rb,
                    &payload,
                    payload.as_ptr(),
                    payload.as_ptr().add(payload.len()),
                    &raw mut p_data_end,
                    &raw mut finished,
                );
                (*pbi).error.setjmp = 0;
                sz
            });
            (*pbi).error.setjmp = 0;

            // `av1_set_reference_dec` must raise `AOM_CODEC_ERROR` ("No reference frame")
            // BEFORE reading or storing `dec_tile_row` / `dec_tile_col`.
            assert_eq!(res, None);
            assert_eq!((*pbi).error.error_code, AOM_CODEC_ERROR);
            assert_eq!((*pbi).error.has_detail, 1);
            let detail = CStr::from_ptr((&raw const (*pbi).error.detail).cast::<c_char>())
                .to_str()
                .expect("utf8");
            assert_eq!(detail, "No reference frame");
            assert_eq!((*pbi).dec_tile_row, -1);
            assert_eq!((*pbi).dec_tile_col, -1);

            aom_free_frame_buffer(&raw mut (*pbi).tile_list_outbuf);
            aom_free(pbi.cast::<c_void>());
        }
    }
}
