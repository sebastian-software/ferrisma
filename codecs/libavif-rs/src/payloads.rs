// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/write.c.

//! The content of the items that no codec makes.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::avif::ErrorCode;
use crate::exif::tiff_header_offset;
use crate::stream::write_part;

/// ISO/IEC 23008-12 Section A.2.1: the position of the TIFF header, and the Exif data.
pub(crate) fn exif(exif: &[u8]) -> Result<Vec<u8>, ErrorCode> {
    let offset = tiff_header_offset(exif).map_err(|_| ErrorCode::InvalidExifPayload)?;
    write_part(|w| {
        w.reserve(4 + exif.len())?;
        w.write_u32(offset as u32)?;
        w.write(exif)
    })
}
