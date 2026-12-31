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

#[cfg(test)]
use ::core::mem::size_of;
use ::core::mem::MaybeUninit;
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
use crate::types::*;
use libc::realloc;

pub const CONFIG_MAX_DECODE_PROFILE: i32 = 2;
pub const CONFIG_NORMAL_TILE_MODE: i32 = 0;

#[forbid(unsafe_code)]
pub(crate) mod core {
    use ::core::ffi::CStr;
    use ::core::mem::MaybeUninit;

    use super::env::{ObuEnv, ObuOp, ObuOut};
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
        UnsupportedSubsampling(i32, i32),
        MemError(&'static CStr),
    }

    #[derive(Clone, Copy)]
    pub(super) struct FormattedObuError {
        pub(super) code: aom_codec_err_t,
        pub(super) fmt: Option<&'static CStr>,
        pub(super) args: [i32; 2],
        pub(super) nargs: u8,
    }

    pub(super) fn format_obu_error(err: ObuError) -> FormattedObuError {
        let mk = |code, fmt: &'static CStr| FormattedObuError {
            code,
            fmt: Some(fmt),
            args: [0, 0],
            nargs: 0,
        };
        match err {
            ObuError::CodeOnly(code) => FormattedObuError {
                code,
                fmt: None,
                args: [0, 0],
                nargs: 0,
            },
            ObuError::TruncatedPacket => mk(AOM_CODEC_CORRUPT_FRAME, c"Truncated packet"),
            ObuError::NonZeroByteAlignment => mk(
                AOM_CODEC_CORRUPT_FRAME,
                c"byte_alignment() is not all 0 bits",
            ),
            ObuError::InvalidTimingZero => mk(
                AOM_CODEC_UNSUP_BITSTREAM,
                c"num_units_in_display_tick and time_scale must be greater than 0.",
            ),
            ObuError::InvalidTimingMaxTicks => mk(
                AOM_CODEC_UNSUP_BITSTREAM,
                c"num_ticks_per_picture_minus_1 cannot be (1 << 32) - 1.",
            ),
            ObuError::UndefinedSeqLevel { level, index } => FormattedObuError {
                code: AOM_CODEC_UNSUP_BITSTREAM,
                fmt: Some(c"Value %d of seq_level_idx[%d] is not yet defined"),
                args: [level, index],
                nargs: 2,
            },
            ObuError::UnsupportedProfileLevelTier => mk(
                AOM_CODEC_UNSUP_BITSTREAM,
                c"AV1 does not support this combination of profile, level, and tier.",
            ),
            ObuError::ExcessInitialDisplayDelay => mk(
                AOM_CODEC_UNSUP_BITSTREAM,
                c"AV1 does not support more than 10 decoded frames delay",
            ),
            ObuError::TileStartAndEndPresentInFrameObu => mk(
                AOM_CODEC_UNSUP_BITSTREAM,
                c"For OBU_FRAME type obu tile_start_and_end_present_flag must be 0",
            ),
            ObuError::TileGroupStartMismatch { start, expected } => FormattedObuError {
                code: AOM_CODEC_CORRUPT_FRAME,
                fmt: Some(c"tg_start (%d) must be equal to %d"),
                args: [start, expected],
                nargs: 2,
            },
            ObuError::TileGroupEndBeforeStart { end, start } => FormattedObuError {
                code: AOM_CODEC_CORRUPT_FRAME,
                fmt: Some(c"tg_end (%d) must be greater than or equal to tg_start (%d)"),
                args: [end, start],
                nargs: 2,
            },
            ObuError::TileGroupEndOutOfRange { end, num_tiles } => FormattedObuError {
                code: AOM_CODEC_CORRUPT_FRAME,
                fmt: Some(c"tg_end (%d) must be less than NumTiles (%d)"),
                args: [end, num_tiles],
                nargs: 2,
            },
            ObuError::ItutT35MissingCountryCode => mk(
                AOM_CODEC_CORRUPT_FRAME,
                c"itu_t_t35_country_code is missing",
            ),
            ObuError::ItutT35MissingCountryCodeExt => mk(
                AOM_CODEC_CORRUPT_FRAME,
                c"itu_t_t35_country_code_extension_byte is missing",
            ),
            ObuError::ItutT35MissingTrailingBits => mk(
                AOM_CODEC_CORRUPT_FRAME,
                c"No trailing bits found in ITU-T T.35 metadata OBU",
            ),
            ObuError::ItutT35BadTrailingByte(byte) => FormattedObuError {
                code: AOM_CODEC_CORRUPT_FRAME,
                fmt: Some(
                    c"The last nonzero byte of the ITU-T T.35 metadata OBU is 0x%02x, should be 0x80.",
                ),
                args: [byte as i32, 0],
                nargs: 1,
            },
            ObuError::HdrCllBadSize => mk(
                AOM_CODEC_CORRUPT_FRAME,
                c"Incorrect HDR CLL metadata payload size",
            ),
            ObuError::HdrMdcvBadSize => mk(
                AOM_CODEC_CORRUPT_FRAME,
                c"Incorrect HDR MDCV metadata payload size",
            ),
            ObuError::UnsupportedSubsampling(sx, sy) => FormattedObuError {
                code: AOM_CODEC_UNSUP_BITSTREAM,
                fmt: Some(c"Only 4:4:4, 4:2:2 and 4:2:0 are currently supported, %d %d subsampling is not supported.\n"),
                args: [sx, sy],
                nargs: 2,
            },
            ObuError::MemError(msg) => mk(AOM_CODEC_MEM_ERROR, msg),
        }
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

    #[allow(clippy::too_many_arguments)]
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

    #[allow(clippy::too_many_arguments)]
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

    pub(super) struct HbdTileCopyPlan {
        pub(super) s_off: usize,
        pub(super) s_len: usize,
        pub(super) s_str: usize,
        pub(super) d_off: usize,
        pub(super) d_len: usize,
        pub(super) d_str: usize,
        pub(super) w: usize,
        pub(super) h: usize,
    }

