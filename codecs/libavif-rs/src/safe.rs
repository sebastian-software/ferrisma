//! Safe, idiomatic Rust API over the workspace `ferrisma-libavif` port.
//!
//! This module wraps libavif's C-style types and functions with explicit RAII
//! allocation ownership, typed errors carrying libavif diagnostics, and
//! lifetime-checked, panic-safe callback ownership for custom [`IoSource`]
//! readers.
//!
//! All existing C ABI symbols and layouts in sibling modules remain untouched.
//! Every `unsafe` block in this crate's safe wrapper is isolated inside this
//! module and documented with its safety invariant.

#![warn(
    clippy::all,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    dead_code,
    unused_assignments,
    unused_mut,
    unused_variables,
    unused_parens,
    unused_must_use,
    unused_unsafe,
    missing_docs
)]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use std::alloc::{Layout, handle_alloc_error};
use std::any::Any;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fmt;
use std::io::{self, Read, Seek, SeekFrom};
use std::marker::PhantomData;
use std::mem::{self, align_of};
use std::ops::{BitAnd, BitOr, Deref};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::ptr::{self, NonNull};
use std::slice;

use crate::{alpha, avif, exif, rawdata, read, reformat, scale, types, write};

/// Result alias returned by safe libavif operations.
pub type Result<T> = std::result::Result<T, Error>;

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

/// Maximum chunk size requested per [`IoSource::read_at`] call when libavif
/// requests an unbounded range (such as `usize::MAX` for an EOF-sized box).
const IO_CHUNK_BYTES: usize = 64 * 1024;

// ---------------------------------------------------------------------------
// Error & diagnostics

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
    /// `AVIF_RESULT_ENCODE_GAIN_MAP_FAILED`
    EncodeGainMapFailed,
    /// `AVIF_RESULT_DECODE_GAIN_MAP_FAILED`
    DecodeGainMapFailed,
    /// `AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE`
    InvalidToneMappedImage,
    /// `AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED`
    EncodeSampleTransformFailed,
    /// `AVIF_RESULT_DECODE_SAMPLE_TRANSFORM_FAILED`
    DecodeSampleTransformFailed,
    /// An `avifResult` numeric value not mapped to a named variant.
    Other(u32),
}

impl ErrorCode {
    /// Convert a raw non-OK `avifResult` to [`ErrorCode`].
    #[must_use]
    pub fn from_raw(result: types::avifResult) -> Self {
        match result {
            types::AVIF_RESULT_UNKNOWN_ERROR => Self::UnknownError,
            types::AVIF_RESULT_INVALID_FTYP => Self::InvalidFtyp,
            types::AVIF_RESULT_NO_CONTENT => Self::NoContent,
            types::AVIF_RESULT_NO_YUV_FORMAT_SELECTED => Self::NoYuvFormatSelected,
            types::AVIF_RESULT_REFORMAT_FAILED => Self::ReformatFailed,
            types::AVIF_RESULT_UNSUPPORTED_DEPTH => Self::UnsupportedDepth,
            types::AVIF_RESULT_ENCODE_COLOR_FAILED => Self::EncodeColorFailed,
            types::AVIF_RESULT_ENCODE_ALPHA_FAILED => Self::EncodeAlphaFailed,
            types::AVIF_RESULT_BMFF_PARSE_FAILED => Self::BmffParseFailed,
            types::AVIF_RESULT_MISSING_IMAGE_ITEM => Self::MissingImageItem,
            types::AVIF_RESULT_DECODE_COLOR_FAILED => Self::DecodeColorFailed,
            types::AVIF_RESULT_DECODE_ALPHA_FAILED => Self::DecodeAlphaFailed,
            types::AVIF_RESULT_COLOR_ALPHA_SIZE_MISMATCH => Self::ColorAlphaSizeMismatch,
            types::AVIF_RESULT_ISPE_SIZE_MISMATCH => Self::IspeSizeMismatch,
            types::AVIF_RESULT_NO_CODEC_AVAILABLE => Self::NoCodecAvailable,
            types::AVIF_RESULT_NO_IMAGES_REMAINING => Self::NoImagesRemaining,
            types::AVIF_RESULT_INVALID_EXIF_PAYLOAD => Self::InvalidExifPayload,
            types::AVIF_RESULT_INVALID_IMAGE_GRID => Self::InvalidImageGrid,
            types::AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION => Self::InvalidCodecSpecificOption,
            types::AVIF_RESULT_TRUNCATED_DATA => Self::TruncatedData,
            types::AVIF_RESULT_IO_NOT_SET => Self::IoNotSet,
            types::AVIF_RESULT_IO_ERROR => Self::IoError,
            types::AVIF_RESULT_WAITING_ON_IO => Self::WaitingOnIo,
            types::AVIF_RESULT_INVALID_ARGUMENT => Self::InvalidArgument,
            types::AVIF_RESULT_NOT_IMPLEMENTED => Self::NotImplemented,
            types::AVIF_RESULT_OUT_OF_MEMORY => Self::OutOfMemory,
            types::AVIF_RESULT_CANNOT_CHANGE_SETTING => Self::CannotChangeSetting,
            types::AVIF_RESULT_INCOMPATIBLE_IMAGE => Self::IncompatibleImage,
            types::AVIF_RESULT_INTERNAL_ERROR => Self::InternalError,
            types::AVIF_RESULT_ENCODE_GAIN_MAP_FAILED => Self::EncodeGainMapFailed,
            types::AVIF_RESULT_DECODE_GAIN_MAP_FAILED => Self::DecodeGainMapFailed,
            types::AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE => Self::InvalidToneMappedImage,
            types::AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED => Self::EncodeSampleTransformFailed,
            types::AVIF_RESULT_DECODE_SAMPLE_TRANSFORM_FAILED => Self::DecodeSampleTransformFailed,
            other => Self::Other(other),
        }
    }
}

/// Error returned by safe libavif operations.
///
/// Carries both the typed [`ErrorCode`] (and raw `avifResult`) and any
/// diagnostic message populated by libavif in `avifDecoder.diag` or
/// `avifEncoder.diag`.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    code: ErrorCode,
    raw_result: types::avifResult,
    diagnostics: Option<String>,
}

impl Error {
    /// Typed error code corresponding to the underlying `avifResult`.
    #[must_use]
    pub fn code(&self) -> ErrorCode {
        self.code
    }

    /// Raw numeric `avifResult` value returned by libavif.
    #[must_use]
    pub fn raw_result(&self) -> types::avifResult {
        self.raw_result
    }

    /// Static libavif description string from `avifResultToString`.
    #[must_use]
    pub fn result_message(&self) -> &'static str {
        // SAFETY: `avifResultToString` returns a valid pointer to a static,
        // NUL-terminated UTF-8/ASCII string for every `avifResult` value,
        // including unknown numeric values.
        let ptr = unsafe { avif::avifResultToString(self.raw_result) };
        if ptr.is_null() {
            return "Unknown Error";
        }
        // SAFETY: `ptr` is non-null and points to a static NUL-terminated string.
        unsafe { CStr::from_ptr(ptr) }
            .to_str()
            .unwrap_or("Unknown Error")
    }

    /// Detailed diagnostic string from `avifDecoder.diag` or
    /// `avifEncoder.diag`, or validation context from this wrapper, if present.
    #[must_use]
    pub fn diagnostics(&self) -> Option<&str> {
        self.diagnostics.as_deref()
    }

    fn from_result(result: types::avifResult) -> Self {
        Self {
            code: ErrorCode::from_raw(result),
            raw_result: result,
            diagnostics: None,
        }
    }

    fn from_result_with_diag(result: types::avifResult, diagnostics: Option<String>) -> Self {
        Self {
            code: ErrorCode::from_raw(result),
            raw_result: result,
            diagnostics: diagnostics.filter(|s| !s.is_empty()),
        }
    }

    fn invalid_argument(message: impl Into<String>) -> Self {
        Self::from_result_with_diag(types::AVIF_RESULT_INVALID_ARGUMENT, Some(message.into()))
    }

    fn out_of_memory(message: impl Into<String>) -> Self {
        Self::from_result_with_diag(types::AVIF_RESULT_OUT_OF_MEMORY, Some(message.into()))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let base = self.result_message();
        match &self.diagnostics {
            Some(diag) if !diag.is_empty() => write!(f, "{base}: {diag}"),
            _ => f.write_str(base),
        }
    }
}

impl std::error::Error for Error {}

fn read_diagnostics_buf(error_buf: &[c_char; 256]) -> Option<String> {
    let bytes: Vec<u8> = error_buf
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect();
    if bytes.is_empty() {
        None
    } else {
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }
}

fn check_result(result: types::avifResult) -> Result<()> {
    if result == types::AVIF_RESULT_OK {
        Ok(())
    } else {
        Err(Error::from_result(result))
    }
}

// ---------------------------------------------------------------------------
// Value types & enums

/// YUV chroma subsampling format (`avifPixelFormat`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PixelFormat {
    /// No YUV planes (`AVIF_PIXEL_FORMAT_NONE`).
    None,
    /// 4:4:4 full chroma resolution (`AVIF_PIXEL_FORMAT_YUV444`).
    Yuv444,
    /// 4:2:2 horizontal half chroma (`AVIF_PIXEL_FORMAT_YUV422`).
    Yuv422,
    /// 4:2:0 horizontal and vertical half chroma (`AVIF_PIXEL_FORMAT_YUV420`).
    Yuv420,
    /// 4:0:0 monochrome luma only (`AVIF_PIXEL_FORMAT_YUV400`).
    Yuv400,
}

impl PixelFormat {
    fn to_raw(self) -> types::avifPixelFormat {
        match self {
            Self::None => types::AVIF_PIXEL_FORMAT_NONE,
            Self::Yuv444 => types::AVIF_PIXEL_FORMAT_YUV444,
            Self::Yuv422 => types::AVIF_PIXEL_FORMAT_YUV422,
            Self::Yuv420 => types::AVIF_PIXEL_FORMAT_YUV420,
            Self::Yuv400 => types::AVIF_PIXEL_FORMAT_YUV400,
        }
    }

    fn from_raw(raw: types::avifPixelFormat) -> Self {
        match raw {
            types::AVIF_PIXEL_FORMAT_YUV444 => Self::Yuv444,
            types::AVIF_PIXEL_FORMAT_YUV422 => Self::Yuv422,
            types::AVIF_PIXEL_FORMAT_YUV420 => Self::Yuv420,
            types::AVIF_PIXEL_FORMAT_YUV400 => Self::Yuv400,
            _ => Self::None,
        }
    }
}

/// Interleaved RGB or grayscale format (`avifRGBFormat`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RgbFormat {
    /// 3-channel RGB (`AVIF_RGB_FORMAT_RGB`).
    Rgb,
    /// 4-channel RGBA (`AVIF_RGB_FORMAT_RGBA`).
    Rgba,
    /// 4-channel ARGB (`AVIF_RGB_FORMAT_ARGB`).
    Argb,
    /// 3-channel BGR (`AVIF_RGB_FORMAT_BGR`).
    Bgr,
    /// 4-channel BGRA (`AVIF_RGB_FORMAT_BGRA`).
    Bgra,
    /// 4-channel ABGR (`AVIF_RGB_FORMAT_ABGR`).
    Abgr,
    /// Packed 16-bit RGB565 (`AVIF_RGB_FORMAT_RGB_565`, decode only, depth 8).
    Rgb565,
    /// 1-channel gray (`AVIF_RGB_FORMAT_GRAY`).
    Gray,
    /// 2-channel gray + alpha (`AVIF_RGB_FORMAT_GRAYA`).
    GrayAlpha,
    /// 2-channel alpha + gray (`AVIF_RGB_FORMAT_AGRAY`).
    AGray,
}

impl RgbFormat {
    fn to_raw(self) -> types::avifRGBFormat {
        match self {
            Self::Rgb => types::AVIF_RGB_FORMAT_RGB,
            Self::Rgba => types::AVIF_RGB_FORMAT_RGBA,
            Self::Argb => types::AVIF_RGB_FORMAT_ARGB,
            Self::Bgr => types::AVIF_RGB_FORMAT_BGR,
            Self::Bgra => types::AVIF_RGB_FORMAT_BGRA,
            Self::Abgr => types::AVIF_RGB_FORMAT_ABGR,
            Self::Rgb565 => types::AVIF_RGB_FORMAT_RGB_565,
            Self::Gray => types::AVIF_RGB_FORMAT_GRAY,
            Self::GrayAlpha => types::AVIF_RGB_FORMAT_GRAYA,
            Self::AGray => types::AVIF_RGB_FORMAT_AGRAY,
        }
    }

    fn from_raw(raw: types::avifRGBFormat) -> Self {
        match raw {
            types::AVIF_RGB_FORMAT_RGB => Self::Rgb,
            types::AVIF_RGB_FORMAT_RGBA => Self::Rgba,
            types::AVIF_RGB_FORMAT_ARGB => Self::Argb,
            types::AVIF_RGB_FORMAT_BGR => Self::Bgr,
            types::AVIF_RGB_FORMAT_BGRA => Self::Bgra,
            types::AVIF_RGB_FORMAT_ABGR => Self::Abgr,
            types::AVIF_RGB_FORMAT_RGB_565 => Self::Rgb565,
            types::AVIF_RGB_FORMAT_GRAY => Self::Gray,
            types::AVIF_RGB_FORMAT_GRAYA => Self::GrayAlpha,
            types::AVIF_RGB_FORMAT_AGRAY => Self::AGray,
            _ => Self::Rgba,
        }
    }

    /// Number of channels per pixel.
    #[must_use]
    pub fn channel_count(self) -> u32 {
        // SAFETY: `to_raw` always yields a valid `avifRGBFormat` enum value.
        unsafe { avif::avifRGBFormatChannelCount(self.to_raw()) }
    }

    /// Whether this format carries an alpha channel.
    #[must_use]
    pub fn has_alpha(self) -> bool {
        // SAFETY: `to_raw` always yields a valid `avifRGBFormat` enum value.
        unsafe { avif::avifRGBFormatHasAlpha(self.to_raw()) != 0 }
    }

    /// Whether this format is a grayscale format.
    #[must_use]
    pub fn is_gray(self) -> bool {
        // SAFETY: `to_raw` always yields a valid `avifRGBFormat` enum value.
        unsafe { avif::avifRGBFormatIsGray(self.to_raw()) != 0 }
    }

    /// Bytes per pixel for a given bit depth (`8`, `10`, `12`, or `16`).
    #[must_use]
    pub fn pixel_size(self, depth: u32) -> u32 {
        if self == Self::Rgb565 {
            2
        } else {
            self.channel_count() * if depth > 8 { 2 } else { 1 }
        }
    }
}

/// YUV sample range (`avifRange`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum YuvRange {
    /// Limited/studio range (`AVIF_RANGE_LIMITED`).
    Limited,
    /// Full range (`AVIF_RANGE_FULL`).
    Full,
}

impl YuvRange {
    fn to_raw(self) -> types::avifRange {
        match self {
            Self::Limited => types::AVIF_RANGE_LIMITED,
            Self::Full => types::AVIF_RANGE_FULL,
        }
    }

    fn from_raw(raw: types::avifRange) -> Self {
        match raw {
            types::AVIF_RANGE_LIMITED => Self::Limited,
            _ => Self::Full,
        }
    }
}

/// Chroma sample siting (`avifChromaSamplePosition`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChromaSamplePosition {
    /// Unknown (`AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN`).
    Unknown,
    /// Vertical / MPEG-2 (`AVIF_CHROMA_SAMPLE_POSITION_VERTICAL`).
    Vertical,
    /// Colocated (`AVIF_CHROMA_SAMPLE_POSITION_COLOCATED`).
    Colocated,
    /// Reserved (`AVIF_CHROMA_SAMPLE_POSITION_RESERVED`).
    Reserved,
}

impl ChromaSamplePosition {
    fn to_raw(self) -> types::avifChromaSamplePosition {
        match self {
            Self::Unknown => types::AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN,
            Self::Vertical => types::AVIF_CHROMA_SAMPLE_POSITION_VERTICAL,
            Self::Colocated => types::AVIF_CHROMA_SAMPLE_POSITION_COLOCATED,
            Self::Reserved => types::AVIF_CHROMA_SAMPLE_POSITION_RESERVED,
        }
    }

    fn from_raw(raw: types::avifChromaSamplePosition) -> Self {
        match raw {
            types::AVIF_CHROMA_SAMPLE_POSITION_VERTICAL => Self::Vertical,
            types::AVIF_CHROMA_SAMPLE_POSITION_COLOCATED => Self::Colocated,
            types::AVIF_CHROMA_SAMPLE_POSITION_RESERVED => Self::Reserved,
            _ => Self::Unknown,
        }
    }
}

/// Chroma upsampling filter for YUV-to-RGB conversion (`avifChromaUpsampling`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChromaUpsampling {
    /// `AVIF_CHROMA_UPSAMPLING_AUTOMATIC`
    Automatic,
    /// `AVIF_CHROMA_UPSAMPLING_FASTEST`
    Fastest,
    /// `AVIF_CHROMA_UPSAMPLING_BEST_QUALITY`
    BestQuality,
    /// `AVIF_CHROMA_UPSAMPLING_NEAREST`
    Nearest,
    /// `AVIF_CHROMA_UPSAMPLING_BILINEAR`
    Bilinear,
}

impl ChromaUpsampling {
    fn to_raw(self) -> types::avifChromaUpsampling {
        match self {
            Self::Automatic => types::AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
            Self::Fastest => types::AVIF_CHROMA_UPSAMPLING_FASTEST,
            Self::BestQuality => types::AVIF_CHROMA_UPSAMPLING_BEST_QUALITY,
            Self::Nearest => types::AVIF_CHROMA_UPSAMPLING_NEAREST,
            Self::Bilinear => types::AVIF_CHROMA_UPSAMPLING_BILINEAR,
        }
    }

    fn from_raw(raw: types::avifChromaUpsampling) -> Self {
        match raw {
            types::AVIF_CHROMA_UPSAMPLING_FASTEST => Self::Fastest,
            types::AVIF_CHROMA_UPSAMPLING_BEST_QUALITY => Self::BestQuality,
            types::AVIF_CHROMA_UPSAMPLING_NEAREST => Self::Nearest,
            types::AVIF_CHROMA_UPSAMPLING_BILINEAR => Self::Bilinear,
            _ => Self::Automatic,
        }
    }
}

/// Chroma downsampling filter for RGB-to-YUV conversion (`avifChromaDownsampling`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChromaDownsampling {
    /// `AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC`
    Automatic,
    /// `AVIF_CHROMA_DOWNSAMPLING_FASTEST`
    Fastest,
    /// `AVIF_CHROMA_DOWNSAMPLING_BEST_QUALITY`
    BestQuality,
    /// `AVIF_CHROMA_DOWNSAMPLING_AVERAGE`
    Average,
    /// `AVIF_CHROMA_DOWNSAMPLING_SHARP_YUV`
    SharpYuv,
}

