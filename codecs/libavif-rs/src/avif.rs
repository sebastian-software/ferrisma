// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/avif.c.

//! What belongs to the whole library.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, missing_docs, clippy::all)]

/// The version of the original
pub(crate) const VERSION: &str = "1.4.2";

pub(crate) const DEFAULT_IMAGE_SIZE_LIMIT: u32 = 16384 * 16384;
pub(crate) const DEFAULT_IMAGE_DIMENSION_LIMIT: u32 = 32768;
pub(crate) const DEFAULT_IMAGE_COUNT_LIMIT: u32 = 12 * 3600 * 60;

/// Default quality sentinel (`AVIF_QUALITY_DEFAULT`, `-1`).
pub const QUALITY_DEFAULT: i32 = -1;
/// Lowest quality setting (`AVIF_QUALITY_WORST`, `0`).
pub const QUALITY_WORST: i32 = 0;
/// Highest / lossless quality setting (`AVIF_QUALITY_BEST`, `100`).
pub const QUALITY_BEST: i32 = 100;
/// Lossless quality setting (`AVIF_QUALITY_LOSSLESS`, `100`).
pub const QUALITY_LOSSLESS: i32 = 100;

/// Default encoder speed sentinel (`AVIF_SPEED_DEFAULT`, `-1`).
pub const SPEED_DEFAULT: i32 = -1;
/// Slowest encoder speed (`AVIF_SPEED_SLOWEST`, `0`).
pub const SPEED_SLOWEST: i32 = 0;
/// Fastest encoder speed (`AVIF_SPEED_FASTEST`, `10`).
pub const SPEED_FASTEST: i32 = 10;

/// Infinite repetition count for animated sequences (`AVIF_REPETITION_COUNT_INFINITE`).
pub const REPETITION_COUNT_INFINITE: i32 = -1;
/// Unknown repetition count for animated sequences (`AVIF_REPETITION_COUNT_UNKNOWN`).
pub const REPETITION_COUNT_UNKNOWN: i32 = -2;

/// Maximum number of spatial layers supported in AV1 (`AVIF_MAX_AV1_LAYER_COUNT`).
pub const MAX_AV1_LAYER_COUNT: u32 = 4;

/// Typed error code corresponding to a non-OK `avifResult`.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    /// `AVIF_RESULT_UNKNOWN_ERROR`
    UnknownError,
    /// `AVIF_RESULT_INVALID_FTYP`
    InvalidFtyp,
    /// `AVIF_RESULT_NO_CONTENT`
    NoContent,
    /// `AVIF_RESULT_NO_YUV_FORMAT_SELECTED`
    NoYuvFormatSelected,
    /// `AVIF_RESULT_REFORMAT_FAILED`
    ReformatFailed,
    /// `AVIF_RESULT_UNSUPPORTED_DEPTH`
    UnsupportedDepth,
    /// `AVIF_RESULT_ENCODE_COLOR_FAILED`
    EncodeColorFailed,
    /// `AVIF_RESULT_ENCODE_ALPHA_FAILED`
    EncodeAlphaFailed,
    /// `AVIF_RESULT_BMFF_PARSE_FAILED`
    BmffParseFailed,
    /// `AVIF_RESULT_MISSING_IMAGE_ITEM` (also `AVIF_RESULT_NO_AV1_ITEMS_FOUND`)
    MissingImageItem,
    /// `AVIF_RESULT_DECODE_COLOR_FAILED`
    DecodeColorFailed,
    /// `AVIF_RESULT_DECODE_ALPHA_FAILED`
    DecodeAlphaFailed,
    /// `AVIF_RESULT_COLOR_ALPHA_SIZE_MISMATCH`
    ColorAlphaSizeMismatch,
    /// `AVIF_RESULT_ISPE_SIZE_MISMATCH`
    IspeSizeMismatch,
    /// `AVIF_RESULT_NO_CODEC_AVAILABLE`
    NoCodecAvailable,
    /// `AVIF_RESULT_NO_IMAGES_REMAINING`
    NoImagesRemaining,
    /// `AVIF_RESULT_INVALID_EXIF_PAYLOAD`
    InvalidExifPayload,
    /// `AVIF_RESULT_INVALID_IMAGE_GRID`
    InvalidImageGrid,
    /// `AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION`
    InvalidCodecSpecificOption,
    /// `AVIF_RESULT_TRUNCATED_DATA`
    TruncatedData,
    /// `AVIF_RESULT_IO_NOT_SET`
    IoNotSet,
    /// `AVIF_RESULT_IO_ERROR`
    IoError,
    /// `AVIF_RESULT_WAITING_ON_IO`
    WaitingOnIo,
    /// `AVIF_RESULT_INVALID_ARGUMENT`
    InvalidArgument,
    /// `AVIF_RESULT_NOT_IMPLEMENTED`
    NotImplemented,
    /// `AVIF_RESULT_OUT_OF_MEMORY`
    OutOfMemory,
    /// `AVIF_RESULT_CANNOT_CHANGE_SETTING`
    CannotChangeSetting,
    /// `AVIF_RESULT_INCOMPATIBLE_IMAGE`
    IncompatibleImage,
    /// `AVIF_RESULT_INTERNAL_ERROR`
    InternalError,
    /// `AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE`
    InvalidToneMappedImage,
    /// An `avifResult` numeric value not mapped to a named variant.
    Other(u32),
}

