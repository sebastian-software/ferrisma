/*
 * Copyright © 2018, VideoLAN and dav1d authors
 * Copyright © 2018, Two Orioles, LLC
 * All rights reserved.
 *
 * Redistribution and use in source and binary forms, with or without
 * modification, are permitted provided that the following conditions are met:
 *
 * 1. Redistributions of source code must retain the above copyright notice, this
 *    list of conditions and the following disclaimer.
 *
 * 2. Redistributions in binary form must reproduce the above copyright notice,
 *    this list of conditions and the following disclaimer in the documentation
 *    and/or other materials provided with the distribution.
 *
 * THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
 * ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
 * WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
 * DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
 * ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
 * (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
 * LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
 * ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
 * (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
 * SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
 */

// OBU parsing and bit magic all originally from dav1d's obu.c and getbits.c,
// but heavily modified/reduced down to simply find the Sequence Header OBU
// and pull a few interesting pieces from it.
//
// Any other code in here is under this license:
//
// Copyright 2020 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/obu.c.

//! Finds the AV1 sequence header in a sample and reads what the container needs
//! to know about it.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::types::*;

const OBU_SEQUENCE_HEADER: u32 = 1;

/// Reads bits from the most significant one down.
///
/// Reading past the end returns zeros and sets `error`, so that a parser can
/// read a whole group of fields before it checks.
struct BitReader<'a> {
    data: &'a [u8],
    /// The next byte to load into `state`.
    pos: usize,
    /// The unread bits, left-aligned.
    state: u64,
    bits_left: u32,
    eof: bool,
    error: bool,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            state: 0,
            bits_left: 0,
            eof: data.is_empty(),
            error: false,
        }
    }

    /// The number of bits read so far.
    fn bit_pos(&self) -> usize {
        self.pos * 8 - self.bits_left as usize
    }

    fn refill(&mut self, n: u32) {
        let mut state = 0;
        while self.bits_left < n {
            state <<= 8;
            self.bits_left += 8;
            if !self.eof {
                state |= u64::from(self.data[self.pos]);
                self.pos += 1;
            }
            if self.pos >= self.data.len() {
                self.error = self.eof;
                self.eof = true;
            }
        }
        self.state |= state << (64 - self.bits_left);
    }

    /// Reads `n` bits, from 1 to 32.
    fn read(&mut self, n: u32) -> u32 {
        debug_assert!((1..=32).contains(&n));
        if n > self.bits_left {
            self.refill(n);
        }
        let value = self.state >> (64 - n);
        self.state <<= n;
        self.bits_left -= n;
        value as u32
    }

    fn flag(&mut self) -> bool {
        self.read(1) != 0
    }

    /// Reads a `leb128()` value. One that does not fit 32 bits is an error.
    fn uleb128(&mut self) -> u32 {
        let mut value = 0;
        let mut more = true;
        let mut shift = 0;
        while more && shift < 56 {
            let byte = self.read(8);
            more = byte & 0x80 != 0;
            value |= u64::from(byte & 0x7f) << shift;
            shift += 7;
        }
        match u32::try_from(value) {
            Ok(value) if !more => value,
            _ => {
                self.error = true;
                0
            }
        }
    }

    /// Reads a `uvlc()` value, which is `u32::MAX` if it has 32 leading zeros.
    fn uvlc(&mut self) -> u32 {
        let mut leading_zeros = 0;
        while !self.flag() {
            leading_zeros += 1;
            if leading_zeros == 32 {
                return u32::MAX;
            }
        }
        if leading_zeros == 0 {
            return 0;
        }
        (1 << leading_zeros) - 1 + self.read(leading_zeros)
    }

    /// `None` if a read went past the end.
    fn check(&self) -> Option<()> {
        (!self.error).then_some(())
    }
}

fn parse_profile(bits: &mut BitReader, header: &mut avifSequenceHeader) -> Option<()> {
    let seq_profile = bits.read(3);
    if seq_profile > 2 {
        return None;
    }
    header.av1C.seqProfile = seq_profile as u8;
    bits.check()
}

