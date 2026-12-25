// Copyright 2024 Brad Hards. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/properties.c.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

/// The types of the boxes and properties that libavif handles itself.
const KNOWN_TYPES: [[u8; 4]; 45] = [
    *b"ftyp", *b"uuid", *b"meta", *b"hdlr", *b"pitm", *b"dinf", *b"dref", *b"idat", *b"iloc",
    *b"iinf", *b"infe", *b"iprp", *b"ipco", *b"av1C", *b"av2C", *b"ispe", *b"pixi", *b"pasp",
    *b"colr", *b"auxC", *b"clap", *b"irot", *b"imir", *b"clli", *b"cclv", *b"mdcv", *b"amve",
    *b"reve", *b"ndwt", *b"a1op", *b"lsel", *b"a1lx", *b"cmin", *b"cmex", *b"ipma", *b"iref",
    *b"auxl", *b"thmb", *b"dimg", *b"prem", *b"cdsc", *b"grpl", *b"altr", *b"ster", *b"mdat",
];

/// The last 12 bytes of the UUIDs that stand for a four-character type.
const ISO_UUID_SUFFIX: [u8; 12] = [
    0x00, 0x01, 0x00, 0x10, 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71,
];

pub(crate) fn is_known_property_type(box_type: [u8; 4]) -> bool {
    KNOWN_TYPES.contains(&box_type)
}

/// Whether an opaque property may have this UUID.
pub(crate) fn is_valid_uuid(uuid: [u8; 16]) -> bool {
    // A known type must not come in through the UUID mechanism.
    // See ISO/IEC 14496-12 Section 4.2.3.
    let is_known = uuid
        .strip_suffix(&ISO_UUID_SUFFIX)
        .is_some_and(|box_type| KNOWN_TYPES.iter().any(|known| known == box_type));
    // The variant excludes the nil and the max UUID. See RFC 9562 Section 4.1.
    let variant = uuid[8] >> 4;
    // See RFC 9562 Section 4.2.
    let version = uuid[6] >> 4;
    !is_known && matches!(variant, 0x8..=0xb) && matches!(version, 1..=8)
}
