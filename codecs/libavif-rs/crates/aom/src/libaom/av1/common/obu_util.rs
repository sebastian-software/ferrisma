/*
 * Copyright (c) 2018, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/common/obu_util.c.

#![forbid(unsafe_code)]

use crate::aom::aom_integer::aom_uleb_decode;
use crate::platform::c_assert;
use crate::types::*;

fn read_obu_size(data: &[u8]) -> Result<(usize, usize), aom_codec_err_t> {
    let Some((u_obu_size, len)) = aom_uleb_decode(data) else {
        return Err(AOM_CODEC_CORRUPT_FRAME);
    };
    if u_obu_size > u32::MAX as u64 {
        return Err(AOM_CODEC_CORRUPT_FRAME);
    }
    Ok((u_obu_size as usize, len))
}

fn read_obu_header(data: &[u8], is_annexb: bool, header: &mut ObuHeader) -> aom_codec_err_t {
    if data.is_empty() {
        return AOM_CODEC_CORRUPT_FRAME;
    }

    let first = data[0];
    header.size = 1;

    // obu_forbidden_bit must be 0.
    if (first & 0x80) != 0 {
        return AOM_CODEC_CORRUPT_FRAME;
    }

    header.type_0 = ((first >> 3) & 0x0f) as OBU_TYPE;
    header.has_extension = i32::from((first >> 2) & 0x01);
    header.has_size_field = i32::from((first >> 1) & 0x01);
    if header.has_size_field == 0 && !is_annexb {
        return AOM_CODEC_UNSUP_BITSTREAM;
    }
    // Bit 0 is obu_reserved_1bit (ignored).

    if header.has_extension != 0 {
        if data.len() < 2 {
            return AOM_CODEC_CORRUPT_FRAME;
        }
        let ext = data[1];
        header.size = header.size.wrapping_add(1);
        header.temporal_layer_id = i32::from((ext >> 5) & 0x07);
        header.spatial_layer_id = i32::from((ext >> 3) & 0x03);
        // Bits 2..0 are extension_header_reserved_3bits (ignored).
    } else {
        header.temporal_layer_id = 0;
        header.spatial_layer_id = 0;
    }

    AOM_CODEC_OK
}

pub fn aom_read_obu_header(
    buffer: &[u8],
    consumed: &mut usize,
    header: &mut ObuHeader,
    is_annexb: bool,
) -> aom_codec_err_t {
    if buffer.is_empty() {
        return AOM_CODEC_INVALID_PARAM;
    }
    let parse_result = read_obu_header(buffer, is_annexb, header);
    if parse_result == AOM_CODEC_OK {
        *consumed = header.size;
    }
    parse_result
}

pub fn aom_read_obu_header_and_size(
    data: &[u8],
    is_annexb: bool,
    obu_header: &mut ObuHeader,
    payload_size: &mut usize,
    bytes_read: &mut usize,
) -> aom_codec_err_t {
    let mut length_field_size_obu: usize = 0;
    let mut length_field_size_payload: usize = 0;
    let mut obu_size: usize = 0;

    if is_annexb {
        match read_obu_size(data) {
            Ok((size, len)) => {
                obu_size = size;
                length_field_size_obu = len;
            }
            Err(status) => return status,
        }
    }

    let status = read_obu_header(&data[length_field_size_obu..], is_annexb, obu_header);
    if status != AOM_CODEC_OK {
        return status;
    }

    if obu_header.has_size_field == 0 {
        c_assert!(
            is_annexb,
            c"is_annexb",
            c"upstream/aom/av1/common/obu_util.c",
            116,
            c"aom_read_obu_header_and_size"
        );
        if obu_size < obu_header.size {
            return AOM_CODEC_CORRUPT_FRAME;
        }
        *payload_size = obu_size - obu_header.size;
    } else {
        let size_offset = length_field_size_obu + obu_header.size;
        match read_obu_size(&data[size_offset..]) {
            Ok((size, len)) => {
                *payload_size = size;
                length_field_size_payload = len;
            }
            Err(status) => return status,
        }
    }

    *bytes_read = length_field_size_obu + obu_header.size + length_field_size_payload;
    AOM_CODEC_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zero_header() -> ObuHeader {
        ObuHeader {
            size: 0,
            type_0: 0,
            has_size_field: 0,
            has_extension: 0,
            temporal_layer_id: 0,
            spatial_layer_id: 0,
        }
    }

    #[test]
    fn read_obu_header_valid_and_errors() {
        let mut hdr = zero_header();
        let mut consumed = 0;
        assert_eq!(
            aom_read_obu_header(&[], &mut consumed, &mut hdr, false),
            AOM_CODEC_INVALID_PARAM
        );

        // Sequence header (type=1), no extension, has_size_field=1 -> 0b0_0001_0_1_0 = 0x0a
        assert_eq!(
            aom_read_obu_header(&[0x0a], &mut consumed, &mut hdr, false),
            AOM_CODEC_OK
        );
        assert_eq!(consumed, 1);
        assert_eq!(hdr.size, 1);
        assert_eq!(hdr.type_0, OBU_SEQUENCE_HEADER);
        assert_eq!(hdr.has_extension, 0);
        assert_eq!(hdr.has_size_field, 1);
        assert_eq!(hdr.temporal_layer_id, 0);
        assert_eq!(hdr.spatial_layer_id, 0);

        // Frame OBU (type=6) with extension: temporal=5 (101), spatial=2 (10)
        // byte0 = 0b0_0110_1_1_0 = 0x36, byte1 = 0b101_10_000 = 0xb0
        assert_eq!(
            aom_read_obu_header(&[0x36, 0xb0], &mut consumed, &mut hdr, false),
            AOM_CODEC_OK
        );
        assert_eq!(consumed, 2);
        assert_eq!(hdr.type_0, OBU_FRAME);
        assert_eq!(hdr.has_extension, 1);
        assert_eq!(hdr.temporal_layer_id, 5);
        assert_eq!(hdr.spatial_layer_id, 2);

        // Truncated extension byte
        assert_eq!(
            aom_read_obu_header(&[0x36], &mut consumed, &mut hdr, false),
            AOM_CODEC_CORRUPT_FRAME
        );
        // Forbidden bit set
        assert_eq!(
            aom_read_obu_header(&[0x8a], &mut consumed, &mut hdr, false),
            AOM_CODEC_CORRUPT_FRAME
        );
        // Missing size field rejected in non-AnnexB, accepted in AnnexB
        assert_eq!(
            aom_read_obu_header(&[0x08], &mut consumed, &mut hdr, false),
            AOM_CODEC_UNSUP_BITSTREAM
        );
        assert_eq!(
            aom_read_obu_header(&[0x08], &mut consumed, &mut hdr, true),
            AOM_CODEC_OK
        );
    }

    #[test]
    fn read_obu_header_and_size_variants() {
        let mut hdr = zero_header();
        let mut payload_size = 0;
        let mut bytes_read = 0;

        // Non-AnnexB: OBU_SEQUENCE_HEADER (0x0a), uleb128 payload size = 128 ([0x80, 0x01])
        assert_eq!(
            aom_read_obu_header_and_size(
                &[0x0a, 0x80, 0x01],
                false,
                &mut hdr,
                &mut payload_size,
                &mut bytes_read,
            ),
            AOM_CODEC_OK
        );
        assert_eq!(hdr.type_0, OBU_SEQUENCE_HEADER);
        assert_eq!(payload_size, 128);
        assert_eq!(bytes_read, 3);

        // AnnexB without size field: obu_size = 10 (1 byte), header = 0x08 (1 byte) -> payload = 9
        assert_eq!(
            aom_read_obu_header_and_size(
                &[10, 0x08],
                true,
                &mut hdr,
                &mut payload_size,
                &mut bytes_read,
            ),
            AOM_CODEC_OK
        );
        assert_eq!(payload_size, 9);
        assert_eq!(bytes_read, 2);

        // AnnexB where obu_size < header.size (obu_size = 1, extended header = 2) -> CORRUPT_FRAME
        assert_eq!(
            aom_read_obu_header_and_size(
                &[1, 0x34, 0x00],
                true,
                &mut hdr,
                &mut payload_size,
                &mut bytes_read,
            ),
            AOM_CODEC_CORRUPT_FRAME
        );

        // Empty input -> CORRUPT_FRAME
        assert_eq!(
            aom_read_obu_header_and_size(&[], false, &mut hdr, &mut payload_size, &mut bytes_read),
            AOM_CODEC_CORRUPT_FRAME
        );
    }
}