fn parse_level_and_tier(bits: &mut BitReader, header: &mut avifSequenceHeader) -> Option<()> {
    let still_picture = bits.flag();
    let reduced_still_picture_header = bits.flag();
    header.reduced_still_picture_header = reduced_still_picture_header.into();
    if reduced_still_picture_header {
        if !still_picture {
            return None;
        }
        header.av1C.seqLevelIdx0 = bits.read(5) as u8;
        header.av1C.seqTier0 = 0;
        return bits.check();
    }

    // The length of the decoder model's delay fields, if there is a model.
    let mut buffer_delay_length = None;
    let timing_info_present = bits.flag();
    if timing_info_present {
        bits.read(32); // num_units_in_display_tick
        bits.read(32); // time_scale
        let equal_picture_interval = bits.flag();
        if equal_picture_interval && bits.uvlc() == u32::MAX {
            return None; // num_ticks_per_picture_minus_1
        }
        let decoder_model_info_present = bits.flag();
        if decoder_model_info_present {
            buffer_delay_length = Some(bits.read(5) + 1);
            bits.read(32); // num_units_in_decoding_tick
            bits.read(10); // buffer_removal_time_length_minus_1, frame_presentation_time_length_minus_1
        }
    }

    let initial_display_delay_present = bits.flag();
    let operating_points = bits.read(5) + 1;
    for i in 0..operating_points {
        bits.read(12); // operating_point_idc
        let seq_level_idx = bits.read(5);
        let seq_tier = if seq_level_idx > 7 { bits.read(1) } else { 0 };
        if i == 0 {
            header.av1C.seqLevelIdx0 = seq_level_idx as u8;
            header.av1C.seqTier0 = seq_tier as u8;
        }
        if let Some(length) = buffer_delay_length {
            let decoder_model_present_for_this_op = bits.flag();
            if decoder_model_present_for_this_op {
                bits.read(length); // decoder_buffer_delay
                bits.read(length); // encoder_buffer_delay
                bits.read(1); // low_delay_mode_flag
            }
        }
        if initial_display_delay_present {
            let initial_display_delay_present_for_this_op = bits.flag();
            if initial_display_delay_present_for_this_op {
                bits.read(4); // initial_display_delay_minus_1
            }
        }
    }
    bits.check()
}

fn parse_max_dimensions(bits: &mut BitReader, header: &mut avifSequenceHeader) -> Option<()> {
    let frame_width_bits = bits.read(4) + 1;
    let frame_height_bits = bits.read(4) + 1;
    header.maxWidth = bits.read(frame_width_bits) + 1;
    header.maxHeight = bits.read(frame_height_bits) + 1;
    let frame_id_numbers_present = header.reduced_still_picture_header == 0 && bits.flag();
    if frame_id_numbers_present {
        bits.read(7); // delta_frame_id_length_minus_2, additional_frame_id_length_minus_1
    }
    bits.check()
}

fn parse_enabled_features(bits: &mut BitReader, header: &avifSequenceHeader) -> Option<()> {
    bits.read(2); // enable_filter_intra, enable_intra_edge_filter
    if header.reduced_still_picture_header == 0 {
        // enable_interintra_compound, enable_masked_compound, enable_warped_motion, enable_dual_filter
        bits.read(4);
        let enable_order_hint = bits.flag();
        if enable_order_hint {
            bits.read(2); // enable_jnt_comp, enable_ref_frame_mvs
        }
        let seq_choose_screen_content_tools = bits.flag();
        let seq_force_screen_content_tools = seq_choose_screen_content_tools || bits.flag();
        if seq_force_screen_content_tools {
            let seq_choose_integer_mv = bits.flag();
            if !seq_choose_integer_mv {
                bits.read(1); // seq_force_integer_mv
            }
        }
        if enable_order_hint {
            bits.read(3); // order_hint_bits_minus_1
        }
    }
    bits.check()
}

fn color_range(bits: &mut BitReader) -> avifRange {
    if bits.flag() {
        AVIF_RANGE_FULL
    } else {
        AVIF_RANGE_LIMITED
    }
}

