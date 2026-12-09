// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Basic Exif orientation parsing from `lib/jxl/base/exif.h`.
//!
//! Translates `kExifOrientationTag`, `IsExif`, `FindExifTagPosition`, and
//! `InterpretExif`. Byte slices replace `std::vector<uint8_t>` and raw
//! pointers; invalid or truncated Exif payloads are treated as a no-op, as in
//! the source.

use super::byte_order::{load_be16, load_be32, load_le16, load_le32};

pub const EXIF_ORIENTATION_TAG: u16 = 274;

/// Checks if a blob looks like Exif, and if so, returns whether the TIFF
/// header is big-endian (`Some(true)`) or little-endian (`Some(false)`).
pub fn is_exif(exif: &[u8]) -> Option<bool> {
    if exif.len() < 12 {
        return None;
    }
    let header = load_le32(exif);
    if header == 0x2A00_4D4D {
        Some(true)
    } else if header == 0x002A_4949 {
        Some(false)
    } else {
        None
    }
}

/// Finds the byte offset of an Exif tag's type/count/value fields, or `0` if
/// not found.
pub fn find_exif_tag_position(exif: &[u8], tagname: u16) -> usize {
    let Some(bigendian) = is_exif(exif) else {
        return 0;
    };
    let offset = u64::from(if bigendian {
        load_be32(&exif[4..])
    } else {
        load_le32(&exif[4..])
    });
    if (exif.len() as u64) < 12u64.saturating_add(offset).saturating_add(2) || offset < 8 {
        return 0;
    }
    let mut pos = offset as usize;
    if pos + 2 >= exif.len() {
        return 0;
    }
    let mut nb_tags = if bigendian {
        load_be16(&exif[pos..])
    } else {
        load_le16(&exif[pos..])
    } as u16;
    pos += 2;
    while nb_tags > 0 {
        if pos + 12 >= exif.len() {
            return 0;
        }
        let tag = if bigendian {
            load_be16(&exif[pos..])
        } else {
            load_le16(&exif[pos..])
        } as u16;
        pos += 2;
        if tag == tagname {
            return pos;
        }
        pos += 10;
        nb_tags -= 1;
    }
    0
}

/// Parses Exif data just enough to extract render-impacting orientation
/// (`1..=8`). Invalid or unparseable Exif data is treated as a no-op.
pub fn interpret_exif(exif: &[u8], orientation: &mut u32) {
    let Some(bigendian) = is_exif(exif) else {
        return;
    };
    let o_pos = find_exif_tag_position(exif, EXIF_ORIENTATION_TAG);
    if o_pos != 0 {
        let tag_type = if bigendian {
            load_be16(&exif[o_pos..])
        } else {
            load_le16(&exif[o_pos..])
        };
        let count = if bigendian {
            load_be32(&exif[o_pos + 2..])
        } else {
            load_le32(&exif[o_pos + 2..])
        };
        let value = if bigendian {
            load_be16(&exif[o_pos + 6..])
        } else {
            load_le16(&exif[o_pos + 6..])
        };
        if tag_type == 3 && count == 1 && (1..=8).contains(&value) {
            *orientation = value;
        }
    }
}