impl ChromaDownsampling {
    fn to_raw(self) -> types::avifChromaDownsampling {
        match self {
            Self::Automatic => types::AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
            Self::Fastest => types::AVIF_CHROMA_DOWNSAMPLING_FASTEST,
            Self::BestQuality => types::AVIF_CHROMA_DOWNSAMPLING_BEST_QUALITY,
            Self::Average => types::AVIF_CHROMA_DOWNSAMPLING_AVERAGE,
            Self::SharpYuv => types::AVIF_CHROMA_DOWNSAMPLING_SHARP_YUV,
        }
    }

    fn from_raw(raw: types::avifChromaDownsampling) -> Self {
        match raw {
            types::AVIF_CHROMA_DOWNSAMPLING_FASTEST => Self::Fastest,
            types::AVIF_CHROMA_DOWNSAMPLING_BEST_QUALITY => Self::BestQuality,
            types::AVIF_CHROMA_DOWNSAMPLING_AVERAGE => Self::Average,
            types::AVIF_CHROMA_DOWNSAMPLING_SHARP_YUV => Self::SharpYuv,
            _ => Self::Automatic,
        }
    }
}

/// Underlying AV1/AV2 codec selection (`avifCodecChoice`).
///
/// This crate contains libaom and dav1d. The other names exist because
/// libavif defines them; selecting one reports [`ErrorCode::NoCodecAvailable`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CodecChoice {
    /// Automatic selection (`AVIF_CODEC_CHOICE_AUTO`).
    #[default]
    Auto,
    /// libaom encoder and decoder (`AVIF_CODEC_CHOICE_AOM`).
    Aom,
    /// dav1d decoder (`AVIF_CODEC_CHOICE_DAV1D`).
    Dav1d,
    /// libgav1 decoder (`AVIF_CODEC_CHOICE_LIBGAV1`).
    Libgav1,
    /// rav1e encoder (`AVIF_CODEC_CHOICE_RAV1E`).
    Rav1e,
    /// SVT-AV1 encoder (`AVIF_CODEC_CHOICE_SVT`).
    Svt,
    /// Experimental AVM/AV2 codec (`AVIF_CODEC_CHOICE_AVM`).
    Avm,
}

impl CodecChoice {
    fn to_raw(self) -> types::avifCodecChoice {
        match self {
            Self::Auto => types::AVIF_CODEC_CHOICE_AUTO,
            Self::Aom => types::AVIF_CODEC_CHOICE_AOM,
            Self::Dav1d => types::AVIF_CODEC_CHOICE_DAV1D,
            Self::Libgav1 => types::AVIF_CODEC_CHOICE_LIBGAV1,
            Self::Rav1e => types::AVIF_CODEC_CHOICE_RAV1E,
            Self::Svt => types::AVIF_CODEC_CHOICE_SVT,
            Self::Avm => types::AVIF_CODEC_CHOICE_AVM,
        }
    }

    fn from_raw(raw: types::avifCodecChoice) -> Self {
        match raw {
            types::AVIF_CODEC_CHOICE_AOM => Self::Aom,
            types::AVIF_CODEC_CHOICE_DAV1D => Self::Dav1d,
            types::AVIF_CODEC_CHOICE_LIBGAV1 => Self::Libgav1,
            types::AVIF_CODEC_CHOICE_RAV1E => Self::Rav1e,
            types::AVIF_CODEC_CHOICE_SVT => Self::Svt,
            types::AVIF_CODEC_CHOICE_AVM => Self::Avm,
            _ => Self::Auto,
        }
    }

    /// Return the codec name if available for decoding.
    #[must_use]
    pub fn decode_name(self) -> Option<&'static str> {
        // SAFETY: `avifCodecName` returns either null or a pointer to a static
        // NUL-terminated ASCII string.
        let ptr = unsafe { avif::avifCodecName(self.to_raw(), types::AVIF_CODEC_FLAG_CAN_DECODE) };
        if ptr.is_null() {
            None
        } else {
            // SAFETY: `ptr` is non-null and points to a static NUL-terminated string.
            unsafe { CStr::from_ptr(ptr) }.to_str().ok()
        }
    }

    /// Return the codec name if available for encoding.
    #[must_use]
    pub fn encode_name(self) -> Option<&'static str> {
        // SAFETY: `avifCodecName` returns either null or a pointer to a static
        // NUL-terminated ASCII string.
        let ptr = unsafe { avif::avifCodecName(self.to_raw(), types::AVIF_CODEC_FLAG_CAN_ENCODE) };
        if ptr.is_null() {
            None
        } else {
            // SAFETY: `ptr` is non-null and points to a static NUL-terminated string.
            unsafe { CStr::from_ptr(ptr) }.to_str().ok()
        }
    }
}

/// Source selection for multi-item/track AVIF files (`avifDecoderSource`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DecoderSource {
    /// Automatic selection based on major brand (`AVIF_DECODER_SOURCE_AUTO`).
    #[default]
    Auto,
    /// Primary item and auxiliary alpha item (`AVIF_DECODER_SOURCE_PRIMARY_ITEM`).
    PrimaryItem,
    /// Sequence tracks in `moov` (`AVIF_DECODER_SOURCE_TRACKS`).
    Tracks,
}

impl DecoderSource {
    fn to_raw(self) -> types::avifDecoderSource {
        match self {
            Self::Auto => types::AVIF_DECODER_SOURCE_AUTO,
            Self::PrimaryItem => types::AVIF_DECODER_SOURCE_PRIMARY_ITEM,
            Self::Tracks => types::AVIF_DECODER_SOURCE_TRACKS,
        }
    }
}

/// Progressive decoding availability state (`avifProgressiveState`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProgressiveState {
    /// Progressive decoding is not available (`AVIF_PROGRESSIVE_STATE_UNAVAILABLE`).
    Unavailable,
    /// Progressive layers exist but `allow_progressive` is false (`AVIF_PROGRESSIVE_STATE_AVAILABLE`).
    Available,
    /// Progressive decoding is active (`AVIF_PROGRESSIVE_STATE_ACTIVE`).
    Active,
}

impl ProgressiveState {
    fn from_raw(raw: types::avifProgressiveState) -> Self {
        match raw {
            types::AVIF_PROGRESSIVE_STATE_AVAILABLE => Self::Available,
            types::AVIF_PROGRESSIVE_STATE_ACTIVE => Self::Active,
            _ => Self::Unavailable,
        }
    }
}

/// Image plane selection mask (`avifPlanesFlags`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Planes(u32);

impl Planes {
    /// YUV color planes (`AVIF_PLANES_YUV`).
    pub const YUV: Self = Self(types::AVIF_PLANES_YUV);
    /// Alpha plane (`AVIF_PLANES_A`).
    pub const ALPHA: Self = Self(types::AVIF_PLANES_A);
    /// All planes (`AVIF_PLANES_ALL`).
    pub const ALL: Self = Self(types::AVIF_PLANES_ALL);

    /// Raw `avifPlanesFlags` bitmask.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }
}

impl BitOr for Planes {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for Planes {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

/// Channel index for accessing individual image planes (`avifChannelIndex`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    /// Luma plane (`AVIF_CHAN_Y`).
    Y,
    /// Chroma U / Cb plane (`AVIF_CHAN_U`).
    U,
    /// Chroma V / Cr plane (`AVIF_CHAN_V`).
    V,
    /// Alpha plane (`AVIF_CHAN_A`).
    A,
}

impl Channel {
    fn to_raw(self) -> c_int {
        match self {
            Self::Y => types::AVIF_CHAN_Y as c_int,
            Self::U => types::AVIF_CHAN_U as c_int,
            Self::V => types::AVIF_CHAN_V as c_int,
            Self::A => types::AVIF_CHAN_A as c_int,
        }
    }
}

/// Strictness bitflags for decoding (`avifStrictFlags`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StrictFlags(u32);

impl StrictFlags {
    /// Disable all strict checks (`AVIF_STRICT_DISABLED`).
    pub const DISABLED: Self = Self(types::AVIF_STRICT_DISABLED);
    /// Require `pixi` property (`AVIF_STRICT_PIXI_REQUIRED`).
    pub const PIXI_REQUIRED: Self = Self(types::AVIF_STRICT_PIXI_REQUIRED);
    /// Require valid `clap` box (`AVIF_STRICT_CLAP_VALID`).
    pub const CLAP_VALID: Self = Self(types::AVIF_STRICT_CLAP_VALID);
    /// Require `ispe` property on alpha auxiliary items (`AVIF_STRICT_ALPHA_ISPE_REQUIRED`).
    pub const ALPHA_ISPE_REQUIRED: Self = Self(types::AVIF_STRICT_ALPHA_ISPE_REQUIRED);
    /// All strict checks enabled (`AVIF_STRICT_ENABLED`, decoder default).
    pub const ENABLED: Self = Self(types::AVIF_STRICT_ENABLED);

    /// Construct from raw `avifStrictFlags` bits.
    #[must_use]
    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Raw `avifStrictFlags` bitmask.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }
}

impl BitOr for StrictFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for StrictFlags {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

/// Flags passed to [`Encoder::add_image`] (`avifAddImageFlags`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AddImageFlags(u32);

impl AddImageFlags {
    /// No special flags (`AVIF_ADD_IMAGE_FLAG_NONE`).
    pub const NONE: Self = Self(types::AVIF_ADD_IMAGE_FLAG_NONE);
    /// Force this frame to be a keyframe (`AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME`).
    pub const FORCE_KEYFRAME: Self = Self(types::AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME);
    /// Single still image (`AVIF_ADD_IMAGE_FLAG_SINGLE`).
    pub const SINGLE: Self = Self(types::AVIF_ADD_IMAGE_FLAG_SINGLE);

    /// Raw `avifAddImageFlags` bitmask.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }
}

impl BitOr for AddImageFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

/// Transform presence bitflags on an [`Image`] (`avifTransformFlags`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TransformFlags(u32);

impl TransformFlags {
    /// No transformations (`AVIF_TRANSFORM_NONE`).
    pub const NONE: Self = Self(types::AVIF_TRANSFORM_NONE);
    /// Pixel aspect ratio (`AVIF_TRANSFORM_PASP`).
    pub const PASP: Self = Self(types::AVIF_TRANSFORM_PASP);
    /// Clean aperture crop (`AVIF_TRANSFORM_CLAP`).
    pub const CLAP: Self = Self(types::AVIF_TRANSFORM_CLAP);
    /// Rotation (`AVIF_TRANSFORM_IROT`).
    pub const IROT: Self = Self(types::AVIF_TRANSFORM_IROT);
    /// Mirroring (`AVIF_TRANSFORM_IMIR`).
    pub const IMIR: Self = Self(types::AVIF_TRANSFORM_IMIR);

    /// Raw `avifTransformFlags` bitmask.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Test whether all bits in `other` are set.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
}

/// CICP color primaries code (`avifColorPrimaries`, ITU-T H.273).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ColorPrimaries(pub u16);

impl ColorPrimaries {
    /// Unknown / sentinel (`0`).
    pub const UNKNOWN: Self = Self(0);
    /// ITU-R BT.709 / sRGB (`1`).
    pub const BT709: Self = Self(1);
    /// sRGB alias for BT.709 (`1`).
    pub const SRGB: Self = Self(1);
    /// Unspecified (`2`).
    pub const UNSPECIFIED: Self = Self(2);
    /// ITU-R BT.470M (`4`).
    pub const BT470M: Self = Self(4);
    /// ITU-R BT.470BG (`5`).
    pub const BT470BG: Self = Self(5);
    /// ITU-R BT.601 (`6`).
    pub const BT601: Self = Self(6);
    /// SMPTE 240M (`7`).
    pub const SMPTE240: Self = Self(7);
    /// Generic film (`8`).
    pub const GENERIC_FILM: Self = Self(8);
    /// ITU-R BT.2020 / BT.2100 (`9`).
    pub const BT2020: Self = Self(9);
    /// CIE 1931 XYZ (`10`).
    pub const XYZ: Self = Self(10);
    /// SMPTE RP 431-2 (`11`).
    pub const SMPTE431: Self = Self(11);
    /// SMPTE EG 432-1 / Display P3 (`12`).
    pub const DCI_P3: Self = Self(12);
    /// EBU Tech. 3213-E (`22`).
    pub const EBU3213: Self = Self(22);
}

/// CICP transfer characteristics code (`avifTransferCharacteristics`, ITU-T H.273).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TransferCharacteristics(pub u16);

impl TransferCharacteristics {
    /// Unknown / sentinel (`0`).
    pub const UNKNOWN: Self = Self(0);
    /// ITU-R BT.709 (`1`).
    pub const BT709: Self = Self(1);
    /// Unspecified (`2`).
    pub const UNSPECIFIED: Self = Self(2);
    /// ITU-R BT.470M / gamma 2.2 (`4`).
    pub const BT470M: Self = Self(4);
    /// ITU-R BT.470BG / gamma 2.8 (`5`).
    pub const BT470BG: Self = Self(5);
    /// ITU-R BT.601 (`6`).
    pub const BT601: Self = Self(6);
    /// SMPTE 240M (`7`).
    pub const SMPTE240: Self = Self(7);
    /// Linear light (`8`).
    pub const LINEAR: Self = Self(8);
    /// Logarithmic 100:1 (`9`).
    pub const LOG100: Self = Self(9);
    /// Logarithmic 100*sqrt(10):1 (`10`).
    pub const LOG100_SQRT10: Self = Self(10);
    /// IEC 61966-2-4 (`11`).
    pub const IEC61966: Self = Self(11);
    /// ITU-R BT.1361 (`12`).
    pub const BT1361: Self = Self(12);
    /// sRGB / IEC 61966-2-1 (`13`).
    pub const SRGB: Self = Self(13);
    /// ITU-R BT.2020 10-bit (`14`).
    pub const BT2020_10BIT: Self = Self(14);
    /// ITU-R BT.2020 12-bit (`15`).
    pub const BT2020_12BIT: Self = Self(15);
    /// Perceptual Quantizer / SMPTE ST 2084 (`16`).
    pub const PQ: Self = Self(16);
    /// SMPTE ST 428 (`17`).
    pub const SMPTE428: Self = Self(17);
    /// Hybrid Log-Gamma / ARIB STD-B67 (`18`).
    pub const HLG: Self = Self(18);
}

/// CICP matrix coefficients code (`avifMatrixCoefficients`, ITU-T H.273).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MatrixCoefficients(pub u16);

impl MatrixCoefficients {
    /// Identity / RGB (`0`).
    pub const IDENTITY: Self = Self(0);
    /// ITU-R BT.709 (`1`).
    pub const BT709: Self = Self(1);
    /// Unspecified (`2`).
    pub const UNSPECIFIED: Self = Self(2);
    /// FCC (`4`).
    pub const FCC: Self = Self(4);
    /// ITU-R BT.470BG (`5`).
    pub const BT470BG: Self = Self(5);
    /// ITU-R BT.601 (`6`).
    pub const BT601: Self = Self(6);
    /// SMPTE 240M (`7`).
    pub const SMPTE240: Self = Self(7);
    /// YCgCo (`8`).
    pub const YCGCO: Self = Self(8);
    /// ITU-R BT.2020 non-constant luminance (`9`).
    pub const BT2020_NCL: Self = Self(9);
    /// ITU-R BT.2020 constant luminance (`10`).
    pub const BT2020_CL: Self = Self(10);
    /// SMPTE ST 2085 (`11`).
    pub const SMPTE2085: Self = Self(11);
    /// Chroma-derived non-constant luminance (`12`).
    pub const CHROMA_DERIVED_NCL: Self = Self(12);
    /// Chroma-derived constant luminance (`13`).
    pub const CHROMA_DERIVED_CL: Self = Self(13);
    /// ICtCp (`14`).
    pub const ICTCP: Self = Self(14);
    /// YCgCo-Re (`16`).
    pub const YCGCO_RE: Self = Self(16);
    /// YCgCo-Ro (`17`).
    pub const YCGCO_RO: Self = Self(17);
}

/// Combined CICP color properties (`colorPrimaries`, `transferCharacteristics`,
/// `matrixCoefficients`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cicp {
    /// Color primaries.
    pub color_primaries: ColorPrimaries,
    /// Transfer characteristics.
    pub transfer_characteristics: TransferCharacteristics,
    /// Matrix coefficients.
    pub matrix_coefficients: MatrixCoefficients,
}

impl Cicp {
    /// Unspecified CICP (`2 / 2 / 2`).
    pub const UNSPECIFIED: Self = Self {
        color_primaries: ColorPrimaries::UNSPECIFIED,
        transfer_characteristics: TransferCharacteristics::UNSPECIFIED,
        matrix_coefficients: MatrixCoefficients::UNSPECIFIED,
    };

    /// sRGB with BT.601 matrix (`1 / 13 / 6`), matching libavif and Ferrisma conventions.
    pub const SRGB: Self = Self {
        color_primaries: ColorPrimaries::BT709,
        transfer_characteristics: TransferCharacteristics::SRGB,
        matrix_coefficients: MatrixCoefficients::BT601,
    };

    /// Display P3 with sRGB transfer and BT.709 matrix (`12 / 13 / 1`).
    pub const DISPLAY_P3: Self = Self {
        color_primaries: ColorPrimaries::DCI_P3,
        transfer_characteristics: TransferCharacteristics::SRGB,
        matrix_coefficients: MatrixCoefficients::BT709,
    };

    /// BT.2020 PQ (`9 / 16 / 9`).
    pub const BT2020_PQ: Self = Self {
        color_primaries: ColorPrimaries::BT2020,
        transfer_characteristics: TransferCharacteristics::PQ,
        matrix_coefficients: MatrixCoefficients::BT2020_NCL,
    };
}

/// Content Light Level Information (`avifContentLightLevelInformationBox`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ContentLightLevelInfo {
    /// Maximum content light level in cd/m^2 (`maxCLL`).
    pub max_cll: u16,
    /// Maximum frame-average light level in cd/m^2 (`maxPALL`).
    pub max_pall: u16,
}

/// Read/write OBU size statistics (`avifIOStats`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct IoStats {
    /// Size in bytes of the color AV1 OBU data.
    pub color_obu_size: usize,
    /// Size in bytes of the alpha AV1 OBU data.
    pub alpha_obu_size: usize,
}

/// Sequence frame timing information (`avifImageTiming`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImageTiming {
    /// Media timescale in Hz.
    pub timescale: u64,
    /// Presentation timestamp in seconds.
    pub pts: f64,
    /// Presentation timestamp in timescale units.
    pub pts_in_timescales: u64,
    /// Frame duration in seconds.
    pub duration: f64,
    /// Frame duration in timescale units.
    pub duration_in_timescales: u64,
}