    /// Validates a `TileCopyRect` against source and destination plane dimensions
    /// including frame borders and strides using overflow-safe `i64` arithmetic.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn validate_tile_copy_rect(
        src_w: i32,
        src_h: i32,
        src_stride: i32,
        src_border_w: i32,
        src_border_h: i32,
        dst_w: i32,
        dst_h: i32,
        dst_stride: i32,
        dst_border_w: i32,
        dst_border_h: i32,
        rect: TileCopyRect,
    ) {
        let (hs1, he1, vs1, ve1, hs2, vs2) = (
            i64::from(rect.hstart1),
            i64::from(rect.hend1),
            i64::from(rect.vstart1),
            i64::from(rect.vend1),
            i64::from(rect.hstart2),
            i64::from(rect.vstart2),
        );
        let (sw, sh, ss, sbw, sbh) = (
            i64::from(src_w),
            i64::from(src_h),
            i64::from(src_stride),
            i64::from(src_border_w),
            i64::from(src_border_h),
        );
        let (dw, dh, ds, dbw, dbh) = (
            i64::from(dst_w),
            i64::from(dst_h),
            i64::from(dst_stride),
            i64::from(dst_border_w),
            i64::from(dst_border_h),
        );
        assert!(
            sw >= 0
                && sh >= 0
                && sbw >= 0
                && sbh >= 0
                && ss >= sw
                && dw >= 0
                && dh >= 0
                && dbw >= 0
                && dbh >= 0
                && ds >= dw
        );
        let src_avail_w = (sw + sbw).min(ss);
        let src_avail_h = sh + sbh;
        let dst_avail_w = (dw + dbw).min(ds);
        let dst_avail_h = dh + dbh;
        assert!(0 <= hs1 && hs1 <= he1 && he1 <= src_avail_w);
        assert!(0 <= vs1 && vs1 <= ve1 && ve1 <= src_avail_h);
        assert!(0 <= hs2 && hs2 + (he1 - hs1) <= dst_avail_w);
        assert!(0 <= vs2 && vs2 + (ve1 - vs1) <= dst_avail_h);
    }

    pub(super) fn plan_hbd_tile_copy(
        src_flags: i32,
        dst_flags: i32,
        src_stride: i32,
        dst_stride: i32,
        rect: TileCopyRect,
    ) -> Option<HbdTileCopyPlan> {
        assert!(
            src_flags & YV12_FLAG_HIGHBITDEPTH != 0,
            "hbd tile copy requires highbitdepth src buffer"
        );
        assert!(
            dst_flags & YV12_FLAG_HIGHBITDEPTH == 0,
            "hbd tile copy requires lowbitdepth dst buffer"
        );
        let s_str = usize::try_from(src_stride).expect("non-negative src stride");
        let d_str = usize::try_from(dst_stride).expect("non-negative dst stride");
        let w = usize::try_from(i64::from(rect.hend1) - i64::from(rect.hstart1)).unwrap_or(0);
        let h = usize::try_from(i64::from(rect.vend1) - i64::from(rect.vstart1)).unwrap_or(0);
        if w == 0 || h == 0 {
            return None;
        }
        assert!(rect.vstart1 >= 0 && rect.hstart1 >= 0 && rect.vstart2 >= 0 && rect.hstart2 >= 0);
        let s_off = (rect.vstart1 as usize)
            .checked_mul(s_str)
            .and_then(|v| v.checked_add(rect.hstart1 as usize))
            .expect("src offset");
        let d_off = (rect.vstart2 as usize)
            .checked_mul(d_str)
            .and_then(|v| v.checked_add(rect.hstart2 as usize))
            .expect("dst offset");
        let s_len = (h - 1)
            .checked_mul(s_str)
            .and_then(|v| v.checked_add(w))
            .expect("src span");
        let d_len = (h - 1)
            .checked_mul(d_str)
            .and_then(|v| v.checked_add(w))
            .expect("dst span");
        Some(HbdTileCopyPlan {
            s_off,
            s_len,
            s_str,
            d_off,
            d_len,
            d_str,
            w,
            h,
        })
    }

    pub(super) const fn new_read_bit_buffer(
        bit_buffer: *const u8,
        bit_buffer_end: *const u8,
    ) -> aom_read_bit_buffer {
        aom_read_bit_buffer {
            bit_buffer,
            bit_buffer_end,
            bit_offset: 0,
            error_handler_data: ::core::ptr::null_mut(),
            error_handler: None,
        }
    }

    pub(super) fn write_num_layers(
        operating_point_idc: i32,
        spatial: Option<&mut u32>,
        temporal: Option<&mut u32>,
    ) -> aom_codec_err_t {
        let (Some(s), Some(t)) = (spatial, temporal) else {
            return AOM_CODEC_INVALID_PARAM;
        };
        let (ns, nt) = num_layers_from_operating_point_idc(operating_point_idc);
        *s = ns;
        *t = nt;
        AOM_CODEC_OK
    }

    pub(super) fn metadata_err_msg(code: i32) -> Option<&'static CStr> {
        match code {
            1 => Some(c"Failed to allocate metadata array"),
            2 => Some(c"Error allocating metadata"),
            3 => Some(c"Error growing metadata array"),
            _ => None,
        }
    }

    pub(super) fn metadata_grow_bytes(sz: usize) -> Option<usize> {
        sz.checked_add(1)?
            .checked_mul(::core::mem::size_of::<*mut aom_metadata_t>())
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

    fn report_error(env: &mut ObuEnv<'_>, err: ObuError) {
        env.op(ObuOp::ReportError(format_obu_error(err)));
    }

    fn read_sequence_header_obu(env: &mut ObuEnv<'_>, payload: &[u8]) -> u32 {
        let saved_bit_offset = env.rb_bit_offset();
        c_assert!(
            env.rb_has_error_handler(),
            c"rb->error_handler",
            c"upstream/aom/av1/decoder/obu.c",
            110,
            c"read_sequence_header_obu"
        );
        let (mut sh, operating_point) = env.with_pbi(|p| (*p.seq_params, *p.operating_point));
        let mut cursor = BitCursor::with_offset(payload, saved_bit_offset);
        let outcome = match parse_sequence_header_prefix(&mut cursor, &mut sh, operating_point) {
            Ok(outcome) => outcome,
            Err(err) => {
                report_error(env, err);
                return 0;
            }
        };
        env.set_rb_bit_offset(cursor.bit_offset());
        env.with_pbi(|p| {
            *p.current_operating_point = outcome.current_operating_point;
            *p.number_spatial_layers = outcome.number_spatial_layers;
            *p.number_temporal_layers = outcome.number_temporal_layers;
        });
        env.op(ObuOp::ReadSeqHeaderAndColor(&mut sh));
        if !is_supported_subsampling(sh.subsampling_x, sh.subsampling_y) {
            report_error(
                env,
                ObuError::UnsupportedSubsampling(sh.subsampling_x, sh.subsampling_y),
            );
        }
        let ObuOut::Bool(trailing_ok) = env.op(ObuOp::FinishSeqHeader(&mut sh)) else {
            unreachable!();
        };
        if !trailing_ok {
            return 0;
        }
        env.with_pbi(|p| {
            if *p.sequence_header_ready != 0 && !are_seq_headers_consistent(p.seq_params, &sh) {
                *p.sequence_header_changed = 1;
            }
            *p.seq_params = sh;
            *p.sequence_header_ready = 1;
        });
        env.rb_bit_offset()
            .wrapping_sub(saved_bit_offset)
            .wrapping_add(7)
            >> 3
    }

    pub(super) fn read_and_decode_one_tile_list(
        env: &mut ObuEnv<'_>,
        payload_pos: usize,
        payload_len: usize,
        frame_decoding_finished: &mut i32,
    ) -> u32 {
        let (num_tiles, mut out_w_tiles_minus_1, mut out_h_tiles_minus_1, mut tile_count_minus_1) =
            env.with_pbi(|p| {
                (
                    p.tiles_cols * p.tiles_rows,
                    *p.output_frame_width_in_tiles_minus_1,
                    *p.output_frame_height_in_tiles_minus_1,
                    *p.tile_count_minus_1,
                )
            });
        let start_tile = 0;
        let end_tile = num_tiles - 1;
        let payload = &env.input()[payload_pos..payload_pos + payload_len];
        let mut cursor = BitCursor::with_offset(payload, env.rb_bit_offset());
        let hdr_res = read_tile_list_header_fields(
            &mut cursor,
            &mut out_w_tiles_minus_1,
            &mut out_h_tiles_minus_1,
            &mut tile_count_minus_1,
        );
        env.set_rb_bit_offset(cursor.bit_offset());
        env.with_pbi(|p| {
            *p.output_frame_width_in_tiles_minus_1 = out_w_tiles_minus_1;
            *p.output_frame_height_in_tiles_minus_1 = out_h_tiles_minus_1;
            *p.tile_count_minus_1 = tile_count_minus_1;
        });
        if let Err(err) = hdr_res {
            report_error(env, err);
            return 0;
        }

        let ObuOut::OptPair(tile_dims) = env.op(ObuOp::GetUniformTileSize) else {
            unreachable!();
        };
        let Some((tile_width, tile_height)) = tile_dims else {
            env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
            return 0;
        };
        let tile_width_in_pixels = tile_width * MI_SIZE;
        let tile_height_in_pixels = tile_height * MI_SIZE;
        let output_frame_width = (out_w_tiles_minus_1 + 1) * tile_width_in_pixels;
        let output_frame_height = (out_h_tiles_minus_1 + 1) * tile_height_in_pixels;
        let (ssx, ssy, use_hbd, byte_align) = env.with_pbi(|p| {
            (
                p.seq_params.subsampling_x,
                p.seq_params.subsampling_y,
                i32::from(
                    p.seq_params.use_highbitdepth != 0 && p.seq_params.bit_depth > AOM_BITS_8,
                ),
                p.byte_alignment,
            )
        });
        let ObuOut::Bool(outbuf_ok) = env.op(ObuOp::AllocTileListOutbuf {
            w: output_frame_width,
            h: output_frame_height,
            ssx,
            ssy,
            use_hbd,
            byte_align,
        }) else {
            unreachable!();
        };
        if !outbuf_ok {
            report_error(
                env,
                ObuError::MemError(c"Failed to allocate the tile list output buffer"),
            );
        }

        const TILE_LIST_INFO_BYTES: usize = 4;
        const TILE_INFO_BYTES: usize = 5;
        let mut tile_list_payload_size: u32 = TILE_LIST_INFO_BYTES as u32;
        let mut offset = TILE_LIST_INFO_BYTES;

        for tile_idx in 0..=tile_count_minus_1 {
            env.op(ObuOp::SetRbBufferAt(payload_pos + offset.min(payload_len)));
            let rem = env.input()[payload_pos..payload_pos + payload_len]
                .get(offset..)
                .unwrap_or(&[]);
            let mut entry_cursor = BitCursor::new(rem);

            let ref_idx = match read_tile_list_ref_idx(&mut entry_cursor) {
                Ok(idx) => {
                    env.set_rb_bit_offset(entry_cursor.bit_offset());
                    idx
                }
                Err(err) => {
                    env.set_rb_bit_offset(entry_cursor.bit_offset());
                    report_error(env, err);
                    return 0;
                }
            };
            env.op(ObuOp::SetTileListRef(ref_idx));

            let (mut dec_tile_row, mut dec_tile_col, tile_rows, tile_cols) =
                env.with_pbi(|p| (*p.dec_tile_row, *p.dec_tile_col, p.tiles_rows, p.tiles_cols));
            let coord_res = read_tile_list_coords(
                &mut entry_cursor,
                &mut dec_tile_row,
                &mut dec_tile_col,
                tile_rows,
                tile_cols,
            );
            env.set_rb_bit_offset(entry_cursor.bit_offset());
            env.with_pbi(|p| {
                *p.dec_tile_row = dec_tile_row;
                *p.dec_tile_col = dec_tile_col;
            });
            if let Err(err) = coord_res {
                report_error(env, err);
                return 0;
            }

            let coded_tile_data_size = match read_tile_list_coded_size(&mut entry_cursor) {
                Ok(sz) => {
                    env.set_rb_bit_offset(entry_cursor.bit_offset());
                    sz
                }
                Err(err) => {
                    env.set_rb_bit_offset(entry_cursor.bit_offset());
                    report_error(env, err);
                    return 0;
                }
            };
            env.with_pbi(|p| *p.coded_tile_data_size = coded_tile_data_size);

            offset += TILE_INFO_BYTES;
            if payload_len.saturating_sub(offset) < coded_tile_data_size as usize {
                env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                return 0;
            }
            let ObuOut::TileDecoded {
                payload_size: tile_payload_size,
                end_offset,
                within_payload,
            } = env.op(ObuOp::DecodeTgTiles {
                start: payload_pos + offset,
                end: payload_pos + offset + coded_tile_data_size as usize,
                payload_base: payload_pos,
                payload_end: payload_pos + payload_len,
                start_tile,
                end_tile,
                is_first: 0,
            })
            else {
                unreachable!();
            };
            c_assert!(
                within_payload,
                c"data <= data_end",
                c"upstream/aom/av1/decoder/obu.c",
                573,
                c"read_and_decode_one_tile_list"
            );
            tile_list_payload_size = tile_list_payload_size
                .wrapping_add((TILE_INFO_BYTES as u32).wrapping_add(tile_payload_size as u32));
            offset = end_offset;

            let (ssx, ssy, is_hbd_8bit) = env.with_pbi(|p| {
                (
                    p.seq_params.subsampling_x,
                    p.seq_params.subsampling_y,
                    p.seq_params.use_highbitdepth != 0 && p.seq_params.bit_depth == AOM_BITS_8,
                )
            });
            let ObuOut::I32(num_planes) = env.op(ObuOp::NumPlanes) else {
                unreachable!();
            };
            for plane in 0..num_planes {
                let rect = tile_list_copy_rect(
                    tile_idx,
                    out_w_tiles_minus_1,
                    dec_tile_row,
                    dec_tile_col,
                    tile_width_in_pixels,
                    tile_height_in_pixels,
                    ssx,
                    ssy,
                    plane,
                );
                env.op(ObuOp::CopyTilePlane {
                    rect,
                    plane,
                    is_hbd_8bit,
                });
            }
        }
        *frame_decoding_finished = 1;
        tile_list_payload_size
    }

    pub(super) fn decode_frame_from_obus(env: &mut ObuEnv<'_>, range_valid: bool) -> i32 {
        let mut frame_decoding_finished: i32 = 0;
        let mut is_first_tg_obu_received: i32 = 1;
        let mut frame_header_range: (usize, usize) = (0, 0);
        let mut frame_header_size: u32 = 0;

        let setjmp_armed = env.with_pbi(|p| {
            *p.seen_frame_header = 0;
            *p.next_start_tile = 0;
            *p.num_tile_groups = 0;
            p.setjmp_armed
        });
        c_assert!(
            setjmp_armed,
            c"pbi->error.setjmp",
            c"upstream/aom/av1/decoder/obu.c",
            889,
            c"aom_decode_frame_from_obus"
        );
        if !range_valid {
            env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
            return -1;
        }
        env.with_pbi(|p| {
            if *p.tiles_large_scale == 0 {
                *p.camera_frame_header_ready = 0;
            }
        });

        let total_len = env.input().len();
        let mut pos: usize = 0;
        while frame_decoding_finished == 0 && env.with_pbi(|p| *p.error_code) == AOM_CODEC_OK {
            let remaining = &env.input()[pos..];
            let (seen_hdr, is_annexb) =
                env.with_pbi(|p| (*p.seen_frame_header != 0, *p.is_annexb != 0));
            if remaining.is_empty() && !seen_hdr {
                env.op(ObuOp::SetDataEndOffset(pos));
                env.with_pbi(|p| *p.error_code = AOM_CODEC_OK);
                break;
            }
            let (obu_header, payload_size, bytes_read) =
                match parse_obu_header_and_size(remaining, is_annexb) {
                    Ok(parsed) => parsed,
                    Err(status) => {
                        env.with_pbi(|p| *p.error_code = status);
                        return -1;
                    }
                };
            env.op(ObuOp::SetObuSizeHdr {
                offset: pos + obu_header.size,
                size: bytes_read.wrapping_sub(obu_header.size),
            });
            pos += bytes_read;
            let Some(payload_end) = pos
                .checked_add(payload_size)
                .filter(|&end| end <= total_len)
            else {
                env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                return -1;
            };
            let payload_pos = pos;

            let cur_op = env.with_pbi(|p| {
                *p.temporal_layer_id = obu_header.temporal_layer_id;
                *p.spatial_layer_id = obu_header.spatial_layer_id;
                *p.current_operating_point
            });
            if obu_header.type_0 != OBU_TEMPORAL_DELIMITER
                && obu_header.type_0 != OBU_SEQUENCE_HEADER
                && !is_obu_in_current_operating_point(cur_op, &obu_header)
            {
                pos += payload_size;
                continue;
            }

            env.op(ObuOp::InitReadBitBuffer {
                start: payload_pos,
                end: payload_end,
            });

            let mut decoded_payload_size: usize = 0;
            let mut obu_payload_offset: usize = 0;
            let mut decode_tile_group = false;

            match obu_header.type_0 {
                OBU_TEMPORAL_DELIMITER => {
                    decoded_payload_size = 0;
                    if env.with_pbi(|p| *p.seen_frame_header != 0) {
                        env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                        return -1;
                    }
                }
                OBU_SEQUENCE_HEADER => {
                    let payload = &env.input()[payload_pos..payload_end];
                    decoded_payload_size = read_sequence_header_obu(env, payload) as usize;
                    let (err_code, seq_changed, seen_hdr) = env.with_pbi(|p| {
                        (
                            *p.error_code,
                            *p.sequence_header_changed != 0,
                            *p.seen_frame_header != 0,
                        )
                    });
                    if err_code != AOM_CODEC_OK {
                        return -1;
                    }
                    if seq_changed && seen_hdr {
                        env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                        return -1;
                    }
                }
                OBU_FRAME_HEADER | OBU_REDUNDANT_FRAME_HEADER | OBU_FRAME => {
                    let (seen_hdr, large_scale, cam_ready, ext_tile_debug) = env.with_pbi(|p| {
                        (
                            *p.seen_frame_header != 0,
                            *p.tiles_large_scale != 0,
                            *p.camera_frame_header_ready != 0,
                            *p.ext_tile_debug != 0,
                        )
                    });
                    if obu_header.type_0 == OBU_REDUNDANT_FRAME_HEADER {
                        if !seen_hdr {
                            env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                            return -1;
                        }
                    } else if seen_hdr {
                        env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                        return -1;
                    }
                    if !seen_hdr
                        || (large_scale
                            && !cam_ready
                            && obu_header.type_0 != OBU_REDUNDANT_FRAME_HEADER)
                    {
                        let ObuOut::U32(hdr_size) = env.op(ObuOp::DecodeFrameHeadersAndSetup {
                            is_not_frame: obu_header.type_0 != OBU_FRAME,
                        }) else {
                            unreachable!();
                        };
                        if env.with_pbi(|p| p.show_existing_frame != 0) {
                            env.op(ObuOp::SetDataEndOffset(payload_pos + hdr_size as usize));
                        }
                        frame_header_size = hdr_size;
                        let hdr_end = payload_pos + (hdr_size as usize).min(payload_size);
                        frame_header_range = (payload_pos, hdr_end);
                        env.with_pbi(|p| {
                            *p.seen_frame_header = 1;
                            if *p.ext_tile_debug == 0 && *p.tiles_large_scale != 0 {
                                *p.camera_frame_header_ready = 1;
                            }
                        });
                    } else {
                        let input = env.input();
                        let payload = &input[payload_pos..payload_end];
                        let prev_header = &input[frame_header_range.0..frame_header_range.1];
                        if frame_header_size as usize > payload_size
                            || !validate_redundant_frame_header(payload, prev_header)
                        {
                            env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                            return -1;
                        }
                        c_assert!(
                            env.rb_bit_offset() == 0,
                            c"rb.bit_offset == 0",
                            c"upstream/aom/av1/decoder/obu.c",
                            1007,
                            c"aom_decode_frame_from_obus"
                        );
                        env.set_rb_bit_offset(8u32.wrapping_mul(frame_header_size));
                    }
                    decoded_payload_size = frame_header_size as usize;
                    env.with_pbi(|p| *p.frame_header_size = frame_header_size as usize);
                    env.op(ObuOp::SetCurFrameLayerIds {
                        temporal: obu_header.temporal_layer_id,
                        spatial: obu_header.spatial_layer_id,
                    });
                    let (show_existing, show_frame, enable_oh, cam_ready_now) = env.with_pbi(|p| {
                        (
                            p.show_existing_frame != 0,
                            p.show_frame != 0,
                            p.seq_params.order_hint_info.enable_order_hint != 0,
                            *p.camera_frame_header_ready != 0,
                        )
                    });
                    if show_existing {
                        if obu_header.type_0 == OBU_FRAME {
                            env.with_pbi(|p| *p.error_code = AOM_CODEC_UNSUP_BITSTREAM);
                            return -1;
                        }
                        frame_decoding_finished = 1;
                        env.with_pbi(|p| {
                            *p.seen_frame_header = 0;
                            if show_frame && !enable_oh {
                                *p.frame_number = p.frame_number.wrapping_add(1);
                            }
                        });
                    } else if !ext_tile_debug && cam_ready_now {
                        frame_decoding_finished = 1;
                        decoded_payload_size = payload_size;
                        env.op(ObuOp::SetDataEndOffset(total_len));
                    } else if obu_header.type_0 == OBU_FRAME {
                        obu_payload_offset = frame_header_size as usize;
                        let mut align_cursor = BitCursor::with_offset(
                            &env.input()[payload_pos..payload_end],
                            env.rb_bit_offset(),
                        );
                        if let Err(err) = align_cursor.byte_alignment_checked() {
                            report_error(env, err);
                        }
                        env.set_rb_bit_offset(align_cursor.bit_offset());
                        decode_tile_group = true;
                    }
                }
                OBU_TILE_GROUP => {
                    decode_tile_group = true;
                }
                OBU_METADATA => {
                    let parsed = parse_metadata_obu(
                        &env.input()[payload_pos..payload_end],
                        obu_header.has_extension != 0,
                    );
                    match parsed {
                        Ok(ParsedMetadata::Ignored(consumed)) => decoded_payload_size = consumed,
                        Ok(ParsedMetadata::Attach {
                            metadata_type,
                            payload: meta_payload,
                            insert_flag,
                            trailing_valid,
                            consumed,
                        }) => {
                            let meta_start = payload_pos
                                + (meta_payload.as_ptr() as usize
                                    - env.input()[payload_pos..payload_end].as_ptr() as usize);
                            let meta_len = meta_payload.len();
                            let ObuOut::I32(err_code) = env.op(ObuOp::AllocReadMetadata {
                                kind: metadata_type,
                                start: meta_start,
                                len: meta_len,
                                insert_flag,
                            }) else {
                                unreachable!();
                            };
                            if let Some(msg) = metadata_err_msg(err_code) {
                                report_error(env, ObuError::MemError(msg));
                            }
                            if !trailing_valid {
                                env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                                return -1;
                            }
                            decoded_payload_size = consumed;
                        }
                        Err(err) => {
                            report_error(env, err);
                            return -1;
                        }
                    }
                    if env.with_pbi(|p| *p.error_code) != AOM_CODEC_OK {
                        return -1;
                    }
                }
                OBU_TILE_LIST => {
                    if env.with_pbi(|p| *p.camera_frame_header_ready == 0) {
                        env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                        return -1;
                    }
                    env.with_pbi(|p| *p.tiles_large_scale = 1);
                    env.op(ObuOp::SetSingleTileDecodingMode);
                    decoded_payload_size = read_and_decode_one_tile_list(
                        env,
                        payload_pos,
                        payload_size,
                        &mut frame_decoding_finished,
                    ) as usize;
                    if env.with_pbi(|p| *p.error_code) != AOM_CODEC_OK {
                        return -1;
                    }
                }
                OBU_PADDING => match validate_padding_obu(&env.input()[payload_pos..payload_end]) {
                    Ok(consumed) => decoded_payload_size = consumed,
                    Err(code) => {
                        env.with_pbi(|p| *p.error_code = code);
                        return -1;
                    }
                },
                _ => {
                    let payload = &env.input()[payload_pos..payload_end];
                    if !payload.is_empty() && last_nonzero_byte(payload) == 0 {
                        env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                        return -1;
                    }
                    decoded_payload_size = payload_size;
                }
            }

            if decode_tile_group {
                if env.with_pbi(|p| *p.seen_frame_header == 0) || obu_payload_offset > payload_size
                {
                    env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                    return -1;
                }
                c_assert!(
                    env.rb_bit_offset() & 7 == 0,
                    c"(rb->bit_offset & 7) == 0",
                    c"upstream/aom/av1/decoder/obu.c",
                    357,
                    c"read_one_tile_group_obu"
                );
                let ObuOut::Bool(rb_aligned) =
                    env.op(ObuOp::CheckRbAtOffset(payload_pos + obu_payload_offset))
                else {
                    unreachable!();
                };
                c_assert!(
                    rb_aligned,
                    c"rb->bit_buffer + aom_rb_bytes_read(rb) == data",
                    c"upstream/aom/av1/decoder/obu.c",
                    358,
                    c"read_one_tile_group_obu"
                );
                let (large_scale, tile_rows, tile_cols, log2_rows, log2_cols, next_start_tile) =
                    env.with_pbi(|p| {
                        (
                            *p.tiles_large_scale,
                            p.tiles_rows,
                            p.tiles_cols,
                            p.tiles_log2_rows,
                            p.tiles_log2_cols,
                            *p.next_start_tile,
                        )
                    });
                let mut tg_cursor = BitCursor::with_offset(
                    &env.input()[payload_pos..payload_end],
                    env.rb_bit_offset(),
                );
                let tg_info = match parse_tile_group_header(
                    &mut tg_cursor,
                    large_scale,
                    tile_rows,
                    tile_cols,
                    log2_rows,
                    log2_cols,
                    next_start_tile,
                    obu_header.type_0 == OBU_FRAME,
                ) {
                    Ok(info) => info,
                    Err(err) => {
                        report_error(env, err);
                        return -1;
                    }
                };
                env.set_rb_bit_offset(tg_cursor.bit_offset());
                env.with_pbi(|p| *p.next_start_tile = tg_info.next_start_tile);
                let tg_start = payload_pos + obu_payload_offset + tg_info.header_size as usize;
                let ObuOut::TileDecoded {
                    payload_size: tg_payload_size,
                    within_payload,
                    ..
                } = env.op(ObuOp::DecodeTgTiles {
                    start: tg_start,
                    end: payload_end,
                    payload_base: payload_pos,
                    payload_end,
                    start_tile: tg_info.start_tile,
                    end_tile: tg_info.end_tile,
                    is_first: is_first_tg_obu_received,
                })
                else {
                    unreachable!();
                };
                c_assert!(
                    within_payload,
                    c"data <= data_end",
                    c"upstream/aom/av1/decoder/obu.c",
                    573,
                    c"read_and_decode_one_tile_list"
                );
                frame_decoding_finished = i32::from(tg_info.is_last_tg);
                decoded_payload_size =
                    decoded_payload_size.wrapping_add(
                        tg_info.header_size.wrapping_add(tg_payload_size as u32) as usize,
                    );
                is_first_tg_obu_received = 0;
                env.with_pbi(|p| {
                    if frame_decoding_finished != 0 {
                        *p.seen_frame_header = 0;
                        *p.next_start_tile = 0;
                    }
                    *p.num_tile_groups += 1;
                });
            }

            if !validate_obu_trailing_zeros(
                &env.input()[payload_pos..payload_end],
                decoded_payload_size,
            ) {
                env.with_pbi(|p| *p.error_code = AOM_CODEC_CORRUPT_FRAME);
                return -1;
            }
            pos += payload_size;
        }

        if env.with_pbi(|p| *p.error_code) != AOM_CODEC_OK {
            return -1;
        }
        frame_decoding_finished
    }
}