/// Reads `color_config()` up to but without `separate_uv_delta_q`.
fn parse_color_config(bits: &mut BitReader, header: &mut avifSequenceHeader) -> Option<()> {
    let seq_profile = header.av1C.seqProfile;
    let high_bitdepth = bits.flag();
    let twelve_bit = seq_profile == 2 && high_bitdepth && bits.flag();
    header.av1C.highBitdepth = high_bitdepth.into();
    header.av1C.twelveBit = twelve_bit.into();
    header.bitDepth = match (high_bitdepth, twelve_bit) {
        (_, true) => 12,
        (true, false) => 10,
        (false, false) => 8,
    };
    let mono_chrome = seq_profile != 1 && bits.flag();
    header.av1C.monochrome = mono_chrome.into();

    let color_description_present = bits.flag();
    if color_description_present {
        header.colorPrimaries = bits.read(8) as avifColorPrimaries;
        header.transferCharacteristics = bits.read(8) as avifTransferCharacteristics;
        header.matrixCoefficients = bits.read(8) as avifMatrixCoefficients;
    } else {
        header.colorPrimaries = AVIF_COLOR_PRIMARIES_UNSPECIFIED;
        header.transferCharacteristics = AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED;
        header.matrixCoefficients = AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED;
    }

    let is_srgb = header.colorPrimaries == AVIF_COLOR_PRIMARIES_BT709
        && header.transferCharacteristics == AVIF_TRANSFER_CHARACTERISTICS_SRGB
        && header.matrixCoefficients == AVIF_MATRIX_COEFFICIENTS_IDENTITY;
    header.chromaSamplePosition = AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN;
    let (subsampling_x, subsampling_y);
    if mono_chrome {
        header.range = color_range(bits);
        (subsampling_x, subsampling_y) = (true, true);
        header.yuvFormat = AVIF_PIXEL_FORMAT_YUV400;
    } else if is_srgb {
        header.range = AVIF_RANGE_FULL;
        (subsampling_x, subsampling_y) = (false, false);
        header.yuvFormat = AVIF_PIXEL_FORMAT_YUV444;
    } else {
        header.range = color_range(bits);
        (subsampling_x, subsampling_y) = match seq_profile {
            0 => (true, true),
            1 => (false, false),
            _ if twelve_bit => {
                let subsampling_x = bits.flag();
                (subsampling_x, subsampling_x && bits.flag())
            }
            _ => (true, false),
        };
        header.yuvFormat = match (subsampling_x, subsampling_y) {
            (true, true) => AVIF_PIXEL_FORMAT_YUV420,
            (true, false) => AVIF_PIXEL_FORMAT_YUV422,
            (false, _) => AVIF_PIXEL_FORMAT_YUV444,
        };
        if subsampling_x && subsampling_y {
            header.chromaSamplePosition = bits.read(2);
        }
    }
    header.av1C.chromaSamplePosition = header.chromaSamplePosition as u8;
    header.av1C.chromaSubsamplingX = subsampling_x.into();
    header.av1C.chromaSubsamplingY = subsampling_y.into();
    bits.check()
}