/// Byte extent required to decode a frame (`avifExtent`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Extent {
    /// Starting byte offset in the input stream.
    pub offset: u64,
    /// Length in bytes (`0` means no further I/O reads are expected).
    pub size: usize,
}

// ---------------------------------------------------------------------------
// RwData

/// Owned raw byte buffer managed by libavif's allocator (`avifRWData`).
///
/// Freed automatically via `avifRWDataFree` on [`Drop`].
pub struct RwData {
    raw: types::avifRWData,
}

// SAFETY: `RwData` uniquely owns a heap byte buffer allocated via `avifAlloc`
// with no thread-affine state or interior mutability.
unsafe impl Send for RwData {}
// SAFETY: Sharing `&RwData` only exposes immutable byte slices.
unsafe impl Sync for RwData {}

impl Default for RwData {
    fn default() -> Self {
        Self::new()
    }
}

impl RwData {
    /// Create an empty `RwData` without allocating.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            raw: types::avifRWData {
                data: ptr::null_mut(),
                size: 0,
            },
        }
    }

    /// Allocate a new `RwData` copied from `bytes`.
    pub fn from_slice(bytes: &[u8]) -> Result<Self> {
        let mut out = Self::new();
        out.set(bytes)?;
        Ok(out)
    }

    /// Replace the buffer contents with a copy of `bytes`.
    pub fn set(&mut self, bytes: &[u8]) -> Result<()> {
        // SAFETY: `self.raw` is a valid `avifRWData`; `bytes.as_ptr()` is valid
        // for `bytes.len()` bytes (when `bytes.is_empty()`, `avifRWDataSet`
        // frees the buffer without reading `data`).
        let result = unsafe { rawdata::avifRWDataSet(&raw mut self.raw, bytes.as_ptr(), bytes.len()) };
        check_result(result)
    }

    /// Free the buffer and reset its length to `0`.
    pub fn clear(&mut self) {
        // SAFETY: `self.raw` is a valid `avifRWData`; `avifRWDataFree` accepts
        // empty buffers and resets `data` to null and `size` to 0.
        unsafe { rawdata::avifRWDataFree(&raw mut self.raw) };
    }

    /// Resize the buffer to `new_size`, filling any newly added bytes with
    /// `fill` so uninitialized memory is never exposed.
    pub fn resize(&mut self, new_size: usize, fill: u8) -> Result<()> {
        let old_size = self.raw.size;
        // SAFETY: `self.raw` is a valid `avifRWData`. On OOM `avifRWDataRealloc`
        // leaves `self.raw` unchanged.
        let result = unsafe { rawdata::avifRWDataRealloc(&raw mut self.raw, new_size) };
        check_result(result)?;
        if new_size > old_size && !self.raw.data.is_null() {
            // SAFETY: `avifRWDataRealloc` succeeded with `new_size > old_size`,
            // so `self.raw.data` points to `new_size` writable bytes.
            unsafe {
                ptr::write_bytes(self.raw.data.add(old_size), fill, new_size - old_size);
            }
        }
        Ok(())
    }

    /// View the owned bytes as a slice.
    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        if self.raw.size == 0 || self.raw.data.is_null() {
            &[]
        } else {
            // SAFETY: `self.raw.data` is non-null and initialized for
            // `self.raw.size` bytes by `avifRWDataSet`, `resize`, or libavif's
            // encoder output.
            unsafe { slice::from_raw_parts(self.raw.data, self.raw.size) }
        }
    }

    /// View the owned bytes as a mutable slice.
    #[must_use]
    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        if self.raw.size == 0 || self.raw.data.is_null() {
            &mut []
        } else {
            // SAFETY: `self` has exclusive access and `self.raw.data` is
            // non-null and initialized for `self.raw.size` bytes.
            unsafe { slice::from_raw_parts_mut(self.raw.data, self.raw.size) }
        }
    }

    /// Length of the buffer in bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.raw.size
    }

    /// Returns `true` if the buffer contains zero bytes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.raw.size == 0
    }

    /// Copy the buffer into a Rust `Vec<u8>`.
    #[must_use]
    pub fn to_vec(&self) -> Vec<u8> {
        self.as_slice().to_vec()
    }
}

impl Deref for RwData {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

impl AsRef<[u8]> for RwData {
    fn as_ref(&self) -> &[u8] {
        self.as_slice()
    }
}

impl AsMut<[u8]> for RwData {
    fn as_mut(&mut self) -> &mut [u8] {
        self.as_mut_slice()
    }
}

impl fmt::Debug for RwData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RwData")
            .field("len", &self.len())
            .finish_non_exhaustive()
    }
}

impl Drop for RwData {
    fn drop(&mut self) {
        // SAFETY: `self.raw` is zero-initialized or allocated via libavif's
        // allocator; `avifRWDataFree` frees it at most once.
        unsafe { rawdata::avifRWDataFree(&raw mut self.raw) };
    }
}

// ---------------------------------------------------------------------------
// Image & ImageRef

/// Borrowed immutable view of an `avifImage`, such as the decoder's current
/// frame returned by [`Decoder::image`].
///
/// The lifetime `'a` binds this view to its owner (`&'a Decoder` or
/// `&'a Image`), preventing mutation or destruction of the underlying
/// `avifImage` while the view is live.
#[derive(Clone, Copy)]
pub struct ImageRef<'a> {
    raw: NonNull<types::avifImage>,
    _owner: PhantomData<&'a types::avifImage>,
}

impl<'a> ImageRef<'a> {
    /// Construct a borrowed view from a valid live `avifImage` pointer.
    ///
    /// # Safety
    /// `raw` must remain valid and unmodified for the entire lifetime `'a`.
    unsafe fn from_raw(raw: NonNull<types::avifImage>) -> Self {
        Self {
            raw,
            _owner: PhantomData,
        }
    }

    fn as_raw(&self) -> &types::avifImage {
        // SAFETY: `self.raw` is valid for `'a` by construction invariant.
        unsafe { self.raw.as_ref() }
    }

    /// Image width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.as_raw().width
    }

    /// Image height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.as_raw().height
    }

    /// Bit depth per channel (typically `8`, `10`, or `12`).
    #[must_use]
    pub fn depth(&self) -> u32 {
        self.as_raw().depth
    }

    /// Whether planes store `u16` samples (`depth > 8`).
    #[must_use]
    pub fn uses_u16(&self) -> bool {
        self.depth() > 8
    }

    /// YUV pixel format.
    #[must_use]
    pub fn yuv_format(&self) -> PixelFormat {
        PixelFormat::from_raw(self.as_raw().yuvFormat)
    }

    /// YUV sample range (limited or full).
    #[must_use]
    pub fn yuv_range(&self) -> YuvRange {
        YuvRange::from_raw(self.as_raw().yuvRange)
    }

    /// Chroma sample position.
    #[must_use]
    pub fn chroma_sample_position(&self) -> ChromaSamplePosition {
        ChromaSamplePosition::from_raw(self.as_raw().yuvChromaSamplePosition)
    }

    /// Combined CICP color properties.
    #[must_use]
    pub fn cicp(&self) -> Cicp {
        let raw = self.as_raw();
        Cicp {
            color_primaries: ColorPrimaries(raw.colorPrimaries),
            transfer_characteristics: TransferCharacteristics(raw.transferCharacteristics),
            matrix_coefficients: MatrixCoefficients(raw.matrixCoefficients),
        }
    }

    /// Whether the alpha plane is present.
    #[must_use]
    pub fn has_alpha_plane(&self) -> bool {
        !self.as_raw().alphaPlane.is_null()
    }

    /// Whether color samples are premultiplied by alpha.
    #[must_use]
    pub fn alpha_premultiplied(&self) -> bool {
        self.as_raw().alphaPremultiplied != 0
    }

    /// Returns `true` if the image has no alpha plane or all alpha samples are
    /// fully opaque.
    #[must_use]
    pub fn is_opaque(&self) -> bool {
        let raw = self.as_raw();
        if raw.alphaPlane.is_null() {
            return true;
        }
        if raw.width == 0 || raw.height == 0 || raw.depth == 0 || raw.depth > 16 {
            return true;
        }
        // SAFETY: `self.raw` is a valid `avifImage` with valid depth and alpha plane.
        unsafe { avif::avifImageIsOpaque(self.raw.as_ptr()) != 0 }
    }

    /// Content Light Level Information (`clli`).
    #[must_use]
    pub fn clli(&self) -> ContentLightLevelInfo {
        let clli = self.as_raw().clli;
        ContentLightLevelInfo {
            max_cll: clli.maxCLL,
            max_pall: clli.maxPALL,
        }
    }

    /// Active transformation flags (`pasp`, `clap`, `irot`, `imir`).
    #[must_use]
    pub fn transform_flags(&self) -> TransformFlags {
        TransformFlags(self.as_raw().transformFlags)
    }

    /// Anticlockwise rotation in quarter turns (`0..=3`), if `IROT` is set.
    #[must_use]
    pub fn rotation(&self) -> Option<u8> {
        let raw = self.as_raw();
        if (raw.transformFlags & types::AVIF_TRANSFORM_IROT) != 0 {
            Some(raw.irot.angle)
        } else {
            None
        }
    }

    /// Mirror axis (`0` top-bottom, `1` left-right), if `IMIR` is set.
    #[must_use]
    pub fn mirror(&self) -> Option<u8> {
        let raw = self.as_raw();
        if (raw.transformFlags & types::AVIF_TRANSFORM_IMIR) != 0 {
            Some(raw.imir.axis)
        } else {
            None
        }
    }

    /// Embedded ICC profile bytes, if present and non-empty.
    #[must_use]
    pub fn icc_profile(&self) -> Option<&'a [u8]> {
        rwdata_as_opt_slice(&self.as_raw().icc)
    }

    /// Embedded EXIF metadata bytes, if present and non-empty.
    #[must_use]
    pub fn exif(&self) -> Option<&'a [u8]> {
        rwdata_as_opt_slice(&self.as_raw().exif)
    }

    /// Embedded XMP metadata bytes, if present and non-empty.
    #[must_use]
    pub fn xmp(&self) -> Option<&'a [u8]> {
        rwdata_as_opt_slice(&self.as_raw().xmp)
    }

    /// Width in samples of `channel` (`0` if the plane is absent).
    #[must_use]
    pub fn plane_width(&self, channel: Channel) -> u32 {
        // SAFETY: `self.raw` is a valid `avifImage`; `channel.to_raw()` is in `0..=3`.
        unsafe { avif::avifImagePlaneWidth(self.raw.as_ptr(), channel.to_raw()) }
    }

    /// Height in rows of `channel` (`0` if the plane is absent).
    #[must_use]
    pub fn plane_height(&self, channel: Channel) -> u32 {
        // SAFETY: `self.raw` is a valid `avifImage`; `channel.to_raw()` is in `0..=3`.
        unsafe { avif::avifImagePlaneHeight(self.raw.as_ptr(), channel.to_raw()) }
    }

    /// Byte stride between consecutive rows of `channel`.
    #[must_use]
    pub fn plane_row_bytes(&self, channel: Channel) -> u32 {
        // SAFETY: `self.raw` is a valid `avifImage`; `channel.to_raw()` is in `0..=3`.
        unsafe { avif::avifImagePlaneRowBytes(self.raw.as_ptr(), channel.to_raw()) }
    }

    /// Borrow one active row of an 8-bit plane (`depth <= 8`).
    ///
    /// Returns `None` if `depth > 8`, the plane is absent, or `y` is out of range.
    #[must_use]
    pub fn plane_row_u8(&self, channel: Channel, y: u32) -> Option<&'a [u8]> {
        if self.uses_u16() {
            return None;
        }
        let width = self.plane_width(channel) as usize;
        let height = self.plane_height(channel);
        let row_bytes = self.plane_row_bytes(channel) as usize;
        if width == 0 || y >= height || row_bytes < width {
            return None;
        }
        // SAFETY: `self.raw` is a valid `avifImage`; `channel.to_raw()` is in `0..=3`.
        let base = unsafe { avif::avifImagePlane(self.raw.as_ptr(), channel.to_raw()) };
        if base.is_null() {
            return None;
        }
        let offset = (y as usize).checked_mul(row_bytes)?;
        // SAFETY: `y < height`, `row_bytes >= width`, and `base` points to a
        // valid plane of `height` rows with stride `row_bytes` owned for `'a`.
        Some(unsafe { slice::from_raw_parts(base.add(offset), width) })
    }

    /// Borrow one active row of a high-bit-depth plane (`depth > 8`).
    ///
    /// Returns `None` if `depth <= 8`, the plane is absent, `y` is out of
    /// range, or the row pointer is not 2-byte aligned.
    #[must_use]
    pub fn plane_row_u16(&self, channel: Channel, y: u32) -> Option<&'a [u16]> {
        if !self.uses_u16() {
            return None;
        }
        let width = self.plane_width(channel) as usize;
        let height = self.plane_height(channel);
        let row_bytes = self.plane_row_bytes(channel) as usize;
        let active_bytes = width.checked_mul(2)?;
        if width == 0 || y >= height || row_bytes < active_bytes {
            return None;
        }
        // SAFETY: `self.raw` is a valid `avifImage`; `channel.to_raw()` is in `0..=3`.
        let base = unsafe { avif::avifImagePlane(self.raw.as_ptr(), channel.to_raw()) };
        if base.is_null() {
            return None;
        }
        let offset = (y as usize).checked_mul(row_bytes)?;
        // SAFETY: `offset` lies within the plane allocation (`y < height`).
        let row_ptr = unsafe { base.add(offset) };
        if !(row_ptr as usize).is_multiple_of(align_of::<u16>()) {
            return None;
        }
        // SAFETY: `row_ptr` is 2-byte aligned and points to `width` valid
        // `u16` samples for lifetime `'a`.
        Some(unsafe { slice::from_raw_parts(row_ptr.cast::<u16>(), width) })
    }

    /// Perform a deep copy into a newly owned [`Image`] (including metadata,
    /// selected planes, and any gain map).
    pub fn to_owned_image(&self, planes: Planes) -> Result<Image> {
        let dst = Image::new_empty()?;
        // SAFETY: Both `dst.raw` and `self.raw` are distinct valid `avifImage`
        // pointers. `avifImageCopy` performs a deep copy owned by `dst`.
        let result = unsafe { avif::avifImageCopy(dst.raw.as_ptr(), self.raw.as_ptr(), planes.bits()) };
        check_result(result)?;
        Ok(dst)
    }

    /// Convert this YUV(A) image into a mutable [`RgbImage`].
    ///
    /// `rgb` must have matching dimensions (`width` and `height`) and a
    /// mutable pixel buffer (either owned or mutably borrowed).
    pub fn to_rgb(&self, rgb: &mut RgbImage<'_>) -> Result<()> {
        if rgb.width() != self.width() || rgb.height() != self.height() {
            return Err(Error::invalid_argument(format!(
                "RGB image dimensions ({}x{}) do not match YUV image ({}x{})",
                rgb.width(),
                rgb.height(),
                self.width(),
                self.height(),
            )));
        }
        rgb.with_raw_mut(|raw_rgb| {
            // SAFETY: `self.raw` is a valid `avifImage` (`types::avifImage` and
            // `types::avifImage` share identical C layout); `raw_rgb` points
            // to a valid `avifRGBImage` with a writable, appropriately aligned
            // and sized pixel buffer of `rowBytes * height` bytes.
            let result = unsafe { reformat::avifImageYUVToRGB(self.raw.as_ptr().cast(), raw_rgb) };
            check_result(result)
        })
    }

    /// Allocate an owned [`RgbImage`] with matching dimensions and depth and
    /// convert this image into it.
    pub fn to_rgb_image(&self, format: RgbFormat) -> Result<RgbImage<'static>> {
        let mut rgb = RgbImage::from_image(*self, format)?;
        self.to_rgb(&mut rgb)?;
        Ok(rgb)
    }
}

impl fmt::Debug for ImageRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageRef")
            .field("width", &self.width())
            .field("height", &self.height())
            .field("depth", &self.depth())
            .field("yuv_format", &self.yuv_format())
            .field("yuv_range", &self.yuv_range())
            .field("has_alpha_plane", &self.has_alpha_plane())
            .finish()
    }
}

fn rwdata_as_opt_slice<'a>(raw: &types::avifRWData) -> Option<&'a [u8]> {
    if raw.size == 0 || raw.data.is_null() {
        None
    } else {
        // SAFETY: `raw.data` is non-null and initialized for `raw.size` bytes
        // for the lifetime of the owning `avifImage`.
        Some(unsafe { slice::from_raw_parts(raw.data, raw.size) })
    }
}

/// Owned `avifImage` with explicit RAII destruction (`avifImageDestroy`).
///
/// Use [`Image::new`] to create an image for encoding (and populate planes via
/// [`Image::from_rgb`] or [`Image::allocate_planes`]), or obtain one from
/// [`Decoder::read`] / [`ImageRef::to_owned_image`].
pub struct Image {
    raw: NonNull<types::avifImage>,
}

// SAFETY: `Image` uniquely owns its `avifImage` and its `avifAlloc`-allocated
// planes, metadata buffers, and optional gain map with no thread-affine state.
unsafe impl Send for Image {}