mod env {
    use super::core::{FormattedObuError, TileCopyRect};
    use super::*;

    pub(super) struct ObuPbi<'a> {
        pub seq_params: &'a mut SequenceHeader,
        pub tiles_rows: i32,
        pub tiles_cols: i32,
        pub tiles_log2_rows: i32,
        pub tiles_log2_cols: i32,
        pub tiles_large_scale: &'a mut u32,
        pub byte_alignment: i32,
        pub temporal_layer_id: &'a mut i32,
        pub spatial_layer_id: &'a mut i32,
        pub show_existing_frame: i32,
        pub show_frame: i32,
        pub frame_number: &'a mut u32,
        pub error_code: &'a mut aom_codec_err_t,
        pub setjmp_armed: bool,
        pub seen_frame_header: &'a mut i32,
        pub next_start_tile: &'a mut i32,
        pub num_tile_groups: &'a mut i32,
        pub camera_frame_header_ready: &'a mut i32,
        pub is_annexb: &'a mut i32,
        pub current_operating_point: &'a mut i32,
        pub operating_point: &'a mut i32,
        pub number_spatial_layers: &'a mut u32,
        pub number_temporal_layers: &'a mut u32,
        pub sequence_header_ready: &'a mut i32,
        pub sequence_header_changed: &'a mut i32,
        pub ext_tile_debug: &'a mut u32,
        pub frame_header_size: &'a mut usize,
        pub output_frame_width_in_tiles_minus_1: &'a mut i32,
        pub output_frame_height_in_tiles_minus_1: &'a mut i32,
        pub tile_count_minus_1: &'a mut i32,
        pub dec_tile_row: &'a mut i32,
        pub dec_tile_col: &'a mut i32,
        pub coded_tile_data_size: &'a mut u32,
    }

    pub(super) enum ObuOp<'b> {
        ReportError(FormattedObuError),
        SetDataEndOffset(usize),
        SetObuSizeHdr {
            offset: usize,
            size: usize,
        },
        InitReadBitBuffer {
            start: usize,
            end: usize,
        },
        SetRbBufferAt(usize),
        CheckRbAtOffset(usize),
        ReadSeqHeaderAndColor(&'b mut SequenceHeader),
        FinishSeqHeader(&'b mut SequenceHeader),
        DecodeFrameHeadersAndSetup {
            is_not_frame: bool,
        },
        SetCurFrameLayerIds {
            temporal: i32,
            spatial: i32,
        },
        AllocReadMetadata {
            kind: OBU_METADATA_TYPE,
            start: usize,
            len: usize,
            insert_flag: aom_metadata_insert_flags_t,
        },
        SetSingleTileDecodingMode,
        GetUniformTileSize,
        AllocTileListOutbuf {
            w: i32,
            h: i32,
            ssx: i32,
            ssy: i32,
            use_hbd: i32,
            byte_align: i32,
        },
        SetTileListRef(i32),
        DecodeTgTiles {
            start: usize,
            end: usize,
            payload_base: usize,
            payload_end: usize,
            start_tile: i32,
            end_tile: i32,
            is_first: i32,
        },
        NumPlanes,
        CopyTilePlane {
            rect: TileCopyRect,
            plane: i32,
            is_hbd_8bit: bool,
        },
    }

    pub(super) enum ObuOut {
        Unit,
        Bool(bool),
        I32(i32),
        U32(u32),
        OptPair(Option<(i32, i32)>),
        TileDecoded {
            payload_size: usize,
            end_offset: usize,
            within_payload: bool,
        },
    }

    pub(super) struct ObuEnv<'a> {
        pbi: *mut AV1Decoder,
        data: *const u8,
        input: &'a [u8],
        p_data_end: *mut *const u8,
        rb: aom_read_bit_buffer,
        rb_start: usize,
        rb_end: usize,
    }

    impl<'a> ObuEnv<'a> {
        // SAFETY: `pbi` must point to a live, exclusively accessible
        // `AV1Decoder` for `'a` whose `common.seq_params == &raw mut (*pbi).seq_params`,
        // `p_data_end` must be valid for writes, and when `data <= data_end`,
        // `data..data_end` must be a valid readable byte slice for `'a`.
        pub(super) unsafe fn new(
            pbi: *mut AV1Decoder,
            data: *const u8,
            data_end: *const u8,
            p_data_end: *mut *const u8,
        ) -> (Self, bool) {
            assert!(!pbi.is_null() && !p_data_end.is_null());
            let ok = data <= data_end;
            let input = if ok && data < data_end {
                slice::from_raw_parts(data, data_end.offset_from(data) as usize)
            } else {
                &[]
            };
            let rb = super::core::new_read_bit_buffer(data, if ok { data_end } else { data });
            let rb_end = input.len();
            (
                Self {
                    pbi,
                    data,
                    input,
                    p_data_end,
                    rb,
                    rb_start: 0,
                    rb_end,
                },
                ok,
            )
        }

        #[inline]
        pub(super) fn input(&self) -> &'a [u8] {
            self.input
        }

        #[inline]
        pub(super) fn rb_bit_offset(&self) -> u32 {
            self.rb.bit_offset
        }

        #[inline]
        pub(super) fn set_rb_bit_offset(&mut self, off: u32) {
            let max_bits = ((self.rb_end - self.rb_start) as u64).saturating_mul(8);
            assert!(u64::from(off) <= max_bits, "rb bit offset out of bounds");
            self.rb.bit_offset = off;
        }

        #[inline]
        pub(super) fn rb_has_error_handler(&self) -> bool {
            self.rb.error_handler.is_some()
        }

        #[inline]
        pub(super) fn with_pbi<R>(&mut self, f: impl FnOnce(ObuPbi<'_>) -> R) -> R {
            // SAFETY: `self.pbi` is live and exclusively accessible; only
            // disjoint scalar fields (and pure-scalar `seq_params`) are
            // projected via `&raw mut`, excluding `error.detail` and all raw
            // pointers, and all borrows end before return.
            unsafe {
                let p = self.pbi;
                let cm = &raw mut (*p).common;
                f(ObuPbi {
                    seq_params: &mut *(&raw mut (*p).seq_params),
                    tiles_rows: (*cm).tiles.rows,
                    tiles_cols: (*cm).tiles.cols,
                    tiles_log2_rows: (*cm).tiles.log2_rows,
                    tiles_log2_cols: (*cm).tiles.log2_cols,
                    tiles_large_scale: &mut *(&raw mut (*cm).tiles.large_scale),
                    byte_alignment: (*cm).features.byte_alignment,
                    temporal_layer_id: &mut *(&raw mut (*cm).temporal_layer_id),
                    spatial_layer_id: &mut *(&raw mut (*cm).spatial_layer_id),
                    show_existing_frame: (*cm).show_existing_frame,
                    show_frame: (*cm).show_frame,
                    frame_number: &mut *(&raw mut (*cm).current_frame.frame_number),
                    error_code: &mut *(&raw mut (*p).error.error_code),
                    setjmp_armed: (*p).error.setjmp != 0,
                    seen_frame_header: &mut *(&raw mut (*p).seen_frame_header),
                    next_start_tile: &mut *(&raw mut (*p).next_start_tile),
                    num_tile_groups: &mut *(&raw mut (*p).num_tile_groups),
                    camera_frame_header_ready: &mut *(&raw mut (*p).camera_frame_header_ready),
                    is_annexb: &mut *(&raw mut (*p).is_annexb),
                    current_operating_point: &mut *(&raw mut (*p).current_operating_point),
                    operating_point: &mut *(&raw mut (*p).operating_point),
                    number_spatial_layers: &mut *(&raw mut (*p).number_spatial_layers),
                    number_temporal_layers: &mut *(&raw mut (*p).number_temporal_layers),
                    sequence_header_ready: &mut *(&raw mut (*p).sequence_header_ready),
                    sequence_header_changed: &mut *(&raw mut (*p).sequence_header_changed),
                    ext_tile_debug: &mut *(&raw mut (*p).ext_tile_debug),
                    frame_header_size: &mut *(&raw mut (*p).frame_header_size),
                    output_frame_width_in_tiles_minus_1: &mut *(&raw mut (*p)
                        .output_frame_width_in_tiles_minus_1),
                    output_frame_height_in_tiles_minus_1: &mut *(&raw mut (*p)
                        .output_frame_height_in_tiles_minus_1),
                    tile_count_minus_1: &mut *(&raw mut (*p).tile_count_minus_1),
                    dec_tile_row: &mut *(&raw mut (*p).dec_tile_row),
                    dec_tile_col: &mut *(&raw mut (*p).dec_tile_col),
                    coded_tile_data_size: &mut *(&raw mut (*p).coded_tile_data_size),
                })
            }
        }

        pub(super) fn op(&mut self, op: ObuOp<'_>) -> ObuOut {
            use ObuOp as O;
            use ObuOut as R;
            let len = self.input.len();
            let meta_slice: Option<&[u8]> = match &op {
                O::CheckRbAtOffset(off) => {
                    assert!(*off <= len);
                    return R::Bool(
                        self.rb_start
                            .checked_add(aom_rb_bytes_read(&self.rb))
                            .is_some_and(|pos| pos == *off),
                    );
                }
                O::SetDataEndOffset(off) | O::SetObuSizeHdr { offset: off, .. } => {
                    assert!(*off <= len);
                    None
                }
                O::SetRbBufferAt(off) => {
                    assert!(*off <= self.rb_end && *off <= len);
                    self.rb_start = *off;
                    None
                }
                O::InitReadBitBuffer { start, end } => {
                    assert!(*start <= *end && *end <= len);
                    self.rb_start = *start;
                    self.rb_end = *end;
                    None
                }
                O::AllocReadMetadata {
                    start, len: mlen, ..
                } => {
                    let end = start.checked_add(*mlen).expect("overflow");
                    Some(self.input.get(*start..end).expect("bounds"))
                }
                O::AllocTileListOutbuf {
                    w,
                    h,
                    ssx,
                    ssy,
                    byte_align,
                    ..
                } => {
                    assert!(
                        *w > 0
                            && *h > 0
                            && (0..=1).contains(ssx)
                            && (0..=1).contains(ssy)
                            && *byte_align >= 0
                    );
                    None
                }
                O::SetTileListRef(ref_idx) => {
                    let idx = usize::try_from(*ref_idx).expect("ref_idx >= 0");
                    assert!(idx < MAX_EXTERNAL_REFERENCES as usize);
                    None
                }
                O::DecodeTgTiles {
                    payload_base,
                    start,
                    end,
                    payload_end,
                    start_tile,
                    end_tile,
                    ..
                } => {
                    assert!(
                        *payload_base <= *start
                            && *start <= *end
                            && *end <= *payload_end
                            && *payload_end <= len
                            && *start_tile >= 0
                            && *end_tile >= *start_tile,
                        "invalid tile group range"
                    );
                    None
                }
                O::CopyTilePlane { plane, .. } => {
                    assert!((0..3).contains(plane));
                    None
                }
                _ => None,
            };
            let copy_fn = match &op {
                O::CopyTilePlane { plane: 0, .. } => aom_yv12_partial_copy_y_c,
                O::CopyTilePlane { plane: 1, .. } => aom_yv12_partial_copy_u_c,
                _ => aom_yv12_partial_copy_v_c,
            };
            let (pbi, d, pe) = (self.pbi, self.data, self.p_data_end);
            // SAFETY: `ObuEnv::new` guarantees `pbi`, `data..data+len`, and
            // `p_data_end` are valid; every offset, index, and slice bound was
            // validated above, and no whole-struct borrow is held across FFI.
            unsafe {
                let (cm, rb) = (&raw mut (*pbi).common, &raw mut self.rb);
                match op {
                    O::CheckRbAtOffset(_) => unreachable!(),
                    O::ReportError(e) => {
                        let err = &raw mut (*pbi).error;
                        match (e.fmt, e.nargs) {
                            (None, _) => (*err).error_code = e.code,
                            (Some(f), 0) => aom_internal_error(err, e.code, f.as_ptr()),
                            (Some(f), 1) => aom_internal_error(err, e.code, f.as_ptr(), e.args[0]),
                            (Some(f), _) => {
                                aom_internal_error(err, e.code, f.as_ptr(), e.args[0], e.args[1])
                            }
                        }
                        R::Unit
                    }
                    O::SetDataEndOffset(o) => {
                        *pe = d.add(o);
                        R::Unit
                    }
                    O::SetObuSizeHdr { offset: o, size } => {
                        ((*pbi).obu_size_hdr.data, (*pbi).obu_size_hdr.size) = (d.add(o), size);
                        R::Unit
                    }
                    O::InitReadBitBuffer { start, end } => {
                        av1_init_read_bit_buffer(pbi, rb, d.add(start), d.add(end));
                        R::Unit
                    }
                    O::SetRbBufferAt(o) => {
                        ((*rb).bit_offset, (*rb).bit_buffer) = (0, d.add(o));
                        R::Unit
                    }
                    O::ReadSeqHeaderAndColor(sh) => {
                        av1_read_sequence_header(cm, rb, sh);
                        av1_read_color_config(
                            rb,
                            (*pbi).allow_lowbitdepth,
                            sh,
                            &raw mut (*pbi).error,
                        );
                        R::Unit
                    }
                    O::FinishSeqHeader(sh) => {
                        sh.film_grain_params_present = aom_rb_read_bit(rb) as u8;
                        R::Bool(av1_check_trailing_bits(pbi, rb) == 0)
                    }
                    O::DecodeFrameHeadersAndSetup { is_not_frame } => R::U32(
                        av1_decode_frame_headers_and_setup(pbi, rb, i32::from(is_not_frame)),
                    ),
                    O::SetCurFrameLayerIds { temporal, spatial } => {
                        let cf = (*cm).cur_frame.as_mut().expect("cf");
                        (cf.temporal_id, cf.spatial_id) = (temporal, spatial);
                        R::Unit
                    }
                    O::AllocReadMetadata {
                        kind, insert_flag, ..
                    } => {
                        let s = meta_slice.expect("validated");
                        if (*pbi).metadata.is_null() {
                            (*pbi).metadata = aom_img_metadata_array_alloc(0);
                        }
                        if (*pbi).metadata.is_null() {
                            return R::I32(1);
                        }
                        let m =
                            aom_img_metadata_alloc(kind as u32, s.as_ptr(), s.len(), insert_flag);
                        if m.is_null() {
                            return R::I32(2);
                        }
                        let arr = (*pbi).metadata;
                        let new_arr = super::core::metadata_grow_bytes((*arr).sz).map_or(
                            ptr::null_mut(),
                            |b| {
                                realloc((*arr).metadata_array.cast(), b)
                                    .cast::<*mut aom_metadata_t>()
                            },
                        );
                        if new_arr.is_null() {
                            aom_img_metadata_free(m);
                            return R::I32(3);
                        }
                        (*arr).metadata_array = new_arr;
                        *new_arr.add((*arr).sz) = m;
                        (*arr).sz = (*arr).sz.wrapping_add(1);
                        R::I32(0)
                    }
                    O::SetSingleTileDecodingMode => {
                        av1_set_single_tile_decoding_mode(cm);
                        R::Unit
                    }
                    O::GetUniformTileSize => {
                        let (mut w, mut h) = (0, 0);
                        R::OptPair(
                            av1_get_uniform_tile_size(cm, &raw mut w, &raw mut h).then_some((w, h)),
                        )
                    }
                    O::AllocTileListOutbuf {
                        w,
                        h,
                        ssx,
                        ssy,
                        use_hbd,
                        byte_align,
                    } => R::Bool(
                        aom_alloc_frame_buffer(
                            &raw mut (*pbi).tile_list_outbuf,
                            w,
                            h,
                            ssx,
                            ssy,
                            use_hbd,
                            0,
                            byte_align,
                            false,
                            0,
                        ) == 0,
                    ),
                    O::SetTileListRef(i) => {
                        av1_set_reference_dec(
                            cm,
                            (*cm).remapped_ref_idx[0],
                            1,
                            (&raw mut (*pbi).ext_refs.refs)
                                .cast::<YV12_BUFFER_CONFIG>()
                                .add(i as usize),
                        );
                        R::Unit
                    }
                    O::DecodeTgTiles {
                        start,
                        end,
                        payload_base,
                        payload_end,
                        start_tile,
                        end_tile,
                        is_first,
                    } => {
                        let num_tiles = i64::from((*cm).tiles.rows)
                            .checked_mul(i64::from((*cm).tiles.cols))
                            .unwrap_or(0);
                        assert!(
                            num_tiles > 0 && i64::from(end_tile) < num_tiles,
                            "end_tile exceeds frame tile count"
                        );
                        let tp = d.add(start);
                        av1_decode_tg_tiles_and_wrapup(
                            pbi,
                            tp,
                            d.add(end),
                            pe,
                            start_tile,
                            end_tile,
                            is_first,
                        );
                        let ep = *pe;
                        assert!(ep >= tp);
                        R::TileDecoded {
                            payload_size: ep.offset_from(tp) as usize,
                            end_offset: ep.offset_from(d.add(payload_base)) as usize,
                            within_payload: ep <= d.add(payload_end),
                        }
                    }
                    O::NumPlanes => R::I32(av1_num_planes(cm)),
                    O::CopyTilePlane {
                        rect: r,
                        plane,
                        is_hbd_8bit,
                    } => {
                        let (s, dst) = (
                            &raw mut (*(*cm).cur_frame.as_mut().expect("cf")).buf,
                            &raw mut (*pbi).tile_list_outbuf,
                        );
                        let uv = usize::from(plane > 0);
                        assert!(
                            !(*s).c2rust_unnamed_4.buffers[plane as usize].is_null()
                                && !(*dst).c2rust_unnamed_4.buffers[plane as usize].is_null()
                        );
                        let plane_border = |b: *const YV12_BUFFER_CONFIG| {
                            if plane > 0 {
                                assert!(
                                    (0..=1).contains(&(*b).subsampling_x)
                                        && (0..=1).contains(&(*b).subsampling_y)
                                );
                                (
                                    (*b).border >> (*b).subsampling_x,
                                    (*b).border >> (*b).subsampling_y,
                                )
                            } else {
                                ((*b).border, (*b).border)
                            }
                        };
                        let (sbw, sbh) = plane_border(s);
                        let (dbw, dbh) = plane_border(dst);
                        super::core::validate_tile_copy_rect(
                            (*s).c2rust_unnamed.widths[uv],
                            (*s).c2rust_unnamed_0.heights[uv],
                            (*s).c2rust_unnamed_3.strides[uv],
                            sbw,
                            sbh,
                            (*dst).c2rust_unnamed.widths[uv],
                            (*dst).c2rust_unnamed_0.heights[uv],
                            (*dst).c2rust_unnamed_3.strides[uv],
                            dbw,
                            dbh,
                            r,
                        );
                        let src_hbd = (*s).flags & YV12_FLAG_HIGHBITDEPTH != 0;
                        let dst_hbd = (*dst).flags & YV12_FLAG_HIGHBITDEPTH != 0;
                        if is_hbd_8bit {
                            assert!(
                                src_hbd && !dst_hbd,
                                "hbd-8bit tile copy requires highbitdepth src and lowbitdepth dst"
                            );
                            assert!(
                                (*cm).seq_params.as_ref().is_some_and(|sp| {
                                    sp.use_highbitdepth != 0 && sp.bit_depth == AOM_BITS_8
                                }),
                                "hbd-8bit tile copy requires highbitdepth 8-bit sequence"
                            );
                            copy_hbd_yv12_tile_to_lbd(s, dst, r, plane);
                        } else {
                            assert!(
                                src_hbd == dst_hbd,
                                "tile copy requires matching src and dst bit-depth flags"
                            );
                            copy_fn(
                                s, r.hstart1, r.hend1, r.vstart1, r.vend1, dst, r.hstart2,
                                r.vstart2,
                            );
                        }
                        R::Unit
                    }
                }
            }
        }
    }

    // SAFETY: caller guarantees `src` is a valid HBD `YV12_BUFFER_CONFIG` with
    // exposed plane provenance, `dst` is a valid LBD `YV12_BUFFER_CONFIG`, and
    // `rect` lies within both buffers for `plane`.
    pub(super) unsafe fn copy_hbd_yv12_tile_to_lbd(
        src: *const YV12_BUFFER_CONFIG,
        dst: *mut YV12_BUFFER_CONFIG,
        rect: TileCopyRect,
        plane: i32,
    ) {
        let uv = usize::from(plane > 0);
        let (sf, df, ss, ds) = (
            (*src).flags,
            (*dst).flags,
            (*src).c2rust_unnamed_3.strides[uv],
            (*dst).c2rust_unnamed_3.strides[uv],
        );
        let Some(p) = super::core::plan_hbd_tile_copy(sf, df, ss, ds, rect) else {
            return;
        };
        let sa = (*src).c2rust_unnamed_4.buffers[plane as usize]
            .addr()
            .checked_mul(2)
            .expect("hbd");
        let sb = slice::from_raw_parts(
            ptr::with_exposed_provenance::<u16>(sa).add(p.s_off),
            p.s_len,
        );
        let db = slice::from_raw_parts_mut(
            (*dst).c2rust_unnamed_4.buffers[plane as usize]
                .add(p.d_off)
                .cast::<MaybeUninit<u8>>(),
            p.d_len,
        );
        super::core::copy_hbd_tile_rows_to_lbd(sb, p.s_str, db, p.d_str, p.w, p.h);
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
    core::write_num_layers(
        operating_point_idc,
        number_spatial_layers.as_mut(),
        number_temporal_layers.as_mut(),
    )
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
    let (mut env, range_valid) = env::ObuEnv::new(pbi, data, data_end, p_data_end);
    core::decode_frame_from_obus(&mut env, range_valid)
}

