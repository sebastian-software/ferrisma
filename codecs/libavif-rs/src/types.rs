// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

//! The C-ABI types and constants that the libavif modules share.
//!
//! They follow `include/avif/avif.h` and `include/avif/internal.h` of the
//! pinned original, in the order of those headers. `tools/check_abi.py`
//! compares every record with the original C layout.

use crate::read::avifDecoderData;
use crate::write::avifEncoderData;

// ---- avif.h ----

pub type avifBool = i32;

pub const AVIF_TRUE: avifBool = 1;
pub const AVIF_FALSE: avifBool = 0;
pub const AVIF_DIAGNOSTICS_ERROR_BUFFER_SIZE: i32 = 256;
pub const AVIF_DEFAULT_IMAGE_SIZE_LIMIT: i32 = 16384 * 16384;
pub const AVIF_DEFAULT_IMAGE_DIMENSION_LIMIT: i32 = 32768;
pub const AVIF_DEFAULT_IMAGE_COUNT_LIMIT: i32 = 12 * 3600 * 60;
pub const AVIF_QUALITY_DEFAULT: i32 = -1;
pub const AVIF_QUALITY_LOSSLESS: i32 = 100;
pub const AVIF_QUANTIZER_LOSSLESS: i32 = 0;
pub const AVIF_QUANTIZER_BEST_QUALITY: i32 = 0;
pub const AVIF_QUANTIZER_WORST_QUALITY: i32 = 63;
pub const AVIF_PLANE_COUNT_YUV: i32 = 3;
pub const AVIF_SPEED_DEFAULT: i32 = -1;
pub const AVIF_REPETITION_COUNT_INFINITE: i32 = -1;
pub const AVIF_REPETITION_COUNT_UNKNOWN: i32 = -2;
pub const AVIF_MAX_AV1_LAYER_COUNT: i32 = 4;

pub type avifPlanesFlag = u32;

pub const AVIF_PLANES_YUV: avifPlanesFlag = 1;
pub const AVIF_PLANES_A: avifPlanesFlag = 2;
pub const AVIF_PLANES_ALL: avifPlanesFlag = 255;

pub type avifPlanesFlags = u32;

pub type avifChannelIndex = u32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifImage {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub yuvFormat: avifPixelFormat,
    pub yuvRange: avifRange,
    pub yuvChromaSamplePosition: avifChromaSamplePosition,
    pub yuvPlanes: [*mut u8; 3],
    pub yuvRowBytes: [u32; 3],
    pub imageOwnsYUVPlanes: avifBool,
    pub alphaPlane: *mut u8,
    pub alphaRowBytes: u32,
    pub imageOwnsAlphaPlane: avifBool,
    pub alphaPremultiplied: avifBool,
    pub icc: avifRWData,
    pub colorPrimaries: avifColorPrimaries,
    pub transferCharacteristics: avifTransferCharacteristics,
    pub matrixCoefficients: avifMatrixCoefficients,
    pub clli: avifContentLightLevelInformationBox,
    pub transformFlags: avifTransformFlags,
    pub pasp: avifPixelAspectRatioBox,
    pub clap: avifCleanApertureBox,
    pub irot: avifImageRotation,
    pub imir: avifImageMirror,
    pub exif: avifRWData,
    pub xmp: avifRWData,
    pub properties: *mut avifImageItemProperty,
    pub numProperties: usize,
    pub gainMap: *mut avifGainMap,
}

pub const AVIF_CHAN_Y: avifChannelIndex = 0;
pub const AVIF_CHAN_U: avifChannelIndex = 1;
pub const AVIF_CHAN_V: avifChannelIndex = 2;
pub const AVIF_CHAN_A: avifChannelIndex = 3;

pub type avifResult = u32;

