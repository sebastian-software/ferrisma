// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/avif.c.

//! What belongs to the whole library.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::types::*;

/// The version of the original
pub(crate) const VERSION: &str = "1.4.2";

/// The description of a result.
pub(crate) fn result_text(result: avifResult) -> &'static str {
    match result {
        AVIF_RESULT_OK => "OK",
        AVIF_RESULT_INVALID_FTYP => "Invalid ftyp",
        AVIF_RESULT_NO_CONTENT => "No content",
        AVIF_RESULT_NO_YUV_FORMAT_SELECTED => "No YUV format selected",
        AVIF_RESULT_REFORMAT_FAILED => "Reformat failed",
        AVIF_RESULT_UNSUPPORTED_DEPTH => "Unsupported depth",
        AVIF_RESULT_ENCODE_COLOR_FAILED => "Encoding of color planes failed",
        AVIF_RESULT_ENCODE_ALPHA_FAILED => "Encoding of alpha plane failed",
        AVIF_RESULT_BMFF_PARSE_FAILED => "BMFF parsing failed",
        AVIF_RESULT_MISSING_IMAGE_ITEM => "Missing or empty image item",
        AVIF_RESULT_DECODE_COLOR_FAILED => "Decoding of color planes failed",
        AVIF_RESULT_DECODE_ALPHA_FAILED => "Decoding of alpha plane failed",
        AVIF_RESULT_COLOR_ALPHA_SIZE_MISMATCH => "Color and alpha planes size mismatch",
        AVIF_RESULT_ISPE_SIZE_MISMATCH => "Plane sizes don't match ispe values",
        AVIF_RESULT_NO_CODEC_AVAILABLE => "No codec available",
        AVIF_RESULT_NO_IMAGES_REMAINING => "No images remaining",
        AVIF_RESULT_INVALID_EXIF_PAYLOAD => "Invalid Exif payload",
        AVIF_RESULT_INVALID_IMAGE_GRID => "Invalid image grid",
        AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION => "Invalid codec-specific option",
        AVIF_RESULT_TRUNCATED_DATA => "Truncated data",
        AVIF_RESULT_IO_NOT_SET => "IO not set",
        AVIF_RESULT_IO_ERROR => "IO Error",
        AVIF_RESULT_WAITING_ON_IO => "Waiting on IO",
        AVIF_RESULT_INVALID_ARGUMENT => "Invalid argument",
        AVIF_RESULT_NOT_IMPLEMENTED => "Not implemented",
        AVIF_RESULT_OUT_OF_MEMORY => "Out of memory",
        AVIF_RESULT_CANNOT_CHANGE_SETTING => "Cannot change some setting during encoding",
        AVIF_RESULT_INCOMPATIBLE_IMAGE => "The image is incompatible with already encoded images",
        AVIF_RESULT_INTERNAL_ERROR => "Internal error",
        AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE => "Invalid tone mapped image item",
        _ => "Unknown Error",
    }
}

/// Whether an image exceeds one of the limits. A limit of zero is no limit. The height
/// must not be zero.
pub(crate) fn dimensions_too_large(
    width: u32,
    height: u32,
    size_limit: u32,
    dimension_limit: u32,
) -> bool {
    size_limit != 0 && width > size_limit / height
        || dimension_limit != 0 && width.max(height) > dimension_limit
}