#[cfg(test)]
mod tests {
    use ::core::ffi::c_void;

    use super::*;
    use crate::av1::common::obu_util::aom_read_obu_header_and_size;

    #[test]
    fn parse_obu_header_matches_upstream_util_and_rejects_malformed() {
        let valid = [0x0au8, 0x03, 0xaa, 0xbb, 0xcc];
        let (hdr, payload_sz, bytes_read) =
            core::parse_obu_header_and_size(&valid, false).expect("valid OBU");
        assert_eq!(hdr.type_0, OBU_SEQUENCE_HEADER);
        assert_eq!(hdr.size, 1);
        assert_eq!(hdr.has_size_field, 1);
        assert_eq!(hdr.has_extension, 0);
        assert_eq!(payload_sz, 3);
        assert_eq!(bytes_read, 2);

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

        let annexb = [0x04u8, 0x10, 0x01, 0x02, 0x03];
        let (ahdr, apayload, aread) =
            core::parse_obu_header_and_size(&annexb, true).expect("valid annexb");
        assert_eq!(ahdr.type_0, OBU_TEMPORAL_DELIMITER);
        assert_eq!(ahdr.has_size_field, 0);
        assert_eq!(apayload, 3);
        assert_eq!(aread, 2);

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

        let t35 = [
            OBU_METADATA_TYPE_ITUT_T35 as u8,
            0xb5,
            0x00,
            0x3c,
            0x80,
            0x00,
        ];
        assert_eq!(
            core::parse_metadata_obu(&t35, false),
            Ok(core::ParsedMetadata::Attach {
                metadata_type: OBU_METADATA_TYPE_ITUT_T35,
                payload: &[0xb5, 0x00, 0x3c],
                insert_flag: AOM_MIF_ANY_FRAME,
                trailing_valid: true,
                consumed: t35.len(),
            })
        );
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
        assert_eq!(
            core::parse_metadata_obu(&[OBU_METADATA_TYPE_HDR_MDCV as u8, 0, 1], false),
            Err(core::ObuError::HdrMdcvBadSize)
        );
        assert_eq!(
            core::parse_metadata_obu(&[7, 0x80], false),
            Ok(core::ParsedMetadata::Ignored(2))
        );
        assert_eq!(
            core::parse_metadata_obu(&[7, 0x00], false),
            Err(core::ObuError::CodeOnly(AOM_CODEC_CORRUPT_FRAME))
        );
        assert_eq!(
            core::parse_metadata_obu(&[OBU_METADATA_TYPE_SCALABILITY as u8, 0x00, 0x80], false),
            Ok(core::ParsedMetadata::Ignored(3))
        );
        assert_eq!(
            core::parse_metadata_obu(&[OBU_METADATA_TYPE_SCALABILITY as u8], false),
            Err(core::ObuError::TruncatedPacket)
        );
    }