/// Reads a `sequence_header_obu()`.
fn parse_av1_sequence_header(data: &[u8]) -> Option<avifSequenceHeader> {
    // The parser sets every field.
    let mut header = avifSequenceHeader {
        reduced_still_picture_header: 0,
        maxWidth: 0,
        maxHeight: 0,
        bitDepth: 0,
        yuvFormat: AVIF_PIXEL_FORMAT_NONE,
        chromaSamplePosition: AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN,
        colorPrimaries: AVIF_COLOR_PRIMARIES_UNKNOWN,
        transferCharacteristics: AVIF_TRANSFER_CHARACTERISTICS_UNKNOWN,
        matrixCoefficients: AVIF_MATRIX_COEFFICIENTS_IDENTITY,
        range: AVIF_RANGE_LIMITED,
        av1C: avifCodecConfigurationBox {
            seqProfile: 0,
            seqLevelIdx0: 0,
            seqTier0: 0,
            highBitdepth: 0,
            twelveBit: 0,
            monochrome: 0,
            chromaSubsamplingX: 0,
            chromaSubsamplingY: 0,
            chromaSamplePosition: 0,
        },
    };
    let bits = &mut BitReader::new(data);
    parse_profile(bits, &mut header)?;
    parse_level_and_tier(bits, &mut header)?;
    parse_max_dimensions(bits, &mut header)?;
    bits.read(1); // use_128x128_superblock
    parse_enabled_features(bits, &header)?;
    bits.read(3); // enable_superres, enable_cdef, enable_restoration
    parse_color_config(bits, &mut header)?;
    if header.av1C.monochrome == 0 {
        bits.read(1); // separate_uv_delta_q
    }
    bits.read(1); // film_grain_params_present
    bits.check()?;
    Some(header)
}

/// Returns the first sequence header among the OBUs of an AV1 sample.
fn find_av1_sequence_header(mut obus: &[u8]) -> Option<avifSequenceHeader> {
    while !obus.is_empty() {
        let bits = &mut BitReader::new(obus);
        let obu_forbidden_bit = bits.flag();
        if obu_forbidden_bit {
            return None;
        }
        let obu_type = bits.read(4);
        let obu_extension_flag = bits.flag();
        let obu_has_size_field = bits.flag();
        bits.read(1); // obu_reserved_1bit
        if obu_extension_flag {
            bits.read(8); // obu_extension_header()
        }
        let obu_size = if obu_has_size_field {
            bits.uleb128() as usize
        } else {
            // Up to the end of the sample, in 32 bits like the C source.
            (obus.len() as u32).wrapping_sub(1 + u32::from(obu_extension_flag)) as usize
        };
        bits.check()?;

        let (_, payload) = obus.split_at(bits.bit_pos() / 8);
        let (obu, rest) = payload.split_at_checked(obu_size)?;
        if obu_type == OBU_SEQUENCE_HEADER {
            return parse_av1_sequence_header(obu);
        }
        obus = rest;
    }
    None
}

/// Returns the first sequence header of a sample.
pub(crate) fn parse_sequence_header(
    sample: &[u8],
    codec_type: avifCodecType,
) -> Option<avifSequenceHeader> {
    match codec_type {
        AVIF_CODEC_TYPE_AV1 => find_av1_sequence_header(sample),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_past_the_end_gives_zeros_and_an_error() {
        let mut bits = BitReader::new(&[0b1010_0000]);
        assert_eq!(bits.read(3), 0b101);
        assert_eq!(bits.read(5), 0);
        assert_eq!(bits.check(), Some(()));
        assert_eq!(bits.bit_pos(), 8);
        assert_eq!(bits.read(32), 0);
        assert_eq!(bits.check(), None);
    }

    #[test]
    fn uleb128_must_fit_32_bits() {
        assert_eq!(BitReader::new(&[0xe5, 0x8e, 0x26]).uleb128(), 624_485);
        let max = [0xff, 0xff, 0xff, 0xff, 0x0f];
        assert_eq!(BitReader::new(&max).uleb128(), u32::MAX);
        let mut too_large = BitReader::new(&[0xff, 0xff, 0xff, 0xff, 0x1f]);
        assert_eq!(too_large.uleb128(), 0);
        assert!(too_large.error);
        let mut endless = BitReader::new(&[0x80; 16]);
        assert_eq!(endless.uleb128(), 0);
        assert!(endless.error);
    }

    #[test]
    fn a_sample_without_a_valid_sequence_header_has_none() {
        let parse = |sample: &[u8]| parse_sequence_header(sample, AVIF_CODEC_TYPE_AV1).is_some();
        assert!(!parse(&[]));
        // A temporal delimiter alone.
        assert!(!parse(&[0x12, 0x00]));
        // An OBU that claims to be longer than the sample.
        assert!(!parse(&[0x0a, 0x0b, 0x00]));
    }
}