impl Image {
    /// Allocate a new `Image` with the given geometry, bit depth (`8`, `10`, or
    /// `12`), and YUV pixel format.
    ///
    /// Planes are not allocated yet; call [`Image::allocate_planes`] or
    /// [`Image::from_rgb`].
    pub fn new(width: u32, height: u32, depth: u32, yuv_format: PixelFormat) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error::invalid_argument(
                "image width and height must be nonzero",
            ));
        }
        if !matches!(depth, 8 | 10 | 12) {
            return Err(Error::from_result_with_diag(
                types::AVIF_RESULT_UNSUPPORTED_DEPTH,
                Some(format!("unsupported AVIF image depth {depth}; expected 8, 10, or 12")),
            ));
        }
        // SAFETY: Arguments are validated above; a null return is handled as OOM.
        let ptr = unsafe { avif::avifImageCreate(width, height, depth, yuv_format.to_raw()) };
        let raw = NonNull::new(ptr)
            .ok_or_else(|| Error::out_of_memory("avifImageCreate returned null"))?;
        Ok(Self { raw })
    }

    /// Allocate an empty `Image` (`0x0`, depth `0`, [`PixelFormat::None`]),
    /// suitable as a decode destination.
    pub fn new_empty() -> Result<Self> {
        // SAFETY: `avifImageCreateEmpty` takes no arguments; null is checked.
        let ptr = unsafe { avif::avifImageCreateEmpty() };
        let raw = NonNull::new(ptr)
            .ok_or_else(|| Error::out_of_memory("avifImageCreateEmpty returned null"))?;
        Ok(Self { raw })
    }

    /// Borrow this image as an immutable [`ImageRef`].
    #[must_use]
    pub fn as_ref(&self) -> ImageRef<'_> {
        // SAFETY: `self.raw` is valid and owned by `self` for the borrow duration.
        unsafe { ImageRef::from_raw(self.raw) }
    }

    /// Deep-copy this image into a new owned `Image`.
    pub fn try_clone(&self, planes: Planes) -> Result<Self> {
        self.as_ref().to_owned_image(planes)
    }

    /// Image width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.as_ref().width()
    }

    /// Image height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.as_ref().height()
    }

    /// Bit depth per channel.
    #[must_use]
    pub fn depth(&self) -> u32 {
        self.as_ref().depth()
    }

    /// Whether planes use `u16` samples (`depth > 8`).
    #[must_use]
    pub fn uses_u16(&self) -> bool {
        self.as_ref().uses_u16()
    }

    /// YUV pixel format.
    #[must_use]
    pub fn yuv_format(&self) -> PixelFormat {
        self.as_ref().yuv_format()
    }

    /// YUV sample range.
    #[must_use]
    pub fn yuv_range(&self) -> YuvRange {
        self.as_ref().yuv_range()
    }

    /// Set YUV sample range (`Limited` or `Full`).
    pub fn set_yuv_range(&mut self, range: YuvRange) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).yuvRange = range.to_raw();
        }
        self
    }

    /// Chroma sample position.
    #[must_use]
    pub fn chroma_sample_position(&self) -> ChromaSamplePosition {
        self.as_ref().chroma_sample_position()
    }

    /// Set chroma sample position.
    pub fn set_chroma_sample_position(&mut self, pos: ChromaSamplePosition) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).yuvChromaSamplePosition = pos.to_raw();
        }
        self
    }

    /// Combined CICP color properties.
    #[must_use]
    pub fn cicp(&self) -> Cicp {
        self.as_ref().cicp()
    }

    /// Set CICP color primaries, transfer characteristics, and matrix coefficients.
    pub fn set_cicp(&mut self, cicp: Cicp) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            let img = &mut *self.raw.as_ptr();
            img.colorPrimaries = cicp.color_primaries.0;
            img.transferCharacteristics = cicp.transfer_characteristics.0;
            img.matrixCoefficients = cicp.matrix_coefficients.0;
        }
        self
    }

    /// Whether the alpha plane is allocated/present.
    #[must_use]
    pub fn has_alpha_plane(&self) -> bool {
        self.as_ref().has_alpha_plane()
    }

    /// Whether RGB/YUV color values are premultiplied by alpha.
    #[must_use]
    pub fn alpha_premultiplied(&self) -> bool {
        self.as_ref().alpha_premultiplied()
    }

    /// Set whether color values are premultiplied by alpha.
    pub fn set_alpha_premultiplied(&mut self, premultiplied: bool) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).alphaPremultiplied = i32::from(premultiplied);
        }
        self
    }

    /// Returns `true` if the image has no alpha plane or all alpha samples are opaque.
    #[must_use]
    pub fn is_opaque(&self) -> bool {
        self.as_ref().is_opaque()
    }

    /// Content Light Level Information (`clli`).
    #[must_use]
    pub fn clli(&self) -> ContentLightLevelInfo {
        self.as_ref().clli()
    }

    /// Set Content Light Level Information (`clli`).
    pub fn set_clli(&mut self, clli: ContentLightLevelInfo) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            let img = &mut *self.raw.as_ptr();
            img.clli.maxCLL = clli.max_cll;
            img.clli.maxPALL = clli.max_pall;
        }
        self
    }

    /// Active transformation flags (`pasp`, `clap`, `irot`, `imir`).
    #[must_use]
    pub fn transform_flags(&self) -> TransformFlags {
        self.as_ref().transform_flags()
    }

    /// Anticlockwise rotation in quarter turns (`0..=3`), if `IROT` is set.
    #[must_use]
    pub fn rotation(&self) -> Option<u8> {
        self.as_ref().rotation()
    }

    /// Mirror axis (`0` top-bottom, `1` left-right), if `IMIR` is set.
    #[must_use]
    pub fn mirror(&self) -> Option<u8> {
        self.as_ref().mirror()
    }

    /// Embedded ICC profile bytes, if present.
    #[must_use]
    pub fn icc_profile(&self) -> Option<&[u8]> {
        self.as_ref().icc_profile()
    }

    /// Set or clear the embedded ICC profile (an empty slice clears it).
    pub fn set_icc_profile(&mut self, icc: &[u8]) -> Result<&mut Self> {
        // SAFETY: `self.raw` is uniquely owned by `self`; `icc.as_ptr()` is
        // valid for `icc.len()` bytes.
        let result = unsafe { avif::avifImageSetProfileICC(self.raw.as_ptr(), icc.as_ptr(), icc.len()) };
        check_result(result)?;
        Ok(self)
    }

    /// Clear any embedded ICC profile.
    pub fn clear_icc_profile(&mut self) -> Result<&mut Self> {
        self.set_icc_profile(&[])
    }

    /// Embedded EXIF metadata bytes, if present.
    #[must_use]
    pub fn exif(&self) -> Option<&[u8]> {
        self.as_ref().exif()
    }

    /// Set or clear EXIF metadata (an empty slice clears it).
    ///
    /// Note: libavif parses the EXIF orientation tag if valid and updates
    /// `transformFlags`, `irot`, and `imir` accordingly.
    pub fn set_exif(&mut self, exif_bytes: &[u8]) -> Result<&mut Self> {
        // SAFETY: `self.raw` is uniquely owned by `self`; `types::avifImage` and
        // `types::avifImage` share identical C layout; `exif_bytes.as_ptr()` is
        // valid for `exif_bytes.len()` bytes.
        let result = unsafe {
            exif::avifImageSetMetadataExif(
                self.raw.as_ptr().cast(),
                exif_bytes.as_ptr(),
                exif_bytes.len(),
            )
        };
        check_result(result)?;
        Ok(self)
    }

    /// Clear any embedded EXIF metadata.
    pub fn clear_exif(&mut self) -> Result<&mut Self> {
        self.set_exif(&[])
    }

    /// Embedded XMP metadata bytes, if present.
    #[must_use]
    pub fn xmp(&self) -> Option<&[u8]> {
        self.as_ref().xmp()
    }

    /// Set or clear XMP metadata (an empty slice clears it).
    pub fn set_xmp(&mut self, xmp_bytes: &[u8]) -> Result<&mut Self> {
        // SAFETY: `self.raw` is uniquely owned by `self`; `xmp_bytes.as_ptr()`
        // is valid for `xmp_bytes.len()` bytes.
        let result = unsafe {
            avif::avifImageSetMetadataXMP(self.raw.as_ptr(), xmp_bytes.as_ptr(), xmp_bytes.len())
        };
        check_result(result)?;
        Ok(self)
    }

    /// Clear any embedded XMP metadata.
    pub fn clear_xmp(&mut self) -> Result<&mut Self> {
        self.set_xmp(&[])
    }

    /// Allocate the requested planes (zero-initialized so safe slice access
    /// never observes uninitialized memory).
    ///
    /// Already-allocated planes are left intact.
    pub fn allocate_planes(&mut self, planes: Planes) -> Result<()> {
        let had = self.plane_presence();
        // SAFETY: `self.raw` is uniquely owned by `self`.
        let result = unsafe { avif::avifImageAllocatePlanes(self.raw.as_ptr(), planes.bits()) };
        if result != types::AVIF_RESULT_OK {
            self.free_newly_allocated_planes(had);
            return Err(Error::from_result(result));
        }
        // Zero-initialize any newly allocated planes because `avifImageAllocatePlanes`
        // uses uninitialized `avifAlloc`.
        for (channel, was_present) in [
            (Channel::Y, had[0]),
            (Channel::U, had[1]),
            (Channel::V, had[2]),
            (Channel::A, had[3]),
        ] {
            if !was_present {
                let row_bytes = self.plane_row_bytes(channel) as usize;
                let height = self.plane_height(channel) as usize;
                // SAFETY: `self.raw` is uniquely owned by `self`.
                let ptr = unsafe { avif::avifImagePlane(self.raw.as_ptr(), channel.to_raw()) };
                if !ptr.is_null() && row_bytes > 0 && height > 0 {
                    let byte_len = row_bytes.saturating_mul(height);
                    // SAFETY: `ptr` was just allocated by `avifImageAllocatePlanes`
                    // with `row_bytes * height` writable bytes.
                    unsafe { ptr::write_bytes(ptr, 0, byte_len) };
                }
            }
        }
        Ok(())
    }

    /// Free the requested planes. Already-freed planes are ignored.
    pub fn free_planes(&mut self, planes: Planes) {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe { avif::avifImageFreePlanes(self.raw.as_ptr(), planes.bits()) };
    }

    fn plane_presence(&self) -> [bool; 4] {
        let image_ref = self.as_ref();
        let raw = image_ref.as_raw();
        [
            !raw.yuvPlanes[0].is_null(),
            !raw.yuvPlanes[1].is_null(),
            !raw.yuvPlanes[2].is_null(),
            !raw.alphaPlane.is_null(),
        ]
    }

    fn free_newly_allocated_planes(&mut self, had: [bool; 4]) {
        let mut to_free = 0u32;
        let now = self.plane_presence();
        if (!had[0] && now[0]) || (!had[1] && now[1]) || (!had[2] && now[2]) {
            to_free |= types::AVIF_PLANES_YUV;
        }
        if !had[3] && now[3] {
            to_free |= types::AVIF_PLANES_A;
        }
        if to_free != 0 {
            // SAFETY: `self.raw` is uniquely owned by `self` and only newly
            // allocated planes are freed.
            unsafe { avif::avifImageFreePlanes(self.raw.as_ptr(), to_free) };
        }
    }

    /// Width in samples of `channel`.
    #[must_use]
    pub fn plane_width(&self, channel: Channel) -> u32 {
        self.as_ref().plane_width(channel)
    }

    /// Height in rows of `channel`.
    #[must_use]
    pub fn plane_height(&self, channel: Channel) -> u32 {
        self.as_ref().plane_height(channel)
    }

    /// Byte stride between rows of `channel`.
    #[must_use]
    pub fn plane_row_bytes(&self, channel: Channel) -> u32 {
        self.as_ref().plane_row_bytes(channel)
    }

    /// Borrow one active row of an 8-bit plane (`depth <= 8`).
    #[must_use]
    pub fn plane_row_u8(&self, channel: Channel, y: u32) -> Option<&[u8]> {
        self.as_ref().plane_row_u8(channel, y)
    }

    /// Mutably borrow one active row of an 8-bit plane (`depth <= 8`).
    #[must_use]
    pub fn plane_row_u8_mut(&mut self, channel: Channel, y: u32) -> Option<&mut [u8]> {
        if self.uses_u16() {
            return None;
        }
        let width = self.plane_width(channel) as usize;
        let height = self.plane_height(channel);
        let row_bytes = self.plane_row_bytes(channel) as usize;
        if width == 0 || y >= height || row_bytes < width {
            return None;
        }
        // SAFETY: `self.raw` is uniquely owned by `self`.
        let base = unsafe { avif::avifImagePlane(self.raw.as_ptr(), channel.to_raw()) };
        if base.is_null() {
            return None;
        }
        let offset = (y as usize).checked_mul(row_bytes)?;
        // SAFETY: `self` has exclusive ownership, `y < height`, and `row_bytes >= width`.
        Some(unsafe { slice::from_raw_parts_mut(base.add(offset), width) })
    }

    /// Borrow one active row of a high-bit-depth plane (`depth > 8`).
    #[must_use]
    pub fn plane_row_u16(&self, channel: Channel, y: u32) -> Option<&[u16]> {
        self.as_ref().plane_row_u16(channel, y)
    }

    /// Mutably borrow one active row of a high-bit-depth plane (`depth > 8`).
    #[must_use]
    pub fn plane_row_u16_mut(&mut self, channel: Channel, y: u32) -> Option<&mut [u16]> {
        if !self.uses_u16() {
            return None;
        }
        let width = self.plane_width(channel) as usize;
        let height = self.plane_height(channel);
        let row_bytes = self.plane_row_bytes(channel) as usize;
        let active_bytes = width.checked_mul(2)?;
        if width == 0 || y >= height || row_bytes < active_bytes {
            return None;
        }
        // SAFETY: `self.raw` is uniquely owned by `self`.
        let base = unsafe { avif::avifImagePlane(self.raw.as_ptr(), channel.to_raw()) };
        if base.is_null() {
            return None;
        }
        let offset = (y as usize).checked_mul(row_bytes)?;
        // SAFETY: `offset` lies within the plane allocation (`y < height`).
        let row_ptr = unsafe { base.add(offset) };
        if !(row_ptr as usize).is_multiple_of(align_of::<u16>()) {
            return None;
        }
        // SAFETY: `self` has exclusive ownership, `row_ptr` is 2-byte aligned,
        // and `width` `u16` samples lie within the row.
        Some(unsafe { slice::from_raw_parts_mut(row_ptr.cast::<u16>(), width) })
    }

    /// Populate this image's YUV (and alpha, if present on `rgb`) planes by
    /// converting from an [`RgbImage`].
    pub fn from_rgb(&mut self, rgb: &RgbImage<'_>) -> Result<()> {
        if rgb.width() != self.width() || rgb.height() != self.height() {
            return Err(Error::invalid_argument(format!(
                "RGB image dimensions ({}x{}) do not match YUV image ({}x{})",
                rgb.width(),
                rgb.height(),
                self.width(),
                self.height(),
            )));
        }
        let had = self.plane_presence();
        let result = rgb.with_raw_const(|raw_rgb| {
            // SAFETY: `self.raw` is uniquely owned by `self` (`types::avifImage`
            // and `types::avifImage` have identical C layout); `raw_rgb` is
            // a valid `avifRGBImage` with readable pixel memory of size
            // `rowBytes * height` and valid alignment for its depth.
            unsafe { reformat::avifImageRGBToYUV(self.raw.as_ptr().cast(), raw_rgb) }
        });
        if result != types::AVIF_RESULT_OK {
            self.free_newly_allocated_planes(had);
            return Err(Error::from_result(result));
        }
        Ok(())
    }

    /// Convert this image's YUV(A) planes into a mutable [`RgbImage`].
    pub fn to_rgb(&self, rgb: &mut RgbImage<'_>) -> Result<()> {
        self.as_ref().to_rgb(rgb)
    }

    /// Allocate an owned [`RgbImage`] with matching dimensions and depth and
    /// convert this image into it.
    pub fn to_rgb_image(&self, format: RgbFormat) -> Result<RgbImage<'static>> {
        self.as_ref().to_rgb_image(format)
    }

    /// Scale this image's YUV/A planes in place.
    pub fn scale(&mut self, dst_width: u32, dst_height: u32) -> Result<()> {
        let mut diag = types::avifDiagnostics { error: [0; 256] };
        // SAFETY: `self.raw` is uniquely owned by `self` (`types::avifImage` and
        // `types::avifImage` share identical C layout); `diag` is valid and
        // zero-initialized.
        let result = unsafe {
            scale::avifImageScale(
                self.raw.as_ptr().cast(),
                dst_width,
                dst_height,
                &raw mut diag,
            )
        };
        if result == types::AVIF_RESULT_OK {
            Ok(())
        } else {
            Err(Error::from_result_with_diag(
                result,
                read_diagnostics_buf(&diag.error),
            ))
        }
    }
}

impl fmt::Debug for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Image")
            .field("width", &self.width())
            .field("height", &self.height())
            .field("depth", &self.depth())
            .field("yuv_format", &self.yuv_format())
            .field("yuv_range", &self.yuv_range())
            .field("has_alpha_plane", &self.has_alpha_plane())
            .finish()
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: `self.raw` came from `avifImageCreate` / `avifImageCreateEmpty`
        // and is destroyed exactly once here.
        unsafe { avif::avifImageDestroy(self.raw.as_ptr()) };
    }
}

// ---------------------------------------------------------------------------
// RgbImage