pub const AVIF_RESULT_OK: avifResult = 0;
pub const AVIF_RESULT_UNKNOWN_ERROR: avifResult = 1;
pub const AVIF_RESULT_INVALID_FTYP: avifResult = 2;
pub const AVIF_RESULT_NO_CONTENT: avifResult = 3;
pub const AVIF_RESULT_NO_YUV_FORMAT_SELECTED: avifResult = 4;
pub const AVIF_RESULT_REFORMAT_FAILED: avifResult = 5;
pub const AVIF_RESULT_UNSUPPORTED_DEPTH: avifResult = 6;
pub const AVIF_RESULT_ENCODE_COLOR_FAILED: avifResult = 7;
pub const AVIF_RESULT_ENCODE_ALPHA_FAILED: avifResult = 8;
pub const AVIF_RESULT_BMFF_PARSE_FAILED: avifResult = 9;
pub const AVIF_RESULT_MISSING_IMAGE_ITEM: avifResult = 10;
pub const AVIF_RESULT_DECODE_COLOR_FAILED: avifResult = 11;
pub const AVIF_RESULT_DECODE_ALPHA_FAILED: avifResult = 12;
pub const AVIF_RESULT_COLOR_ALPHA_SIZE_MISMATCH: avifResult = 13;
pub const AVIF_RESULT_ISPE_SIZE_MISMATCH: avifResult = 14;
pub const AVIF_RESULT_NO_CODEC_AVAILABLE: avifResult = 15;
pub const AVIF_RESULT_NO_IMAGES_REMAINING: avifResult = 16;
pub const AVIF_RESULT_INVALID_EXIF_PAYLOAD: avifResult = 17;
pub const AVIF_RESULT_INVALID_IMAGE_GRID: avifResult = 18;
pub const AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION: avifResult = 19;
pub const AVIF_RESULT_TRUNCATED_DATA: avifResult = 20;
pub const AVIF_RESULT_IO_NOT_SET: avifResult = 21;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifIO {
    pub destroy: avifIODestroyFunc,
    pub read: avifIOReadFunc,
    pub write: avifIOWriteFunc,
    pub sizeHint: u64,
    pub persistent: avifBool,
    pub data: *mut core::ffi::c_void,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifDecoder {
    pub codecChoice: avifCodecChoice,
    pub maxThreads: i32,
    pub requestedSource: avifDecoderSource,
    pub allowProgressive: avifBool,
    pub allowIncremental: avifBool,
    pub ignoreExif: avifBool,
    pub ignoreXMP: avifBool,
    pub imageSizeLimit: u32,
    pub imageDimensionLimit: u32,
    pub imageCountLimit: u32,
    pub strictFlags: avifStrictFlags,
    pub image: *mut avifImage,
    pub imageIndex: i32,
    pub imageCount: i32,
    pub progressiveState: avifProgressiveState,
    pub imageTiming: avifImageTiming,
    pub timescale: u64,
    pub duration: f64,
    pub durationInTimescales: u64,
    pub repetitionCount: i32,
    pub alphaPresent: avifBool,
    pub ioStats: avifIOStats,
    pub diag: avifDiagnostics,
    pub io: *mut avifIO,
    pub data: *mut avifDecoderData,
    pub imageSequenceTrackPresent: avifBool,
    pub imageContentToDecode: avifImageContentTypeFlags,
    pub ignoreICC: avifBool,
}

pub const AVIF_RESULT_IO_ERROR: avifResult = 22;
pub const AVIF_RESULT_WAITING_ON_IO: avifResult = 23;
pub const AVIF_RESULT_INVALID_ARGUMENT: avifResult = 24;
pub const AVIF_RESULT_NOT_IMPLEMENTED: avifResult = 25;
pub const AVIF_RESULT_OUT_OF_MEMORY: avifResult = 26;
pub const AVIF_RESULT_CANNOT_CHANGE_SETTING: avifResult = 27;
pub const AVIF_RESULT_INCOMPATIBLE_IMAGE: avifResult = 28;
pub const AVIF_RESULT_INTERNAL_ERROR: avifResult = 29;
pub const AVIF_RESULT_ENCODE_GAIN_MAP_FAILED: avifResult = 30;
pub const AVIF_RESULT_DECODE_GAIN_MAP_FAILED: avifResult = 31;
pub const AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE: avifResult = 32;
pub const AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED: avifResult = 33;
pub const AVIF_RESULT_DECODE_SAMPLE_TRANSFORM_FAILED: avifResult = 34;
pub const AVIF_RESULT_NO_AV1_ITEMS_FOUND: avifResult = 10;

pub type avifHeaderFormat = u32;

pub const AVIF_HEADER_DEFAULT: avifHeaderFormat = 0;
pub const AVIF_HEADER_FULL: avifHeaderFormat = 0;

pub type avifHeaderFormatFlags = i32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifROData {
    pub data: *const u8,
    pub size: usize,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifRWData {
    pub data: *mut u8,
    pub size: usize,
}

pub type avifPixelFormat = u32;

pub const AVIF_PIXEL_FORMAT_NONE: avifPixelFormat = 0;
pub const AVIF_PIXEL_FORMAT_YUV444: avifPixelFormat = 1;
pub const AVIF_PIXEL_FORMAT_YUV422: avifPixelFormat = 2;
pub const AVIF_PIXEL_FORMAT_YUV420: avifPixelFormat = 3;
pub const AVIF_PIXEL_FORMAT_YUV400: avifPixelFormat = 4;
pub const AVIF_PIXEL_FORMAT_COUNT: avifPixelFormat = 5;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifPixelFormatInfo {
    pub monochrome: avifBool,
    pub chromaShiftX: i32,
    pub chromaShiftY: i32,
}

pub type avifChromaSamplePosition = u32;

pub const AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN: avifChromaSamplePosition = 0;
pub const AVIF_CHROMA_SAMPLE_POSITION_VERTICAL: avifChromaSamplePosition = 1;
pub const AVIF_CHROMA_SAMPLE_POSITION_COLOCATED: avifChromaSamplePosition = 2;
pub const AVIF_CHROMA_SAMPLE_POSITION_RESERVED: avifChromaSamplePosition = 3;

pub type avifRange = u32;

pub const AVIF_RANGE_LIMITED: avifRange = 0;
pub const AVIF_RANGE_FULL: avifRange = 1;
pub const AVIF_COLOR_PRIMARIES_UNKNOWN: avifColorPrimaries = 0;
pub const AVIF_COLOR_PRIMARIES_BT709: avifColorPrimaries = 1;
pub const AVIF_COLOR_PRIMARIES_SRGB: avifColorPrimaries = 1;
pub const AVIF_COLOR_PRIMARIES_IEC61966_2_4: avifColorPrimaries = 1;
pub const AVIF_COLOR_PRIMARIES_UNSPECIFIED: avifColorPrimaries = 2;
pub const AVIF_COLOR_PRIMARIES_BT470M: avifColorPrimaries = 4;
pub const AVIF_COLOR_PRIMARIES_BT470BG: avifColorPrimaries = 5;
pub const AVIF_COLOR_PRIMARIES_BT601: avifColorPrimaries = 6;
pub const AVIF_COLOR_PRIMARIES_SMPTE240: avifColorPrimaries = 7;
pub const AVIF_COLOR_PRIMARIES_GENERIC_FILM: avifColorPrimaries = 8;
pub const AVIF_COLOR_PRIMARIES_BT2020: avifColorPrimaries = 9;
pub const AVIF_COLOR_PRIMARIES_BT2100: avifColorPrimaries = 9;
pub const AVIF_COLOR_PRIMARIES_XYZ: avifColorPrimaries = 10;
pub const AVIF_COLOR_PRIMARIES_SMPTE431: avifColorPrimaries = 11;
pub const AVIF_COLOR_PRIMARIES_SMPTE432: avifColorPrimaries = 12;
pub const AVIF_COLOR_PRIMARIES_DCI_P3: avifColorPrimaries = 12;
pub const AVIF_COLOR_PRIMARIES_EBU3213: avifColorPrimaries = 22;

pub type avifColorPrimaries = u16;

pub const AVIF_TRANSFER_CHARACTERISTICS_UNKNOWN: avifTransferCharacteristics = 0;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT709: avifTransferCharacteristics = 1;
pub const AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED: avifTransferCharacteristics = 2;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT470M: avifTransferCharacteristics = 4;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT470BG: avifTransferCharacteristics = 5;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT601: avifTransferCharacteristics = 6;
pub const AVIF_TRANSFER_CHARACTERISTICS_SMPTE240: avifTransferCharacteristics = 7;
pub const AVIF_TRANSFER_CHARACTERISTICS_LINEAR: avifTransferCharacteristics = 8;
pub const AVIF_TRANSFER_CHARACTERISTICS_LOG100: avifTransferCharacteristics = 9;
pub const AVIF_TRANSFER_CHARACTERISTICS_LOG100_SQRT10: avifTransferCharacteristics = 10;
pub const AVIF_TRANSFER_CHARACTERISTICS_IEC61966: avifTransferCharacteristics = 11;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT1361: avifTransferCharacteristics = 12;
pub const AVIF_TRANSFER_CHARACTERISTICS_SRGB: avifTransferCharacteristics = 13;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT2020_10BIT: avifTransferCharacteristics = 14;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT2020_12BIT: avifTransferCharacteristics = 15;
pub const AVIF_TRANSFER_CHARACTERISTICS_PQ: avifTransferCharacteristics = 16;
pub const AVIF_TRANSFER_CHARACTERISTICS_SMPTE2084: avifTransferCharacteristics = 16;
pub const AVIF_TRANSFER_CHARACTERISTICS_SMPTE428: avifTransferCharacteristics = 17;
pub const AVIF_TRANSFER_CHARACTERISTICS_HLG: avifTransferCharacteristics = 18;

pub type avifTransferCharacteristics = u16;

pub const AVIF_MATRIX_COEFFICIENTS_IDENTITY: avifMatrixCoefficients = 0;
pub const AVIF_MATRIX_COEFFICIENTS_BT709: avifMatrixCoefficients = 1;
pub const AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED: avifMatrixCoefficients = 2;
pub const AVIF_MATRIX_COEFFICIENTS_FCC: avifMatrixCoefficients = 4;
pub const AVIF_MATRIX_COEFFICIENTS_BT470BG: avifMatrixCoefficients = 5;
pub const AVIF_MATRIX_COEFFICIENTS_BT601: avifMatrixCoefficients = 6;
pub const AVIF_MATRIX_COEFFICIENTS_SMPTE240: avifMatrixCoefficients = 7;
pub const AVIF_MATRIX_COEFFICIENTS_YCGCO: avifMatrixCoefficients = 8;
pub const AVIF_MATRIX_COEFFICIENTS_BT2020_NCL: avifMatrixCoefficients = 9;
pub const AVIF_MATRIX_COEFFICIENTS_BT2020_CL: avifMatrixCoefficients = 10;
pub const AVIF_MATRIX_COEFFICIENTS_SMPTE2085: avifMatrixCoefficients = 11;
pub const AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_NCL: avifMatrixCoefficients = 12;
pub const AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_CL: avifMatrixCoefficients = 13;
pub const AVIF_MATRIX_COEFFICIENTS_ICTCP: avifMatrixCoefficients = 14;
pub const AVIF_MATRIX_COEFFICIENTS_YCGCO_RE: avifMatrixCoefficients = 16;
pub const AVIF_MATRIX_COEFFICIENTS_YCGCO_RO: avifMatrixCoefficients = 17;
pub const AVIF_MATRIX_COEFFICIENTS_LAST: avifMatrixCoefficients = 18;

pub type avifMatrixCoefficients = u16;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifDiagnostics {
    pub error: [core::ffi::c_char; 256],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoder {
    pub codecChoice: avifCodecChoice,
    pub maxThreads: i32,
    pub speed: i32,
    pub keyframeInterval: i32,
    pub timescale: u64,
    pub repetitionCount: i32,
    pub extraLayerCount: u32,
    pub quality: i32,
    pub qualityAlpha: i32,
    pub minQuantizer: i32,
    pub maxQuantizer: i32,
    pub minQuantizerAlpha: i32,
    pub maxQuantizerAlpha: i32,
    pub tileRowsLog2: i32,
    pub tileColsLog2: i32,
    pub autoTiling: avifBool,
    pub scalingMode: avifScalingMode,
    pub ioStats: avifIOStats,
    pub diag: avifDiagnostics,
    pub data: *mut avifEncoderData,
    pub csOptions: *mut avifCodecSpecificOptions,
    pub headerFormat: avifHeaderFormatFlags,
    pub qualityGainMap: i32,
    pub creationTime: u64,
    pub modificationTime: u64,
    pub sampleTransformRecipe: avifSampleTransformRecipe,
    pub width: u32,
    pub height: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifFraction {
    pub n: i32,
    pub d: i32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSignedFraction {
    pub n: i32,
    pub d: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifUnsignedFraction {
    pub n: u32,
    pub d: u32,
}

pub type avifTransformFlag = u32;

pub const AVIF_TRANSFORM_NONE: avifTransformFlag = 0;
pub const AVIF_TRANSFORM_PASP: avifTransformFlag = 1;
pub const AVIF_TRANSFORM_CLAP: avifTransformFlag = 2;
pub const AVIF_TRANSFORM_IROT: avifTransformFlag = 4;
pub const AVIF_TRANSFORM_IMIR: avifTransformFlag = 8;

pub type avifTransformFlags = u32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifPixelAspectRatioBox {
    pub hSpacing: u32,
    pub vSpacing: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCleanApertureBox {
    pub widthN: u32,
    pub widthD: u32,
    pub heightN: u32,
    pub heightD: u32,
    pub horizOffN: u32,
    pub horizOffD: u32,
    pub vertOffN: u32,
    pub vertOffD: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifImageRotation {
    pub angle: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifImageMirror {
    pub axis: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifRGBImage {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub format: avifRGBFormat,
    pub chromaUpsampling: avifChromaUpsampling,
    pub chromaDownsampling: avifChromaDownsampling,
    pub avoidLibYUV: avifBool,
    pub ignoreAlpha: avifBool,
    pub alphaPremultiplied: avifBool,
    pub isFloat: avifBool,
    pub maxThreads: i32,
    pub pixels: *mut u8,
    pub rowBytes: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifContentLightLevelInformationBox {
    pub maxCLL: u16,
    pub maxPALL: u16,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifGainMap {
    pub image: *mut avifImage,
    pub gainMapMin: [avifSignedFraction; 3],
    pub gainMapMax: [avifSignedFraction; 3],
    pub gainMapGamma: [avifUnsignedFraction; 3],
    pub baseOffset: [avifSignedFraction; 3],
    pub alternateOffset: [avifSignedFraction; 3],
    pub baseHdrHeadroom: avifUnsignedFraction,
    pub alternateHdrHeadroom: avifUnsignedFraction,
    pub useBaseColorSpace: avifBool,
    pub altICC: avifRWData,
    pub altColorPrimaries: avifColorPrimaries,
    pub altTransferCharacteristics: avifTransferCharacteristics,
    pub altMatrixCoefficients: avifMatrixCoefficients,
    pub altYUVRange: avifRange,
    pub altDepth: u32,
    pub altPlaneCount: u32,
    pub altCLLI: avifContentLightLevelInformationBox,
}

pub type avifSampleTransformRecipe = u32;

pub const AVIF_SAMPLE_TRANSFORM_NONE: avifSampleTransformRecipe = 0;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B: avifSampleTransformRecipe = 1;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B: avifSampleTransformRecipe = 2;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B: avifSampleTransformRecipe = 3;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifImageItemProperty {
    pub boxtype: [u8; 4],
    pub usertype: [u8; 16],
    pub boxPayload: avifRWData,
}

pub const AVIF_CHROMA_UPSAMPLING_BEST_QUALITY: avifChromaUpsampling = 2;
pub const AVIF_CHROMA_DOWNSAMPLING_BEST_QUALITY: avifChromaDownsampling = 2;

pub type avifRGBFormat = u32;

pub const AVIF_RGB_FORMAT_RGB: avifRGBFormat = 0;
pub const AVIF_RGB_FORMAT_RGBA: avifRGBFormat = 1;
pub const AVIF_RGB_FORMAT_ARGB: avifRGBFormat = 2;
pub const AVIF_RGB_FORMAT_BGR: avifRGBFormat = 3;
pub const AVIF_RGB_FORMAT_BGRA: avifRGBFormat = 4;
pub const AVIF_RGB_FORMAT_ABGR: avifRGBFormat = 5;
pub const AVIF_RGB_FORMAT_RGB_565: avifRGBFormat = 6;
pub const AVIF_RGB_FORMAT_GRAY: avifRGBFormat = 7;
pub const AVIF_RGB_FORMAT_GRAYA: avifRGBFormat = 8;
pub const AVIF_RGB_FORMAT_AGRAY: avifRGBFormat = 9;
pub const AVIF_RGB_FORMAT_COUNT: avifRGBFormat = 10;

pub type avifChromaUpsampling = u32;

pub const AVIF_CHROMA_UPSAMPLING_AUTOMATIC: avifChromaUpsampling = 0;
pub const AVIF_CHROMA_UPSAMPLING_FASTEST: avifChromaUpsampling = 1;
pub const AVIF_CHROMA_UPSAMPLING_NEAREST: avifChromaUpsampling = 3;
pub const AVIF_CHROMA_UPSAMPLING_BILINEAR: avifChromaUpsampling = 4;

pub type avifChromaDownsampling = u32;

pub const AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC: avifChromaDownsampling = 0;
pub const AVIF_CHROMA_DOWNSAMPLING_FASTEST: avifChromaDownsampling = 1;
pub const AVIF_CHROMA_DOWNSAMPLING_AVERAGE: avifChromaDownsampling = 3;
pub const AVIF_CHROMA_DOWNSAMPLING_SHARP_YUV: avifChromaDownsampling = 4;

pub type avifCodecChoice = u32;

pub const AVIF_CODEC_CHOICE_AUTO: avifCodecChoice = 0;
pub const AVIF_CODEC_CHOICE_AOM: avifCodecChoice = 1;
pub const AVIF_CODEC_CHOICE_DAV1D: avifCodecChoice = 2;
pub const AVIF_CODEC_CHOICE_LIBGAV1: avifCodecChoice = 3;
pub const AVIF_CODEC_CHOICE_RAV1E: avifCodecChoice = 4;
pub const AVIF_CODEC_CHOICE_SVT: avifCodecChoice = 5;
pub const AVIF_CODEC_CHOICE_AVM: avifCodecChoice = 6;

pub type avifCodecFlag = u32;

pub const AVIF_CODEC_FLAG_CAN_DECODE: avifCodecFlag = 1;
pub const AVIF_CODEC_FLAG_CAN_ENCODE: avifCodecFlag = 2;

pub type avifCodecFlags = u32;

pub type avifIODestroyFunc = Option<unsafe extern "C" fn(*mut avifIO) -> ()>;

pub type avifIOReadFunc = Option<
    unsafe extern "C" fn(
        *mut avifIO,
        u32,
        u64,
        usize,
        *mut avifROData,
    ) -> avifResult,
>;

pub type avifIOWriteFunc = Option<
    unsafe extern "C" fn(
        *mut avifIO,
        u32,
        u64,
        *const u8,
        usize,
    ) -> avifResult,
>;

pub type avifStrictFlag = u32;

pub const AVIF_STRICT_DISABLED: avifStrictFlag = 0;
pub const AVIF_STRICT_PIXI_REQUIRED: avifStrictFlag = 1;
pub const AVIF_STRICT_CLAP_VALID: avifStrictFlag = 2;
pub const AVIF_STRICT_ALPHA_ISPE_REQUIRED: avifStrictFlag = 4;
pub const AVIF_STRICT_ENABLED: avifStrictFlag = 7;

pub type avifStrictFlags = u32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifIOStats {
    pub colorOBUSize: usize,
    pub alphaOBUSize: usize,
}

pub type avifDecoderSource = u32;

pub const AVIF_DECODER_SOURCE_AUTO: avifDecoderSource = 0;
pub const AVIF_DECODER_SOURCE_PRIMARY_ITEM: avifDecoderSource = 1;
pub const AVIF_DECODER_SOURCE_TRACKS: avifDecoderSource = 2;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifImageTiming {
    pub timescale: u64,
    pub pts: f64,
    pub ptsInTimescales: u64,
    pub duration: f64,
    pub durationInTimescales: u64,
}

pub type avifProgressiveState = u32;

pub const AVIF_PROGRESSIVE_STATE_UNAVAILABLE: avifProgressiveState = 0;
pub const AVIF_PROGRESSIVE_STATE_AVAILABLE: avifProgressiveState = 1;
pub const AVIF_PROGRESSIVE_STATE_ACTIVE: avifProgressiveState = 2;

pub type avifImageContentTypeFlag = u32;

pub const AVIF_IMAGE_CONTENT_NONE: avifImageContentTypeFlag = 0;
pub const AVIF_IMAGE_CONTENT_COLOR: avifImageContentTypeFlag = 1;
pub const AVIF_IMAGE_CONTENT_ALPHA: avifImageContentTypeFlag = 2;
pub const AVIF_IMAGE_CONTENT_COLOR_AND_ALPHA: avifImageContentTypeFlag = 3;
pub const AVIF_IMAGE_CONTENT_GAIN_MAP: avifImageContentTypeFlag = 4;
pub const AVIF_IMAGE_CONTENT_ALL: avifImageContentTypeFlag = 7;
pub const AVIF_IMAGE_CONTENT_SAMPLE_TRANSFORMS: avifImageContentTypeFlag = 8;
pub const AVIF_IMAGE_CONTENT_DECODE_DEFAULT: avifImageContentTypeFlag = 3;

pub type avifImageContentTypeFlags = u32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifExtent {
    pub offset: u64,
    pub size: usize,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodecSpecificOptions {
    pub entries: *mut avifCodecSpecificOption,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifScalingMode {
    pub horizontal: avifFraction,
    pub vertical: avifFraction,
}

pub type avifAddImageFlag = u32;

pub const AVIF_ADD_IMAGE_FLAG_NONE: avifAddImageFlag = 0;
pub const AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME: avifAddImageFlag = 1;
pub const AVIF_ADD_IMAGE_FLAG_SINGLE: avifAddImageFlag = 2;

pub type avifAddImageFlags = u32;

// ---- internal.h ----

pub const AVIF_URN_ALPHA0: [core::ffi::c_char; 44] = unsafe {
    ::core::mem::transmute::<
        [u8; 44],
        [core::ffi::c_char; 44],
    >(*b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0")
};
pub const AVIF_URN_ALPHA1: [core::ffi::c_char; 27] = unsafe {
    ::core::mem::transmute::<
        [u8; 27],
        [core::ffi::c_char; 27],
    >(*b"urn:mpeg:hevc:2015:auxid:1\0")
};
pub const AVIF_CONTENT_TYPE_XMP: [core::ffi::c_char; 20] = unsafe {
    ::core::mem::transmute::<
        [u8; 20],
        [core::ffi::c_char; 20],
    >(*b"application/rdf+xml\0")
};

pub type avifTransferFunction = Option<
    unsafe extern "C" fn(f32) -> f32,
>;

pub type avifSampleTransformBitDepth = u32;

pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_8: avifSampleTransformBitDepth = 0;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_16: avifSampleTransformBitDepth = 1;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32: avifSampleTransformBitDepth = 2;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_64: avifSampleTransformBitDepth = 3;

pub type avifSampleTransformTokenType = u32;

pub const AVIF_SAMPLE_TRANSFORM_CONSTANT: avifSampleTransformTokenType = 0;
pub const AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX: avifSampleTransformTokenType = 1;
pub const AVIF_SAMPLE_TRANSFORM_FIRST_INPUT_IMAGE_ITEM_INDEX: avifSampleTransformTokenType = 1;
pub const AVIF_SAMPLE_TRANSFORM_LAST_INPUT_IMAGE_ITEM_INDEX: avifSampleTransformTokenType = 32;
pub const AVIF_SAMPLE_TRANSFORM_FIRST_UNARY_OPERATOR: avifSampleTransformTokenType = 64;
pub const AVIF_SAMPLE_TRANSFORM_NEGATION: avifSampleTransformTokenType = 64;
pub const AVIF_SAMPLE_TRANSFORM_ABSOLUTE: avifSampleTransformTokenType = 65;
pub const AVIF_SAMPLE_TRANSFORM_NOT: avifSampleTransformTokenType = 66;
pub const AVIF_SAMPLE_TRANSFORM_BSR: avifSampleTransformTokenType = 67;
pub const AVIF_SAMPLE_TRANSFORM_LAST_UNARY_OPERATOR: avifSampleTransformTokenType = 67;
pub const AVIF_SAMPLE_TRANSFORM_FIRST_BINARY_OPERATOR: avifSampleTransformTokenType = 128;
pub const AVIF_SAMPLE_TRANSFORM_SUM: avifSampleTransformTokenType = 128;
pub const AVIF_SAMPLE_TRANSFORM_DIFFERENCE: avifSampleTransformTokenType = 129;
pub const AVIF_SAMPLE_TRANSFORM_PRODUCT: avifSampleTransformTokenType = 130;
pub const AVIF_SAMPLE_TRANSFORM_QUOTIENT: avifSampleTransformTokenType = 131;
pub const AVIF_SAMPLE_TRANSFORM_AND: avifSampleTransformTokenType = 132;
pub const AVIF_SAMPLE_TRANSFORM_OR: avifSampleTransformTokenType = 133;
pub const AVIF_SAMPLE_TRANSFORM_XOR: avifSampleTransformTokenType = 134;
pub const AVIF_SAMPLE_TRANSFORM_POW: avifSampleTransformTokenType = 135;
pub const AVIF_SAMPLE_TRANSFORM_MIN: avifSampleTransformTokenType = 136;
pub const AVIF_SAMPLE_TRANSFORM_MAX: avifSampleTransformTokenType = 137;
pub const AVIF_SAMPLE_TRANSFORM_LAST_BINARY_OPERATOR: avifSampleTransformTokenType = 137;
pub const AVIF_SAMPLE_TRANSFORM_RESERVED: avifSampleTransformTokenType = 138;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTransformToken {
    pub type_0: avifSampleTransformTokenType,
    pub constant: i32,
    pub inputImageItemIndex: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTransformExpression {
    pub tokens: *mut avifSampleTransformToken,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifAlphaParams {
    pub width: u32,
    pub height: u32,
    pub srcDepth: u32,
    pub srcPlane: *const u8,
    pub srcRowBytes: u32,
    pub srcOffsetBytes: u32,
    pub srcPixelBytes: u32,
    pub dstDepth: u32,
    pub dstPlane: *mut u8,
    pub dstRowBytes: u32,
    pub dstOffsetBytes: u32,
    pub dstPixelBytes: u32,
}

pub type avifReformatMode = u32;

pub const AVIF_REFORMAT_MODE_YUV_COEFFICIENTS: avifReformatMode = 0;
pub const AVIF_REFORMAT_MODE_IDENTITY: avifReformatMode = 1;
pub const AVIF_REFORMAT_MODE_YCGCO: avifReformatMode = 2;
pub const AVIF_REFORMAT_MODE_YCGCO_RE: avifReformatMode = 3;
pub const AVIF_REFORMAT_MODE_YCGCO_RO: avifReformatMode = 4;

pub type avifAlphaMultiplyMode = u32;

pub const AVIF_ALPHA_MULTIPLY_MODE_NO_OP: avifAlphaMultiplyMode = 0;
pub const AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY: avifAlphaMultiplyMode = 1;
pub const AVIF_ALPHA_MULTIPLY_MODE_UNMULTIPLY: avifAlphaMultiplyMode = 2;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifRGBColorSpaceInfo {
    pub channelBytes: u32,
    pub pixelBytes: u32,
    pub offsetBytesR: u32,
    pub offsetBytesG: u32,
    pub offsetBytesB: u32,
    pub offsetBytesA: u32,
    pub offsetBytesGray: u32,
    pub maxChannel: i32,
    pub maxChannelF: f32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifYUVColorSpaceInfo {
    pub kr: f32,
    pub kg: f32,
    pub kb: f32,
    pub channelBytes: u32,
    pub depth: u32,
    pub range: avifRange,
    pub maxChannel: i32,
    pub biasY: f32,
    pub biasUV: f32,
    pub rangeY: f32,
    pub rangeUV: f32,
    pub formatInfo: avifPixelFormatInfo,
    pub mode: avifReformatMode,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifReformatState {
    pub rgb: avifRGBColorSpaceInfo,
    pub yuv: avifYUVColorSpaceInfo,
}

pub type avifItemCategory = u32;

pub const AVIF_ITEM_COLOR: avifItemCategory = 0;
pub const AVIF_ITEM_ALPHA: avifItemCategory = 1;
pub const AVIF_ITEM_GAIN_MAP: avifItemCategory = 2;
pub const AVIF_ITEM_SAMPLE_TRANSFORM: avifItemCategory = 3;
pub const AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR: avifItemCategory = 4;
pub const AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_1_COLOR: avifItemCategory = 5;
pub const AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA: avifItemCategory = 6;
pub const AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_1_ALPHA: avifItemCategory = 7;
pub const AVIF_ITEM_CATEGORY_COUNT: avifItemCategory = 8;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodecDecodeInput {
    pub samples: avifDecodeSampleArray,
    pub allLayers: avifBool,
    pub itemCategory: avifItemCategory,
}

pub const AVIF_SPATIAL_ID_UNSET: i32 = 0xff as i32;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifDecodeSample {
    pub data: avifROData,
    pub ownsData: avifBool,
    pub partialData: avifBool,
    pub itemID: u32,
    pub offset: u64,
    pub size: usize,
    pub spatialID: u8,
    pub sync: avifBool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifDecodeSampleArray {
    pub sample: *mut avifDecodeSample,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodecEncodeOutput {
    pub samples: avifEncodeSampleArray,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncodeSample {
    pub data: avifRWData,
    pub sync: avifBool,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncodeSampleArray {
    pub sample: *mut avifEncodeSample,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodecSpecificOption {
    pub key: *mut core::ffi::c_char,
    pub value: *mut core::ffi::c_char,
}

pub type avifCodecType = u32;

pub const AVIF_CODEC_TYPE_UNKNOWN: avifCodecType = 0;
pub const AVIF_CODEC_TYPE_AV1: avifCodecType = 1;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodec {
    pub csOptions: *const avifCodecSpecificOptions,
    pub internal: *mut avifCodecInternal,
    pub diag: *mut avifDiagnostics,
    pub maxThreads: i32,
    pub imageSizeLimit: u32,
    pub imageDimensionLimit: u32,
    pub operatingPoint: u8,
    pub allLayers: avifBool,
    pub getNextImage: avifCodecGetNextImageFunc,
    pub encodeImage: avifCodecEncodeImageFunc,
    pub encodeFinish: avifCodecEncodeFinishFunc,
    pub destroyInternal: avifCodecDestroyInternalFunc,
}

#[repr(C)]
pub struct avifCodecInternal([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);

pub type avifEncoderChange = u32;

pub const AVIF_ENCODER_CHANGE_MIN_QUANTIZER: avifEncoderChange = 1;
pub const AVIF_ENCODER_CHANGE_MAX_QUANTIZER: avifEncoderChange = 2;
pub const AVIF_ENCODER_CHANGE_MIN_QUANTIZER_ALPHA: avifEncoderChange = 4;
pub const AVIF_ENCODER_CHANGE_MAX_QUANTIZER_ALPHA: avifEncoderChange = 8;
pub const AVIF_ENCODER_CHANGE_TILE_ROWS_LOG2: avifEncoderChange = 16;
pub const AVIF_ENCODER_CHANGE_TILE_COLS_LOG2: avifEncoderChange = 32;
pub const AVIF_ENCODER_CHANGE_QUALITY: avifEncoderChange = 64;
pub const AVIF_ENCODER_CHANGE_QUALITY_ALPHA: avifEncoderChange = 128;
pub const AVIF_ENCODER_CHANGE_SCALING_MODE: avifEncoderChange = 256;
pub const AVIF_ENCODER_CHANGE_CODEC_SPECIFIC: avifEncoderChange = 1073741824;

pub type avifEncoderChanges = i32;

pub type avifCodecGetNextImageFunc = Option<
    unsafe extern "C" fn(
        *mut avifCodec,
        *const avifDecodeSample,
        avifBool,
        *mut avifBool,
        *mut avifImage,
    ) -> avifBool,
>;

pub type avifCodecEncodeImageFunc = Option<
    unsafe extern "C" fn(
        *mut avifCodec,
        *mut avifEncoder,
        *const avifImage,
        avifBool,
        i32,
        i32,
        i32,
        avifEncoderChanges,
        avifBool,
        avifAddImageFlags,
        *mut avifCodecEncodeOutput,
    ) -> avifResult,
>;

pub type avifCodecEncodeFinishFunc = Option<
    unsafe extern "C" fn(*mut avifCodec, *mut avifCodecEncodeOutput) -> avifBool,
>;

pub type avifCodecDestroyInternalFunc = Option<
    unsafe extern "C" fn(*mut avifCodec) -> (),
>;

pub type avifBoxMarker = usize;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifBoxHeader {
    pub isSizeZeroBox: avifBool,
    pub size: usize,
    pub type_0: [u8; 4],
    pub usertype: [u8; 16],
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifROStream {
    pub raw: *mut avifROData,
    pub offset: usize,
    pub numUsedBitsInPartialByte: usize,
    pub diag: *mut avifDiagnostics,
    pub diagContext: *const core::ffi::c_char,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifRWStream {
    pub raw: *mut avifRWData,
    pub offset: usize,
    pub numUsedBitsInPartialByte: usize,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodecConfigurationBox {
    pub seqProfile: u8,
    pub seqLevelIdx0: u8,
    pub seqTier0: u8,
    pub highBitdepth: u8,
    pub twelveBit: u8,
    pub monochrome: u8,
    pub chromaSubsamplingX: u8,
    pub chromaSubsamplingY: u8,
    pub chromaSamplePosition: u8,
}

#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSequenceHeader {
    pub reduced_still_picture_header: u8,
    pub maxWidth: u32,
    pub maxHeight: u32,
    pub bitDepth: u32,
    pub yuvFormat: avifPixelFormat,
    pub chromaSamplePosition: avifChromaSamplePosition,
    pub colorPrimaries: avifColorPrimaries,
    pub transferCharacteristics: avifTransferCharacteristics,
    pub matrixCoefficients: avifMatrixCoefficients,
    pub range: avifRange,
    pub av1C: avifCodecConfigurationBox,
}

pub const AVIF_INDEFINITE_DURATION64: u64 = u64::MAX;
pub const AVIF_INDEFINITE_DURATION32: u32 = u32::MAX;
