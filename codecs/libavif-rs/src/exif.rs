// Copyright 2022 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/exif.c.

//! Finds the orientation in an Exif payload.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::types::*;

const TIFF_HEADER_BE: [u8; 4] = *b"MM\0\x2a";
const TIFF_HEADER_LE: [u8; 4] = *b"II\x2a\0";
/// The largest payload that the 32-bit offsets of the container can address.
const MAX_PAYLOAD: usize = u32::MAX as usize;

/// The payload is not a valid Exif payload.
#[derive(Debug)]
pub(crate) struct InvalidExif;

/// The offset of the TIFF header, or how far the search went without one.
pub(crate) fn tiff_header_offset(exif: &[u8]) -> Result<usize, usize> {
    let exif = &exif[..exif.len().min(MAX_PAYLOAD)];
    exif.windows(4)
        .position(|bytes| bytes == TIFF_HEADER_BE || bytes == TIFF_HEADER_LE)
        .ok_or(exif.len().saturating_sub(3))
}

/// Reads the integers of a TIFF file, which has its own byte order.
struct TiffReader<'a> {
    data: &'a [u8],
    offset: usize,
    little_endian: bool,
}

impl TiffReader<'_> {
    fn bytes<const N: usize>(&mut self) -> Result<[u8; N], InvalidExif> {
        let bytes = self.data[self.offset..].first_chunk().ok_or(InvalidExif)?;
        self.offset += N;
        Ok(*bytes)
    }

    fn u16(&mut self) -> Result<u16, InvalidExif> {
        let bytes = self.bytes()?;
        Ok(if self.little_endian {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    }

    fn u32(&mut self) -> Result<u32, InvalidExif> {
        let bytes = self.bytes()?;
        Ok(if self.little_endian {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    }
}

/// The offset of the byte with the orientation, or `None` if the payload is valid
/// but has no orientation tag.
pub(crate) fn orientation_offset(exif: &[u8]) -> Result<Option<usize>, InvalidExif> {
    let tiff_offset = tiff_header_offset(exif).map_err(|_| InvalidExif)?;
    orientation_offset_in_tiff(exif, tiff_offset)
}

/// Like [`orientation_offset`], for a known offset of the TIFF header.
pub(crate) fn orientation_offset_in_tiff(
    exif: &[u8],
    tiff_offset: usize,
) -> Result<Option<usize>, InvalidExif> {
    let data = &exif[tiff_offset..];
    let mut tiff = TiffReader {
        data,
        offset: TIFF_HEADER_LE.len(),
        little_endian: data.starts_with(&TIFF_HEADER_LE),
    };

    // The orientation is in the 0th IFD, so there is no need to parse the others.
    let ifd_offset = tiff.u32()?;
    tiff.offset = data.len().min(ifd_offset as usize);
    let field_count = tiff.u16()?;
    for _ in 0..field_count {
        let tag = tiff.u16()?;
        let field_type = tiff.u16()?;
        let count = tiff.u32()?;
        let value_offset = tiff.offset;
        let value = tiff.u16()?;
        tiff.bytes::<2>()?;
        // The orientation attribute of JEITA CP-3451C section 4.6.4 is one SHORT.
        // Reserved values are ignored.
        if tag == 0x0112 && field_type == 3 && count == 1 && (1..=8).contains(&value) {
            let low_byte = if tiff.little_endian { 0 } else { 1 };
            return Ok(Some(tiff_offset + value_offset + low_byte));
        }
    }
    Ok(None)
}

/// Sets the `irot` and `imir` properties of the image for an Exif orientation.
///
/// This maps the orientations of JEITA CP-3451C section 4.6.4.A to the boxes of
/// ISO/IEC 23008-12:2021 sections 6.5.10 and 6.5.12. The rotation comes before
/// the mirroring according to ISO/IEC 23000-22 section 7.3.6.7.
pub(crate) fn set_orientation(image: &mut avifImage, orientation: Option<u8>) {
    const IROT: avifTransformFlags = AVIF_TRANSFORM_IROT;
    const IMIR: avifTransformFlags = AVIF_TRANSFORM_IMIR;
    // Without a flag, its value is ignored.
    let (flags, angle, axis) = match orientation {
        Some(2) => (IMIR, 0, 1),
        Some(3) => (IROT, 2, 0),
        Some(4) => (IMIR, 0, 0),
        Some(5) => (IROT | IMIR, 1, 0),
        Some(6) => (IROT, 3, 0),
        Some(7) => (IROT | IMIR, 3, 0),
        Some(8) => (IROT, 1, 0),
        // The tag is recommended but not mandatory according to JEITA CP-3451C
        // section 4.6.8.A, and its default is 1.
        _ => (AVIF_TRANSFORM_NONE, 0, 0),
    };
    image.transformFlags = image.transformFlags & !(IROT | IMIR) | flags;
    image.irot.angle = angle;
    image.imir.axis = axis;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A payload with two bytes before the TIFF header and one field.
    fn payload(little_endian: bool, tag: u16, value: u16) -> Vec<u8> {
        let u16 = |v: u16| {
            if little_endian {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let u32 = |v: u32| {
            if little_endian {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let header = if little_endian {
            TIFF_HEADER_LE
        } else {
            TIFF_HEADER_BE
        };
        let mut exif = vec![0, 0];
        exif.extend(header);
        exif.extend(u32(8));
        exif.extend(u16(1));
        exif.extend(u16(tag));
        exif.extend(u16(3));
        exif.extend(u32(1));
        exif.extend(u16(value));
        exif.extend([0, 0]);
        exif
    }

    #[test]
    fn finds_the_orientation_in_both_byte_orders() {
        for little_endian in [true, false] {
            let exif = payload(little_endian, 0x0112, 6);
            let offset = orientation_offset(&exif).unwrap().unwrap();
            assert_eq!(exif[offset], 6);
        }
    }

    #[test]
    fn other_tags_and_reserved_values_are_no_orientation() {
        assert_eq!(orientation_offset(&payload(true, 0x0110, 6)).unwrap(), None);
        assert_eq!(orientation_offset(&payload(true, 0x0112, 9)).unwrap(), None);
    }

    #[test]
    fn a_truncated_payload_is_invalid() {
        let exif = payload(false, 0x0112, 6);
        for size in 0..exif.len() {
            assert!(orientation_offset(&exif[..size]).is_err(), "{size}");
        }
    }
}