/// Backing pixel storage for [`RgbImage`].
///
/// Keeping borrowed slices inside this enum (while keeping `raw.pixels` null at
/// rest for borrowed variants) prevents Stacked Borrows pointer invalidation
/// when [`RgbImage`] is moved, and enforces immutability vs mutability.
enum RgbStorage<'a> {
    /// Pixel buffer allocated via `avifRGBImageAllocatePixels` and freed via
    /// `avifRGBImageFreePixels` on [`Drop`].
    Owned {
        /// Total allocated bytes (`row_bytes * height`).
        byte_len: usize,
    },
    /// Immutably borrowed 8-bit pixel slice (usable for RGB-to-YUV input only).
    BorrowedU8(&'a [u8]),
    /// Mutably borrowed 8-bit pixel slice (usable for both RGB-to-YUV and YUV-to-RGB).
    BorrowedU8Mut(&'a mut [u8]),
    /// Immutably borrowed 16-bit pixel slice (depth > 8 or `Rgb565`, input only).
    BorrowedU16(&'a [u16]),
    /// Mutably borrowed 16-bit pixel slice (depth > 8 or `Rgb565`).
    BorrowedU16Mut(&'a mut [u16]),
}

/// Safe wrapper around `avifRGBImage` with either an owned libavif pixel buffer
/// or a lifetime-bound borrowed view.
///
/// - Owned buffers (`RgbImage<'static>`) are allocated via
///   `avifRGBImageAllocatePixels`, zero-initialized, and freed via
///   `avifRGBImageFreePixels` on [`Drop`].
/// - Borrowed views (`RgbImage<'a>`) validate buffer length, row stride, depth,
///   and `u16` alignment at construction time and never free caller memory.
pub struct RgbImage<'a> {
    raw: types::avifRGBImage,
    storage: RgbStorage<'a>,
}

// SAFETY: `RgbImage` owns its heap allocation or borrows a slice whose
// reference types (`&'a [u8]`, `&'a mut [u8]`, `&'a [u16]`, `&'a mut [u16]`)
// are all `Send`; `avifRGBImage` has no thread-affine state.
unsafe impl Send for RgbImage<'_> {}

fn validate_rgb_depth_and_format(depth: u32, format: RgbFormat) -> Result<()> {
    if !matches!(depth, 8 | 10 | 12 | 16) {
        return Err(Error::from_result_with_diag(
            types::AVIF_RESULT_UNSUPPORTED_DEPTH,
            Some(format!(
                "unsupported RGB depth {depth}; expected 8, 10, 12, or 16"
            )),
        ));
    }
    if format == RgbFormat::Rgb565 && depth != 8 {
        return Err(Error::invalid_argument(
            "RgbFormat::Rgb565 requires depth 8",
        ));
    }
    Ok(())
}

fn default_raw_rgb(width: u32, height: u32, depth: u32, format: RgbFormat) -> types::avifRGBImage {
    types::avifRGBImage {
        width,
        height,
        depth,
        format: format.to_raw(),
        chromaUpsampling: types::AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
        chromaDownsampling: types::AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        avoidLibYUV: 0,
        ignoreAlpha: 0,
        alphaPremultiplied: 0,
        isFloat: 0,
        maxThreads: 1,
        pixels: ptr::null_mut(),
        rowBytes: 0,
    }
}

fn validate_borrowed_layout(
    width: u32,
    height: u32,
    depth: u32,
    format: RgbFormat,
    row_bytes: u32,
    buffer_bytes: usize,
) -> Result<()> {
    if width == 0 || height == 0 {
        return Err(Error::invalid_argument(
            "RGB image width and height must be nonzero",
        ));
    }
    validate_rgb_depth_and_format(depth, format)?;
    let pixel_size = format.pixel_size(depth);
    let min_row_bytes = width
        .checked_mul(pixel_size)
        .ok_or_else(|| Error::invalid_argument("RGB row byte size overflows u32"))?;
    if row_bytes < min_row_bytes {
        return Err(Error::invalid_argument(format!(
            "row_bytes ({row_bytes}) is smaller than minimum required ({min_row_bytes})"
        )));
    }
    if (depth > 8 || format == RgbFormat::Rgb565) && !row_bytes.is_multiple_of(2) {
        return Err(Error::invalid_argument(format!(
            "row_bytes ({row_bytes}) must be a multiple of 2 for 16-bit pixel storage"
        )));
    }
    let required_bytes = (row_bytes as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| Error::invalid_argument("RGB buffer byte size overflows usize"))?;
    if isize::try_from(required_bytes).is_err() {
        return Err(Error::invalid_argument(
            "RGB buffer byte size exceeds isize::MAX",
        ));
    }
    if buffer_bytes < required_bytes {
        return Err(Error::invalid_argument(format!(
            "borrowed RGB buffer too small: got {buffer_bytes} bytes, need at least {required_bytes}"
        )));
    }
    Ok(())
}

impl RgbImage<'static> {
    /// Allocate an owned `RgbImage` backed by `avifRGBImageAllocatePixels` and
    /// zero-initialized.
    pub fn new(width: u32, height: u32, depth: u32, format: RgbFormat) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error::invalid_argument(
                "RGB image width and height must be nonzero",
            ));
        }
        validate_rgb_depth_and_format(depth, format)?;
        let mut raw = default_raw_rgb(width, height, depth, format);
        // SAFETY: `raw` is a valid `avifRGBImage` (`types::avifRGBImage` and
        // `types::avifRGBImage` share identical C layout) with null `pixels`.
        let result = unsafe { avif::avifRGBImageAllocatePixels((&raw mut raw).cast()) };
        check_result(result)?;
        let byte_len = (raw.rowBytes as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| {
                // SAFETY: `raw.pixels` was just allocated and must be freed on error.
                unsafe { avif::avifRGBImageFreePixels((&raw mut raw).cast()) };
                Error::invalid_argument("RGB buffer byte size overflows usize")
            })?;
        if !raw.pixels.is_null() && byte_len > 0 {
            // SAFETY: `avifRGBImageAllocatePixels` allocated `byte_len` writable bytes.
            unsafe { ptr::write_bytes(raw.pixels, 0, byte_len) };
        }
        Ok(Self {
            raw,
            storage: RgbStorage::Owned { byte_len },
        })
    }

    /// Allocate an owned `RgbImage` matching `image`'s dimensions and bit depth
    /// with the specified [`RgbFormat`].
    pub fn from_image(image: ImageRef<'_>, format: RgbFormat) -> Result<Self> {
        let mut raw = default_raw_rgb(0, 0, 0, format);
        // SAFETY: `raw` is writable and `image.raw` is a valid `avifImage`.
        // `types::avifRGBImage` and `types::avifRGBImage` share identical C layout.
        unsafe { avif::avifRGBImageSetDefaults((&raw mut raw).cast(), image.raw.as_ptr()) };
        raw.format = format.to_raw();
        if raw.width == 0 || raw.height == 0 {
            return Err(Error::invalid_argument(
                "source image dimensions must be nonzero",
            ));
        }
        validate_rgb_depth_and_format(raw.depth, format)?;
        // SAFETY: `raw` has validated dimensions, depth, and format, and null `pixels`.
        let result = unsafe { avif::avifRGBImageAllocatePixels((&raw mut raw).cast()) };
        check_result(result)?;
        let byte_len = (raw.rowBytes as usize)
            .checked_mul(raw.height as usize)
            .ok_or_else(|| {
                // SAFETY: `raw.pixels` was just allocated and must be freed on error.
                unsafe { avif::avifRGBImageFreePixels((&raw mut raw).cast()) };
                Error::invalid_argument("RGB buffer byte size overflows usize")
            })?;
        if !raw.pixels.is_null() && byte_len > 0 {
            // SAFETY: `avifRGBImageAllocatePixels` allocated `byte_len` writable bytes.
            unsafe { ptr::write_bytes(raw.pixels, 0, byte_len) };
        }
        Ok(Self {
            raw,
            storage: RgbStorage::Owned { byte_len },
        })
    }
}

impl<'a> RgbImage<'a> {
    /// Wrap an immutably borrowed 8-bit pixel slice for RGB-to-YUV input.
    ///
    /// Rejects `RgbFormat::Rgb565` (use [`Self::from_borrowed_u16`] for 16-bit
    /// alignment).
    pub fn from_borrowed_u8(
        width: u32,
        height: u32,
        format: RgbFormat,
        pixels: &'a [u8],
        row_bytes: u32,
    ) -> Result<Self> {
        if format == RgbFormat::Rgb565 {
            return Err(Error::invalid_argument(
                "RgbFormat::Rgb565 requires u16-aligned storage; use from_borrowed_u16",
            ));
        }
        validate_borrowed_layout(width, height, 8, format, row_bytes, pixels.len())?;
        let mut raw = default_raw_rgb(width, height, 8, format);
        raw.rowBytes = row_bytes;
        Ok(Self {
            raw,
            storage: RgbStorage::BorrowedU8(pixels),
        })
    }

    /// Wrap a mutably borrowed 8-bit pixel slice for YUV-to-RGB output or
    /// RGB-to-YUV input.
    pub fn from_borrowed_u8_mut(
        width: u32,
        height: u32,
        format: RgbFormat,
        pixels: &'a mut [u8],
        row_bytes: u32,
    ) -> Result<Self> {
        if format == RgbFormat::Rgb565 {
            return Err(Error::invalid_argument(
                "RgbFormat::Rgb565 requires u16-aligned storage; use from_borrowed_u16_mut",
            ));
        }
        validate_borrowed_layout(width, height, 8, format, row_bytes, pixels.len())?;
        let mut raw = default_raw_rgb(width, height, 8, format);
        raw.rowBytes = row_bytes;
        Ok(Self {
            raw,
            storage: RgbStorage::BorrowedU8Mut(pixels),
        })
    }

    /// Wrap an immutably borrowed `u16` pixel slice for high-bit-depth
    /// (`10`, `12`, or `16`) RGB-to-YUV input (or `Rgb565` at depth 8).
    pub fn from_borrowed_u16(
        width: u32,
        height: u32,
        depth: u32,
        format: RgbFormat,
        pixels: &'a [u16],
        row_bytes: u32,
    ) -> Result<Self> {
        if depth <= 8 && format != RgbFormat::Rgb565 {
            return Err(Error::invalid_argument(
                "from_borrowed_u16 requires depth > 8 (10, 12, or 16) or RgbFormat::Rgb565",
            ));
        }
        let buffer_bytes = pixels
            .len()
            .checked_mul(2)
            .ok_or_else(|| Error::invalid_argument("borrowed u16 slice byte size overflows"))?;
        validate_borrowed_layout(width, height, depth, format, row_bytes, buffer_bytes)?;
        let mut raw = default_raw_rgb(width, height, depth, format);
        raw.rowBytes = row_bytes;
        Ok(Self {
            raw,
            storage: RgbStorage::BorrowedU16(pixels),
        })
    }

    /// Wrap a mutably borrowed `u16` pixel slice for high-bit-depth (`10`,
    /// `12`, or `16`) YUV-to-RGB output or RGB-to-YUV input (or `Rgb565` at
    /// depth 8).
    pub fn from_borrowed_u16_mut(
        width: u32,
        height: u32,
        depth: u32,
        format: RgbFormat,
        pixels: &'a mut [u16],
        row_bytes: u32,
    ) -> Result<Self> {
        if depth <= 8 && format != RgbFormat::Rgb565 {
            return Err(Error::invalid_argument(
                "from_borrowed_u16_mut requires depth > 8 (10, 12, or 16) or RgbFormat::Rgb565",
            ));
        }
        let buffer_bytes = pixels
            .len()
            .checked_mul(2)
            .ok_or_else(|| Error::invalid_argument("borrowed u16 slice byte size overflows"))?;
        validate_borrowed_layout(width, height, depth, format, row_bytes, buffer_bytes)?;
        let mut raw = default_raw_rgb(width, height, depth, format);
        raw.rowBytes = row_bytes;
        Ok(Self {
            raw,
            storage: RgbStorage::BorrowedU16Mut(pixels),
        })
    }

    /// Returns `true` if this `RgbImage` owns its libavif-allocated pixel buffer.
    #[must_use]
    pub fn is_owned(&self) -> bool {
        matches!(self.storage, RgbStorage::Owned { .. })
    }

    /// Returns `true` if the backing pixel buffer can be written to.
    #[must_use]
    pub fn is_mutable(&self) -> bool {
        matches!(
            self.storage,
            RgbStorage::Owned { .. } | RgbStorage::BorrowedU8Mut(_) | RgbStorage::BorrowedU16Mut(_)
        )
    }

    /// Image width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.raw.width
    }

    /// Image height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.raw.height
    }

    /// Bit depth per channel (`8`, `10`, `12`, or `16`).
    #[must_use]
    pub fn depth(&self) -> u32 {
        self.raw.depth
    }

    /// RGB/gray channel format.
    #[must_use]
    pub fn format(&self) -> RgbFormat {
        RgbFormat::from_raw(self.raw.format)
    }

    /// Stride in bytes between consecutive pixel rows.
    #[must_use]
    pub fn row_bytes(&self) -> u32 {
        self.raw.rowBytes
    }

    /// Chroma upsampling filter used for YUV-to-RGB conversion.
    #[must_use]
    pub fn chroma_upsampling(&self) -> ChromaUpsampling {
        ChromaUpsampling::from_raw(self.raw.chromaUpsampling)
    }

    /// Set chroma upsampling filter used for YUV-to-RGB conversion.
    pub fn set_chroma_upsampling(&mut self, upsampling: ChromaUpsampling) -> &mut Self {
        self.raw.chromaUpsampling = upsampling.to_raw();
        self
    }

    /// Chroma downsampling filter used for RGB-to-YUV conversion.
    #[must_use]
    pub fn chroma_downsampling(&self) -> ChromaDownsampling {
        ChromaDownsampling::from_raw(self.raw.chromaDownsampling)
    }

    /// Set chroma downsampling filter used for RGB-to-YUV conversion.
    pub fn set_chroma_downsampling(&mut self, downsampling: ChromaDownsampling) -> &mut Self {
        self.raw.chromaDownsampling = downsampling.to_raw();
        self
    }

    /// Whether libyuv fast paths are disabled for conversions.
    #[must_use]
    pub fn avoid_libyuv(&self) -> bool {
        self.raw.avoidLibYUV != 0
    }

    /// Disable or allow libyuv conversion fast paths.
    pub fn set_avoid_libyuv(&mut self, avoid: bool) -> &mut Self {
        self.raw.avoidLibYUV = i32::from(avoid);
        self
    }

    /// Whether the alpha channel is ignored during conversions.
    #[must_use]
    pub fn ignore_alpha(&self) -> bool {
        self.raw.ignoreAlpha != 0
    }

    /// Set whether to ignore the alpha channel during conversions.
    pub fn set_ignore_alpha(&mut self, ignore: bool) -> &mut Self {
        self.raw.ignoreAlpha = i32::from(ignore);
        self
    }

    /// Whether RGB values are premultiplied by alpha.
    #[must_use]
    pub fn alpha_premultiplied(&self) -> bool {
        self.raw.alphaPremultiplied != 0
    }

    /// Set whether RGB values are premultiplied by alpha.
    pub fn set_alpha_premultiplied(&mut self, premultiplied: bool) -> &mut Self {
        self.raw.alphaPremultiplied = i32::from(premultiplied);
        self
    }

    /// Whether 16-bit pixels are half-float (`f16`).
    #[must_use]
    pub fn is_float(&self) -> bool {
        self.raw.isFloat != 0
    }

    /// Enable or disable half-float (`f16`) interpretation (valid only when `depth == 16`).
    pub fn set_is_float(&mut self, is_float: bool) -> Result<&mut Self> {
        if is_float && self.raw.depth != 16 {
            return Err(Error::invalid_argument("is_float requires depth == 16"));
        }
        self.raw.isFloat = i32::from(is_float);
        Ok(self)
    }

    /// Number of threads used for YUV-to-RGB conversion.
    #[must_use]
    pub fn max_threads(&self) -> u32 {
        u32::try_from(self.raw.maxThreads.max(1)).unwrap_or(1)
    }

    /// Set the number of threads used for YUV-to-RGB conversion (clamped to `1..=i32::MAX`).
    pub fn set_max_threads(&mut self, threads: u32) -> &mut Self {
        let clamped = threads.max(1).min(i32::MAX as u32) as i32;
        self.raw.maxThreads = clamped;
        self
    }

    /// View 8-bit pixel data as `&[u8]`.
    ///
    /// Returns `None` for high-bit-depth (`depth > 8`) or `Rgb565` images.
    #[must_use]
    pub fn pixels_u8(&self) -> Option<&[u8]> {
        if self.raw.depth > 8 || self.format() == RgbFormat::Rgb565 {
            return None;
        }
        match &self.storage {
            RgbStorage::Owned { byte_len } => {
                if *byte_len == 0 || self.raw.pixels.is_null() {
                    Some(&[])
                } else {
                    // SAFETY: Owned pixel buffer was allocated and initialized
                    // for `*byte_len` bytes.
                    Some(unsafe { slice::from_raw_parts(self.raw.pixels, *byte_len) })
                }
            }
            RgbStorage::BorrowedU8(slice) => Some(slice),
            RgbStorage::BorrowedU8Mut(slice) => Some(slice),
            RgbStorage::BorrowedU16(_) | RgbStorage::BorrowedU16Mut(_) => None,
        }
    }

    /// Mutably view 8-bit pixel data as `&mut [u8]`.
    ///
    /// Returns `None` for immutably borrowed, high-bit-depth, or `Rgb565` images.
    #[must_use]
    pub fn pixels_u8_mut(&mut self) -> Option<&mut [u8]> {
        if self.raw.depth > 8 || self.format() == RgbFormat::Rgb565 {
            return None;
        }
        match &mut self.storage {
            RgbStorage::Owned { byte_len } => {
                if *byte_len == 0 || self.raw.pixels.is_null() {
                    Some(&mut [])
                } else {
                    // SAFETY: Exclusive access to owned initialized buffer of `*byte_len` bytes.
                    Some(unsafe { slice::from_raw_parts_mut(self.raw.pixels, *byte_len) })
                }
            }
            RgbStorage::BorrowedU8Mut(slice) => Some(slice),
            RgbStorage::BorrowedU8(_)
            | RgbStorage::BorrowedU16(_)
            | RgbStorage::BorrowedU16Mut(_) => None,
        }
    }

    /// View 16-bit pixel data (`depth > 8` or `Rgb565`) as `&[u16]`.
    #[must_use]
    pub fn pixels_u16(&self) -> Option<&[u16]> {
        if self.raw.depth <= 8 && self.format() != RgbFormat::Rgb565 {
            return None;
        }
        match &self.storage {
            RgbStorage::Owned { byte_len } => {
                if *byte_len == 0 || self.raw.pixels.is_null() {
                    return Some(&[]);
                }
                if !(*byte_len).is_multiple_of(2)
                    || !(self.raw.pixels as usize).is_multiple_of(align_of::<u16>())
                {
                    return None;
                }
                // SAFETY: Owned buffer is initialized, 2-byte aligned, and has
                // `*byte_len / 2` `u16` elements.
                Some(unsafe { slice::from_raw_parts(self.raw.pixels.cast::<u16>(), *byte_len / 2) })
            }
            RgbStorage::BorrowedU16(slice) => Some(slice),
            RgbStorage::BorrowedU16Mut(slice) => Some(slice),
            RgbStorage::BorrowedU8(_) | RgbStorage::BorrowedU8Mut(_) => None,
        }
    }

    /// Mutably view 16-bit pixel data (`depth > 8` or `Rgb565`) as `&mut [u16]`.
    ///
    /// Returns `None` for immutably borrowed or 8-bit non-`Rgb565` images.
    #[must_use]
    pub fn pixels_u16_mut(&mut self) -> Option<&mut [u16]> {
        if self.raw.depth <= 8 && self.format() != RgbFormat::Rgb565 {
            return None;
        }
        match &mut self.storage {
            RgbStorage::Owned { byte_len } => {
                if *byte_len == 0 || self.raw.pixels.is_null() {
                    return Some(&mut []);
                }
                if !(*byte_len).is_multiple_of(2)
                    || !(self.raw.pixels as usize).is_multiple_of(align_of::<u16>())
                {
                    return None;
                }
                // SAFETY: Exclusive access to initialized, 2-byte-aligned owned buffer.
                Some(unsafe {
                    slice::from_raw_parts_mut(self.raw.pixels.cast::<u16>(), *byte_len / 2)
                })
            }
            RgbStorage::BorrowedU16Mut(slice) => Some(slice),
            RgbStorage::BorrowedU16(_)
            | RgbStorage::BorrowedU8(_)
            | RgbStorage::BorrowedU8Mut(_) => None,
        }
    }

    /// Premultiply RGB channels by alpha in place.
    pub fn premultiply_alpha(&mut self) -> Result<()> {
        self.with_raw_mut(|raw| {
            // SAFETY: `raw` is a valid mutable `avifRGBImage` with writable
            // pixel storage (`types::avifRGBImage` and `types::avifRGBImage`
            // share identical C layout).
            let result = unsafe { alpha::avifRGBImagePremultiplyAlpha(raw.cast()) };
            check_result(result)
        })?;
        self.raw.alphaPremultiplied = 1;
        Ok(())
    }

    /// Unpremultiply RGB channels by alpha in place.
    pub fn unpremultiply_alpha(&mut self) -> Result<()> {
        self.with_raw_mut(|raw| {
            // SAFETY: `raw` is a valid mutable `avifRGBImage` with writable
            // pixel storage (`types::avifRGBImage` and `types::avifRGBImage`
            // share identical C layout).
            let result = unsafe { alpha::avifRGBImageUnpremultiplyAlpha(raw.cast()) };
            check_result(result)
        })?;
        self.raw.alphaPremultiplied = 0;
        Ok(())
    }

    fn with_raw_const<R>(&self, f: impl FnOnce(*const types::avifRGBImage) -> R) -> R {
        let mut transient = self.raw;
        transient.pixels = match &self.storage {
            RgbStorage::Owned { .. } => self.raw.pixels,
            RgbStorage::BorrowedU8(s) => s.as_ptr().cast_mut(),
            RgbStorage::BorrowedU8Mut(s) => s.as_ptr().cast_mut(),
            RgbStorage::BorrowedU16(s) => s.as_ptr().cast::<u8>().cast_mut(),
            RgbStorage::BorrowedU16Mut(s) => s.as_ptr().cast::<u8>().cast_mut(),
        };
        f(&raw const transient)
    }

    fn with_raw_mut<R>(&mut self, f: impl FnOnce(*mut types::avifRGBImage) -> Result<R>) -> Result<R> {
        let pixels = match &mut self.storage {
            RgbStorage::Owned { .. } => self.raw.pixels,
            RgbStorage::BorrowedU8Mut(s) => s.as_mut_ptr(),
            RgbStorage::BorrowedU16Mut(s) => s.as_mut_ptr().cast::<u8>(),
            RgbStorage::BorrowedU8(_) | RgbStorage::BorrowedU16(_) => {
                return Err(Error::invalid_argument(
                    "cannot mutate an immutably borrowed RgbImage",
                ));
            }
        };
        let mut transient = self.raw;
        transient.pixels = pixels;
        f(&raw mut transient)
    }
}