impl ErrorCode {
    /// Convert a raw non-OK `avifResult` to [`ErrorCode`].
    #[must_use]
    pub fn from_raw(result: u32) -> Self {
        match result {
            1 => Self::UnknownError,
            2 => Self::InvalidFtyp,
            3 => Self::NoContent,
            4 => Self::NoYuvFormatSelected,
            5 => Self::ReformatFailed,
            6 => Self::UnsupportedDepth,
            7 => Self::EncodeColorFailed,
            8 => Self::EncodeAlphaFailed,
            9 => Self::BmffParseFailed,
            10 => Self::MissingImageItem,
            11 => Self::DecodeColorFailed,
            12 => Self::DecodeAlphaFailed,
            13 => Self::ColorAlphaSizeMismatch,
            14 => Self::IspeSizeMismatch,
            15 => Self::NoCodecAvailable,
            16 => Self::NoImagesRemaining,
            17 => Self::InvalidExifPayload,
            18 => Self::InvalidImageGrid,
            19 => Self::InvalidCodecSpecificOption,
            20 => Self::TruncatedData,
            21 => Self::IoNotSet,
            22 => Self::IoError,
            23 => Self::WaitingOnIo,
            24 => Self::InvalidArgument,
            25 => Self::NotImplemented,
            26 => Self::OutOfMemory,
            27 => Self::CannotChangeSetting,
            28 => Self::IncompatibleImage,
            29 => Self::InternalError,
            32 => Self::InvalidToneMappedImage,
            other => Self::Other(other),
        }
    }

    /// The numeric `avifResult` code of the C library.
    pub(crate) const fn to_raw(self) -> u32 {
        match self {
            Self::UnknownError => 1,
            Self::InvalidFtyp => 2,
            Self::NoContent => 3,
            Self::NoYuvFormatSelected => 4,
            Self::ReformatFailed => 5,
            Self::UnsupportedDepth => 6,
            Self::EncodeColorFailed => 7,
            Self::EncodeAlphaFailed => 8,
            Self::BmffParseFailed => 9,
            Self::MissingImageItem => 10,
            Self::DecodeColorFailed => 11,
            Self::DecodeAlphaFailed => 12,
            Self::ColorAlphaSizeMismatch => 13,
            Self::IspeSizeMismatch => 14,
            Self::NoCodecAvailable => 15,
            Self::NoImagesRemaining => 16,
            Self::InvalidExifPayload => 17,
            Self::InvalidImageGrid => 18,
            Self::InvalidCodecSpecificOption => 19,
            Self::TruncatedData => 20,
            Self::IoNotSet => 21,
            Self::IoError => 22,
            Self::WaitingOnIo => 23,
            Self::InvalidArgument => 24,
            Self::NotImplemented => 25,
            Self::OutOfMemory => 26,
            Self::CannotChangeSetting => 27,
            Self::IncompatibleImage => 28,
            Self::InternalError => 29,
            Self::InvalidToneMappedImage => 32,
            Self::Other(code) => code,
        }
    }

    /// The description of the result in the C library.
    pub(crate) const fn text(self) -> &'static str {
        match self {
            Self::Other(0) => "OK",
            Self::InvalidFtyp => "Invalid ftyp",
            Self::NoContent => "No content",
            Self::NoYuvFormatSelected => "No YUV format selected",
            Self::ReformatFailed => "Reformat failed",
            Self::UnsupportedDepth => "Unsupported depth",
            Self::EncodeColorFailed => "Encoding of color planes failed",
            Self::EncodeAlphaFailed => "Encoding of alpha plane failed",
            Self::BmffParseFailed => "BMFF parsing failed",
            Self::MissingImageItem => "Missing or empty image item",
            Self::DecodeColorFailed => "Decoding of color planes failed",
            Self::DecodeAlphaFailed => "Decoding of alpha plane failed",
            Self::ColorAlphaSizeMismatch => "Color and alpha planes size mismatch",
            Self::IspeSizeMismatch => "Plane sizes don't match ispe values",
            Self::NoCodecAvailable => "No codec available",
            Self::NoImagesRemaining => "No images remaining",
            Self::InvalidExifPayload => "Invalid Exif payload",
            Self::InvalidImageGrid => "Invalid image grid",
            Self::InvalidCodecSpecificOption => "Invalid codec-specific option",
            Self::TruncatedData => "Truncated data",
            Self::IoNotSet => "IO not set",
            Self::IoError => "IO Error",
            Self::WaitingOnIo => "Waiting on IO",
            Self::InvalidArgument => "Invalid argument",
            Self::NotImplemented => "Not implemented",
            Self::OutOfMemory => "Out of memory",
            Self::CannotChangeSetting => "Cannot change some setting during encoding",
            Self::IncompatibleImage => "The image is incompatible with already encoded images",
            Self::InternalError => "Internal error",
            Self::InvalidToneMappedImage => "Invalid tone mapped image item",
            Self::UnknownError | Self::Other(_) => "Unknown Error",
        }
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