    #[test]
    fn sequence_header_prefix_and_tile_group_header_parsing() {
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

        let mut cursor_bad = core::BitCursor::new(&[0x08u8, 0x00]);
        assert_eq!(
            core::parse_sequence_header_prefix(&mut cursor_bad, &mut sh, 0),
            Err(core::ObuError::CodeOnly(AOM_CODEC_UNSUP_BITSTREAM))
        );

        let mut sh2 = sh;
        assert!(core::are_seq_headers_consistent(&sh, &sh2));
        sh2.tier[0] = 1;
        assert!(!core::are_seq_headers_consistent(&sh, &sh2));

        let mut tg_cursor = core::BitCursor::new(&[0x88u8]);
        let tg = core::parse_tile_group_header(&mut tg_cursor, 0, 2, 2, 1, 1, 0, false)
            .expect("valid tile group");
        assert_eq!(tg.start_tile, 0);
        assert_eq!(tg.end_tile, 1);
        assert_eq!(tg.next_start_tile, 2);
        assert_eq!(tg.header_size, 1);
        assert!(!tg.is_last_tg);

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

            for plane in 0..3i32 {
                let rect = core::tile_list_copy_rect(1, 1, 1, 0, 16, 16, 1, 1, plane);
                env::copy_hbd_yv12_tile_to_lbd(&raw const src, &raw mut dst, rect, plane);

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
            (*cm).tiles.width = 4;
            (*cm).tiles.height = 4;
            (*cm).tiles.rows = 2;
            (*cm).tiles.cols = 2;

            let run_tile_list = |pbi: *mut AV1Decoder, payload: &[u8]| -> Option<u32> {
                (*pbi).error.error_code = AOM_CODEC_OK;
                (*pbi).error.has_detail = 0;
                let mut p_data_end: *const u8 = ptr::null();
                let mut finished = 0i32;
                let (mut env, ok) = env::ObuEnv::new(
                    pbi,
                    payload.as_ptr(),
                    payload.as_ptr().add(payload.len()),
                    &raw mut p_data_end,
                );
                assert!(ok);
                let res = crate::jump::scope((&raw mut (*pbi).error.jmp).cast(), || {
                    (*pbi).error.setjmp = 1;
                    let sz = core::read_and_decode_one_tile_list(
                        &mut env,
                        0,
                        payload.len(),
                        &mut finished,
                    );
                    (*pbi).error.setjmp = 0;
                    sz
                });
                (*pbi).error.setjmp = 0;
                res
            };

            let bad_hdr = [0u8, 0, 0, 5];
            assert_eq!(run_tile_list(pbi, &bad_hdr), Some(0));
            assert_eq!((*pbi).error.error_code, AOM_CODEC_CORRUPT_FRAME);
            assert_eq!((*pbi).output_frame_width_in_tiles_minus_1, 0);
            assert_eq!((*pbi).output_frame_height_in_tiles_minus_1, 0);
            assert_eq!((*pbi).tile_count_minus_1, 5);

            assert_eq!(
                aom_alloc_frame_buffer(&raw mut (*ref_buf).buf, 32, 32, 1, 1, 0, 0, 0, false, 0),
                0
            );
            (*cm).ref_frame_map[0] = ref_buf;
            (*cm).remapped_ref_idx[0] = 0;
            (*pbi).ext_refs.refs[0] = (*ref_buf).buf;

            let bad_row = [0u8, 0, 0, 0, 0, 7, 1, 0, 0];
            assert_eq!(run_tile_list(pbi, &bad_row), Some(0));
            assert_eq!((*pbi).error.error_code, AOM_CODEC_CORRUPT_FRAME);
            assert_eq!((*pbi).dec_tile_row, 7);
            assert_eq!((*pbi).dec_tile_col, 1);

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

            let payload = [0u8, 0, 0, 0, 0, 9, 3, 0, 0];
            let mut p_data_end: *const u8 = ptr::null();
            let mut finished = 0i32;
            let (mut env, ok) = env::ObuEnv::new(
                pbi,
                payload.as_ptr(),
                payload.as_ptr().add(payload.len()),
                &raw mut p_data_end,
            );
            assert!(ok);
            let res = crate::jump::scope((&raw mut (*pbi).error.jmp).cast(), || {
                (*pbi).error.setjmp = 1;
                let sz =
                    core::read_and_decode_one_tile_list(&mut env, 0, payload.len(), &mut finished);
                (*pbi).error.setjmp = 0;
                sz
            });
            (*pbi).error.setjmp = 0;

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
    fn obu_env_rejects_out_of_bounds_offset() {
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        let data = [1u8, 2, 3, 4];
        let mut p_end: *const u8 = ptr::null();
        // SAFETY: `pbi`, `data`, and `p_end` are valid local allocations.
        let (mut env, ok) = unsafe {
            env::ObuEnv::new(
                &raw mut *pbi,
                data.as_ptr(),
                data.as_ptr().add(data.len()),
                &raw mut p_end,
            )
        };
        assert!(ok);
        env.op(env::ObuOp::SetDataEndOffset(data.len() + 1));
    }

    #[test]
    #[should_panic]
    fn obu_env_rejects_metadata_slice_overflow() {
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        let data = [1u8, 2, 3, 4];
        let mut p_end: *const u8 = ptr::null();
        // SAFETY: `pbi`, `data`, and `p_end` are valid local allocations.
        let (mut env, ok) = unsafe {
            env::ObuEnv::new(
                &raw mut *pbi,
                data.as_ptr(),
                data.as_ptr().add(data.len()),
                &raw mut p_end,
            )
        };
        assert!(ok);
        let _ = env.op(env::ObuOp::AllocReadMetadata {
            kind: OBU_METADATA_TYPE_HDR_CLL,
            start: 2,
            len: usize::MAX,
            insert_flag: AOM_MIF_ANY_FRAME,
        });
    }

    #[test]
    #[should_panic]
    fn obu_env_rejects_negative_tile_list_ref() {
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        let data = [1u8, 2, 3, 4];
        let mut p_end: *const u8 = ptr::null();
        // SAFETY: `pbi`, `data`, and `p_end` are valid local allocations.
        let (mut env, ok) = unsafe {
            env::ObuEnv::new(
                &raw mut *pbi,
                data.as_ptr(),
                data.as_ptr().add(data.len()),
                &raw mut p_end,
            )
        };
        assert!(ok);
        let _ = env.op(env::ObuOp::SetTileListRef(-1));
    }

    #[test]
    fn obu_metadata_grow_bytes_and_hbd_plan_reject_overflow() {
        assert_eq!(core::metadata_grow_bytes(usize::MAX), None);
        assert_eq!(
            core::metadata_grow_bytes(0),
            Some(::core::mem::size_of::<*mut aom_metadata_t>())
        );
        let empty = core::TileCopyRect {
            hstart1: 4,
            hend1: 4,
            vstart1: 0,
            vend1: 4,
            hstart2: 0,
            vstart2: 0,
        };
        assert!(core::plan_hbd_tile_copy(YV12_FLAG_HIGHBITDEPTH, 0, 16, 16, empty).is_none());
    }

    #[test]
    #[should_panic]
    fn obu_env_rejects_out_of_bounds_rb_bit_offset() {
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        let data = [1u8, 2, 3, 4];
        let mut p_end: *const u8 = ptr::null();
        // SAFETY: `pbi`, `data`, and `p_end` are valid local allocations.
        let (mut env, ok) = unsafe {
            env::ObuEnv::new(
                &raw mut *pbi,
                data.as_ptr(),
                data.as_ptr().add(data.len()),
                &raw mut p_end,
            )
        };
        assert!(ok);
        env.set_rb_bit_offset(u32::MAX);
    }

    #[test]
    #[should_panic]
    fn obu_env_rejects_invalid_tile_range() {
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        let data = [1u8, 2, 3, 4];
        let mut p_end: *const u8 = ptr::null();
        // SAFETY: `pbi`, `data`, and `p_end` are valid local allocations.
        let (mut env, ok) = unsafe {
            env::ObuEnv::new(
                &raw mut *pbi,
                data.as_ptr(),
                data.as_ptr().add(data.len()),
                &raw mut p_end,
            )
        };
        assert!(ok);
        let _ = env.op(env::ObuOp::DecodeTgTiles {
            start: 0,
            end: 4,
            payload_base: 0,
            payload_end: 4,
            start_tile: 3,
            end_tile: 1,
            is_first: 1,
        });
    }

    #[test]
    #[should_panic]
    fn obu_validate_tile_copy_rect_rejects_overflow() {
        core::validate_tile_copy_rect(
            16,
            16,
            16,
            0,
            0,
            16,
            16,
            16,
            0,
            0,
            core::TileCopyRect {
                hstart1: 0,
                hend1: 8,
                vstart1: 0,
                vend1: 8,
                hstart2: i32::MAX,
                vstart2: 0,
            },
        );
    }

    #[test]
    fn obu_validate_tile_copy_rect_allows_narrow_last_tile_with_border() {
        // 100 px wide frame (aligned_w = 104, border = 32, stride = 192) with 64 px tiles:
        // col 1 spans [64..128), extending into the right border (<= 104 + 32 = 136).
        core::validate_tile_copy_rect(
            104,
            64,
            192,
            32,
            32,
            64,
            64,
            64,
            0,
            0,
            core::TileCopyRect {
                hstart1: 64,
                hend1: 128,
                vstart1: 0,
                vend1: 64,
                hstart2: 0,
                vstart2: 0,
            },
        );
    }

    #[test]
    #[should_panic]
    fn obu_validate_tile_copy_rect_rejects_beyond_border() {
        core::validate_tile_copy_rect(
            104,
            64,
            192,
            32,
            32,
            128,
            64,
            128,
            0,
            0,
            core::TileCopyRect {
                hstart1: 64,
                hend1: 137,
                vstart1: 0,
                vend1: 64,
                hstart2: 0,
                vstart2: 0,
            },
        );
    }

    #[test]
    #[should_panic(expected = "end_tile exceeds frame tile count")]
    fn obu_env_decode_tg_tiles_enforces_frame_tile_count_above_512() {
        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        pbi.common.tiles.rows = 24;
        pbi.common.tiles.cols = 22;
        let data = [1u8, 2, 3, 4];
        let mut p_end: *const u8 = ptr::null();
        // SAFETY: `pbi`, `data`, and `p_end` are valid local allocations.
        let (mut env, ok) = unsafe {
            env::ObuEnv::new(
                &raw mut *pbi,
                data.as_ptr(),
                data.as_ptr().add(data.len()),
                &raw mut p_end,
            )
        };
        assert!(ok);
        let _ = env.op(env::ObuOp::DecodeTgTiles {
            start: 0,
            end: 4,
            payload_base: 0,
            payload_end: 4,
            start_tile: 0,
            end_tile: 528,
            is_first: 1,
        });
    }

    #[test]
    #[should_panic(expected = "hbd-8bit tile copy requires highbitdepth src and lowbitdepth dst")]
    fn obu_env_copy_tile_plane_rejects_hbd_8bit_on_lbd_frame() {
        use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;

        struct FbGuard(*mut YV12_BUFFER_CONFIG, *mut YV12_BUFFER_CONFIG);
        impl Drop for FbGuard {
            fn drop(&mut self) {
                // SAFETY: both pointers refer to live test `YV12_BUFFER_CONFIG`s.
                unsafe {
                    aom_free_frame_buffer(self.0);
                    aom_free_frame_buffer(self.1);
                }
            }
        }

        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        let mut cur: Box<RefCntBuffer> = boxed_zeroed();
        let pbi_ptr = &raw mut *pbi;
        let cur_ptr = &raw mut *cur;
        // SAFETY: `pbi` and `cur` are exclusively owned local allocations.
        let _guard = unsafe {
            let cur_buf = &raw mut (*cur_ptr).buf;
            let out_buf = &raw mut (*pbi_ptr).tile_list_outbuf;
            assert_eq!(
                aom_alloc_frame_buffer(cur_buf, 32, 32, 1, 1, 0, 0, 0, false, 0),
                0
            );
            assert_eq!(
                aom_alloc_frame_buffer(out_buf, 32, 32, 1, 1, 0, 0, 0, false, 0),
                0
            );
            FbGuard(cur_buf, out_buf)
        };
        let data = [1u8, 2, 3, 4];
        let mut p_end: *const u8 = ptr::null();
        // SAFETY: `pbi_ptr`, `cur_ptr`, `data`, and `p_end` are live for this test.
        let (mut env, ok) = unsafe {
            (*pbi_ptr).common.cur_frame = cur_ptr;
            (*pbi_ptr).common.seq_params = &raw mut (*pbi_ptr).seq_params;
            (*pbi_ptr).seq_params.bit_depth = AOM_BITS_8;
            (*pbi_ptr).seq_params.use_highbitdepth = 0;
            env::ObuEnv::new(
                pbi_ptr,
                data.as_ptr(),
                data.as_ptr().add(data.len()),
                &raw mut p_end,
            )
        };
        assert!(ok);
        let _ = env.op(env::ObuOp::CopyTilePlane {
            rect: core::TileCopyRect {
                hstart1: 0,
                hend1: 16,
                vstart1: 0,
                vend1: 16,
                hstart2: 0,
                vstart2: 0,
            },
            plane: 0,
            is_hbd_8bit: true,
        });
    }

    #[test]
    #[should_panic(expected = "tile copy requires matching src and dst bit-depth flags")]
    fn obu_env_copy_tile_plane_rejects_mismatched_hbd_flags() {
        use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;

        struct FbGuard(*mut YV12_BUFFER_CONFIG, *mut YV12_BUFFER_CONFIG);
        impl Drop for FbGuard {
            fn drop(&mut self) {
                // SAFETY: both pointers refer to live test `YV12_BUFFER_CONFIG`s.
                unsafe {
                    aom_free_frame_buffer(self.0);
                    aom_free_frame_buffer(self.1);
                }
            }
        }

        let mut pbi: Box<AV1Decoder> = boxed_zeroed();
        let mut cur: Box<RefCntBuffer> = boxed_zeroed();
        let pbi_ptr = &raw mut *pbi;
        let cur_ptr = &raw mut *cur;
        // SAFETY: `pbi` and `cur` are exclusively owned local allocations.
        let _guard = unsafe {
            let cur_buf = &raw mut (*cur_ptr).buf;
            let out_buf = &raw mut (*pbi_ptr).tile_list_outbuf;
            assert_eq!(
                aom_alloc_frame_buffer(cur_buf, 32, 32, 1, 1, 0, 0, 0, false, 0),
                0
            );
            (*cur_buf).flags = YV12_FLAG_HIGHBITDEPTH;
            assert_eq!(
                aom_alloc_frame_buffer(out_buf, 32, 32, 1, 1, 0, 0, 0, false, 0),
                0
            );
            FbGuard(cur_buf, out_buf)
        };
        let data = [1u8, 2, 3, 4];
        let mut p_end: *const u8 = ptr::null();
        // SAFETY: `pbi_ptr`, `cur_ptr`, `data`, and `p_end` are live for this test.
        let (mut env, ok) = unsafe {
            (*pbi_ptr).common.cur_frame = cur_ptr;
            env::ObuEnv::new(
                pbi_ptr,
                data.as_ptr(),
                data.as_ptr().add(data.len()),
                &raw mut p_end,
            )
        };
        assert!(ok);
        let _ = env.op(env::ObuOp::CopyTilePlane {
            rect: core::TileCopyRect {
                hstart1: 0,
                hend1: 16,
                vstart1: 0,
                vend1: 16,
                hstart2: 0,
                vstart2: 0,
            },
            plane: 0,
            is_hbd_8bit: false,
        });
    }

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn decode_valid_frame_with_over_512_tiles() {
        use crate::api::{
            DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame,
            Packet, PixelFormat, SuperblockSize, Usage,
        };

        // 2048x2048 with 64x64 superblocks and log2(tile_cols)=5, log2(tile_rows)=5
        // produces 32x32 = 1,024 uniform tiles (> MAX_TILES = 512).
        let (w, h) = (2048u32, 2048u32);
        let mut enc_cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
        enc_cfg.set_size(w, h).set_limit(1).set_lag_in_frames(0);
        let mut encoder = Encoder::open(&enc_cfg).unwrap();
        encoder.set_control(EncoderControl::CpuUsed(9)).unwrap();
        encoder
            .set_control(EncoderControl::SuperblockSize(SuperblockSize::Size64x64))
            .unwrap();
        encoder.set_control(EncoderControl::TileColumns(5)).unwrap();
        encoder.set_control(EncoderControl::TileRows(5)).unwrap();

        let y = vec![128u8; (w * h) as usize];
        let u = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let v = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let frame = Frame::from_u8(
            w,
            h,
            PixelFormat::I420,
            [&y, &u, &v],
            [w as usize, (w / 2) as usize, (w / 2) as usize],
        )
        .unwrap();

        let mut bitstream = Vec::new();
        {
            let mut packets = encoder.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = packets.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    bitstream.extend_from_slice(fp.data);
                }
            }
        }
        {
            let mut packets = encoder.flush(-1, 0, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = packets.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    bitstream.extend_from_slice(fp.data);
                }
            }
        }
        assert!(!bitstream.is_empty());

        let mut decoder = Decoder::open(DecodeConfig {
            threads: 1,
            allow_lowbitdepth: true,
        })
        .unwrap();
        decoder.decode(&bitstream).unwrap();
        let pic = decoder
            .next_picture()
            .unwrap()
            .expect("decoded 528-tile picture");
        assert_eq!((pic.width(), pic.height()), (w, h));
    }
}