impl fmt::Debug for RgbImage<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RgbImage")
            .field("width", &self.width())
            .field("height", &self.height())
            .field("depth", &self.depth())
            .field("format", &self.format())
            .field("row_bytes", &self.row_bytes())
            .field("is_owned", &self.is_owned())
            .field("is_mutable", &self.is_mutable())
            .finish()
    }
}

impl Drop for RgbImage<'_> {
    fn drop(&mut self) {
        if matches!(self.storage, RgbStorage::Owned { .. }) {
            // SAFETY: `self.raw.pixels` was allocated by
            // `avifRGBImageAllocatePixels` and is freed exactly once here.
            unsafe { avif::avifRGBImageFreePixels((&raw mut self.raw).cast()) };
        }
    }
}

// ---------------------------------------------------------------------------
// Custom IoSource callback bridge

/// Outcome of a single [`IoSource::read_at`] call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IoReadStatus {
    /// `n` bytes (`0..=buf.len()`) were written into the destination buffer.
    ///
    /// Returning `Read(0)` signals EOF at the requested `offset`. Returning
    /// fewer than `buf.len()` bytes signals a partial read; the decoder bridge
    /// will keep calling `read_at` at advanced offsets until either libavif's
    /// requested range is filled or `Read(0)` (EOF) is returned.
    Read(usize),
    /// The requested range is not available yet (`AVIF_RESULT_WAITING_ON_IO`).
    WaitingOnIo,
}

/// Safe custom input source trait backing libavif's `avifIO` callback contract.
///
/// Ownership of the `IoSource` is transferred to [`Decoder`] via
/// [`Decoder::set_io`], bound to the decoder's `'io` lifetime, and dropped
/// cleanly in Rust when the IO source is replaced or the [`Decoder`] is
/// dropped.
pub trait IoSource {
    /// Read up to `buf.len()` bytes starting at `offset` into `buf`.
    ///
    /// Contract:
    /// - Return `Ok(IoReadStatus::Read(n))` with `n <= buf.len()`.
    /// - Return `Ok(IoReadStatus::Read(0))` when `offset` is at EOF.
    /// - Return `Ok(IoReadStatus::WaitingOnIo)` when bytes are not yet ready.
    /// - Return `Err(err)` when `offset` is past EOF or an I/O error occurs.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus>;

    /// Optional upper bound on total byte length (`avifIO::sizeHint`).
    ///
    /// Returning `0` means the size is unknown.
    fn size_hint(&self) -> u64 {
        0
    }
}

impl IoSource for &[u8] {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus> {
        let len = self.len() as u64;
        if offset > len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "read offset exceeds slice length",
            ));
        }
        let start = offset as usize;
        let available = &self[start..];
        let n = available.len().min(buf.len());
        buf[..n].copy_from_slice(&available[..n]);
        Ok(IoReadStatus::Read(n))
    }

    fn size_hint(&self) -> u64 {
        self.len() as u64
    }
}

impl IoSource for Vec<u8> {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus> {
        let mut slice: &[u8] = self.as_slice();
        slice.read_at(offset, buf)
    }

    fn size_hint(&self) -> u64 {
        self.len() as u64
    }
}

/// Adapter exposing any `std::io::Read + std::io::Seek` stream as an [`IoSource`].
pub struct SeekReader<R> {
    inner: R,
    size_hint: u64,
}

impl<R: Read + Seek> SeekReader<R> {
    /// Wrap `inner`, querying its total length via `SeekFrom::End(0)` for
    /// `size_hint` and past-EOF validation.
    pub fn new(mut inner: R) -> io::Result<Self> {
        let len = inner.seek(SeekFrom::End(0))?;
        inner.seek(SeekFrom::Start(0))?;
        Ok(Self {
            inner,
            size_hint: len,
        })
    }

    /// Wrap `inner` with an explicit `size_hint` (`0` if unknown).
    #[must_use]
    pub fn with_size_hint(inner: R, size_hint: u64) -> Self {
        Self { inner, size_hint }
    }

    /// Consume the adapter and return the inner reader.
    #[must_use]
    pub fn into_inner(self) -> R {
        self.inner
    }
}

impl<R: Read + Seek> IoSource for SeekReader<R> {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<IoReadStatus> {
        if self.size_hint > 0 && offset > self.size_hint {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "read offset exceeds stream size",
            ));
        }
        self.inner.seek(SeekFrom::Start(offset))?;
        if buf.is_empty() {
            return Ok(IoReadStatus::Read(0));
        }
        let n = self.inner.read(buf)?;
        Ok(IoReadStatus::Read(n))
    }

    fn size_hint(&self) -> u64 {
        self.size_hint
    }
}

/// Rust-owned state referenced by `avifIO::data`.
///
/// Kept as a separate heap allocation from `avifIO` so `io_read_trampoline`
/// never aliases the `avifIO` struct accessed by libavif.
struct IoState<'io> {
    source: Box<dyn IoSource + 'io>,
    buffer: Vec<u8>,
    last_io_error: Option<String>,
    panic: Option<Box<dyn Any + Send>>,
}

/// Explicitly owned custom `avifIO` pair stored on [`Decoder`].
///
/// `avifIO::destroy` is set to `None` so libavif never frees these allocations;
/// [`Decoder`] destroys `avifDecoder` first and then drops `CustomIo` in normal
/// Rust code (eliminating cross-FFI drop unwinding and dangling pointers).
struct CustomIo<'io> {
    io: NonNull<types::avifIO>,
    state: NonNull<IoState<'io>>,
    _marker: PhantomData<Box<dyn IoSource + 'io>>,
}

impl<'io> CustomIo<'io> {
    fn new<S: IoSource + 'io>(source: S) -> Self {
        let size_hint = source.size_hint();
        let state_box = Box::new(IoState {
            source: Box::new(source),
            buffer: Vec::new(),
            last_io_error: None,
            panic: None,
        });
        let state = NonNull::from(Box::leak(state_box));
        let io_box = Box::new(types::avifIO {
            // Owned explicitly by `Decoder<'io>`, not by libavif.
            destroy: None,
            read: Some(io_read_trampoline),
            write: None,
            sizeHint: size_hint,
            // Non-persistent: libavif copies data and only expects returned
            // slices to remain valid until the next `read` call.
            persistent: 0,
            data: state.as_ptr().cast::<c_void>(),
        });
        let io = NonNull::from(Box::leak(io_box));
        Self {
            io,
            state,
            _marker: PhantomData,
        }
    }

    fn io_ptr(&self) -> *mut types::avifIO {
        self.io.as_ptr().cast()
    }

    fn take_panic(&mut self) -> Option<Box<dyn Any + Send>> {
        // SAFETY: `Decoder` holds exclusive access to `self` and libavif is not
        // currently executing inside `io_read_trampoline`.
        unsafe { self.state.as_mut().panic.take() }
    }

    fn take_last_io_error(&mut self) -> Option<String> {
        // SAFETY: `Decoder` holds exclusive access to `self` and libavif is not
        // currently executing inside `io_read_trampoline`.
        unsafe { self.state.as_mut().last_io_error.take() }
    }
}

impl Drop for CustomIo<'_> {
    fn drop(&mut self) {
        // SAFETY: Both `self.io` and `self.state` were created with `Box::leak`
        // in `CustomIo::new`, and `Decoder` guarantees `avifDecoder` no longer
        // references `self.io` before `CustomIo` is dropped.
        unsafe {
            drop(Box::from_raw(self.io.as_ptr()));
            drop(Box::from_raw(self.state.as_ptr()));
        }
    }
}

unsafe extern "C" fn io_read_trampoline(
    io: *mut types::avifIO,
    read_flags: u32,
    offset: u64,
    size: usize,
    out: *mut types::avifROData,
) -> types::avifResult {
    if out.is_null() {
        return types::AVIF_RESULT_IO_ERROR;
    }
    // SAFETY: `out` was checked non-null and points to caller-owned output struct.
    unsafe {
        (*out).data = ptr::null();
        (*out).size = 0;
    }
    if io.is_null() || read_flags != 0 {
        return types::AVIF_RESULT_IO_ERROR;
    }
    // SAFETY: `io` was checked non-null and created by `CustomIo::new`.
    let state_ptr = unsafe { (*io).data }.cast::<IoState<'_>>();
    if state_ptr.is_null() {
        return types::AVIF_RESULT_IO_ERROR;
    }
    // SAFETY: `state_ptr` came from `CustomIo::new`, is live for the entire
    // duration of the `avifDecoder` call, and is only accessed sequentially by
    // libavif's I/O calls on the current thread.
    let state = unsafe { &mut *state_ptr };
    state.last_io_error = None;

    let outcome = catch_unwind(AssertUnwindSafe(|| io_read_inner(state, offset, size)));
    match outcome {
        Ok(Ok(bytes_read)) => {
            // SAFETY: `out` is valid and `state.buffer` remains alive and
            // unmutated until the next `io_read_trampoline` call or drop.
            unsafe {
                (*out).data = state.buffer.as_ptr();
                (*out).size = bytes_read;
            }
            types::AVIF_RESULT_OK
        }
        Ok(Err(code)) => code,
        Err(payload) => {
            state.panic = Some(payload);
            types::AVIF_RESULT_IO_ERROR
        }
    }
}

fn io_read_inner(
    state: &mut IoState<'_>,
    offset: u64,
    size: usize,
) -> std::result::Result<usize, types::avifResult> {
    state.buffer.clear();

    if size == 0 {
        match state.source.read_at(offset, &mut []) {
            Ok(IoReadStatus::Read(0)) => return Ok(0),
            Ok(IoReadStatus::Read(_)) => {
                state.last_io_error = Some("IoSource returned nonzero bytes for empty read".into());
                return Err(types::AVIF_RESULT_IO_ERROR);
            }
            Ok(IoReadStatus::WaitingOnIo) => return Err(types::AVIF_RESULT_WAITING_ON_IO),
            Err(err) => {
                state.last_io_error = Some(err.to_string());
                return Err(types::AVIF_RESULT_IO_ERROR);
            }
        }
    }

    let mut total_read: usize = 0;
    while total_read < size {
        let remaining = size - total_read;
        let chunk_len = remaining.min(IO_CHUNK_BYTES);
        let cur_offset = offset
            .checked_add(total_read as u64)
            .ok_or(types::AVIF_RESULT_IO_ERROR)?;

        let target_len = total_read
            .checked_add(chunk_len)
            .ok_or(types::AVIF_RESULT_OUT_OF_MEMORY)?;
        if state.buffer.len() < target_len {
            state
                .buffer
                .try_reserve(target_len - state.buffer.len())
                .map_err(|_| types::AVIF_RESULT_OUT_OF_MEMORY)?;
            state.buffer.resize(target_len, 0);
        }

        let dst = &mut state.buffer[total_read..total_read + chunk_len];
        match state.source.read_at(cur_offset, dst) {
            Ok(IoReadStatus::Read(0)) => {
                // Reached EOF; return whatever bytes were read so far.
                break;
            }
            Ok(IoReadStatus::Read(n)) => {
                if n > chunk_len {
                    state.last_io_error = Some(format!(
                        "IoSource reported {n} bytes read into a {chunk_len}-byte buffer"
                    ));
                    return Err(types::AVIF_RESULT_IO_ERROR);
                }
                total_read += n;
            }
            Ok(IoReadStatus::WaitingOnIo) => return Err(types::AVIF_RESULT_WAITING_ON_IO),
            Err(err) => {
                state.last_io_error = Some(err.to_string());
                return Err(types::AVIF_RESULT_IO_ERROR);
            }
        }
    }
    state.buffer.truncate(total_read);
    Ok(total_read)
}

// ---------------------------------------------------------------------------
// Decoder

/// Safe RAII wrapper around `avifDecoder` with explicit input lifetime and
/// callback ownership.
///
/// The lifetime `'io` ties any borrowed memory slice ([`Decoder::set_io_memory`])
/// or custom [`IoSource`] ([`Decoder::set_io`]) to the decoder, preventing
/// dangling pointers at compile time:
///
/// ```compile_fail,E0597
/// use avif::safe::Decoder;
/// let mut decoder = Decoder::new().unwrap();
/// {
///     let bytes = vec![0_u8; 16];
///     let _ = decoder.set_io_memory(&bytes);
/// }
/// drop(decoder);
/// ```
pub struct Decoder<'io> {
    raw: NonNull<types::avifDecoder>,
    custom_io: Option<CustomIo<'io>>,
    parsed: bool,
    _io_borrow: PhantomData<&'io [u8]>,
}

impl<'io> Decoder<'io> {
    /// Create a new `Decoder` initialized with libavif's default settings.
    pub fn new() -> Result<Self> {
        // SAFETY: `avifDecoderCreate` takes no arguments; null is checked.
        let ptr = unsafe { read::avifDecoderCreate() };
        let raw = NonNull::new(ptr)
            .ok_or_else(|| Error::out_of_memory("avifDecoderCreate returned null"))?;
        Ok(Self {
            raw,
            custom_io: None,
            parsed: false,
            _io_borrow: PhantomData,
        })
    }

    /// Convenience helper to decode a single image from a memory buffer into an
    /// owned [`Image`] using default settings.
    pub fn decode_memory(data: &[u8]) -> Result<Image> {
        let mut decoder = Decoder::new()?;
        decoder.read_memory(data)
    }

    /// Selected AV1/AV2 codec choice.
    #[must_use]
    pub fn codec_choice(&self) -> CodecChoice {
        // SAFETY: `self.raw` is live and owned by `self`.
        CodecChoice::from_raw(unsafe { self.raw.as_ref().codecChoice })
    }

    /// Select the underlying AV1/AV2 decoder codec.
    pub fn set_codec_choice(&mut self, choice: CodecChoice) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).codecChoice = choice.to_raw();
        }
        self
    }

    /// Maximum decoder thread count.
    #[must_use]
    pub fn max_threads(&self) -> u32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        let threads = unsafe { self.raw.as_ref().maxThreads };
        u32::try_from(threads.max(1)).unwrap_or(1)
    }

    /// Set the maximum decoder thread count (clamped to `1..=i32::MAX`).
    pub fn set_max_threads(&mut self, max_threads: u32) -> &mut Self {
        let clamped = max_threads.max(1).min(i32::MAX as u32) as i32;
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).maxThreads = clamped;
        }
        self
    }

    /// Select whether to decode the primary item, tracks, or auto-detect.
    ///
    /// When the decoder is already parsed with an attached IO source, this
    /// calls `avifDecoderSetSource` to switch sources and reset the decoding
    /// position. Before [`Self::parse`] (or after [`Self::clear_io`] or
    /// [`Self::read_memory`]), it only updates the requested source setting
    /// without invoking `avifDecoderReset`.
    pub fn set_source(&mut self, source: DecoderSource) -> Result<&mut Self> {
        if !self.parsed {
            // SAFETY: `self.raw` is uniquely owned by `self`.
            unsafe {
                (*self.raw.as_ptr()).requestedSource = source.to_raw();
            }
            return Ok(self);
        }
        // SAFETY: `self.raw` is live and owned by `self`.
        if unsafe { self.raw.as_ref().io.is_null() } {
            self.parsed = false;
            return Err(Error::from_result(types::AVIF_RESULT_IO_NOT_SET));
        }
        // SAFETY: `self.raw` is uniquely owned, parsed, and has an attached IO.
        let result = unsafe { read::avifDecoderSetSource(self.raw.as_ptr(), source.to_raw()) };
        if result != types::AVIF_RESULT_OK {
            self.parsed = false;
        }
        self.check_decoder_result(result)?;
        Ok(self)
    }

    /// Whether progressive layer decoding is enabled.
    #[must_use]
    pub fn allow_progressive(&self) -> bool {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().allowProgressive != 0 }
    }

    /// Enable or disable progressive layer decoding.
    pub fn set_allow_progressive(&mut self, allow: bool) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).allowProgressive = i32::from(allow);
        }
        self
    }

    /// Whether incremental decoding is enabled.
    #[must_use]
    pub fn allow_incremental(&self) -> bool {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().allowIncremental != 0 }
    }

    /// Enable or disable incremental decoding.
    pub fn set_allow_incremental(&mut self, allow: bool) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).allowIncremental = i32::from(allow);
        }
        self
    }

    /// Whether EXIF metadata parsing is skipped.
    #[must_use]
    pub fn ignore_exif(&self) -> bool {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().ignoreExif != 0 }
    }

    /// Skip or retain EXIF metadata during parse.
    pub fn set_ignore_exif(&mut self, ignore: bool) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).ignoreExif = i32::from(ignore);
        }
        self
    }

    /// Whether XMP metadata parsing is skipped.
    #[must_use]
    pub fn ignore_xmp(&self) -> bool {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().ignoreXMP != 0 }
    }

    /// Skip or retain XMP metadata during parse.
    pub fn set_ignore_xmp(&mut self, ignore: bool) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).ignoreXMP = i32::from(ignore);
        }
        self
    }

    /// Whether ICC profile parsing is skipped.
    #[must_use]
    pub fn ignore_icc(&self) -> bool {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().ignoreICC != 0 }
    }

    /// Skip or retain ICC profiles during parse.
    pub fn set_ignore_icc(&mut self, ignore: bool) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).ignoreICC = i32::from(ignore);
        }
        self
    }

    /// Maximum pixel count limit (`0` = unlimited).
    #[must_use]
    pub fn image_size_limit(&self) -> u32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().imageSizeLimit }
    }

    /// Set the maximum pixel count limit (`0` = unlimited).
    pub fn set_image_size_limit(&mut self, limit: u32) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).imageSizeLimit = limit;
        }
        self
    }

    /// Maximum image dimension (width or height) limit (`0` = unlimited).
    #[must_use]
    pub fn image_dimension_limit(&self) -> u32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().imageDimensionLimit }
    }

    /// Set the maximum image dimension limit (`0` = unlimited).
    pub fn set_image_dimension_limit(&mut self, limit: u32) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).imageDimensionLimit = limit;
        }
        self
    }

    /// Maximum frame count limit (`0` = unlimited).
    #[must_use]
    pub fn image_count_limit(&self) -> u32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().imageCountLimit }
    }

    /// Set the maximum frame count limit (`0` = unlimited).
    pub fn set_image_count_limit(&mut self, limit: u32) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).imageCountLimit = limit;
        }
        self
    }

    /// Active strictness validation flags.
    #[must_use]
    pub fn strict_flags(&self) -> StrictFlags {
        // SAFETY: `self.raw` is live and owned by `self`.
        StrictFlags::from_bits(unsafe { self.raw.as_ref().strictFlags })
    }

    /// Set strictness validation flags.
    pub fn set_strict_flags(&mut self, flags: StrictFlags) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).strictFlags = flags.bits();
        }
        self
    }

    /// Bind an in-memory AVIF byte slice to this decoder.
    ///
    /// The slice must outlive the decoder (`'io`). Any previously installed
    /// IO source and parsed container state are discarded first while
    /// preserving all decoder settings.
    pub fn set_io_memory(&mut self, data: &'io [u8]) -> Result<&mut Self> {
        self.try_clear_io()?;
        // SAFETY: `self.raw` is uniquely owned by `self`; `data` is valid for
        // `'io` (which outlives `self`), and `try_clear_io` already detached
        // any prior IO and parsed state.
        let result =
            unsafe { read::avifDecoderSetIOMemory(self.raw.as_ptr(), data.as_ptr(), data.len()) };
        if result != types::AVIF_RESULT_OK {
            return Err(Error::from_result(result));
        }
        Ok(self)
    }

    /// Install a custom [`IoSource`] owned by this decoder for lifetime `'io`.
    ///
    /// Any previously installed IO source and parsed container state are
    /// discarded first while preserving all decoder settings.
    pub fn set_io<S: IoSource + 'io>(&mut self, source: S) -> &mut Self {
        let new_io = CustomIo::new(source);
        let new_io_ptr = new_io.io_ptr();
        self.clear_io();
        // SAFETY: `self.raw` is uniquely owned by `self`; `new_io_ptr` points to
        // a valid heap-allocated `avifIO` whose `destroy` pointer is `None`,
        // and `clear_io` already detached any prior IO and parsed state.
        unsafe { read::avifDecoderSetIO(self.raw.as_ptr(), new_io_ptr) };
        self.custom_io = Some(new_io);
        self
    }

    /// Detach and drop any active IO source on this decoder, discarding any
    /// parsed container state while preserving decoder settings.
    pub fn clear_io(&mut self) {
        self.try_clear_io().unwrap_or_else(|_| {
            handle_alloc_error(Layout::new::<types::avifDecoder>());
        });
    }

    /// Parse the AVIF container headers from the configured IO source.
    pub fn parse(&mut self) -> Result<()> {
        self.parsed = false;
        // SAFETY: `self.raw` is uniquely owned by `self`, and any active IO
        // source is valid for the duration of this call.
        let result = unsafe { read::avifDecoderParse(self.raw.as_ptr()) };
        self.resume_if_io_panicked();
        if result == types::AVIF_RESULT_OK {
            self.parsed = true;
            Ok(())
        } else {
            Err(self.error_from_result(result))
        }
    }

    /// Decode the next image frame in the parsed AVIF stream.
    pub fn next_image(&mut self) -> Result<()> {
        if !self.parsed {
            return Err(Error::invalid_argument(
                "Decoder::parse must succeed before calling next_image",
            ));
        }
        // SAFETY: `self.raw` is uniquely owned and parsed.
        let result = unsafe { read::avifDecoderNextImage(self.raw.as_ptr()) };
        self.check_decoder_result(result)
    }

    /// Decode a specific 0-based frame index in the parsed AVIF stream.
    pub fn nth_image(&mut self, frame_index: u32) -> Result<()> {
        if !self.parsed {
            return Err(Error::invalid_argument(
                "Decoder::parse must succeed before calling nth_image",
            ));
        }
        // SAFETY: `self.raw` is uniquely owned and parsed.
        let result = unsafe { read::avifDecoderNthImage(self.raw.as_ptr(), frame_index) };
        self.check_decoder_result(result)
    }

    /// Reset decoding position back to before the first frame while retaining
    /// parsed container state.
    ///
    /// Requires a preceding successful [`Self::parse`] (or [`Self::read`])
    /// with an active IO source still attached.
    pub fn reset(&mut self) -> Result<()> {
        if !self.parsed {
            return Err(Error::invalid_argument(
                "Decoder::parse must succeed before calling reset",
            ));
        }
        // SAFETY: `self.raw` is live and owned by `self`.
        if unsafe { self.raw.as_ref().io.is_null() } {
            self.parsed = false;
            return Err(Error::from_result(types::AVIF_RESULT_IO_NOT_SET));
        }
        // SAFETY: `self.raw` is uniquely owned, parsed, and has an attached IO.
        let result = unsafe { read::avifDecoderReset(self.raw.as_ptr()) };
        if result != types::AVIF_RESULT_OK {
            self.parsed = false;
        }
        self.check_decoder_result(result)
    }

    /// Parse and decode a single image from the currently configured IO source
    /// into a newly owned [`Image`].
    pub fn read(&mut self) -> Result<Image> {
        let dst = Image::new_empty()?;
        self.parsed = false;
        // SAFETY: `self.raw` and `dst.raw` are distinct valid live objects
        // (`types::avifImage` and `types::avifImage` share identical C layout).
        let result = unsafe { read::avifDecoderRead(self.raw.as_ptr(), dst.raw.as_ptr().cast()) };
        self.check_decoder_result(result)?;
        self.parsed = true;
        Ok(dst)
    }

    /// Parse and decode a single image from a temporary memory slice into a
    /// newly owned [`Image`].
    ///
    /// Unlike [`Self::set_io_memory`], `data` does not need to outlive `self`:
    /// decoding runs on a temporary `avifDecoder` carrying `self`'s settings
    /// that is destroyed before this method returns, and any previous IO
    /// source and parsed state on `self` are cleared so neither `decoder->io`
    /// nor cached container items can retain pointers into `data`.
    pub fn read_memory(&mut self, data: &[u8]) -> Result<Image> {
        self.try_clear_io()?;
        let dst = Image::new_empty()?;

        struct TempDecoder {
            raw: NonNull<types::avifDecoder>,
        }
        impl Drop for TempDecoder {
            fn drop(&mut self) {
                // SAFETY: `self.raw` came from `avifDecoderCreate` and is
                // destroyed exactly once here, freeing parsed container items,
                // decoded image state, and the memory reader before `data` can
                // end its borrow.
                unsafe { read::avifDecoderDestroy(self.raw.as_ptr()) };
            }
        }

        let temp = TempDecoder {
            raw: self.create_raw_with_settings()?,
        };
        // SAFETY: `temp.raw` is uniquely owned; `data` stays alive for the
        // entirety of this function and `temp` is destroyed before returning.
        let set_result =
            unsafe { read::avifDecoderSetIOMemory(temp.raw.as_ptr(), data.as_ptr(), data.len()) };
        if set_result != types::AVIF_RESULT_OK {
            return Err(Error::from_result(set_result));
        }

        // SAFETY: `temp.raw` has a live memory reader for `data` and `dst.raw`
        // is a distinct valid `avifImage`.
        let result = unsafe { read::avifDecoderRead(temp.raw.as_ptr(), dst.raw.as_ptr().cast()) };

        // Propagate scalar stats and diagnostics (no pointers) back to `self`.
        // SAFETY: `self.raw` and `temp.raw` are distinct live `avifDecoder`
        // structs.
        unsafe {
            let self_raw = self.raw.as_mut();
            let temp_raw = temp.raw.as_ref();
            self_raw.diag = temp_raw.diag;
            if result == types::AVIF_RESULT_OK {
                self_raw.ioStats = temp_raw.ioStats;
            }
        }

        if result == types::AVIF_RESULT_OK {
            Ok(dst)
        } else {
            Err(self.error_from_result(result))
        }
    }

    /// Borrow the decoder's current `avifImage` (populated with container
    /// metadata after [`Self::parse`] and decoded planes after
    /// [`Self::next_image`] / [`Self::nth_image`]).
    #[must_use]
    pub fn image(&self) -> Option<ImageRef<'_>> {
        if !self.parsed {
            return None;
        }
        // SAFETY: `self.raw` is live and owned by `self`.
        let img_ptr = unsafe { self.raw.as_ref().image }.cast::<types::avifImage>();
        let non_null = NonNull::new(img_ptr)?;
        // SAFETY: `decoder->image` is owned by `self` and stays unmodified for
        // the duration of the `&self` borrow.
        Some(unsafe { ImageRef::from_raw(non_null) })
    }

    /// 0-based index of the most recently decoded frame (`-1` before the first frame).
    #[must_use]
    pub fn image_index(&self) -> i32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().imageIndex }
    }

    /// Total number of images/frames reported after [`Self::parse`].
    #[must_use]
    pub fn image_count(&self) -> u32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        let count = unsafe { self.raw.as_ref().imageCount };
        u32::try_from(count.max(0)).unwrap_or(0)
    }

    /// Whether an alpha plane was detected during [`Self::parse`].
    #[must_use]
    pub fn alpha_present(&self) -> bool {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().alphaPresent != 0 }
    }

    /// Whether an image sequence track (`avis`) was detected during [`Self::parse`].
    #[must_use]
    pub fn image_sequence_track_present(&self) -> bool {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().imageSequenceTrackPresent != 0 }
    }

    /// Progressive state of the parsed source.
    #[must_use]
    pub fn progressive_state(&self) -> ProgressiveState {
        // SAFETY: `self.raw` is live and owned by `self`.
        ProgressiveState::from_raw(unsafe { self.raw.as_ref().progressiveState })
    }

    /// Media timescale in Hz for image sequences.
    #[must_use]
    pub fn timescale(&self) -> u64 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().timescale }
    }

    /// Total sequence playback duration in seconds.
    #[must_use]
    pub fn duration(&self) -> f64 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().duration }
    }

    /// Total sequence playback duration in timescale units.
    #[must_use]
    pub fn duration_in_timescales(&self) -> u64 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().durationInTimescales }
    }

    /// Sequence repetition count (may be [`REPETITION_COUNT_INFINITE`] or
    /// [`REPETITION_COUNT_UNKNOWN`]).
    #[must_use]
    pub fn repetition_count(&self) -> i32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().repetitionCount }
    }

    /// Timing of the currently decoded frame.
    #[must_use]
    pub fn image_timing(&self) -> ImageTiming {
        // SAFETY: `self.raw` is live and owned by `self`.
        let t = unsafe { self.raw.as_ref().imageTiming };
        ImageTiming {
            timescale: t.timescale,
            pts: t.pts,
            pts_in_timescales: t.ptsInTimescales,
            duration: t.duration,
            duration_in_timescales: t.durationInTimescales,
        }
    }

    /// OBU byte-size statistics from the most recent read.
    #[must_use]
    pub fn io_stats(&self) -> IoStats {
        // SAFETY: `self.raw` is live and owned by `self`.
        let stats = unsafe { self.raw.as_ref().ioStats };
        IoStats {
            color_obu_size: stats.colorOBUSize,
            alpha_obu_size: stats.alphaOBUSize,
        }
    }

    /// Number of decoded top rows available (for incremental decoding).
    ///
    /// Returns `0` when the decoder is not currently in a parsed state.
    #[must_use]
    pub fn decoded_row_count(&self) -> u32 {
        if !self.parsed {
            return 0;
        }
        // SAFETY: `self.raw` is live and owned by `self`.
        let raw = unsafe { self.raw.as_ref() };
        if raw.data.is_null() || raw.image.is_null() {
            return 0;
        }
        // SAFETY: `self.raw` is live, parsed, and both `decoder->data` and
        // `decoder->image` are non-null.
        unsafe { read::avifDecoderDecodedRowCount(self.raw.as_ptr()) }
    }

    /// Whether `frame_index` is a keyframe (requires a successful [`Self::parse`]).
    #[must_use]
    pub fn is_keyframe(&self, frame_index: u32) -> Option<bool> {
        if !self.parsed {
            return None;
        }
        // SAFETY: `self.raw` is live and parsed.
        Some(unsafe { read::avifDecoderIsKeyframe(self.raw.as_ptr(), frame_index) != 0 })
    }

    /// Nearest keyframe at or before `frame_index` (requires a successful [`Self::parse`]).
    #[must_use]
    pub fn nearest_keyframe(&self, frame_index: u32) -> Option<u32> {
        if !self.parsed {
            return None;
        }
        // SAFETY: `self.raw` is live and parsed.
        Some(unsafe { read::avifDecoderNearestKeyframe(self.raw.as_ptr(), frame_index) })
    }

    /// Query timing for a specific frame index without decoding it.
    pub fn nth_image_timing(&self, frame_index: u32) -> Result<ImageTiming> {
        if !self.parsed {
            return Err(Error::invalid_argument(
                "Decoder::parse must succeed before calling nth_image_timing",
            ));
        }
        let mut timing = types::avifImageTiming {
            timescale: 0,
            pts: 0.0,
            ptsInTimescales: 0,
            duration: 0.0,
            durationInTimescales: 0,
        };
        // SAFETY: `self.raw` is live and parsed; `timing` is a valid output struct.
        let result =
            unsafe { read::avifDecoderNthImageTiming(self.raw.as_ptr(), frame_index, &raw mut timing) };
        check_result(result)?;
        Ok(ImageTiming {
            timescale: timing.timescale,
            pts: timing.pts,
            pts_in_timescales: timing.ptsInTimescales,
            duration: timing.duration,
            duration_in_timescales: timing.durationInTimescales,
        })
    }

    /// Query the maximal input byte extent needed to decode `frame_index`.
    pub fn nth_image_max_extent(&self, frame_index: u32) -> Result<Extent> {
        if !self.parsed {
            return Err(Error::invalid_argument(
                "Decoder::parse must succeed before calling nth_image_max_extent",
            ));
        }
        let mut extent = types::avifExtent { offset: 0, size: 0 };
        // SAFETY: `self.raw` is live and parsed; `extent` is a valid output struct.
        let result = unsafe {
            read::avifDecoderNthImageMaxExtent(self.raw.as_ptr(), frame_index, &raw mut extent)
        };
        check_result(result)?;
        Ok(Extent {
            offset: extent.offset,
            size: extent.size,
        })
    }

    /// Return the current diagnostic string from `avifDecoder.diag`, if non-empty.
    #[must_use]
    pub fn diagnostics(&self) -> Option<String> {
        // SAFETY: `self.raw` is live and owned by `self`.
        let error_buf = unsafe { &self.raw.as_ref().diag.error };
        read_diagnostics_buf(error_buf)
    }

    fn copy_settings(src: &types::avifDecoder, dst: &mut types::avifDecoder) {
        dst.codecChoice = src.codecChoice;
        dst.maxThreads = src.maxThreads;
        dst.requestedSource = src.requestedSource;
        dst.allowProgressive = src.allowProgressive;
        dst.allowIncremental = src.allowIncremental;
        dst.ignoreExif = src.ignoreExif;
        dst.ignoreXMP = src.ignoreXMP;
        dst.imageSizeLimit = src.imageSizeLimit;
        dst.imageDimensionLimit = src.imageDimensionLimit;
        dst.imageCountLimit = src.imageCountLimit;
        dst.strictFlags = src.strictFlags;
        dst.imageContentToDecode = src.imageContentToDecode;
        dst.ignoreICC = src.ignoreICC;
    }

    fn create_raw_with_settings(&self) -> Result<NonNull<types::avifDecoder>> {
        // SAFETY: `avifDecoderCreate` takes no arguments; null is checked.
        let ptr = unsafe { read::avifDecoderCreate() };
        let mut raw = NonNull::new(ptr)
            .ok_or_else(|| Error::out_of_memory("avifDecoderCreate returned null"))?;
        // SAFETY: `self.raw` and `raw` are distinct live `avifDecoder` structs.
        unsafe {
            Self::copy_settings(self.raw.as_ref(), raw.as_mut());
        }
        Ok(raw)
    }

    fn try_clear_io(&mut self) -> Result<()> {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        let has_parsed_state = unsafe {
            let raw = self.raw.as_ref();
            !raw.data.is_null() || !raw.image.is_null()
        };
        if has_parsed_state {
            // Allocate the replacement before mutating `self` so OOM leaves
            // `self` unchanged. Recreating `avifDecoder` destroys `data`
            // (including any cached pointers into persistent IO buffers) and
            // `image` while preserving all caller-configured settings.
            let fresh = self.create_raw_with_settings()?;
            self.parsed = false;
            let old = mem::replace(&mut self.raw, fresh);
            // SAFETY: `old` came from `avifDecoderCreate` and is destroyed
            // before dropping `self.custom_io` so `old->io` never dangles.
            unsafe { read::avifDecoderDestroy(old.as_ptr()) };
        } else {
            self.parsed = false;
            // SAFETY: `self.raw` is uniquely owned by `self`; setting `io` to
            // null destroys any libavif-owned reader and clears `decoder->io`.
            unsafe {
                read::avifDecoderSetIO(self.raw.as_ptr(), ptr::null_mut());
                let raw = self.raw.as_mut();
                raw.diag.error.fill(0);
                raw.ioStats.colorOBUSize = 0;
                raw.ioStats.alphaOBUSize = 0;
            }
        }
        self.custom_io = None;
        Ok(())
    }

    fn resume_if_io_panicked(&mut self) {
        if let Some(payload) = self.custom_io.as_mut().and_then(CustomIo::take_panic) {
            resume_unwind(payload);
        }
    }

    fn error_from_result(&mut self, result: types::avifResult) -> Error {
        let io_err = self
            .custom_io
            .as_mut()
            .and_then(CustomIo::take_last_io_error);
        let diag = self.diagnostics().or(io_err);
        Error::from_result_with_diag(result, diag)
    }

    fn check_decoder_result(&mut self, result: types::avifResult) -> Result<()> {
        self.resume_if_io_panicked();
        if result == types::AVIF_RESULT_OK {
            Ok(())
        } else {
            Err(self.error_from_result(result))
        }
    }
}

impl fmt::Debug for Decoder<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Decoder")
            .field("codec_choice", &self.codec_choice())
            .field("max_threads", &self.max_threads())
            .field("parsed", &self.parsed)
            .field("image_count", &self.image_count())
            .field("alpha_present", &self.alpha_present())
            .finish()
    }
}

impl Drop for Decoder<'_> {
    fn drop(&mut self) {
        // Destroy the C `avifDecoder` FIRST while any `CustomIo` allocation is
        // still alive at its heap address. Because `CustomIo` leaves
        // `avifIO::destroy` as `None`, `avifDecoderDestroy` does not touch
        // `self.custom_io` (and properly frees any libavif memory reader).
        // SAFETY: `self.raw` came from `avifDecoderCreate` and is destroyed
        // exactly once here.
        unsafe { read::avifDecoderDestroy(self.raw.as_ptr()) };
        // Now drop `self.custom_io` in normal Rust code.
        self.custom_io = None;
    }
}

// ---------------------------------------------------------------------------
// Encoder

/// Safe RAII wrapper around `avifEncoder` (`avifEncoderCreate` / `avifEncoderDestroy`).
///
/// Consuming methods ([`Encoder::write`] and [`Encoder::finish`]) enforce
/// libavif's single-use encoder contract at compile time:
///
/// ```compile_fail,E0382
/// use avif::safe::{Encoder, Image, PixelFormat};
/// let img = Image::new(4, 4, 8, PixelFormat::Yuv444).unwrap();
/// let enc = Encoder::new().unwrap();
/// let _ = enc.write(&img);
/// let _ = enc.write(&img);
/// ```
pub struct Encoder {
    raw: NonNull<types::avifEncoder>,
}

// SAFETY: `Encoder` uniquely owns its `avifEncoder` allocation and internal
// codec state with no thread-local affinity.
unsafe impl Send for Encoder {}

impl Encoder {
    /// Create a new `Encoder` initialized with libavif's default settings.
    pub fn new() -> Result<Self> {
        // SAFETY: `avifEncoderCreate` takes no arguments; null is checked.
        let ptr = unsafe { write::avifEncoderCreate() };
        let raw = NonNull::new(ptr)
            .ok_or_else(|| Error::out_of_memory("avifEncoderCreate returned null"))?;
        Ok(Self { raw })
    }

    /// Selected encoder codec choice.
    #[must_use]
    pub fn codec_choice(&self) -> CodecChoice {
        // SAFETY: `self.raw` is live and owned by `self`.
        CodecChoice::from_raw(unsafe { self.raw.as_ref().codecChoice })
    }

    /// Select the underlying AV1/AV2 encoder codec.
    pub fn set_codec_choice(&mut self, choice: CodecChoice) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).codecChoice = choice.to_raw();
        }
        self
    }

    /// Maximum thread count configured on the encoder.
    #[must_use]
    pub fn max_threads(&self) -> u32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        let threads = unsafe { self.raw.as_ref().maxThreads };
        u32::try_from(threads.max(1)).unwrap_or(1)
    }

    /// Set the maximum thread count (clamped to `1..=i32::MAX`).
    pub fn set_max_threads(&mut self, max_threads: u32) -> &mut Self {
        let clamped = max_threads.max(1).min(i32::MAX as u32) as i32;
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).maxThreads = clamped;
        }
        self
    }

    /// Configured encoder speed (`SPEED_DEFAULT` or `0..=10`).
    #[must_use]
    pub fn speed(&self) -> i32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().speed }
    }

    /// Set encoder speed (`SPEED_DEFAULT` (`-1`) or `0..=10`).
    pub fn set_speed(&mut self, speed: i32) -> Result<&mut Self> {
        if speed != SPEED_DEFAULT && !(SPEED_SLOWEST..=SPEED_FASTEST).contains(&speed) {
            return Err(Error::invalid_argument(format!(
                "speed ({speed}) must be SPEED_DEFAULT (-1) or in 0..=10"
            )));
        }
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).speed = speed;
        }
        Ok(self)
    }

    /// Configured color quality (`QUALITY_DEFAULT` or `0..=100`).
    #[must_use]
    pub fn quality(&self) -> i32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().quality }
    }

    /// Set color quality (`QUALITY_DEFAULT` (`-1`) or `0..=100`).
    pub fn set_quality(&mut self, quality: i32) -> Result<&mut Self> {
        if quality != QUALITY_DEFAULT && !(QUALITY_WORST..=QUALITY_BEST).contains(&quality) {
            return Err(Error::invalid_argument(format!(
                "quality ({quality}) must be QUALITY_DEFAULT (-1) or in 0..=100"
            )));
        }
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).quality = quality;
        }
        Ok(self)
    }

    /// Configured alpha quality (`QUALITY_DEFAULT` or `0..=100`).
    #[must_use]
    pub fn quality_alpha(&self) -> i32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().qualityAlpha }
    }

    /// Set alpha quality (`QUALITY_DEFAULT` (`-1`) or `0..=100`).
    pub fn set_quality_alpha(&mut self, quality: i32) -> Result<&mut Self> {
        if quality != QUALITY_DEFAULT && !(QUALITY_WORST..=QUALITY_BEST).contains(&quality) {
            return Err(Error::invalid_argument(format!(
                "quality_alpha ({quality}) must be QUALITY_DEFAULT (-1) or in 0..=100"
            )));
        }
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).qualityAlpha = quality;
        }
        Ok(self)
    }

    /// Keyframe interval for image sequences (`0` = unrestricted).
    #[must_use]
    pub fn keyframe_interval(&self) -> i32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().keyframeInterval }
    }

    /// Set keyframe interval for image sequences (`>= 0`).
    pub fn set_keyframe_interval(&mut self, interval: i32) -> Result<&mut Self> {
        if interval < 0 {
            return Err(Error::invalid_argument(
                "keyframe_interval must be non-negative",
            ));
        }
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).keyframeInterval = interval;
        }
        Ok(self)
    }

    /// Media timescale in Hz for image sequences.
    #[must_use]
    pub fn timescale(&self) -> u64 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().timescale }
    }

    /// Set media timescale in Hz for image sequences.
    pub fn set_timescale(&mut self, timescale: u64) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).timescale = timescale;
        }
        self
    }

    /// Sequence repetition count.
    #[must_use]
    pub fn repetition_count(&self) -> i32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().repetitionCount }
    }

    /// Set sequence repetition count (non-negative or [`REPETITION_COUNT_INFINITE`]).
    pub fn set_repetition_count(&mut self, count: i32) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).repetitionCount = count;
        }
        self
    }

    /// Log2 of horizontal tile rows (`0..=6`).
    #[must_use]
    pub fn tile_rows_log2(&self) -> i32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().tileRowsLog2 }
    }

    /// Set log2 of tile rows (`0..=6`).
    pub fn set_tile_rows_log2(&mut self, log2: i32) -> Result<&mut Self> {
        if !(0..=6).contains(&log2) {
            return Err(Error::invalid_argument(format!(
                "tile_rows_log2 ({log2}) must be in 0..=6"
            )));
        }
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).tileRowsLog2 = log2;
        }
        Ok(self)
    }

    /// Log2 of vertical tile columns (`0..=6`).
    #[must_use]
    pub fn tile_cols_log2(&self) -> i32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().tileColsLog2 }
    }

    /// Set log2 of tile columns (`0..=6`).
    pub fn set_tile_cols_log2(&mut self, log2: i32) -> Result<&mut Self> {
        if !(0..=6).contains(&log2) {
            return Err(Error::invalid_argument(format!(
                "tile_cols_log2 ({log2}) must be in 0..=6"
            )));
        }
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).tileColsLog2 = log2;
        }
        Ok(self)
    }

    /// Whether automatic tiling is enabled.
    #[must_use]
    pub fn auto_tiling(&self) -> bool {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().autoTiling != 0 }
    }

    /// Enable or disable automatic tiling.
    pub fn set_auto_tiling(&mut self, auto: bool) -> &mut Self {
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).autoTiling = i32::from(auto);
        }
        self
    }

    /// Number of extra spatial layers (`0..MAX_AV1_LAYER_COUNT`).
    #[must_use]
    pub fn extra_layer_count(&self) -> u32 {
        // SAFETY: `self.raw` is live and owned by `self`.
        unsafe { self.raw.as_ref().extraLayerCount }
    }

    /// Set the number of extra spatial layers (`0..MAX_AV1_LAYER_COUNT`).
    pub fn set_extra_layer_count(&mut self, count: u32) -> Result<&mut Self> {
        if count >= MAX_AV1_LAYER_COUNT {
            return Err(Error::invalid_argument(format!(
                "extra_layer_count ({count}) must be < {MAX_AV1_LAYER_COUNT}"
            )));
        }
        // SAFETY: `self.raw` is uniquely owned by `self`.
        unsafe {
            (*self.raw.as_ptr()).extraLayerCount = count;
        }
        Ok(self)
    }

    /// Set or clear (`value = None`) a codec-specific string option.
    pub fn set_codec_specific_option(
        &mut self,
        key: &str,
        value: Option<&str>,
    ) -> Result<&mut Self> {
        let c_key = CString::new(key)
            .map_err(|_| Error::invalid_argument("codec-specific option key contains interior NUL"))?;
        let c_value = match value {
            Some(v) => Some(CString::new(v).map_err(|_| {
                Error::invalid_argument("codec-specific option value contains interior NUL")
            })?),
            None => None,
        };
        let value_ptr = c_value.as_ref().map_or(ptr::null(), |v| v.as_ptr());
        // SAFETY: `self.raw` is uniquely owned by `self`; `c_key` and `c_value`
        // are valid NUL-terminated C strings live for the duration of the call.
        let result = unsafe {
            write::avifEncoderSetCodecSpecificOption(self.raw.as_ptr(), c_key.as_ptr(), value_ptr)
        };
        if result == types::AVIF_RESULT_OK {
            Ok(self)
        } else {
            Err(self.error_from_result(result))
        }
    }

    /// Add one image frame to the encoder (for multi-frame sequences or custom
    /// flags).
    pub fn add_image(
        &mut self,
        image: &Image,
        duration_in_timescales: u64,
        flags: AddImageFlags,
    ) -> Result<()> {
        self.add_image_ref(image.as_ref(), duration_in_timescales, flags)
    }

    /// Add one borrowed [`ImageRef`] frame to the encoder.
    pub fn add_image_ref(
        &mut self,
        image: ImageRef<'_>,
        duration_in_timescales: u64,
        flags: AddImageFlags,
    ) -> Result<()> {
        // SAFETY: `self.raw` is uniquely owned by `self` and `image.raw` is a
        // valid `avifImage` (`types::avifImage` and `types::avifImage` share
        // identical C layout).
        let result = unsafe {
            write::avifEncoderAddImage(
                self.raw.as_ptr(),
                image.raw.as_ptr().cast(),
                duration_in_timescales,
                flags.bits(),
            )
        };
        if result == types::AVIF_RESULT_OK {
            Ok(())
        } else {
            Err(self.error_from_result(result))
        }
    }

    /// Finish encoding all added frames and return the encoded AVIF bytes.
    ///
    /// Consumes `self` because a libavif `avifEncoder` cannot be reused after
    /// `avifEncoderFinish`.
    pub fn finish(self) -> Result<RwData> {
        let (data, _) = self.finish_with_stats()?;
        Ok(data)
    }

    /// Finish encoding all added frames and return both the encoded AVIF bytes
    /// and [`IoStats`].
    pub fn finish_with_stats(self) -> Result<(RwData, IoStats)> {
        let mut output = RwData::new();
        // SAFETY: `self.raw` is uniquely owned by `self`; `output.raw` is a
        // zero-initialized `avifRWData` (`types::avifRWData` and
        // `types::avifRWData` share identical C layout).
        let result =
            unsafe { write::avifEncoderFinish(self.raw.as_ptr(), (&raw mut output.raw).cast()) };
        if result == types::AVIF_RESULT_OK {
            let stats = self.io_stats();
            Ok((output, stats))
        } else {
            Err(self.error_from_result(result))
        }
    }

    /// Encode a single still [`Image`] and return the encoded AVIF bytes.
    ///
    /// Consumes `self` because a libavif `avifEncoder` cannot be reused after
    /// `avifEncoderWrite`.
    pub fn write(self, image: &Image) -> Result<RwData> {
        self.write_ref(image.as_ref())
    }

    /// Encode a single still [`ImageRef`] and return the encoded AVIF bytes.
    pub fn write_ref(self, image: ImageRef<'_>) -> Result<RwData> {
        let (data, _) = self.write_ref_with_stats(image)?;
        Ok(data)
    }

    /// Encode a single still [`Image`] and return both the encoded AVIF bytes
    /// and [`IoStats`].
    pub fn write_with_stats(self, image: &Image) -> Result<(RwData, IoStats)> {
        self.write_ref_with_stats(image.as_ref())
    }

    /// Encode a single still [`ImageRef`] and return both the encoded AVIF
    /// bytes and [`IoStats`].
    pub fn write_ref_with_stats(self, image: ImageRef<'_>) -> Result<(RwData, IoStats)> {
        let mut output = RwData::new();
        // SAFETY: `self.raw` is uniquely owned by `self`, `image.raw` is a
        // valid `avifImage`, and `output.raw` is a zero-initialized `avifRWData`.
        let result = unsafe {
            write::avifEncoderWrite(
                self.raw.as_ptr(),
                image.raw.as_ptr().cast(),
                (&raw mut output.raw).cast(),
            )
        };
        if result == types::AVIF_RESULT_OK {
            let stats = self.io_stats();
            Ok((output, stats))
        } else {
            Err(self.error_from_result(result))
        }
    }

    /// OBU byte-size statistics from the most recent write.
    #[must_use]
    pub fn io_stats(&self) -> IoStats {
        // SAFETY: `self.raw` is live and owned by `self`.
        let stats = unsafe { self.raw.as_ref().ioStats };
        IoStats {
            color_obu_size: stats.colorOBUSize,
            alpha_obu_size: stats.alphaOBUSize,
        }
    }

    /// Return the current diagnostic string from `avifEncoder.diag`, if non-empty.
    #[must_use]
    pub fn diagnostics(&self) -> Option<String> {
        // SAFETY: `self.raw` is live and owned by `self`.
        let error_buf = unsafe { &self.raw.as_ref().diag.error };
        read_diagnostics_buf(error_buf)
    }

    fn error_from_result(&self, result: types::avifResult) -> Error {
        Error::from_result_with_diag(result, self.diagnostics())
    }
}

impl fmt::Debug for Encoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Encoder")
            .field("codec_choice", &self.codec_choice())
            .field("max_threads", &self.max_threads())
            .field("speed", &self.speed())
            .field("quality", &self.quality())
            .field("quality_alpha", &self.quality_alpha())
            .finish()
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: `self.raw` came from `avifEncoderCreate` and is destroyed
        // exactly once here.
        unsafe { write::avifEncoderDestroy(self.raw.as_ptr()) };
    }
}

// ---------------------------------------------------------------------------
// Free helper functions

/// Check whether `input` starts with a compatible AVIF/AVIS `ftyp` box without
/// allocating.
#[must_use]
pub fn peek_compatible_file_type(input: &[u8]) -> bool {
    let ro = types::avifROData {
        data: input.as_ptr(),
        size: input.len(),
    };
    // SAFETY: `ro.data` is valid for `ro.size` readable bytes.
    unsafe { read::avifPeekCompatibleFileType(&raw const ro) != 0 }
}

/// Return libavif's version string (e.g. `"1.4.2"`).
#[must_use]
pub fn version() -> &'static str {
    // SAFETY: `avifVersion` returns a pointer to a static NUL-terminated ASCII string.
    let ptr = unsafe { avif::avifVersion() };
    if ptr.is_null() {
        return "";
    }
    // SAFETY: `ptr` is non-null and points to a static NUL-terminated string.
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap_or("")
}

/// Return a human-readable summary of available codec versions.
#[must_use]
pub fn codec_versions() -> String {
    let mut buf = [0 as c_char; 256];
    // SAFETY: `buf` has length 256 as required by `avifCodecVersions(char outBuffer[256])`.
    unsafe { avif::avifCodecVersions(buf.as_mut_ptr()) };
    read_diagnostics_buf(&buf).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Internal cross-module C ABI layout assertions

#[cfg(test)]
mod layout_tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn cross_module_c_abi_layouts_match() {
        macro_rules! same_layout {
            ($a:ty, $b:ty, [$($field:ident),* $(,)?]) => {
                assert_eq!(size_of::<$a>(), size_of::<$b>(), concat!(stringify!($a), " vs ", stringify!($b), " size"));
                assert_eq!(align_of::<$a>(), align_of::<$b>(), concat!(stringify!($a), " vs ", stringify!($b), " align"));
                $(
                    assert_eq!(
                        offset_of!($a, $field),
                        offset_of!($b, $field),
                        concat!(stringify!($a), "::", stringify!($field))
                    );
                )*
            };
        }

        same_layout!(types::avifRWData, types::avifRWData, [data, size]);
        same_layout!(types::avifRWData, types::avifRWData, [data, size]);
        same_layout!(types::avifROData, types::avifROData, [data, size]);
        same_layout!(
            types::avifIO,
            types::avifIO,
            [destroy, read, write, sizeHint, persistent, data]
        );
        same_layout!(
            types::avifRGBImage,
            types::avifRGBImage,
            [
                width,
                height,
                depth,
                format,
                chromaUpsampling,
                chromaDownsampling,
                avoidLibYUV,
                ignoreAlpha,
                alphaPremultiplied,
                isFloat,
                maxThreads,
                pixels,
                rowBytes
            ]
        );
        same_layout!(
            types::avifRGBImage,
            types::avifRGBImage,
            [
                width,
                height,
                depth,
                format,
                chromaUpsampling,
                chromaDownsampling,
                avoidLibYUV,
                ignoreAlpha,
                alphaPremultiplied,
                isFloat,
                maxThreads,
                pixels,
                rowBytes
            ]
        );

        macro_rules! check_image {
            ($other:ty) => {
                same_layout!(
                    types::avifImage,
                    $other,
                    [
                        width,
                        height,
                        depth,
                        yuvFormat,
                        yuvRange,
                        yuvChromaSamplePosition,
                        yuvPlanes,
                        yuvRowBytes,
                        imageOwnsYUVPlanes,
                        alphaPlane,
                        alphaRowBytes,
                        imageOwnsAlphaPlane,
                        alphaPremultiplied,
                        icc,
                        colorPrimaries,
                        transferCharacteristics,
                        matrixCoefficients,
                        clli,
                        transformFlags,
                        pasp,
                        clap,
                        irot,
                        imir,
                        exif,
                        xmp,
                        properties,
                        numProperties,
                        gainMap
                    ]
                );
            };
        }
        check_image!(types::avifImage);
        check_image!(types::avifImage);
        check_image!(types::avifImage);
        check_image!(types::avifImage);
        check_image!(types::avifImage);
    }
}
