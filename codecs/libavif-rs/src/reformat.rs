// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/reformat.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
use crate::platform::{pthread_create, pthread_join};
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifAlloc")]
    fn avifAlloc(size: usize) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifFree")]
    fn avifFree(p: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifGetPixelFormatInfo")]
    fn avifGetPixelFormatInfo(format: avifPixelFormat, info: *mut avifPixelFormatInfo);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageSetViewRect")]
    fn avifImageSetViewRect(
        dstImage: *mut avifImage,
        srcImage: *const avifImage,
        rect: *const avifCropRect,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageAllocatePlanes")]
    fn avifImageAllocatePlanes(
        image: *mut avifImage,
        planes: avifPlanesFlags,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRGBFormatChannelCount")]
    fn avifRGBFormatChannelCount(format: avifRGBFormat) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRGBFormatHasAlpha")]
    fn avifRGBFormatHasAlpha(format: avifRGBFormat) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRGBFormatIsGray")]
    fn avifRGBFormatIsGray(format: avifRGBFormat) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRGBImagePixelSize")]
    fn avifRGBImagePixelSize(rgb: *const avifRGBImage) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRGBImagePremultiplyAlpha")]
    fn avifRGBImagePremultiplyAlpha(rgb: *mut avifRGBImage) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRGBImageUnpremultiplyAlpha")]
    fn avifRGBImageUnpremultiplyAlpha(rgb: *mut avifRGBImage) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRoundf")]
    fn avifRoundf(v: f32) -> f32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCalcYUVCoefficients")]
    fn avifCalcYUVCoefficients(
        image: *const avifImage,
        outR: *mut f32,
        outG: *mut f32,
        outB: *mut f32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifFillAlpha")]
    fn avifFillAlpha(params: *const avifAlphaParams);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifReformatAlpha")]
    fn avifReformatAlpha(params: *const avifAlphaParams);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageRGBToYUVLibYUV")]
    fn avifImageRGBToYUVLibYUV(
        image: *mut avifImage,
        rgb: *const avifRGBImage,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageYUVToRGBLibYUV")]
    fn avifImageYUVToRGBLibYUV(
        image: *const avifImage,
        rgb: *mut avifRGBImage,
        reformatAlpha: avifBool,
        alphaReformattedWithLibYUV: *mut avifBool,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageRGBToYUVLibSharpYUV")]
    fn avifImageRGBToYUVLibSharpYUV(
        image: *mut avifImage,
        rgb: *const avifRGBImage,
        state: *const avifReformatState,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRGBImageToF16LibYUV")]
    fn avifRGBImageToF16LibYUV(rgb: *mut avifRGBImage) -> avifResult;
    fn memset(
        __b: *mut core::ffi::c_void,
        __c: i32,
        __len: usize,
    ) -> *mut core::ffi::c_void;
}
pub type avifBool = i32;
pub type avifPlanesFlag = u32;
pub const AVIF_PLANES_ALL: avifPlanesFlag = 255;
pub const AVIF_PLANES_A: avifPlanesFlag = 2;
pub const AVIF_PLANES_YUV: avifPlanesFlag = 1;
pub type avifPlanesFlags = u32;
pub type avifChannelIndex = u32;
pub const AVIF_CHAN_A: avifChannelIndex = 3;
pub const AVIF_CHAN_V: avifChannelIndex = 2;
pub const AVIF_CHAN_U: avifChannelIndex = 1;
pub const AVIF_CHAN_Y: avifChannelIndex = 0;
pub type avifResult = u32;
pub const AVIF_RESULT_NO_AV1_ITEMS_FOUND: avifResult = 10;
pub const AVIF_RESULT_DECODE_SAMPLE_TRANSFORM_FAILED: avifResult = 34;
pub const AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED: avifResult = 33;
pub const AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE: avifResult = 32;
pub const AVIF_RESULT_DECODE_GAIN_MAP_FAILED: avifResult = 31;
pub const AVIF_RESULT_ENCODE_GAIN_MAP_FAILED: avifResult = 30;
pub const AVIF_RESULT_INTERNAL_ERROR: avifResult = 29;
pub const AVIF_RESULT_INCOMPATIBLE_IMAGE: avifResult = 28;
pub const AVIF_RESULT_CANNOT_CHANGE_SETTING: avifResult = 27;
pub const AVIF_RESULT_OUT_OF_MEMORY: avifResult = 26;
pub const AVIF_RESULT_NOT_IMPLEMENTED: avifResult = 25;
pub const AVIF_RESULT_INVALID_ARGUMENT: avifResult = 24;
pub const AVIF_RESULT_WAITING_ON_IO: avifResult = 23;
pub const AVIF_RESULT_IO_ERROR: avifResult = 22;
pub const AVIF_RESULT_IO_NOT_SET: avifResult = 21;
pub const AVIF_RESULT_TRUNCATED_DATA: avifResult = 20;
pub const AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION: avifResult = 19;
pub const AVIF_RESULT_INVALID_IMAGE_GRID: avifResult = 18;
pub const AVIF_RESULT_INVALID_EXIF_PAYLOAD: avifResult = 17;
pub const AVIF_RESULT_NO_IMAGES_REMAINING: avifResult = 16;
pub const AVIF_RESULT_NO_CODEC_AVAILABLE: avifResult = 15;
pub const AVIF_RESULT_ISPE_SIZE_MISMATCH: avifResult = 14;
pub const AVIF_RESULT_COLOR_ALPHA_SIZE_MISMATCH: avifResult = 13;
pub const AVIF_RESULT_DECODE_ALPHA_FAILED: avifResult = 12;
pub const AVIF_RESULT_DECODE_COLOR_FAILED: avifResult = 11;
pub const AVIF_RESULT_MISSING_IMAGE_ITEM: avifResult = 10;
pub const AVIF_RESULT_BMFF_PARSE_FAILED: avifResult = 9;
pub const AVIF_RESULT_ENCODE_ALPHA_FAILED: avifResult = 8;
pub const AVIF_RESULT_ENCODE_COLOR_FAILED: avifResult = 7;
pub const AVIF_RESULT_UNSUPPORTED_DEPTH: avifResult = 6;
pub const AVIF_RESULT_REFORMAT_FAILED: avifResult = 5;
pub const AVIF_RESULT_NO_YUV_FORMAT_SELECTED: avifResult = 4;
pub const AVIF_RESULT_NO_CONTENT: avifResult = 3;
pub const AVIF_RESULT_INVALID_FTYP: avifResult = 2;
pub const AVIF_RESULT_UNKNOWN_ERROR: avifResult = 1;
pub const AVIF_RESULT_OK: avifResult = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifRWData {
    pub data: *mut u8,
    pub size: usize,
}
pub type avifPixelFormat = u32;
pub const AVIF_PIXEL_FORMAT_COUNT: avifPixelFormat = 5;
pub const AVIF_PIXEL_FORMAT_YUV400: avifPixelFormat = 4;
pub const AVIF_PIXEL_FORMAT_YUV420: avifPixelFormat = 3;
pub const AVIF_PIXEL_FORMAT_YUV422: avifPixelFormat = 2;
pub const AVIF_PIXEL_FORMAT_YUV444: avifPixelFormat = 1;
pub const AVIF_PIXEL_FORMAT_NONE: avifPixelFormat = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifPixelFormatInfo {
    pub monochrome: avifBool,
    pub chromaShiftX: i32,
    pub chromaShiftY: i32,
}
pub type avifChromaSamplePosition = u32;
pub const AVIF_CHROMA_SAMPLE_POSITION_RESERVED: avifChromaSamplePosition = 3;
pub const AVIF_CHROMA_SAMPLE_POSITION_COLOCATED: avifChromaSamplePosition = 2;
pub const AVIF_CHROMA_SAMPLE_POSITION_VERTICAL: avifChromaSamplePosition = 1;
pub const AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN: avifChromaSamplePosition = 0;
pub type avifRange = u32;
pub const AVIF_RANGE_FULL: avifRange = 1;
pub const AVIF_RANGE_LIMITED: avifRange = 0;
pub type avifColorPrimaries = u16;
pub type avifTransferCharacteristics = u16;
pub const AVIF_MATRIX_COEFFICIENTS_LAST: avifMatrixCoefficients = 18;
pub const AVIF_MATRIX_COEFFICIENTS_YCGCO_RO: avifMatrixCoefficients = 17;
pub const AVIF_MATRIX_COEFFICIENTS_YCGCO_RE: avifMatrixCoefficients = 16;
pub const AVIF_MATRIX_COEFFICIENTS_ICTCP: avifMatrixCoefficients = 14;
pub const AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_CL: avifMatrixCoefficients = 13;
pub const AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_NCL: avifMatrixCoefficients = 12;
pub const AVIF_MATRIX_COEFFICIENTS_SMPTE2085: avifMatrixCoefficients = 11;
pub const AVIF_MATRIX_COEFFICIENTS_BT2020_CL: avifMatrixCoefficients = 10;
pub const AVIF_MATRIX_COEFFICIENTS_BT2020_NCL: avifMatrixCoefficients = 9;
pub const AVIF_MATRIX_COEFFICIENTS_YCGCO: avifMatrixCoefficients = 8;
pub const AVIF_MATRIX_COEFFICIENTS_SMPTE240: avifMatrixCoefficients = 7;
pub const AVIF_MATRIX_COEFFICIENTS_BT601: avifMatrixCoefficients = 6;
pub const AVIF_MATRIX_COEFFICIENTS_BT470BG: avifMatrixCoefficients = 5;
pub const AVIF_MATRIX_COEFFICIENTS_FCC: avifMatrixCoefficients = 4;
pub const AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED: avifMatrixCoefficients = 2;
pub const AVIF_MATRIX_COEFFICIENTS_BT709: avifMatrixCoefficients = 1;
pub const AVIF_MATRIX_COEFFICIENTS_IDENTITY: avifMatrixCoefficients = 0;
pub type avifMatrixCoefficients = u16;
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
pub struct avifContentLightLevelInformationBox {
    pub maxCLL: u16,
    pub maxPALL: u16,
}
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
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifImageItemProperty {
    pub boxtype: [u8; 4],
    pub usertype: [u8; 16],
    pub boxPayload: avifRWData,
}
pub type avifRGBFormat = u32;
pub const AVIF_RGB_FORMAT_COUNT: avifRGBFormat = 10;
pub const AVIF_RGB_FORMAT_AGRAY: avifRGBFormat = 9;
pub const AVIF_RGB_FORMAT_GRAYA: avifRGBFormat = 8;
pub const AVIF_RGB_FORMAT_GRAY: avifRGBFormat = 7;
pub const AVIF_RGB_FORMAT_RGB_565: avifRGBFormat = 6;
pub const AVIF_RGB_FORMAT_ABGR: avifRGBFormat = 5;
pub const AVIF_RGB_FORMAT_BGRA: avifRGBFormat = 4;
pub const AVIF_RGB_FORMAT_BGR: avifRGBFormat = 3;
pub const AVIF_RGB_FORMAT_ARGB: avifRGBFormat = 2;
pub const AVIF_RGB_FORMAT_RGBA: avifRGBFormat = 1;
pub const AVIF_RGB_FORMAT_RGB: avifRGBFormat = 0;
pub type avifChromaUpsampling = u32;
pub const AVIF_CHROMA_UPSAMPLING_BILINEAR: avifChromaUpsampling = 4;
pub const AVIF_CHROMA_UPSAMPLING_NEAREST: avifChromaUpsampling = 3;
pub const AVIF_CHROMA_UPSAMPLING_BEST_QUALITY: avifChromaUpsampling = 2;
pub const AVIF_CHROMA_UPSAMPLING_FASTEST: avifChromaUpsampling = 1;
pub const AVIF_CHROMA_UPSAMPLING_AUTOMATIC: avifChromaUpsampling = 0;
pub type avifChromaDownsampling = u32;
pub const AVIF_CHROMA_DOWNSAMPLING_SHARP_YUV: avifChromaDownsampling = 4;
pub const AVIF_CHROMA_DOWNSAMPLING_AVERAGE: avifChromaDownsampling = 3;
pub const AVIF_CHROMA_DOWNSAMPLING_BEST_QUALITY: avifChromaDownsampling = 2;
pub const AVIF_CHROMA_DOWNSAMPLING_FASTEST: avifChromaDownsampling = 1;
pub const AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC: avifChromaDownsampling = 0;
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
pub struct avifReformatState {
    pub rgb: avifRGBColorSpaceInfo,
    pub yuv: avifYUVColorSpaceInfo,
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
pub type avifReformatMode = u32;
pub const AVIF_REFORMAT_MODE_YCGCO_RO: avifReformatMode = 4;
pub const AVIF_REFORMAT_MODE_YCGCO_RE: avifReformatMode = 3;
pub const AVIF_REFORMAT_MODE_YCGCO: avifReformatMode = 2;
pub const AVIF_REFORMAT_MODE_IDENTITY: avifReformatMode = 1;
pub const AVIF_REFORMAT_MODE_YUV_COEFFICIENTS: avifReformatMode = 0;
pub const AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY: avifAlphaMultiplyMode = 1;
pub type avifAlphaMultiplyMode = u32;
pub const AVIF_ALPHA_MULTIPLY_MODE_UNMULTIPLY: avifAlphaMultiplyMode = 2;
pub const AVIF_ALPHA_MULTIPLY_MODE_NO_OP: avifAlphaMultiplyMode = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct YUVBlock {
    pub y: f32,
    pub u: f32,
    pub v: f32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct YUVToRGBThreadData {
    pub thread: pthread_t,
    pub image: avifImage,
    pub rgb: avifRGBImage,
    pub state: *mut avifReformatState,
    pub alphaMultiplyMode: avifAlphaMultiplyMode,
    pub result: avifResult,
    pub threadCreated: avifBool,
}
pub type pthread_t = crate::platform::pthread_t;
#[derive(Copy, Clone)]
#[repr(C)]
pub union avifF16 {
    pub f: f32,
    pub u32_0: u32,
}
pub type pthread_attr_t = crate::platform::pthread_attr_t;
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const AVIF_TRUE: i32 = 1 as i32;
pub const AVIF_FALSE: i32 = 0 as i32;
unsafe extern "C" fn avifMemset16(
    mut dest: *mut core::ffi::c_void,
    mut val: i32,
    mut count: usize,
) -> *mut core::ffi::c_void {
    let mut dest16: *mut u16 = dest as *mut u16;
    let mut i: usize = 0 as usize;
    while i < count {
        let fresh0 = dest16;
        dest16 = dest16.offset(1);
        *fresh0 = val as u16;
        i = i.wrapping_add(1);
    }
    return dest;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGetRGBColorSpaceInfo")]
pub unsafe extern "C" fn avifGetRGBColorSpaceInfo(
    mut rgb: *const avifRGBImage,
    mut info: *mut avifRGBColorSpaceInfo,
) -> avifBool {
    if !((*rgb).depth == 8 as u32 || (*rgb).depth == 10 as u32
        || (*rgb).depth == 12 as u32 || (*rgb).depth == 16 as u32)
    {
        return AVIF_FALSE;
    }
    if (*rgb).isFloat != 0 {
        if !((*rgb).depth == 16 as u32) {
            return AVIF_FALSE;
        }
    }
    if (*rgb).format as u32
        == AVIF_RGB_FORMAT_RGB_565 as i32 as u32
    {
        if !((*rgb).depth == 8 as u32) {
            return AVIF_FALSE;
        }
    }
    if !((*rgb).format as i32 >= AVIF_RGB_FORMAT_RGB as i32
        && ((*rgb).format as u32)
            < AVIF_RGB_FORMAT_COUNT as i32 as u32)
    {
        return AVIF_FALSE;
    }
    (*info).channelBytes = (if (*rgb).depth > 8 as u32 {
        2 as i32
    } else {
        1 as i32
    }) as u32;
    (*info).pixelBytes = avifRGBImagePixelSize(rgb);
    (*info).offsetBytesR = 0 as u32;
    (*info).offsetBytesG = 0 as u32;
    (*info).offsetBytesB = 0 as u32;
    (*info).offsetBytesA = 0 as u32;
    (*info).offsetBytesGray = 0 as u32;
    match (*rgb).format as u32 {
        0 => {
            (*info).offsetBytesR = ((*info).channelBytes).wrapping_mul(0 as u32);
            (*info).offsetBytesG = ((*info).channelBytes).wrapping_mul(1 as u32);
            (*info).offsetBytesB = ((*info).channelBytes).wrapping_mul(2 as u32);
        }
        1 => {
            (*info).offsetBytesR = ((*info).channelBytes).wrapping_mul(0 as u32);
            (*info).offsetBytesG = ((*info).channelBytes).wrapping_mul(1 as u32);
            (*info).offsetBytesB = ((*info).channelBytes).wrapping_mul(2 as u32);
            (*info).offsetBytesA = ((*info).channelBytes).wrapping_mul(3 as u32);
        }
        2 => {
            (*info).offsetBytesA = ((*info).channelBytes).wrapping_mul(0 as u32);
            (*info).offsetBytesR = ((*info).channelBytes).wrapping_mul(1 as u32);
            (*info).offsetBytesG = ((*info).channelBytes).wrapping_mul(2 as u32);
            (*info).offsetBytesB = ((*info).channelBytes).wrapping_mul(3 as u32);
        }
        3 => {
            (*info).offsetBytesB = ((*info).channelBytes).wrapping_mul(0 as u32);
            (*info).offsetBytesG = ((*info).channelBytes).wrapping_mul(1 as u32);
            (*info).offsetBytesR = ((*info).channelBytes).wrapping_mul(2 as u32);
        }
        4 => {
            (*info).offsetBytesB = ((*info).channelBytes).wrapping_mul(0 as u32);
            (*info).offsetBytesG = ((*info).channelBytes).wrapping_mul(1 as u32);
            (*info).offsetBytesR = ((*info).channelBytes).wrapping_mul(2 as u32);
            (*info).offsetBytesA = ((*info).channelBytes).wrapping_mul(3 as u32);
        }
        5 => {
            (*info).offsetBytesA = ((*info).channelBytes).wrapping_mul(0 as u32);
            (*info).offsetBytesB = ((*info).channelBytes).wrapping_mul(1 as u32);
            (*info).offsetBytesG = ((*info).channelBytes).wrapping_mul(2 as u32);
            (*info).offsetBytesR = ((*info).channelBytes).wrapping_mul(3 as u32);
        }
        6 => {
            (*info).offsetBytesR = 0 as u32;
            (*info).offsetBytesG = 0 as u32;
            (*info).offsetBytesB = 0 as u32;
        }
        7 => {
            (*info).offsetBytesGray = ((*info).channelBytes).wrapping_mul(0 as u32);
        }
        8 => {
            (*info).offsetBytesGray = ((*info).channelBytes).wrapping_mul(0 as u32);
            (*info).offsetBytesA = ((*info).channelBytes).wrapping_mul(1 as u32);
        }
        9 => {
            (*info).offsetBytesA = ((*info).channelBytes).wrapping_mul(0 as u32);
            (*info).offsetBytesGray = ((*info).channelBytes).wrapping_mul(1 as u32);
        }
        10 => return AVIF_FALSE,
        _ => {}
    }
    (*info).maxChannel = ((1 as i32) << (*rgb).depth)
        - 1 as i32;
    (*info).maxChannelF = (*info).maxChannel as f32;
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGetYUVColorSpaceInfo")]
pub unsafe extern "C" fn avifGetYUVColorSpaceInfo(
    mut image: *const avifImage,
    mut info: *mut avifYUVColorSpaceInfo,
) -> avifBool {
    if !((*image).depth == 8 as u32 || (*image).depth == 10 as u32
        || (*image).depth == 12 as u32 || (*image).depth == 16 as u32)
    {
        return AVIF_FALSE;
    }
    if !((*image).yuvFormat as u32
        >= AVIF_PIXEL_FORMAT_YUV444 as i32 as u32
        && ((*image).yuvFormat as u32)
            < AVIF_PIXEL_FORMAT_COUNT as i32 as u32)
    {
        return AVIF_FALSE;
    }
    if !((*image).yuvRange as u32
        == AVIF_RANGE_LIMITED as i32 as u32
        || (*image).yuvRange as u32
            == AVIF_RANGE_FULL as i32 as u32)
    {
        return AVIF_FALSE;
    }
    if (*image).matrixCoefficients as i32 == 3 as i32
        || ((*image).matrixCoefficients as i32
            == AVIF_MATRIX_COEFFICIENTS_YCGCO as i32
            || (*image).matrixCoefficients as i32
                == AVIF_MATRIX_COEFFICIENTS_YCGCO_RE as i32
            || (*image).matrixCoefficients as i32
                == AVIF_MATRIX_COEFFICIENTS_YCGCO_RO as i32)
            && (*image).yuvRange as u32
                == AVIF_RANGE_LIMITED as i32 as u32
        || (*image).matrixCoefficients as i32
            == AVIF_MATRIX_COEFFICIENTS_BT2020_CL as i32
        || (*image).matrixCoefficients as i32
            == AVIF_MATRIX_COEFFICIENTS_SMPTE2085 as i32
        || (*image).matrixCoefficients as i32
            == AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_CL as i32
        || (*image).matrixCoefficients as i32
            == AVIF_MATRIX_COEFFICIENTS_ICTCP as i32
        || (*image).matrixCoefficients as i32
            >= AVIF_MATRIX_COEFFICIENTS_LAST as i32
    {
        return AVIF_FALSE;
    }
    if (*image).matrixCoefficients as i32
        == AVIF_MATRIX_COEFFICIENTS_IDENTITY as i32
        && (*image).yuvFormat as u32
            != AVIF_PIXEL_FORMAT_YUV444 as i32 as u32
        && (*image).yuvFormat as u32
            != AVIF_PIXEL_FORMAT_YUV400 as i32 as u32
    {
        return AVIF_FALSE;
    }
    avifGetPixelFormatInfo((*image).yuvFormat, &mut (*info).formatInfo);
    avifCalcYUVCoefficients(image, &mut (*info).kr, &mut (*info).kg, &mut (*info).kb);
    (*info).channelBytes = (if (*image).depth > 8 as u32 {
        2 as i32
    } else {
        1 as i32
    }) as u32;
    (*info).depth = (*image).depth;
    (*info).range = (*image).yuvRange;
    (*info).maxChannel = ((1 as i32) << (*image).depth)
        - 1 as i32;
    (*info).biasY = if (*info).range as u32
        == AVIF_RANGE_LIMITED as i32 as u32
    {
        ((16 as i32) << ((*info).depth).wrapping_sub(8 as u32))
            as f32
    } else {
        0.0f32
    };
    (*info).biasUV = ((1 as i32)
        << ((*info).depth).wrapping_sub(1 as u32)) as f32;
    (*info).rangeY = (if (*info).range as u32
        == AVIF_RANGE_LIMITED as i32 as u32
    {
        (219 as i32) << ((*info).depth).wrapping_sub(8 as u32)
    } else {
        (*info).maxChannel
    }) as f32;
    (*info).rangeUV = (if (*info).range as u32
        == AVIF_RANGE_LIMITED as i32 as u32
    {
        (224 as i32) << ((*info).depth).wrapping_sub(8 as u32)
    } else {
        (*info).maxChannel
    }) as f32;
    return AVIF_TRUE;
}
unsafe extern "C" fn avifPrepareReformatState(
    mut image: *const avifImage,
    mut rgb: *const avifRGBImage,
    mut state: *mut avifReformatState,
) -> avifBool {
    if (*rgb).width != (*image).width || (*rgb).height != (*image).height {
        return AVIF_FALSE;
    }
    let useYCgCoRe: avifBool = ((*image).matrixCoefficients as i32
        == AVIF_MATRIX_COEFFICIENTS_YCGCO_RE as i32) as i32;
    let useYCgCoRo: avifBool = ((*image).matrixCoefficients as i32
        == AVIF_MATRIX_COEFFICIENTS_YCGCO_RO as i32) as i32;
    if useYCgCoRe != 0 || useYCgCoRo != 0 {
        let bitOffset: i32 = if useYCgCoRe != 0 {
            2 as i32
        } else {
            1 as i32
        };
        if ((*image).depth).wrapping_sub(bitOffset as u32) != (*rgb).depth {
            return AVIF_FALSE;
        }
    }
    if avifGetRGBColorSpaceInfo(rgb, &mut (*state).rgb) == 0 {
        return AVIF_FALSE;
    }
    if avifGetYUVColorSpaceInfo(image, &mut (*state).yuv) == 0 {
        return AVIF_FALSE;
    }
    (*state).yuv.mode = AVIF_REFORMAT_MODE_YUV_COEFFICIENTS;
    if (*image).matrixCoefficients as i32
        == AVIF_MATRIX_COEFFICIENTS_IDENTITY as i32
    {
        (*state).yuv.mode = AVIF_REFORMAT_MODE_IDENTITY;
    } else if (*image).matrixCoefficients as i32
        == AVIF_MATRIX_COEFFICIENTS_YCGCO as i32
    {
        (*state).yuv.mode = AVIF_REFORMAT_MODE_YCGCO;
    } else if useYCgCoRe != 0 {
        (*state).yuv.mode = AVIF_REFORMAT_MODE_YCGCO_RE;
    } else if useYCgCoRo != 0 {
        (*state).yuv.mode = AVIF_REFORMAT_MODE_YCGCO_RO;
    }
    if (*state).yuv.mode as u32
        != AVIF_REFORMAT_MODE_YUV_COEFFICIENTS as i32 as u32
    {
        (*state).yuv.kr = 0.0f32;
        (*state).yuv.kg = 0.0f32;
        (*state).yuv.kb = 0.0f32;
    }
    return AVIF_TRUE;
}
unsafe extern "C" fn avifYUVColorSpaceInfoYToUNorm(
    mut info: *mut avifYUVColorSpaceInfo,
    mut v: f32,
) -> i32 {
    let mut unorm: i32 = avifRoundf(v * (*info).rangeY + (*info).biasY)
        as i32;
    return if unorm < 0 as i32 {
        0 as i32
    } else if (*info).maxChannel < unorm {
        (*info).maxChannel
    } else {
        unorm
    };
}
unsafe extern "C" fn avifYUVColorSpaceInfoUVToUNorm(
    mut info: *mut avifYUVColorSpaceInfo,
    mut v: f32,
) -> i32 {
    let mut unorm: i32 = 0;
    if (*info).mode as u32
        == AVIF_REFORMAT_MODE_IDENTITY as i32 as u32
    {
        unorm = avifRoundf(v * (*info).rangeY + (*info).biasY) as i32;
    } else {
        unorm = avifRoundf(v * (*info).rangeUV + (*info).biasUV) as i32;
    }
    return if unorm < 0 as i32 {
        0 as i32
    } else if (*info).maxChannel < unorm {
        (*info).maxChannel
    } else {
        unorm
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageRGBToYUV")]
pub unsafe extern "C" fn avifImageRGBToYUV(
    mut image: *mut avifImage,
    mut rgb: *const avifRGBImage,
) -> avifResult {
    if ((*rgb).pixels).is_null()
        || (*rgb).format as u32
            == AVIF_RGB_FORMAT_RGB_565 as i32 as u32
    {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    let mut state: avifReformatState = avifReformatState {
        rgb: avifRGBColorSpaceInfo {
            channelBytes: 0,
            pixelBytes: 0,
            offsetBytesR: 0,
            offsetBytesG: 0,
            offsetBytesB: 0,
            offsetBytesA: 0,
            offsetBytesGray: 0,
            maxChannel: 0,
            maxChannelF: 0.,
        },
        yuv: avifYUVColorSpaceInfo {
            kr: 0.,
            kg: 0.,
            kb: 0.,
            channelBytes: 0,
            depth: 0,
            range: AVIF_RANGE_LIMITED,
            maxChannel: 0,
            biasY: 0.,
            biasUV: 0.,
            rangeY: 0.,
            rangeUV: 0.,
            formatInfo: avifPixelFormatInfo {
                monochrome: 0,
                chromaShiftX: 0,
                chromaShiftY: 0,
            },
            mode: AVIF_REFORMAT_MODE_YUV_COEFFICIENTS,
        },
    };
    if avifPrepareReformatState(image, rgb, &mut state) == 0 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    if (*rgb).isFloat != 0 {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let hasAlpha: avifBool = (avifRGBFormatHasAlpha((*rgb).format) != 0
        && (*rgb).ignoreAlpha == 0) as i32;
    let mut allocationResult: avifResult = avifImageAllocatePlanes(
        image,
        (if hasAlpha != 0 {
            AVIF_PLANES_ALL as i32
        } else {
            AVIF_PLANES_YUV as i32
        }) as avifPlanesFlags,
    );
    if allocationResult as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return allocationResult;
    }
    let mut alphaMode: avifAlphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_NO_OP;
    if hasAlpha != 0 {
        if (*rgb).alphaPremultiplied == 0 && (*image).alphaPremultiplied != 0 {
            alphaMode = AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY;
        } else if (*rgb).alphaPremultiplied != 0 && (*image).alphaPremultiplied == 0 {
            alphaMode = AVIF_ALPHA_MULTIPLY_MODE_UNMULTIPLY;
        }
    }
    let isGray: avifBool = avifRGBFormatIsGray((*rgb).format) as avifBool;
    let mut converted: avifBool = AVIF_FALSE;
    if isGray == 0 {
        if (*rgb).chromaDownsampling as u32
            == AVIF_CHROMA_DOWNSAMPLING_SHARP_YUV as i32
                as u32
            && (*image).yuvFormat as u32
                == AVIF_PIXEL_FORMAT_YUV420 as i32 as u32
        {
            let libSharpYUVResult: avifResult = avifImageRGBToYUVLibSharpYUV(
                image,
                rgb,
                &mut state,
            ) as avifResult;
            if libSharpYUVResult as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return libSharpYUVResult;
            }
            converted = AVIF_TRUE as avifBool;
        }
        if converted == 0 && (*rgb).avoidLibYUV == 0
            && alphaMode as u32
                == AVIF_ALPHA_MULTIPLY_MODE_NO_OP as i32
                    as u32
        {
            let mut libyuvResult: avifResult = avifImageRGBToYUVLibYUV(image, rgb);
            if libyuvResult as u32
                == AVIF_RESULT_OK as i32 as u32
            {
                converted = AVIF_TRUE as avifBool;
            } else if libyuvResult as u32
                != AVIF_RESULT_NOT_IMPLEMENTED as i32 as u32
            {
                return libyuvResult
            }
        }
    }
    if converted == 0 && isGray == 0 {
        let kr: f32 = state.yuv.kr;
        let kg: f32 = state.yuv.kg;
        let kb: f32 = state.yuv.kb;
        let mut yuvBlock: [[YUVBlock; 2]; 2] = [[YUVBlock {
            y: 0.,
            u: 0.,
            v: 0.,
        }; 2]; 2];
        let mut rgbPixel: [f32; 3] = [0.; 3];
        let rgbPixelBytes: u32 = state.rgb.pixelBytes;
        let offsetBytesR: u32 = state.rgb.offsetBytesR;
        let offsetBytesG: u32 = state.rgb.offsetBytesG;
        let offsetBytesB: u32 = state.rgb.offsetBytesB;
        let offsetBytesA: u32 = state.rgb.offsetBytesA;
        let rgbRowBytes: usize = (*rgb).rowBytes as usize;
        let rgbMaxChannelF: f32 = state.rgb.maxChannelF;
        let mut yPlane: *mut u8 = (*image)
            .yuvPlanes[AVIF_CHAN_Y as i32 as usize];
        let mut uPlane: *mut u8 = (*image)
            .yuvPlanes[AVIF_CHAN_U as i32 as usize];
        let mut vPlane: *mut u8 = (*image)
            .yuvPlanes[AVIF_CHAN_V as i32 as usize];
        let yRowBytes: usize = (*image)
            .yuvRowBytes[AVIF_CHAN_Y as i32 as usize] as usize;
        let uRowBytes: usize = (*image)
            .yuvRowBytes[AVIF_CHAN_U as i32 as usize] as usize;
        let vRowBytes: usize = (*image)
            .yuvRowBytes[AVIF_CHAN_V as i32 as usize] as usize;
        let mut outerJ: usize = 0 as usize;
        while outerJ < (*image).height as usize {
            let mut outerI: usize = 0 as usize;
            while outerI < (*image).width as usize {
                let mut blockW: u32 = 2 as u32;
                let mut blockH: u32 = 2 as u32;
                if outerI.wrapping_add(1 as usize) >= (*image).width as usize {
                    blockW = 1 as u32;
                }
                if outerJ.wrapping_add(1 as usize) >= (*image).height as usize {
                    blockH = 1 as u32;
                }
                let mut bJ: u32 = 0 as u32;
                while bJ < blockH {
                    let mut bI: u32 = 0 as u32;
                    while bI < blockW {
                        let i: usize = outerI.wrapping_add(bI as usize);
                        let j: usize = outerJ.wrapping_add(bJ as usize);
                        if state.rgb.channelBytes > 1 as u32 {
                            rgbPixel[0 as i32 as usize] = *(&mut *((*rgb)
                                .pixels)
                                .offset(
                                    (offsetBytesR as usize)
                                        .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                        .wrapping_add(j.wrapping_mul(rgbRowBytes)) as isize,
                                ) as *mut u8 as *mut u16) as i32
                                as f32 / rgbMaxChannelF;
                            rgbPixel[1 as i32 as usize] = *(&mut *((*rgb)
                                .pixels)
                                .offset(
                                    (offsetBytesG as usize)
                                        .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                        .wrapping_add(j.wrapping_mul(rgbRowBytes)) as isize,
                                ) as *mut u8 as *mut u16) as i32
                                as f32 / rgbMaxChannelF;
                            rgbPixel[2 as i32 as usize] = *(&mut *((*rgb)
                                .pixels)
                                .offset(
                                    (offsetBytesB as usize)
                                        .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                        .wrapping_add(j.wrapping_mul(rgbRowBytes)) as isize,
                                ) as *mut u8 as *mut u16) as i32
                                as f32 / rgbMaxChannelF;
                        } else {
                            rgbPixel[0 as i32 as usize] = *((*rgb).pixels)
                                .offset(
                                    (offsetBytesR as usize)
                                        .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                        .wrapping_add(j.wrapping_mul(rgbRowBytes)) as isize,
                                ) as i32 as f32
                                / rgbMaxChannelF;
                            rgbPixel[1 as i32 as usize] = *((*rgb).pixels)
                                .offset(
                                    (offsetBytesG as usize)
                                        .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                        .wrapping_add(j.wrapping_mul(rgbRowBytes)) as isize,
                                ) as i32 as f32
                                / rgbMaxChannelF;
                            rgbPixel[2 as i32 as usize] = *((*rgb).pixels)
                                .offset(
                                    (offsetBytesB as usize)
                                        .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                        .wrapping_add(j.wrapping_mul(rgbRowBytes)) as isize,
                                ) as i32 as f32
                                / rgbMaxChannelF;
                        }
                        if alphaMode as u32
                            != AVIF_ALPHA_MULTIPLY_MODE_NO_OP as i32
                                as u32
                        {
                            let mut a: f32 = 0.;
                            if state.rgb.channelBytes > 1 as u32 {
                                a = *(&mut *((*rgb).pixels)
                                    .offset(
                                        (offsetBytesA as usize)
                                            .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                            .wrapping_add(j.wrapping_mul(rgbRowBytes)) as isize,
                                    ) as *mut u8 as *mut u16) as i32
                                    as f32 / rgbMaxChannelF;
                            } else {
                                a = *((*rgb).pixels)
                                    .offset(
                                        (offsetBytesA as usize)
                                            .wrapping_add(i.wrapping_mul(rgbPixelBytes as usize))
                                            .wrapping_add(j.wrapping_mul(rgbRowBytes)) as isize,
                                    ) as i32 as f32
                                    / rgbMaxChannelF;
                            }
                            if alphaMode as u32
                                == AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY as i32
                                    as u32
                            {
                                if a == 0 as i32 as f32 {
                                    rgbPixel[0 as i32 as usize] = 0
                                        as i32 as f32;
                                    rgbPixel[1 as i32 as usize] = 0
                                        as i32 as f32;
                                    rgbPixel[2 as i32 as usize] = 0
                                        as i32 as f32;
                                } else if a < 1.0f32 {
                                    rgbPixel[0 as i32 as usize] *= a;
                                    rgbPixel[1 as i32 as usize] *= a;
                                    rgbPixel[2 as i32 as usize] *= a;
                                }
                            } else if a == 0 as i32 as f32 {
                                rgbPixel[0 as i32 as usize] = 0
                                    as i32 as f32;
                                rgbPixel[1 as i32 as usize] = 0
                                    as i32 as f32;
                                rgbPixel[2 as i32 as usize] = 0
                                    as i32 as f32;
                            } else if a < 1.0f32 {
                                rgbPixel[0 as i32 as usize] /= a;
                                rgbPixel[1 as i32 as usize] /= a;
                                rgbPixel[2 as i32 as usize] /= a;
                                rgbPixel[0 as i32 as usize] = if rgbPixel[0
                                    as i32 as usize] < 1.0f32
                                {
                                    rgbPixel[0 as i32 as usize]
                                } else {
                                    1.0f32
                                };
                                rgbPixel[1 as i32 as usize] = if rgbPixel[1
                                    as i32 as usize] < 1.0f32
                                {
                                    rgbPixel[1 as i32 as usize]
                                } else {
                                    1.0f32
                                };
                                rgbPixel[2 as i32 as usize] = if rgbPixel[2
                                    as i32 as usize] < 1.0f32
                                {
                                    rgbPixel[2 as i32 as usize]
                                } else {
                                    1.0f32
                                };
                            }
                        }
                        if state.yuv.mode as u32
                            == AVIF_REFORMAT_MODE_IDENTITY as i32
                                as u32
                        {
                            yuvBlock[bI as usize][bJ as usize].y = rgbPixel[1
                                as i32 as usize];
                            yuvBlock[bI as usize][bJ as usize].u = rgbPixel[2
                                as i32 as usize];
                            yuvBlock[bI as usize][bJ as usize].v = rgbPixel[0
                                as i32 as usize];
                        } else if state.yuv.mode as u32
                            == AVIF_REFORMAT_MODE_YCGCO as i32
                                as u32
                        {
                            yuvBlock[bI as usize][bJ as usize].y = 0.5f32
                                * rgbPixel[1 as i32 as usize]
                                + 0.25f32
                                    * (rgbPixel[0 as i32 as usize]
                                        + rgbPixel[2 as i32 as usize]);
                            yuvBlock[bI as usize][bJ as usize].u = 0.5f32
                                * rgbPixel[1 as i32 as usize]
                                - 0.25f32
                                    * (rgbPixel[0 as i32 as usize]
                                        + rgbPixel[2 as i32 as usize]);
                            yuvBlock[bI as usize][bJ as usize].v = 0.5f32
                                * (rgbPixel[0 as i32 as usize]
                                    - rgbPixel[2 as i32 as usize]);
                        } else if state.yuv.mode as u32
                            == AVIF_REFORMAT_MODE_YCGCO_RE as i32
                                as u32
                            || state.yuv.mode as u32
                                == AVIF_REFORMAT_MODE_YCGCO_RO as i32
                                    as u32
                        {
                            let R: i32 = avifRoundf(
                                if rgbPixel[0 as i32 as usize] * rgbMaxChannelF
                                    < 0.0f32
                                {
                                    0.0f32
                                } else if rgbMaxChannelF
                                    < rgbPixel[0 as i32 as usize] * rgbMaxChannelF
                                {
                                    rgbMaxChannelF
                                } else {
                                    rgbPixel[0 as i32 as usize] * rgbMaxChannelF
                                },
                            ) as i32;
                            let G: i32 = avifRoundf(
                                if rgbPixel[1 as i32 as usize] * rgbMaxChannelF
                                    < 0.0f32
                                {
                                    0.0f32
                                } else if rgbMaxChannelF
                                    < rgbPixel[1 as i32 as usize] * rgbMaxChannelF
                                {
                                    rgbMaxChannelF
                                } else {
                                    rgbPixel[1 as i32 as usize] * rgbMaxChannelF
                                },
                            ) as i32;
                            let B: i32 = avifRoundf(
                                if rgbPixel[2 as i32 as usize] * rgbMaxChannelF
                                    < 0.0f32
                                {
                                    0.0f32
                                } else if rgbMaxChannelF
                                    < rgbPixel[2 as i32 as usize] * rgbMaxChannelF
                                {
                                    rgbMaxChannelF
                                } else {
                                    rgbPixel[2 as i32 as usize] * rgbMaxChannelF
                                },
                            ) as i32;
                            let Co: i32 = R - B;
                            let t: i32 = B + (Co >> 1 as i32);
                            let Cg: i32 = G - t;
                            yuvBlock[bI as usize][bJ as usize].y = (t
                                + (Cg >> 1 as i32)) as f32
                                / state.yuv.rangeY;
                            yuvBlock[bI as usize][bJ as usize].u = Cg
                                as f32 / state.yuv.rangeUV;
                            yuvBlock[bI as usize][bJ as usize].v = Co
                                as f32 / state.yuv.rangeUV;
                        } else {
                            let mut Y: f32 = kr
                                * rgbPixel[0 as i32 as usize]
                                + kg * rgbPixel[1 as i32 as usize]
                                + kb * rgbPixel[2 as i32 as usize];
                            yuvBlock[bI as usize][bJ as usize].y = Y;
                            yuvBlock[bI as usize][bJ as usize].u = (rgbPixel[2
                                as i32 as usize] - Y)
                                / (2 as i32 as f32
                                    * (1 as i32 as f32 - kb));
                            yuvBlock[bI as usize][bJ as usize].v = (rgbPixel[0
                                as i32 as usize] - Y)
                                / (2 as i32 as f32
                                    * (1 as i32 as f32 - kr));
                        }
                        if state.yuv.channelBytes > 1 as u32 {
                            let mut pY: *mut u16 = &mut *yPlane
                                .offset(
                                    i
                                        .wrapping_mul(2 as usize)
                                        .wrapping_add(j.wrapping_mul(yRowBytes)) as isize,
                                ) as *mut u8 as *mut u16;
                            *pY = avifYUVColorSpaceInfoYToUNorm(
                                &mut state.yuv,
                                yuvBlock[bI as usize][bJ as usize].y,
                            ) as u16;
                            if (*image).yuvFormat as u32
                                == AVIF_PIXEL_FORMAT_YUV444 as i32
                                    as u32
                            {
                                let mut pU: *mut u16 = &mut *uPlane
                                    .offset(
                                        i
                                            .wrapping_mul(2 as usize)
                                            .wrapping_add(j.wrapping_mul(uRowBytes)) as isize,
                                    ) as *mut u8 as *mut u16;
                                *pU = avifYUVColorSpaceInfoUVToUNorm(
                                    &mut state.yuv,
                                    yuvBlock[bI as usize][bJ as usize].u,
                                ) as u16;
                                let mut pV: *mut u16 = &mut *vPlane
                                    .offset(
                                        i
                                            .wrapping_mul(2 as usize)
                                            .wrapping_add(j.wrapping_mul(vRowBytes)) as isize,
                                    ) as *mut u8 as *mut u16;
                                *pV = avifYUVColorSpaceInfoUVToUNorm(
                                    &mut state.yuv,
                                    yuvBlock[bI as usize][bJ as usize].v,
                                ) as u16;
                            }
                        } else {
                            *yPlane
                                .offset(
                                    i.wrapping_add(j.wrapping_mul(yRowBytes)) as isize,
                                ) = avifYUVColorSpaceInfoYToUNorm(
                                &mut state.yuv,
                                yuvBlock[bI as usize][bJ as usize].y,
                            ) as u8;
                            if (*image).yuvFormat as u32
                                == AVIF_PIXEL_FORMAT_YUV444 as i32
                                    as u32
                            {
                                *uPlane
                                    .offset(
                                        i.wrapping_add(j.wrapping_mul(uRowBytes)) as isize,
                                    ) = avifYUVColorSpaceInfoUVToUNorm(
                                    &mut state.yuv,
                                    yuvBlock[bI as usize][bJ as usize].u,
                                ) as u8;
                                *vPlane
                                    .offset(
                                        i.wrapping_add(j.wrapping_mul(vRowBytes)) as isize,
                                    ) = avifYUVColorSpaceInfoUVToUNorm(
                                    &mut state.yuv,
                                    yuvBlock[bI as usize][bJ as usize].v,
                                ) as u8;
                            }
                        }
                        bI = bI.wrapping_add(1);
                    }
                    bJ = bJ.wrapping_add(1);
                }
                if !((*image).yuvFormat as u32
                    == AVIF_PIXEL_FORMAT_YUV400 as i32 as u32)
                {
                    if (*image).yuvFormat as u32
                        == AVIF_PIXEL_FORMAT_YUV420 as i32
                            as u32
                    {
                        let mut sumU: f32 = 0.0f32;
                        let mut sumV: f32 = 0.0f32;
                        let mut bJ_0: u32 = 0 as u32;
                        while bJ_0 < blockH {
                            let mut bI_0: u32 = 0 as u32;
                            while bI_0 < blockW {
                                sumU += yuvBlock[bI_0 as usize][bJ_0 as usize].u;
                                sumV += yuvBlock[bI_0 as usize][bJ_0 as usize].v;
                                bI_0 = bI_0.wrapping_add(1);
                            }
                            bJ_0 = bJ_0.wrapping_add(1);
                        }
                        let mut totalSamples: f32 = blockW
                            .wrapping_mul(blockH) as f32;
                        let mut avgU: f32 = sumU / totalSamples;
                        let mut avgV: f32 = sumV / totalSamples;
                        let chromaShiftX: i32 = 1 as i32;
                        let chromaShiftY: i32 = 1 as i32;
                        let mut uvI: usize = outerI >> chromaShiftX;
                        let mut uvJ: usize = outerJ >> chromaShiftY;
                        if state.yuv.channelBytes > 1 as u32 {
                            let mut pU_0: *mut u16 = &mut *uPlane
                                .offset(
                                    uvI
                                        .wrapping_mul(2 as usize)
                                        .wrapping_add(uvJ.wrapping_mul(uRowBytes)) as isize,
                                ) as *mut u8 as *mut u16;
                            *pU_0 = avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgU)
                                as u16;
                            let mut pV_0: *mut u16 = &mut *vPlane
                                .offset(
                                    uvI
                                        .wrapping_mul(2 as usize)
                                        .wrapping_add(uvJ.wrapping_mul(vRowBytes)) as isize,
                                ) as *mut u8 as *mut u16;
                            *pV_0 = avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgV)
                                as u16;
                        } else {
                            *uPlane
                                .offset(
                                    uvI.wrapping_add(uvJ.wrapping_mul(uRowBytes)) as isize,
                                ) = avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgU)
                                as u8;
                            *vPlane
                                .offset(
                                    uvI.wrapping_add(uvJ.wrapping_mul(vRowBytes)) as isize,
                                ) = avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgV)
                                as u8;
                        }
                    } else if (*image).yuvFormat as u32
                        == AVIF_PIXEL_FORMAT_YUV422 as i32
                            as u32
                    {
                        let mut bJ_1: u32 = 0 as u32;
                        while bJ_1 < blockH {
                            let mut sumU_0: f32 = 0.0f32;
                            let mut sumV_0: f32 = 0.0f32;
                            let mut bI_1: u32 = 0 as u32;
                            while bI_1 < blockW {
                                sumU_0 += yuvBlock[bI_1 as usize][bJ_1 as usize].u;
                                sumV_0 += yuvBlock[bI_1 as usize][bJ_1 as usize].v;
                                bI_1 = bI_1.wrapping_add(1);
                            }
                            let mut totalSamples_0: f32 = blockW
                                as f32;
                            let mut avgU_0: f32 = sumU_0 / totalSamples_0;
                            let mut avgV_0: f32 = sumV_0 / totalSamples_0;
                            let chromaShiftX_0: i32 = 1 as i32;
                            let mut uvI_0: usize = outerI >> chromaShiftX_0;
                            let mut uvJ_0: usize = outerJ.wrapping_add(bJ_1 as usize);
                            if state.yuv.channelBytes > 1 as u32 {
                                let mut pU_1: *mut u16 = &mut *uPlane
                                    .offset(
                                        uvI_0
                                            .wrapping_mul(2 as usize)
                                            .wrapping_add(uvJ_0.wrapping_mul(uRowBytes)) as isize,
                                    ) as *mut u8 as *mut u16;
                                *pU_1 = avifYUVColorSpaceInfoUVToUNorm(
                                    &mut state.yuv,
                                    avgU_0,
                                ) as u16;
                                let mut pV_1: *mut u16 = &mut *vPlane
                                    .offset(
                                        uvI_0
                                            .wrapping_mul(2 as usize)
                                            .wrapping_add(uvJ_0.wrapping_mul(vRowBytes)) as isize,
                                    ) as *mut u8 as *mut u16;
                                *pV_1 = avifYUVColorSpaceInfoUVToUNorm(
                                    &mut state.yuv,
                                    avgV_0,
                                ) as u16;
                            } else {
                                *uPlane
                                    .offset(
                                        uvI_0.wrapping_add(uvJ_0.wrapping_mul(uRowBytes)) as isize,
                                    ) = avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgU_0)
                                    as u8;
                                *vPlane
                                    .offset(
                                        uvI_0.wrapping_add(uvJ_0.wrapping_mul(vRowBytes)) as isize,
                                    ) = avifYUVColorSpaceInfoUVToUNorm(&mut state.yuv, avgV_0)
                                    as u8;
                            }
                            bJ_1 = bJ_1.wrapping_add(1);
                        }
                    }
                }
                outerI = outerI.wrapping_add(2 as usize);
            }
            outerJ = outerJ.wrapping_add(2 as usize);
        }
    } else if converted == 0 && isGray != 0 {
        let grayPixelBytes: u32 = state.rgb.pixelBytes;
        let offsetBytesGray: u32 = state.rgb.offsetBytesGray;
        let offsetBytesA_0: u32 = state.rgb.offsetBytesA;
        let grayRowBytes: usize = (*rgb).rowBytes as usize;
        let grayMaxChannelF: f32 = state.rgb.maxChannelF;
        let mut yPlane_0: *mut u8 = (*image)
            .yuvPlanes[AVIF_CHAN_Y as i32 as usize];
        let yRowBytes_0: usize = (*image)
            .yuvRowBytes[AVIF_CHAN_Y as i32 as usize] as usize;
        let mut j_0: usize = 0 as usize;
        while j_0 < (*image).height as usize {
            let mut i_0: usize = 0 as usize;
            while i_0 < (*image).width as usize {
                let mut g: f32 = 0.;
                if state.rgb.channelBytes > 1 as u32 {
                    g = *(&mut *((*rgb).pixels)
                        .offset(
                            (offsetBytesGray as usize)
                                .wrapping_add(i_0.wrapping_mul(grayPixelBytes as usize))
                                .wrapping_add(j_0.wrapping_mul(grayRowBytes)) as isize,
                        ) as *mut u8 as *mut u16) as i32
                        as f32 / grayMaxChannelF;
                } else {
                    g = *((*rgb).pixels)
                        .offset(
                            (offsetBytesGray as usize)
                                .wrapping_add(i_0.wrapping_mul(grayPixelBytes as usize))
                                .wrapping_add(j_0.wrapping_mul(grayRowBytes)) as isize,
                        ) as i32 as f32 / grayMaxChannelF;
                }
                if alphaMode as u32
                    != AVIF_ALPHA_MULTIPLY_MODE_NO_OP as i32
                        as u32
                {
                    let mut a_0: f32 = 0.;
                    if state.rgb.channelBytes > 1 as u32 {
                        a_0 = *(&mut *((*rgb).pixels)
                            .offset(
                                (offsetBytesA_0 as usize)
                                    .wrapping_add(i_0.wrapping_mul(grayPixelBytes as usize))
                                    .wrapping_add(j_0.wrapping_mul(grayRowBytes)) as isize,
                            ) as *mut u8 as *mut u16) as i32
                            as f32 / grayMaxChannelF;
                    } else {
                        a_0 = *((*rgb).pixels)
                            .offset(
                                (offsetBytesA_0 as usize)
                                    .wrapping_add(i_0.wrapping_mul(grayPixelBytes as usize))
                                    .wrapping_add(j_0.wrapping_mul(grayRowBytes)) as isize,
                            ) as i32 as f32
                            / grayMaxChannelF;
                    }
                    if alphaMode as u32
                        == AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY as i32
                            as u32
                    {
                        if a_0 == 0 as i32 as f32 {
                            g = 0 as i32 as f32;
                        } else if a_0 < 1.0f32 {
                            g *= a_0;
                        }
                    } else if a_0 == 0 as i32 as f32 {
                        g = 0 as i32 as f32;
                    } else if a_0 < 1.0f32 {
                        g /= a_0;
                        g = if g < 1.0f32 { g } else { 1.0f32 };
                    }
                }
                let mut gInt: i32 = avifYUVColorSpaceInfoYToUNorm(
                    &mut state.yuv,
                    g,
                );
                if state.yuv.channelBytes > 1 as u32 {
                    let mut pY_0: *mut u16 = &mut *yPlane_0
                        .offset(
                            i_0
                                .wrapping_mul(2 as usize)
                                .wrapping_add(j_0.wrapping_mul(yRowBytes_0)) as isize,
                        ) as *mut u8 as *mut u16;
                    *pY_0 = gInt as u16;
                } else {
                    *yPlane_0
                        .offset(
                            i_0.wrapping_add(j_0.wrapping_mul(yRowBytes_0)) as isize,
                        ) = gInt as u8;
                }
                i_0 = i_0.wrapping_add(1);
            }
            j_0 = j_0.wrapping_add(1);
        }
        let mut info: avifPixelFormatInfo = avifPixelFormatInfo {
            monochrome: 0,
            chromaShiftX: 0,
            chromaShiftY: 0,
        };
        avifGetPixelFormatInfo((*image).yuvFormat, &mut info);
        let shiftedH: u32 = (((*image).height as u64)
            .wrapping_add(info.chromaShiftY as u64) >> info.chromaShiftY)
            as u32;
        let half: i32 = (1 as i32)
            << ((*image).depth).wrapping_sub(1 as u32);
        if !((*image).yuvPlanes[AVIF_CHAN_U as i32 as usize]).is_null() {
            let mut uPlane_0: *mut u8 = (*image)
                .yuvPlanes[AVIF_CHAN_U as i32 as usize];
            let uRowBytes_0: usize = (*image)
                .yuvRowBytes[AVIF_CHAN_U as i32 as usize] as usize;
            if state.yuv.channelBytes > 1 as u32 {
                avifMemset16(
                    uPlane_0 as *mut core::ffi::c_void,
                    half,
                    (shiftedH as usize)
                        .wrapping_mul(uRowBytes_0)
                        .wrapping_div(2 as usize),
                );
            } else {
                memset(
                    uPlane_0 as *mut core::ffi::c_void,
                    half,
                    (shiftedH as usize).wrapping_mul(uRowBytes_0),
                );
            }
        }
        if !((*image).yuvPlanes[AVIF_CHAN_V as i32 as usize]).is_null() {
            let mut vPlane_0: *mut u8 = (*image)
                .yuvPlanes[AVIF_CHAN_V as i32 as usize];
            let vRowBytes_0: usize = (*image)
                .yuvRowBytes[AVIF_CHAN_V as i32 as usize] as usize;
            if state.yuv.channelBytes > 1 as u32 {
                avifMemset16(
                    vPlane_0 as *mut core::ffi::c_void,
                    half,
                    (shiftedH as usize)
                        .wrapping_mul(vRowBytes_0)
                        .wrapping_div(2 as usize),
                );
            } else {
                memset(
                    vPlane_0 as *mut core::ffi::c_void,
                    half,
                    (shiftedH as usize).wrapping_mul(vRowBytes_0),
                );
            }
        }
    }
    if !((*image).alphaPlane).is_null() && (*image).alphaRowBytes != 0 {
        let mut params: avifAlphaParams = avifAlphaParams {
            width: 0,
            height: 0,
            srcDepth: 0,
            srcPlane: 0 as *const u8,
            srcRowBytes: 0,
            srcOffsetBytes: 0,
            srcPixelBytes: 0,
            dstDepth: 0,
            dstPlane: 0 as *mut u8,
            dstRowBytes: 0,
            dstOffsetBytes: 0,
            dstPixelBytes: 0,
        };
        params.width = (*image).width;
        params.height = (*image).height;
        params.dstDepth = (*image).depth;
        params.dstPlane = (*image).alphaPlane;
        params.dstRowBytes = (*image).alphaRowBytes;
        params.dstOffsetBytes = 0 as u32;
        params.dstPixelBytes = state.yuv.channelBytes;
        if avifRGBFormatHasAlpha((*rgb).format) != 0 && (*rgb).ignoreAlpha == 0 {
            params.srcDepth = (*rgb).depth;
            params.srcPlane = (*rgb).pixels;
            params.srcRowBytes = (*rgb).rowBytes;
            params.srcOffsetBytes = state.rgb.offsetBytesA;
            params.srcPixelBytes = state.rgb.pixelBytes;
            avifReformatAlpha(&mut params);
        } else {
            avifFillAlpha(&mut params);
        }
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifCreateYUVToRGBLookUpTables(
    mut unormFloatTableY: *mut *mut f32,
    mut unormFloatTableUV: *mut *mut f32,
    mut depth: u32,
    mut state: *const avifReformatState,
) -> avifBool {
    let cpCount: usize = (1 as i32 as usize) << depth;
    *unormFloatTableY = avifAlloc(
        cpCount.wrapping_mul(::core::mem::size_of::<f32>() as usize),
    ) as *mut f32;
    if (*unormFloatTableY).is_null() {
        return AVIF_FALSE;
    }
    let mut cp: u32 = 0 as u32;
    while (cp as usize) < cpCount {
        *(*unormFloatTableY).offset(cp as isize) = (cp as f32
            - (*state).yuv.biasY) / (*state).yuv.rangeY;
        cp = cp.wrapping_add(1);
    }
    if !unormFloatTableUV.is_null() {
        if (*state).yuv.mode as u32
            == AVIF_REFORMAT_MODE_IDENTITY as i32 as u32
        {
            *unormFloatTableUV = *unormFloatTableY;
        } else {
            *unormFloatTableUV = avifAlloc(
                cpCount
                    .wrapping_mul(::core::mem::size_of::<f32>() as usize),
            ) as *mut f32;
            if (*unormFloatTableUV).is_null() {
                avifFree(*unormFloatTableY as *mut core::ffi::c_void);
                *unormFloatTableY = 0 as *mut f32;
                return AVIF_FALSE;
            }
            let mut cp_0: u32 = 0 as u32;
            while (cp_0 as usize) < cpCount {
                *(*unormFloatTableUV).offset(cp_0 as isize) = (cp_0 as f32
                    - (*state).yuv.biasUV) / (*state).yuv.rangeUV;
                cp_0 = cp_0.wrapping_add(1);
            }
        }
    }
    return AVIF_TRUE;
}
unsafe extern "C" fn avifFreeYUVToRGBLookUpTables(
    mut unormFloatTableY: *mut *mut f32,
    mut unormFloatTableUV: *mut *mut f32,
) {
    if !unormFloatTableUV.is_null() {
        if *unormFloatTableUV != *unormFloatTableY {
            avifFree(*unormFloatTableUV as *mut core::ffi::c_void);
        }
        *unormFloatTableUV = 0 as *mut f32;
    }
    avifFree(*unormFloatTableY as *mut core::ffi::c_void);
    *unormFloatTableY = 0 as *mut f32;
}
unsafe extern "C" fn avifStoreRGB8Pixel(
    mut format: avifRGBFormat,
    mut R: u8,
    mut G: u8,
    mut B: u8,
    mut ptrR: *mut u8,
    mut ptrG: *mut u8,
    mut ptrB: *mut u8,
) {
    if format as u32
        == AVIF_RGB_FORMAT_RGB_565 as i32 as u32
    {
        *(ptrR as *mut u16) = (B as i32 >> 3 as i32
            | (G as i32 >> 2 as i32) << 5 as i32
            | (R as i32 >> 3 as i32) << 11 as i32)
            as u16;
        return;
    }
    *ptrR = R;
    *ptrG = G;
    *ptrB = B;
}
unsafe extern "C" fn avifGetRGB565(
    mut ptrR: *const u8,
    mut R: *mut u8,
    mut G: *mut u8,
    mut B: *mut u8,
) {
    let rgb656: u16 = *(ptrR as *const u16)
        .offset(0 as i32 as isize);
    let r5: u16 = ((rgb656 as i32 & 0xf800 as i32)
        >> 11 as i32) as u16;
    let g6: u16 = ((rgb656 as i32 & 0x7e0 as i32)
        >> 5 as i32) as u16;
    let b5: u16 = (rgb656 as i32 & 0x1f as i32)
        as u16;
    *R = ((r5 as i32) << 3 as i32
        | r5 as i32 >> 2 as i32) as u8;
    *G = ((g6 as i32) << 2 as i32
        | g6 as i32 >> 4 as i32) as u8;
    *B = ((b5 as i32) << 3 as i32
        | b5 as i32 >> 2 as i32) as u8;
}
unsafe extern "C" fn avifImageYUVAnyToRGBAnySlow(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut state: *const avifReformatState,
    mut alphaMultiplyMode: avifAlphaMultiplyMode,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let mut unormFloatTableY: *mut f32 = 0 as *mut f32;
    let mut unormFloatTableUV: *mut f32 = 0 as *mut f32;
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        &mut unormFloatTableUV,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let yuvChannelBytes: usize = (*state).yuv.channelBytes as usize;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut yPlane: *const u8 = (*image)
        .yuvPlanes[AVIF_CHAN_Y as i32 as usize];
    let mut uPlane: *const u8 = (*image)
        .yuvPlanes[AVIF_CHAN_U as i32 as usize];
    let mut vPlane: *const u8 = (*image)
        .yuvPlanes[AVIF_CHAN_V as i32 as usize];
    let mut aPlane: *const u8 = (*image).alphaPlane;
    let yRowBytes: usize = (*image)
        .yuvRowBytes[AVIF_CHAN_Y as i32 as usize] as usize;
    let uRowBytes: usize = (*image)
        .yuvRowBytes[AVIF_CHAN_U as i32 as usize] as usize;
    let vRowBytes: usize = (*image)
        .yuvRowBytes[AVIF_CHAN_V as i32 as usize] as usize;
    let aRowBytes: usize = (*image).alphaRowBytes as usize;
    let yuvHasColor: avifBool = (!uPlane.is_null() && !vPlane.is_null()
        && (*image).yuvFormat as u32
            != AVIF_PIXEL_FORMAT_YUV400 as i32 as u32)
        as i32;
    let rgbHasColor: avifBool = (avifRGBFormatIsGray((*rgb).format) == 0)
        as i32;
    let yuvMaxChannel: u16 = (*state).yuv.maxChannel as u16;
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: u32 = 0 as u32;
    while j < (*image).height {
        let uvJ: u32 = if yuvHasColor != 0 {
            j >> (*state).yuv.formatInfo.chromaShiftY
        } else {
            0 as u32
        };
        let mut ptrY8: *const u8 = &*yPlane
            .offset((j as usize).wrapping_mul(yRowBytes) as isize) as *const u8;
        let mut ptrU8: *const u8 = if !uPlane.is_null() {
            &*uPlane.offset((uvJ as usize).wrapping_mul(uRowBytes) as isize)
                as *const u8
        } else {
            0 as *const u8
        };
        let mut ptrV8: *const u8 = if !vPlane.is_null() {
            &*vPlane.offset((uvJ as usize).wrapping_mul(vRowBytes) as isize)
                as *const u8
        } else {
            0 as *const u8
        };
        let mut ptrA8: *const u8 = if !aPlane.is_null() {
            &*aPlane.offset((j as usize).wrapping_mul(aRowBytes) as isize)
                as *const u8
        } else {
            0 as *const u8
        };
        let mut ptrY16: *const u16 = ptrY8 as *const u16;
        let mut ptrU16: *const u16 = ptrU8 as *const u16;
        let mut ptrV16: *const u16 = ptrV8 as *const u16;
        let mut ptrA16: *const u16 = ptrA8 as *const u16;
        let mut ptrR: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesR as usize)
                    .wrapping_add((j as usize).wrapping_mul((*rgb).rowBytes as usize))
                    as isize,
            ) as *mut u8;
        let mut ptrG: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesG as usize)
                    .wrapping_add((j as usize).wrapping_mul((*rgb).rowBytes as usize))
                    as isize,
            ) as *mut u8;
        let mut ptrB: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesB as usize)
                    .wrapping_add((j as usize).wrapping_mul((*rgb).rowBytes as usize))
                    as isize,
            ) as *mut u8;
        let mut ptrGray: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesGray as usize)
                    .wrapping_add((j as usize).wrapping_mul((*rgb).rowBytes as usize))
                    as isize,
            ) as *mut u8;
        let mut i: u32 = 0 as u32;
        while i < (*image).width {
            let mut Y: f32 = 0.;
            let mut Cb: f32 = 0.5f32;
            let mut Cr: f32 = 0.5f32;
            let mut unormY: u16 = 0;
            if (*image).depth == 8 as u32 {
                unormY = *ptrY8.offset(i as isize) as u16;
            } else {
                unormY = (if (*ptrY16.offset(i as isize) as i32)
                    < yuvMaxChannel as i32
                {
                    *ptrY16.offset(i as isize) as i32
                } else {
                    yuvMaxChannel as i32
                }) as u16;
            }
            Y = *unormFloatTableY.offset(unormY as isize);
            if yuvHasColor != 0 {
                let uvI: u32 = i >> (*state).yuv.formatInfo.chromaShiftX;
                if (*image).yuvFormat as u32
                    == AVIF_PIXEL_FORMAT_YUV444 as i32 as u32
                {
                    let mut unormU: u16 = 0;
                    let mut unormV: u16 = 0;
                    if (*image).depth == 8 as u32 {
                        unormU = *ptrU8.offset(uvI as isize) as u16;
                        unormV = *ptrV8.offset(uvI as isize) as u16;
                    } else {
                        unormU = (if (*ptrU16.offset(uvI as isize) as i32)
                            < yuvMaxChannel as i32
                        {
                            *ptrU16.offset(uvI as isize) as i32
                        } else {
                            yuvMaxChannel as i32
                        }) as u16;
                        unormV = (if (*ptrV16.offset(uvI as isize) as i32)
                            < yuvMaxChannel as i32
                        {
                            *ptrV16.offset(uvI as isize) as i32
                        } else {
                            yuvMaxChannel as i32
                        }) as u16;
                    }
                    Cb = *unormFloatTableUV.offset(unormU as isize);
                    Cr = *unormFloatTableUV.offset(unormV as isize);
                } else {
                    let mut unormU_0: [[u16; 2]; 2] = [[0; 2]; 2];
                    let mut unormV_0: [[u16; 2]; 2] = [[0; 2]; 2];
                    let mut uAdjCol: isize = 0;
                    let mut vAdjCol: isize = 0;
                    let mut uAdjRow: isize = 0;
                    let mut vAdjRow: isize = 0;
                    if i == 0 as u32
                        || i == ((*image).width).wrapping_sub(1 as u32)
                            && i.wrapping_rem(2 as u32) != 0 as u32
                    {
                        uAdjCol = 0 as isize;
                        vAdjCol = 0 as isize;
                    } else if i.wrapping_rem(2 as u32) != 0 as u32 {
                        uAdjCol = yuvChannelBytes as isize;
                        vAdjCol = yuvChannelBytes as isize;
                    } else {
                        uAdjCol = -(1 as i32) as isize
                            * yuvChannelBytes as isize;
                        vAdjCol = -(1 as i32) as isize
                            * yuvChannelBytes as isize;
                    }
                    if j == 0 as u32
                        || j == ((*image).height).wrapping_sub(1 as u32)
                            && j.wrapping_rem(2 as u32) != 0 as u32
                        || (*image).yuvFormat as u32
                            == AVIF_PIXEL_FORMAT_YUV422 as i32
                                as u32
                    {
                        uAdjRow = 0 as isize;
                        vAdjRow = 0 as isize;
                    } else if j.wrapping_rem(2 as u32) != 0 as u32 {
                        uAdjRow = uRowBytes as isize;
                        vAdjRow = vRowBytes as isize;
                    } else {
                        uAdjRow = -(1 as i32) as isize
                            * uRowBytes as isize;
                        vAdjRow = -(1 as i32) as isize
                            * vRowBytes as isize;
                    }
                    let mut pU: *const u8 = &*uPlane
                        .offset(
                            (uvJ as usize)
                                .wrapping_mul(uRowBytes)
                                .wrapping_add((uvI as usize).wrapping_mul(yuvChannelBytes))
                                as isize,
                        ) as *const u8;
                    let mut pV: *const u8 = &*vPlane
                        .offset(
                            (uvJ as usize)
                                .wrapping_mul(vRowBytes)
                                .wrapping_add((uvI as usize).wrapping_mul(yuvChannelBytes))
                                as isize,
                        ) as *const u8;
                    if (*image).depth == 8 as u32 {
                        unormU_0[0 as i32
                            as usize][0 as i32 as usize] = *pU as u16;
                        unormV_0[0 as i32
                            as usize][0 as i32 as usize] = *pV as u16;
                        unormU_0[1 as i32
                            as usize][0 as i32 as usize] = *pU
                            .offset(uAdjCol as isize) as u16;
                        unormV_0[1 as i32
                            as usize][0 as i32 as usize] = *pV
                            .offset(vAdjCol as isize) as u16;
                        unormU_0[0 as i32
                            as usize][1 as i32 as usize] = *pU
                            .offset(uAdjRow as isize) as u16;
                        unormV_0[0 as i32
                            as usize][1 as i32 as usize] = *pV
                            .offset(vAdjRow as isize) as u16;
                        unormU_0[1 as i32
                            as usize][1 as i32 as usize] = *pU
                            .offset(uAdjCol as isize)
                            .offset(uAdjRow as isize) as u16;
                        unormV_0[1 as i32
                            as usize][1 as i32 as usize] = *pV
                            .offset(vAdjCol as isize)
                            .offset(vAdjRow as isize) as u16;
                    } else {
                        unormU_0[0 as i32
                            as usize][0 as i32 as usize] = *(pU
                            as *const u16);
                        unormV_0[0 as i32
                            as usize][0 as i32 as usize] = *(pV
                            as *const u16);
                        unormU_0[1 as i32
                            as usize][0 as i32 as usize] = *(pU
                            .offset(uAdjCol as isize) as *const u16);
                        unormV_0[1 as i32
                            as usize][0 as i32 as usize] = *(pV
                            .offset(vAdjCol as isize) as *const u16);
                        unormU_0[0 as i32
                            as usize][1 as i32 as usize] = *(pU
                            .offset(uAdjRow as isize) as *const u16);
                        unormV_0[0 as i32
                            as usize][1 as i32 as usize] = *(pV
                            .offset(vAdjRow as isize) as *const u16);
                        unormU_0[1 as i32
                            as usize][1 as i32 as usize] = *(pU
                            .offset(uAdjCol as isize)
                            .offset(uAdjRow as isize) as *const u16);
                        unormV_0[1 as i32
                            as usize][1 as i32 as usize] = *(pV
                            .offset(vAdjCol as isize)
                            .offset(vAdjRow as isize) as *const u16);
                        let mut bJ: i32 = 0 as i32;
                        while bJ < 2 as i32 {
                            let mut bI: i32 = 0 as i32;
                            while bI < 2 as i32 {
                                unormU_0[bI as usize][bJ as usize] = (if (unormU_0[bI
                                    as usize][bJ as usize] as i32)
                                    < yuvMaxChannel as i32
                                {
                                    unormU_0[bI as usize][bJ as usize] as i32
                                } else {
                                    yuvMaxChannel as i32
                                }) as u16;
                                unormV_0[bI as usize][bJ as usize] = (if (unormV_0[bI
                                    as usize][bJ as usize] as i32)
                                    < yuvMaxChannel as i32
                                {
                                    unormV_0[bI as usize][bJ as usize] as i32
                                } else {
                                    yuvMaxChannel as i32
                                }) as u16;
                                bI += 1;
                            }
                            bJ += 1;
                        }
                    }
                    if (*rgb).chromaUpsampling as u32
                        == AVIF_CHROMA_UPSAMPLING_FASTEST as i32
                            as u32
                        || (*rgb).chromaUpsampling as u32
                            == AVIF_CHROMA_UPSAMPLING_NEAREST as i32
                                as u32
                    {
                        Cb = *unormFloatTableUV
                            .offset(
                                unormU_0[0 as i32
                                    as usize][0 as i32 as usize] as isize,
                            );
                        Cr = *unormFloatTableUV
                            .offset(
                                unormV_0[0 as i32
                                    as usize][0 as i32 as usize] as isize,
                            );
                    } else {
                        Cb = *unormFloatTableUV
                            .offset(
                                unormU_0[0 as i32
                                    as usize][0 as i32 as usize] as isize,
                            ) * (9.0f32 / 16.0f32)
                            + *unormFloatTableUV
                                .offset(
                                    unormU_0[1 as i32
                                        as usize][0 as i32 as usize] as isize,
                                ) * (3.0f32 / 16.0f32)
                            + *unormFloatTableUV
                                .offset(
                                    unormU_0[0 as i32
                                        as usize][1 as i32 as usize] as isize,
                                ) * (3.0f32 / 16.0f32)
                            + *unormFloatTableUV
                                .offset(
                                    unormU_0[1 as i32
                                        as usize][1 as i32 as usize] as isize,
                                ) * (1.0f32 / 16.0f32);
                        Cr = *unormFloatTableUV
                            .offset(
                                unormV_0[0 as i32
                                    as usize][0 as i32 as usize] as isize,
                            ) * (9.0f32 / 16.0f32)
                            + *unormFloatTableUV
                                .offset(
                                    unormV_0[1 as i32
                                        as usize][0 as i32 as usize] as isize,
                                ) * (3.0f32 / 16.0f32)
                            + *unormFloatTableUV
                                .offset(
                                    unormV_0[0 as i32
                                        as usize][1 as i32 as usize] as isize,
                                ) * (3.0f32 / 16.0f32)
                            + *unormFloatTableUV
                                .offset(
                                    unormV_0[1 as i32
                                        as usize][1 as i32 as usize] as isize,
                                ) * (1.0f32 / 16.0f32);
                    }
                }
            }
            let mut Rc: f32 = 0.0f32;
            let mut Gc: f32 = 0.0f32;
            let mut Bc: f32 = 0.0f32;
            let mut grayc: f32 = 0.0f32;
            if rgbHasColor != 0 {
                let mut R: f32 = 0.;
                let mut G: f32 = 0.;
                let mut B: f32 = 0.;
                if yuvHasColor != 0 {
                    if (*state).yuv.mode as u32
                        == AVIF_REFORMAT_MODE_IDENTITY as i32
                            as u32
                    {
                        G = Y;
                        B = Cb;
                        R = Cr;
                    } else if (*state).yuv.mode as u32
                        == AVIF_REFORMAT_MODE_YCGCO as i32
                            as u32
                    {
                        let t: f32 = Y - Cb;
                        G = Y + Cb;
                        B = t - Cr;
                        R = t + Cr;
                    } else if (*state).yuv.mode as u32
                        == AVIF_REFORMAT_MODE_YCGCO_RE as i32
                            as u32
                        || (*state).yuv.mode as u32
                            == AVIF_REFORMAT_MODE_YCGCO_RO as i32
                                as u32
                    {
                        let YY: i32 = unormY as i32;
                        let Cg: i32 = avifRoundf(
                            Cb * yuvMaxChannel as i32 as f32,
                        ) as i32;
                        let Co: i32 = avifRoundf(
                            Cr * yuvMaxChannel as i32 as f32,
                        ) as i32;
                        let t_0: i32 = YY - (Cg >> 1 as i32);
                        G = (if t_0 + Cg < 0 as i32 {
                            0 as i32
                        } else if (*state).rgb.maxChannel < t_0 + Cg {
                            (*state).rgb.maxChannel
                        } else {
                            t_0 + Cg
                        }) as f32;
                        B = (if t_0 - (Co >> 1 as i32)
                            < 0 as i32
                        {
                            0 as i32
                        } else if (*state).rgb.maxChannel
                            < t_0 - (Co >> 1 as i32)
                        {
                            (*state).rgb.maxChannel
                        } else {
                            t_0 - (Co >> 1 as i32)
                        }) as f32;
                        R = if (B + Co as f32)
                            < 0 as i32 as f32
                        {
                            0 as i32 as f32
                        } else if ((*state).rgb.maxChannel as f32)
                            < B + Co as f32
                        {
                            (*state).rgb.maxChannel as f32
                        } else {
                            B + Co as f32
                        };
                        G /= rgbMaxChannelF;
                        B /= rgbMaxChannelF;
                        R /= rgbMaxChannelF;
                    } else {
                        R = Y
                            + 2 as i32 as f32
                                * (1 as i32 as f32 - kr) * Cr;
                        B = Y
                            + 2 as i32 as f32
                                * (1 as i32 as f32 - kb) * Cb;
                        G = Y
                            - 2 as i32 as f32
                                * (kr * (1 as i32 as f32 - kr)
                                    * Cr
                                    + kb * (1 as i32 as f32 - kb)
                                        * Cb) / kg;
                    }
                } else {
                    R = Y;
                    G = Y;
                    B = Y;
                }
                Rc = if R < 0.0f32 { 0.0f32 } else if 1.0f32 < R { 1.0f32 } else { R };
                Gc = if G < 0.0f32 { 0.0f32 } else if 1.0f32 < G { 1.0f32 } else { G };
                Bc = if B < 0.0f32 { 0.0f32 } else if 1.0f32 < B { 1.0f32 } else { B };
            } else {
                let mut gray: f32 = Y;
                grayc = if gray < 0.0f32 {
                    0.0f32
                } else if 1.0f32 < gray {
                    1.0f32
                } else {
                    gray
                };
            }
            if alphaMultiplyMode as u32
                != AVIF_ALPHA_MULTIPLY_MODE_NO_OP as i32
                    as u32
            {
                let mut unormA: u16 = 0;
                if (*image).depth == 8 as u32 {
                    unormA = *ptrA8.offset(i as isize) as u16;
                } else {
                    unormA = (if (*ptrA16.offset(i as isize) as i32)
                        < yuvMaxChannel as i32
                    {
                        *ptrA16.offset(i as isize) as i32
                    } else {
                        yuvMaxChannel as i32
                    }) as u16;
                }
                let A: f32 = unormA as i32
                    as f32
                    / (*state).yuv.maxChannel as f32;
                let Ac: f32 = if A < 0.0f32 {
                    0.0f32
                } else if 1.0f32 < A {
                    1.0f32
                } else {
                    A
                };
                if alphaMultiplyMode as u32
                    == AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY as i32
                        as u32
                {
                    if rgbHasColor != 0 {
                        if Ac == 0.0f32 {
                            Rc = 0.0f32;
                            Gc = 0.0f32;
                            Bc = 0.0f32;
                        } else if Ac < 1.0f32 {
                            Rc *= Ac;
                            Gc *= Ac;
                            Bc *= Ac;
                        }
                    } else if Ac == 0.0f32 {
                        grayc = 0.0f32;
                    } else if Ac < 1.0f32 {
                        grayc *= Ac;
                    }
                } else if rgbHasColor != 0 {
                    if Ac == 0.0f32 {
                        Rc = 0.0f32;
                        Gc = 0.0f32;
                        Bc = 0.0f32;
                    } else if Ac < 1.0f32 {
                        Rc /= Ac;
                        Gc /= Ac;
                        Bc /= Ac;
                        Rc = if Rc < 1.0f32 { Rc } else { 1.0f32 };
                        Gc = if Gc < 1.0f32 { Gc } else { 1.0f32 };
                        Bc = if Bc < 1.0f32 { Bc } else { 1.0f32 };
                    }
                } else if Ac == 0.0f32 {
                    grayc = 0.0f32;
                } else if Ac < 1.0f32 {
                    grayc /= Ac;
                    grayc = if grayc < 1.0f32 { grayc } else { 1.0f32 };
                }
            }
            if rgbHasColor != 0 {
                if (*rgb).depth == 8 as u32 {
                    avifStoreRGB8Pixel(
                        (*rgb).format,
                        (0.5f32 + Rc * rgbMaxChannelF) as u8,
                        (0.5f32 + Gc * rgbMaxChannelF) as u8,
                        (0.5f32 + Bc * rgbMaxChannelF) as u8,
                        ptrR,
                        ptrG,
                        ptrB,
                    );
                } else {
                    *(ptrR as *mut u16) = (0.5f32 + Rc * rgbMaxChannelF)
                        as u16;
                    *(ptrG as *mut u16) = (0.5f32 + Gc * rgbMaxChannelF)
                        as u16;
                    *(ptrB as *mut u16) = (0.5f32 + Bc * rgbMaxChannelF)
                        as u16;
                }
                ptrR = ptrR.offset(rgbPixelBytes as isize);
                ptrG = ptrG.offset(rgbPixelBytes as isize);
                ptrB = ptrB.offset(rgbPixelBytes as isize);
            } else {
                if (*rgb).depth == 8 as u32 {
                    *ptrGray = (0.5f32 + grayc * rgbMaxChannelF) as u8;
                } else {
                    *(ptrGray as *mut u16) = (0.5f32 + grayc * rgbMaxChannelF)
                        as u16;
                }
                ptrGray = ptrGray.offset(rgbPixelBytes as isize);
            }
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, &mut unormFloatTableUV);
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageYUV16ToRGB16Color(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = 0 as *mut f32;
    let mut unormFloatTableUV: *mut f32 = 0 as *mut f32;
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        &mut unormFloatTableUV,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let yuvMaxChannel: u16 = (*state).yuv.maxChannel as u16;
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0 as usize;
    while j < (*image).height as usize {
        let uvJ: usize = j >> (*state).yuv.formatInfo.chromaShiftY;
        let ptrY: *const u16 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
            .offset(
                j
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_Y as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8 as *mut u16;
        let ptrU: *const u16 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_U as i32 as isize))
            .offset(
                uvJ
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_U as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8 as *mut u16;
        let ptrV: *const u16 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_V as i32 as isize))
            .offset(
                uvJ
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_V as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8 as *mut u16;
        let mut ptrR: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesR as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrG: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesG as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrB: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesB as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut i: usize = 0 as usize;
        while i < (*image).width as usize {
            let mut uvI: usize = i >> (*state).yuv.formatInfo.chromaShiftX;
            let unormY: u16 = (if (*ptrY.offset(i as isize) as i32)
                < yuvMaxChannel as i32
            {
                *ptrY.offset(i as isize) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let unormU: u16 = (if (*ptrU.offset(uvI as isize) as i32)
                < yuvMaxChannel as i32
            {
                *ptrU.offset(uvI as isize) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let unormV: u16 = (if (*ptrV.offset(uvI as isize) as i32)
                < yuvMaxChannel as i32
            {
                *ptrV.offset(uvI as isize) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let Y: f32 = *unormFloatTableY.offset(unormY as isize);
            let Cb: f32 = *unormFloatTableUV.offset(unormU as isize);
            let Cr: f32 = *unormFloatTableUV.offset(unormV as isize);
            let R: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kr) * Cr;
            let B: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kb) * Cb;
            let G: f32 = Y
                - 2 as i32 as f32
                    * (kr * (1 as i32 as f32 - kr) * Cr
                        + kb * (1 as i32 as f32 - kb) * Cb)
                    / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            *(ptrR as *mut u16) = (0.5f32 + Rc * rgbMaxChannelF) as u16;
            *(ptrG as *mut u16) = (0.5f32 + Gc * rgbMaxChannelF) as u16;
            *(ptrB as *mut u16) = (0.5f32 + Bc * rgbMaxChannelF) as u16;
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, &mut unormFloatTableUV);
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageYUV16ToRGB16Mono(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = 0 as *mut f32;
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        0 as *mut *mut f32,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let maxChannel: u16 = (*state).yuv.maxChannel as u16;
    let maxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0 as usize;
    while j < (*image).height as usize {
        let ptrY: *const u16 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
            .offset(
                j
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_Y as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8 as *mut u16;
        let mut ptrR: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesR as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrG: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesG as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrB: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesB as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut i: usize = 0 as usize;
        while i < (*image).width as usize {
            let unormY: u16 = (if (*ptrY.offset(i as isize) as i32)
                < maxChannel as i32
            {
                *ptrY.offset(i as isize) as i32
            } else {
                maxChannel as i32
            }) as u16;
            let Y: f32 = *unormFloatTableY.offset(unormY as isize);
            let Cb: f32 = 0.0f32;
            let Cr: f32 = 0.0f32;
            let R: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kr) * Cr;
            let B: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kb) * Cb;
            let G: f32 = Y
                - 2 as i32 as f32
                    * (kr * (1 as i32 as f32 - kr) * Cr
                        + kb * (1 as i32 as f32 - kb) * Cb)
                    / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            *(ptrR as *mut u16) = (0.5f32 + Rc * maxChannelF) as u16;
            *(ptrG as *mut u16) = (0.5f32 + Gc * maxChannelF) as u16;
            *(ptrB as *mut u16) = (0.5f32 + Bc * maxChannelF) as u16;
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        0 as *mut *mut f32,
    );
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageYUV16ToRGB8Color(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = 0 as *mut f32;
    let mut unormFloatTableUV: *mut f32 = 0 as *mut f32;
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        &mut unormFloatTableUV,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let yuvMaxChannel: u16 = (*state).yuv.maxChannel as u16;
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0 as usize;
    while j < (*image).height as usize {
        let uvJ: usize = j >> (*state).yuv.formatInfo.chromaShiftY;
        let ptrY: *const u16 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
            .offset(
                j
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_Y as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8 as *mut u16;
        let ptrU: *const u16 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_U as i32 as isize))
            .offset(
                uvJ
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_U as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8 as *mut u16;
        let ptrV: *const u16 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_V as i32 as isize))
            .offset(
                uvJ
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_V as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8 as *mut u16;
        let mut ptrR: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesR as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrG: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesG as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrB: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesB as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut i: usize = 0 as usize;
        while i < (*image).width as usize {
            let mut uvI: usize = i >> (*state).yuv.formatInfo.chromaShiftX;
            let unormY: u16 = (if (*ptrY.offset(i as isize) as i32)
                < yuvMaxChannel as i32
            {
                *ptrY.offset(i as isize) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let unormU: u16 = (if (*ptrU.offset(uvI as isize) as i32)
                < yuvMaxChannel as i32
            {
                *ptrU.offset(uvI as isize) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let unormV: u16 = (if (*ptrV.offset(uvI as isize) as i32)
                < yuvMaxChannel as i32
            {
                *ptrV.offset(uvI as isize) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let Y: f32 = *unormFloatTableY.offset(unormY as isize);
            let Cb: f32 = *unormFloatTableUV.offset(unormU as isize);
            let Cr: f32 = *unormFloatTableUV.offset(unormV as isize);
            let R: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kr) * Cr;
            let B: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kb) * Cb;
            let G: f32 = Y
                - 2 as i32 as f32
                    * (kr * (1 as i32 as f32 - kr) * Cr
                        + kb * (1 as i32 as f32 - kb) * Cb)
                    / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            avifStoreRGB8Pixel(
                (*rgb).format,
                (0.5f32 + Rc * rgbMaxChannelF) as u8,
                (0.5f32 + Gc * rgbMaxChannelF) as u8,
                (0.5f32 + Bc * rgbMaxChannelF) as u8,
                ptrR,
                ptrG,
                ptrB,
            );
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, &mut unormFloatTableUV);
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageYUV16ToRGB8Mono(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = 0 as *mut f32;
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        0 as *mut *mut f32,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let yuvMaxChannel: u16 = (*state).yuv.maxChannel as u16;
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0 as usize;
    while j < (*image).height as usize {
        let ptrY: *const u16 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
            .offset(
                j
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_Y as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8 as *mut u16;
        let mut ptrR: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesR as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrG: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesG as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrB: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesB as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut i: usize = 0 as usize;
        while i < (*image).width as usize {
            let unormY: u16 = (if (*ptrY.offset(i as isize) as i32)
                < yuvMaxChannel as i32
            {
                *ptrY.offset(i as isize) as i32
            } else {
                yuvMaxChannel as i32
            }) as u16;
            let Y: f32 = *unormFloatTableY.offset(unormY as isize);
            let Cb: f32 = 0.0f32;
            let Cr: f32 = 0.0f32;
            let R: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kr) * Cr;
            let B: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kb) * Cb;
            let G: f32 = Y
                - 2 as i32 as f32
                    * (kr * (1 as i32 as f32 - kr) * Cr
                        + kb * (1 as i32 as f32 - kb) * Cb)
                    / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            avifStoreRGB8Pixel(
                (*rgb).format,
                (0.5f32 + Rc * rgbMaxChannelF) as u8,
                (0.5f32 + Gc * rgbMaxChannelF) as u8,
                (0.5f32 + Bc * rgbMaxChannelF) as u8,
                ptrR,
                ptrG,
                ptrB,
            );
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        0 as *mut *mut f32,
    );
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageYUV8ToRGB16Color(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = 0 as *mut f32;
    let mut unormFloatTableUV: *mut f32 = 0 as *mut f32;
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        &mut unormFloatTableUV,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0 as usize;
    while j < (*image).height as usize {
        let uvJ: usize = j >> (*state).yuv.formatInfo.chromaShiftY;
        let ptrY: *const u8 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
            .offset(
                j
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_Y as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8;
        let ptrU: *const u8 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_U as i32 as isize))
            .offset(
                uvJ
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_U as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8;
        let ptrV: *const u8 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_V as i32 as isize))
            .offset(
                uvJ
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_V as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8;
        let mut ptrR: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesR as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrG: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesG as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrB: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesB as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut i: usize = 0 as usize;
        while i < (*image).width as usize {
            let mut uvI: usize = i >> (*state).yuv.formatInfo.chromaShiftX;
            let Y: f32 = *unormFloatTableY
                .offset(*ptrY.offset(i as isize) as isize);
            let Cb: f32 = *unormFloatTableUV
                .offset(*ptrU.offset(uvI as isize) as isize);
            let Cr: f32 = *unormFloatTableUV
                .offset(*ptrV.offset(uvI as isize) as isize);
            let R: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kr) * Cr;
            let B: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kb) * Cb;
            let G: f32 = Y
                - 2 as i32 as f32
                    * (kr * (1 as i32 as f32 - kr) * Cr
                        + kb * (1 as i32 as f32 - kb) * Cb)
                    / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            *(ptrR as *mut u16) = (0.5f32 + Rc * rgbMaxChannelF) as u16;
            *(ptrG as *mut u16) = (0.5f32 + Gc * rgbMaxChannelF) as u16;
            *(ptrB as *mut u16) = (0.5f32 + Bc * rgbMaxChannelF) as u16;
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, &mut unormFloatTableUV);
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageYUV8ToRGB16Mono(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = 0 as *mut f32;
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        0 as *mut *mut f32,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0 as usize;
    while j < (*image).height as usize {
        let ptrY: *const u8 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
            .offset(
                j
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_Y as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8;
        let mut ptrR: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesR as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrG: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesG as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrB: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesB as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut i: usize = 0 as usize;
        while i < (*image).width as usize {
            let Y: f32 = *unormFloatTableY
                .offset(*ptrY.offset(i as isize) as isize);
            let Cb: f32 = 0.0f32;
            let Cr: f32 = 0.0f32;
            let R: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kr) * Cr;
            let B: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kb) * Cb;
            let G: f32 = Y
                - 2 as i32 as f32
                    * (kr * (1 as i32 as f32 - kr) * Cr
                        + kb * (1 as i32 as f32 - kb) * Cb)
                    / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            *(ptrR as *mut u16) = (0.5f32 + Rc * rgbMaxChannelF) as u16;
            *(ptrG as *mut u16) = (0.5f32 + Gc * rgbMaxChannelF) as u16;
            *(ptrB as *mut u16) = (0.5f32 + Bc * rgbMaxChannelF) as u16;
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        0 as *mut *mut f32,
    );
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageIdentity8ToRGB8ColorFullRange(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut state: *mut avifReformatState,
) -> avifResult {
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut j: usize = 0 as usize;
    while j < (*image).height as usize {
        let ptrY: *const u8 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
            .offset(
                j
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_Y as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8;
        let ptrU: *const u8 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_U as i32 as isize))
            .offset(
                j
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_U as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8;
        let ptrV: *const u8 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_V as i32 as isize))
            .offset(
                j
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_V as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8;
        let mut ptrR: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesR as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrG: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesG as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrB: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesB as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        if (*rgb).format as u32
            == AVIF_RGB_FORMAT_RGB_565 as i32 as u32
        {
            let mut i: usize = 0 as usize;
            while i < (*image).width as usize {
                *(ptrR as *mut u16) = (*ptrU.offset(i as isize) as i32
                    >> 3 as i32
                    | (*ptrY.offset(i as isize) as i32
                        >> 2 as i32) << 5 as i32
                    | (*ptrV.offset(i as isize) as i32
                        >> 3 as i32) << 11 as i32) as u16;
                ptrR = ptrR.offset(rgbPixelBytes as isize);
                i = i.wrapping_add(1);
            }
        } else {
            let mut i_0: usize = 0 as usize;
            while i_0 < (*image).width as usize {
                *ptrR = *ptrV.offset(i_0 as isize);
                *ptrG = *ptrY.offset(i_0 as isize);
                *ptrB = *ptrU.offset(i_0 as isize);
                ptrR = ptrR.offset(rgbPixelBytes as isize);
                ptrG = ptrG.offset(rgbPixelBytes as isize);
                ptrB = ptrB.offset(rgbPixelBytes as isize);
                i_0 = i_0.wrapping_add(1);
            }
        }
        j = j.wrapping_add(1);
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageYUV8ToRGB8Color(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = 0 as *mut f32;
    let mut unormFloatTableUV: *mut f32 = 0 as *mut f32;
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        &mut unormFloatTableUV,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0 as usize;
    while j < (*image).height as usize {
        let uvJ: usize = j >> (*state).yuv.formatInfo.chromaShiftY;
        let ptrY: *const u8 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
            .offset(
                j
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_Y as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8;
        let ptrU: *const u8 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_U as i32 as isize))
            .offset(
                uvJ
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_U as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8;
        let ptrV: *const u8 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_V as i32 as isize))
            .offset(
                uvJ
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_V as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8;
        let mut ptrR: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesR as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrG: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesG as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrB: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesB as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut i: usize = 0 as usize;
        while i < (*image).width as usize {
            let mut uvI: usize = i >> (*state).yuv.formatInfo.chromaShiftX;
            let Y: f32 = *unormFloatTableY
                .offset(*ptrY.offset(i as isize) as isize);
            let Cb: f32 = *unormFloatTableUV
                .offset(*ptrU.offset(uvI as isize) as isize);
            let Cr: f32 = *unormFloatTableUV
                .offset(*ptrV.offset(uvI as isize) as isize);
            let R: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kr) * Cr;
            let B: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kb) * Cb;
            let G: f32 = Y
                - 2 as i32 as f32
                    * (kr * (1 as i32 as f32 - kr) * Cr
                        + kb * (1 as i32 as f32 - kb) * Cb)
                    / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            avifStoreRGB8Pixel(
                (*rgb).format,
                (0.5f32 + Rc * rgbMaxChannelF) as u8,
                (0.5f32 + Gc * rgbMaxChannelF) as u8,
                (0.5f32 + Bc * rgbMaxChannelF) as u8,
                ptrR,
                ptrG,
                ptrB,
            );
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(&mut unormFloatTableY, &mut unormFloatTableUV);
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageYUV8ToRGB8Mono(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut state: *mut avifReformatState,
) -> avifResult {
    let kr: f32 = (*state).yuv.kr;
    let kg: f32 = (*state).yuv.kg;
    let kb: f32 = (*state).yuv.kb;
    let rgbPixelBytes: u32 = (*state).rgb.pixelBytes;
    let mut unormFloatTableY: *mut f32 = 0 as *mut f32;
    if avifCreateYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        0 as *mut *mut f32,
        (*image).depth,
        state,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let rgbMaxChannelF: f32 = (*state).rgb.maxChannelF;
    let mut j: usize = 0 as usize;
    while j < (*image).height as usize {
        let ptrY: *const u8 = &mut *(*((*image).yuvPlanes)
            .as_ptr()
            .offset(AVIF_CHAN_Y as i32 as isize))
            .offset(
                j
                    .wrapping_mul(
                        *((*image).yuvRowBytes)
                            .as_ptr()
                            .offset(AVIF_CHAN_Y as i32 as isize) as usize,
                    ) as isize,
            ) as *mut u8;
        let mut ptrR: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesR as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrG: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesG as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut ptrB: *mut u8 = &mut *((*rgb).pixels)
            .offset(
                ((*state).rgb.offsetBytesB as usize)
                    .wrapping_add(j.wrapping_mul((*rgb).rowBytes as usize)) as isize,
            ) as *mut u8;
        let mut i: usize = 0 as usize;
        while i < (*image).width as usize {
            let Y: f32 = *unormFloatTableY
                .offset(*ptrY.offset(i as isize) as isize);
            let Cb: f32 = 0.0f32;
            let Cr: f32 = 0.0f32;
            let R: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kr) * Cr;
            let B: f32 = Y
                + 2 as i32 as f32
                    * (1 as i32 as f32 - kb) * Cb;
            let G: f32 = Y
                - 2 as i32 as f32
                    * (kr * (1 as i32 as f32 - kr) * Cr
                        + kb * (1 as i32 as f32 - kb) * Cb)
                    / kg;
            let Rc: f32 = if R < 0.0f32 {
                0.0f32
            } else if 1.0f32 < R {
                1.0f32
            } else {
                R
            };
            let Gc: f32 = if G < 0.0f32 {
                0.0f32
            } else if 1.0f32 < G {
                1.0f32
            } else {
                G
            };
            let Bc: f32 = if B < 0.0f32 {
                0.0f32
            } else if 1.0f32 < B {
                1.0f32
            } else {
                B
            };
            avifStoreRGB8Pixel(
                (*rgb).format,
                (0.5f32 + Rc * rgbMaxChannelF) as u8,
                (0.5f32 + Gc * rgbMaxChannelF) as u8,
                (0.5f32 + Bc * rgbMaxChannelF) as u8,
                ptrR,
                ptrG,
                ptrB,
            );
            ptrR = ptrR.offset(rgbPixelBytes as isize);
            ptrG = ptrG.offset(rgbPixelBytes as isize);
            ptrB = ptrB.offset(rgbPixelBytes as isize);
            i = i.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    avifFreeYUVToRGBLookUpTables(
        &mut unormFloatTableY,
        0 as *mut *mut f32,
    );
    return AVIF_RESULT_OK;
}
pub const F16_MULTIPLIER: f32 = 1.9259299444e-34f32;
unsafe extern "C" fn avifRGBImageToF16(mut rgb: *mut avifRGBImage) -> avifResult {
    let mut libyuvResult: avifResult = AVIF_RESULT_NOT_IMPLEMENTED;
    if (*rgb).avoidLibYUV == 0 {
        libyuvResult = avifRGBImageToF16LibYUV(rgb);
    }
    if libyuvResult as u32
        != AVIF_RESULT_NOT_IMPLEMENTED as i32 as u32
    {
        return libyuvResult;
    }
    let channelCount: usize = avifRGBFormatChannelCount((*rgb).format) as usize;
    let scale: f32 = 1.0f32
        / (((1 as i32) << (*rgb).depth) - 1 as i32)
            as f32;
    let multiplier: f32 = F16_MULTIPLIER * scale;
    let mut pixelRowBase: *mut u16 = (*rgb).pixels as *mut u16;
    let stride: u32 = (*rgb).rowBytes >> 1 as i32;
    let mut j: usize = 0 as usize;
    while j < (*rgb).height as usize {
        let mut pixel: *mut u16 = pixelRowBase;
        let mut i: usize = 0 as usize;
        while i < ((*rgb).width as usize).wrapping_mul(channelCount) {
            let mut f16: avifF16 = avifF16 { f: 0. };
            f16.f = *pixel as i32 as f32 * multiplier;
            *pixel = (f16.u32_0 >> 13 as i32) as u16;
            i = i.wrapping_add(1);
            pixel = pixel.offset(1);
        }
        pixelRowBase = pixelRowBase.offset(stride as isize);
        j = j.wrapping_add(1);
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageYUVToRGBImpl(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
    mut state: *mut avifReformatState,
    mut alphaMultiplyMode: avifAlphaMultiplyMode,
) -> avifResult {
    let mut convertedWithLibYUV: avifBool = AVIF_FALSE;
    let mut reformatAlpha: avifBool = (avifRGBFormatHasAlpha((*rgb).format) != 0
        && ((*rgb).ignoreAlpha == 0
            || alphaMultiplyMode as u32
                != AVIF_ALPHA_MULTIPLY_MODE_NO_OP as i32
                    as u32)) as i32;
    let mut alphaReformattedWithLibYUV: avifBool = AVIF_FALSE;
    if (*rgb).avoidLibYUV == 0
        && (alphaMultiplyMode as u32
            == AVIF_ALPHA_MULTIPLY_MODE_NO_OP as i32 as u32
            || avifRGBFormatHasAlpha((*rgb).format) != 0)
    {
        let mut libyuvResult: avifResult = avifImageYUVToRGBLibYUV(
            image,
            rgb,
            reformatAlpha,
            &mut alphaReformattedWithLibYUV,
        );
        if libyuvResult as u32
            == AVIF_RESULT_OK as i32 as u32
        {
            convertedWithLibYUV = AVIF_TRUE as avifBool;
        } else if libyuvResult as u32
            != AVIF_RESULT_NOT_IMPLEMENTED as i32 as u32
        {
            return libyuvResult
        }
    }
    if reformatAlpha != 0 && alphaReformattedWithLibYUV == 0 {
        let mut params: avifAlphaParams = avifAlphaParams {
            width: 0,
            height: 0,
            srcDepth: 0,
            srcPlane: 0 as *const u8,
            srcRowBytes: 0,
            srcOffsetBytes: 0,
            srcPixelBytes: 0,
            dstDepth: 0,
            dstPlane: 0 as *mut u8,
            dstRowBytes: 0,
            dstOffsetBytes: 0,
            dstPixelBytes: 0,
        };
        params.width = (*rgb).width;
        params.height = (*rgb).height;
        params.dstDepth = (*rgb).depth;
        params.dstPlane = (*rgb).pixels;
        params.dstRowBytes = (*rgb).rowBytes;
        params.dstOffsetBytes = (*state).rgb.offsetBytesA;
        params.dstPixelBytes = (*state).rgb.pixelBytes;
        if !((*image).alphaPlane).is_null() && (*image).alphaRowBytes != 0 {
            params.srcDepth = (*image).depth;
            params.srcPlane = (*image).alphaPlane;
            params.srcRowBytes = (*image).alphaRowBytes;
            params.srcOffsetBytes = 0 as u32;
            params.srcPixelBytes = (*state).yuv.channelBytes;
            avifReformatAlpha(&mut params);
        } else {
            avifFillAlpha(&mut params);
        }
    }
    if convertedWithLibYUV == 0 {
        let mut convertResult: avifResult = AVIF_RESULT_NOT_IMPLEMENTED;
        let hasColor: avifBool = ((*image)
            .yuvRowBytes[AVIF_CHAN_U as i32 as usize] != 0
            && (*image).yuvRowBytes[AVIF_CHAN_V as i32 as usize] != 0
            && (*image).yuvFormat as u32
                != AVIF_PIXEL_FORMAT_YUV400 as i32 as u32)
            as i32;
        if avifRGBFormatIsGray((*rgb).format) == 0
            && (hasColor == 0
                || (*image).yuvFormat as u32
                    == AVIF_PIXEL_FORMAT_YUV444 as i32 as u32
                || ((*rgb).chromaUpsampling as u32
                    == AVIF_CHROMA_UPSAMPLING_FASTEST as i32
                        as u32
                    || (*rgb).chromaUpsampling as u32
                        == AVIF_CHROMA_UPSAMPLING_NEAREST as i32
                            as u32))
            && (alphaMultiplyMode as u32
                == AVIF_ALPHA_MULTIPLY_MODE_NO_OP as i32
                    as u32 || avifRGBFormatHasAlpha((*rgb).format) != 0)
        {
            if (*state).yuv.mode as u32
                == AVIF_REFORMAT_MODE_IDENTITY as i32 as u32
            {
                if (*image).depth == 8 as u32 && (*rgb).depth == 8 as u32
                    && (*image).yuvFormat as u32
                        == AVIF_PIXEL_FORMAT_YUV444 as i32
                            as u32
                    && (*image).yuvRange as u32
                        == AVIF_RANGE_FULL as i32 as u32
                {
                    convertResult = avifImageIdentity8ToRGB8ColorFullRange(
                        image,
                        rgb,
                        state,
                    );
                }
            } else if (*state).yuv.mode as u32
                == AVIF_REFORMAT_MODE_YUV_COEFFICIENTS as i32
                    as u32
            {
                if (*image).depth > 8 as u32 {
                    if (*rgb).depth > 8 as u32 {
                        if hasColor != 0 {
                            convertResult = avifImageYUV16ToRGB16Color(
                                image,
                                rgb,
                                state,
                            );
                        } else {
                            convertResult = avifImageYUV16ToRGB16Mono(image, rgb, state);
                        }
                    } else if hasColor != 0 {
                        convertResult = avifImageYUV16ToRGB8Color(image, rgb, state);
                    } else {
                        convertResult = avifImageYUV16ToRGB8Mono(image, rgb, state);
                    }
                } else if (*rgb).depth > 8 as u32 {
                    if hasColor != 0 {
                        convertResult = avifImageYUV8ToRGB16Color(image, rgb, state);
                    } else {
                        convertResult = avifImageYUV8ToRGB16Mono(image, rgb, state);
                    }
                } else if hasColor != 0 {
                    convertResult = avifImageYUV8ToRGB8Color(image, rgb, state);
                } else {
                    convertResult = avifImageYUV8ToRGB8Mono(image, rgb, state);
                }
            }
        }
        if convertResult as u32
            == AVIF_RESULT_NOT_IMPLEMENTED as i32 as u32
        {
            convertResult = avifImageYUVAnyToRGBAnySlow(
                image,
                rgb,
                state,
                alphaMultiplyMode,
            );
            alphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_NO_OP;
        }
        if convertResult as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return convertResult;
        }
    }
    if alphaMultiplyMode as u32
        == AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY as i32 as u32
    {
        let mut result: avifResult = avifRGBImagePremultiplyAlpha(rgb);
        if result as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result;
        }
    } else if alphaMultiplyMode as u32
        == AVIF_ALPHA_MULTIPLY_MODE_UNMULTIPLY as i32 as u32
    {
        let mut result_0: avifResult = avifRGBImageUnpremultiplyAlpha(rgb);
        if result_0 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result_0;
        }
    }
    if (*rgb).isFloat != 0 {
        return avifRGBImageToF16(rgb);
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageYUVToRGBThreadWorker(
    mut arg: *mut core::ffi::c_void,
) -> *mut core::ffi::c_void {
    let mut data: *mut YUVToRGBThreadData = arg as *mut YUVToRGBThreadData;
    (*data).result = avifImageYUVToRGBImpl(
        &mut (*data).image,
        &mut (*data).rgb,
        (*data).state,
        (*data).alphaMultiplyMode,
    );
    return NULL;
}
unsafe extern "C" fn avifCreateYUVToRGBThread(
    mut tdata: *mut YUVToRGBThreadData,
) -> avifBool {
    return (pthread_create(
        &mut (*tdata).thread,
        0 as *const pthread_attr_t,
        Some(
            avifImageYUVToRGBThreadWorker
                as unsafe extern "C" fn(*mut core::ffi::c_void) -> *mut core::ffi::c_void,
        ),
        tdata as *mut core::ffi::c_void,
    ) == 0 as i32) as i32;
}
unsafe extern "C" fn avifJoinYUVToRGBThread(
    mut tdata: *mut YUVToRGBThreadData,
) -> avifBool {
    return (pthread_join((*tdata).thread as pthread_t, 0 as *mut *mut core::ffi::c_void)
        == 0 as i32) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageYUVToRGB")]
pub unsafe extern "C" fn avifImageYUVToRGB(
    mut image: *const avifImage,
    mut rgb: *mut avifRGBImage,
) -> avifResult {
    if ((*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize]).is_null()
        || (*rgb).maxThreads < 0 as i32
    {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    let mut state: avifReformatState = avifReformatState {
        rgb: avifRGBColorSpaceInfo {
            channelBytes: 0,
            pixelBytes: 0,
            offsetBytesR: 0,
            offsetBytesG: 0,
            offsetBytesB: 0,
            offsetBytesA: 0,
            offsetBytesGray: 0,
            maxChannel: 0,
            maxChannelF: 0.,
        },
        yuv: avifYUVColorSpaceInfo {
            kr: 0.,
            kg: 0.,
            kb: 0.,
            channelBytes: 0,
            depth: 0,
            range: AVIF_RANGE_LIMITED,
            maxChannel: 0,
            biasY: 0.,
            biasUV: 0.,
            rangeY: 0.,
            rangeUV: 0.,
            formatInfo: avifPixelFormatInfo {
                monochrome: 0,
                chromaShiftX: 0,
                chromaShiftY: 0,
            },
            mode: AVIF_REFORMAT_MODE_YUV_COEFFICIENTS,
        },
    };
    if avifPrepareReformatState(image, rgb, &mut state) == 0 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    let mut alphaMultiplyMode: avifAlphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_NO_OP;
    if !((*image).alphaPlane).is_null() {
        if avifRGBFormatHasAlpha((*rgb).format) == 0 || (*rgb).ignoreAlpha != 0 {
            if (*image).alphaPremultiplied == 0 {
                alphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY;
            }
        } else if (*image).alphaPremultiplied == 0 && (*rgb).alphaPremultiplied != 0 {
            alphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_MULTIPLY;
        } else if (*image).alphaPremultiplied != 0 && (*rgb).alphaPremultiplied == 0 {
            alphaMultiplyMode = AVIF_ALPHA_MULTIPLY_MODE_UNMULTIPLY;
        }
    }
    let mut jobs: u32 = (if (*rgb).maxThreads < 1 as i32 {
        1 as i32
    } else if (8 as i32) < (*rgb).maxThreads {
        8 as i32
    } else {
        (*rgb).maxThreads
    }) as u32;
    if (*image).yuvFormat as u32
        == AVIF_PIXEL_FORMAT_YUV420 as i32 as u32
        && ((*rgb).chromaUpsampling as u32
            == AVIF_CHROMA_UPSAMPLING_AUTOMATIC as i32 as u32
            || (*rgb).chromaUpsampling as u32
                == AVIF_CHROMA_UPSAMPLING_BEST_QUALITY as i32
                    as u32
            || (*rgb).chromaUpsampling as u32
                == AVIF_CHROMA_UPSAMPLING_BILINEAR as i32
                    as u32)
    {
        jobs = 1 as u32;
    }
    if jobs == 1 as u32 || ((*image).height).wrapping_div(2 as u32) < jobs {
        return avifImageYUVToRGBImpl(image, rgb, &mut state, alphaMultiplyMode);
    }
    let byteCount: usize = (::core::mem::size_of::<YUVToRGBThreadData>() as usize)
        .wrapping_mul(jobs as usize);
    let mut threadData: *mut YUVToRGBThreadData = avifAlloc(byteCount)
        as *mut YUVToRGBThreadData;
    if threadData.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    memset(threadData as *mut core::ffi::c_void, 0 as i32, byteCount);
    let mut rowsPerJob: u32 = ((*image).height).wrapping_div(jobs);
    if rowsPerJob.wrapping_rem(2 as u32) != 0 {
        rowsPerJob = rowsPerJob.wrapping_add(1);
        jobs = ((*image).height)
            .wrapping_add(rowsPerJob)
            .wrapping_sub(1 as u32)
            .wrapping_div(rowsPerJob);
    }
    let rowsForLastJob: u32 = ((*image).height)
        .wrapping_sub(rowsPerJob.wrapping_mul(jobs.wrapping_sub(1 as u32)));
    let mut startRow: u32 = 0 as u32;
    let mut i: u32 = 0;
    i = 0 as u32;
    while i < jobs {
        let mut tdata: *mut YUVToRGBThreadData = &mut *threadData.offset(i as isize)
            as *mut YUVToRGBThreadData;
        let rect: avifCropRect = {
            let mut init = avifCropRect {
                x: 0 as u32,
                y: startRow,
                width: (*image).width,
                height: if i == jobs.wrapping_sub(1 as u32) {
                    rowsForLastJob
                } else {
                    rowsPerJob
                },
            };
            init
        };
        if avifImageSetViewRect(&mut (*tdata).image, image, &rect) as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            (*tdata).result = AVIF_RESULT_REFORMAT_FAILED;
            break;
        } else {
            (*tdata).rgb = *rgb;
            (*tdata).rgb.pixels = ((*tdata).rgb.pixels)
                .offset(
                    (startRow as usize).wrapping_mul((*rgb).rowBytes as usize) as isize,
                );
            (*tdata).rgb.height = (*tdata).image.height;
            (*tdata).state = &mut state;
            (*tdata).alphaMultiplyMode = alphaMultiplyMode;
            if i > 0 as u32 {
                (*tdata).threadCreated = avifCreateYUVToRGBThread(tdata);
                if (*tdata).threadCreated == 0 {
                    (*tdata).result = AVIF_RESULT_REFORMAT_FAILED;
                    break;
                }
            }
            i = i.wrapping_add(1);
            startRow = startRow.wrapping_add(rowsPerJob);
        }
    }
    if i == jobs {
        avifImageYUVToRGBThreadWorker(
            &mut *threadData.offset(0 as i32 as isize)
                as *mut YUVToRGBThreadData as *mut core::ffi::c_void,
        );
    }
    let mut result: avifResult = AVIF_RESULT_OK;
    i = 0 as u32;
    while i < jobs {
        let mut tdata_0: *mut YUVToRGBThreadData = &mut *threadData.offset(i as isize)
            as *mut YUVToRGBThreadData;
        if (*tdata_0).threadCreated != 0 && avifJoinYUVToRGBThread(tdata_0) == 0 {
            result = AVIF_RESULT_REFORMAT_FAILED;
        }
        if (*tdata_0).result as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            result = (*tdata_0).result;
        }
        i = i.wrapping_add(1);
    }
    avifFree(threadData as *mut core::ffi::c_void);
    return result;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifLimitedToFullY")]
pub unsafe extern "C" fn avifLimitedToFullY(
    mut depth: u32,
    mut v: i32,
) -> i32 {
    match depth {
        8 => {
            v = ((v - 16 as i32) * 255 as i32
                + (235 as i32 - 16 as i32)
                    / 2 as i32)
                / (235 as i32 - 16 as i32);
            v = if v < 0 as i32 {
                0 as i32
            } else if (255 as i32) < v {
                255 as i32
            } else {
                v
            };
        }
        10 => {
            v = ((v - 64 as i32) * 1023 as i32
                + (940 as i32 - 64 as i32)
                    / 2 as i32)
                / (940 as i32 - 64 as i32);
            v = if v < 0 as i32 {
                0 as i32
            } else if (1023 as i32) < v {
                1023 as i32
            } else {
                v
            };
        }
        12 => {
            v = ((v - 256 as i32) * 4095 as i32
                + (3760 as i32 - 256 as i32)
                    / 2 as i32)
                / (3760 as i32 - 256 as i32);
            v = if v < 0 as i32 {
                0 as i32
            } else if (4095 as i32) < v {
                4095 as i32
            } else {
                v
            };
        }
        _ => {}
    }
    return v;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifLimitedToFullUV")]
pub unsafe extern "C" fn avifLimitedToFullUV(
    mut depth: u32,
    mut v: i32,
) -> i32 {
    match depth {
        8 => {
            v = ((v - 16 as i32) * 255 as i32
                + (240 as i32 - 16 as i32)
                    / 2 as i32)
                / (240 as i32 - 16 as i32);
            v = if v < 0 as i32 {
                0 as i32
            } else if (255 as i32) < v {
                255 as i32
            } else {
                v
            };
        }
        10 => {
            v = ((v - 64 as i32) * 1023 as i32
                + (960 as i32 - 64 as i32)
                    / 2 as i32)
                / (960 as i32 - 64 as i32);
            v = if v < 0 as i32 {
                0 as i32
            } else if (1023 as i32) < v {
                1023 as i32
            } else {
                v
            };
        }
        12 => {
            v = ((v - 256 as i32) * 4095 as i32
                + (3840 as i32 - 256 as i32)
                    / 2 as i32)
                / (3840 as i32 - 256 as i32);
            v = if v < 0 as i32 {
                0 as i32
            } else if (4095 as i32) < v {
                4095 as i32
            } else {
                v
            };
        }
        _ => {}
    }
    return v;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFullToLimitedY")]
pub unsafe extern "C" fn avifFullToLimitedY(
    mut depth: u32,
    mut v: i32,
) -> i32 {
    match depth {
        8 => {
            v = (v * (235 as i32 - 16 as i32)
                + 255 as i32 / 2 as i32)
                / 255 as i32 + 16 as i32;
            v = if v < 16 as i32 {
                16 as i32
            } else if (235 as i32) < v {
                235 as i32
            } else {
                v
            };
        }
        10 => {
            v = (v * (940 as i32 - 64 as i32)
                + 1023 as i32 / 2 as i32)
                / 1023 as i32 + 64 as i32;
            v = if v < 64 as i32 {
                64 as i32
            } else if (940 as i32) < v {
                940 as i32
            } else {
                v
            };
        }
        12 => {
            v = (v * (3760 as i32 - 256 as i32)
                + 4095 as i32 / 2 as i32)
                / 4095 as i32 + 256 as i32;
            v = if v < 256 as i32 {
                256 as i32
            } else if (3760 as i32) < v {
                3760 as i32
            } else {
                v
            };
        }
        _ => {}
    }
    return v;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFullToLimitedUV")]
pub unsafe extern "C" fn avifFullToLimitedUV(
    mut depth: u32,
    mut v: i32,
) -> i32 {
    match depth {
        8 => {
            v = (v * (240 as i32 - 16 as i32)
                + 255 as i32 / 2 as i32)
                / 255 as i32 + 16 as i32;
            v = if v < 16 as i32 {
                16 as i32
            } else if (240 as i32) < v {
                240 as i32
            } else {
                v
            };
        }
        10 => {
            v = (v * (960 as i32 - 64 as i32)
                + 1023 as i32 / 2 as i32)
                / 1023 as i32 + 64 as i32;
            v = if v < 64 as i32 {
                64 as i32
            } else if (960 as i32) < v {
                960 as i32
            } else {
                v
            };
        }
        12 => {
            v = (v * (3840 as i32 - 256 as i32)
                + 4095 as i32 / 2 as i32)
                / 4095 as i32 + 256 as i32;
            v = if v < 256 as i32 {
                256 as i32
            } else if (3840 as i32) < v {
                3840 as i32
            } else {
                v
            };
        }
        _ => {}
    }
    return v;
}
#[inline]
unsafe extern "C" fn avifFloatToF16(mut v: f32) -> u16 {
    let mut f16: avifF16 = avifF16 { f: 0. };
    f16.f = v * F16_MULTIPLIER;
    return (f16.u32_0 >> 13 as i32) as u16;
}
#[inline]
unsafe extern "C" fn avifF16ToFloat(mut v: u16) -> f32 {
    let mut f16: avifF16 = avifF16 { f: 0. };
    f16.u32_0 = ((v as i32) << 13 as i32) as u32;
    return f16.f / F16_MULTIPLIER;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGetRGBAPixel")]
pub unsafe extern "C" fn avifGetRGBAPixel(
    mut src: *const avifRGBImage,
    mut x: u32,
    mut y: u32,
    mut info: *const avifRGBColorSpaceInfo,
    mut rgbaPixel: *mut f32,
) {
    let srcPixel: *const u8 = &mut *((*src).pixels)
        .offset(
            (y as usize)
                .wrapping_mul((*src).rowBytes as usize)
                .wrapping_add((x as usize).wrapping_mul((*info).pixelBytes as usize))
                as isize,
        ) as *mut u8;
    if (*info).channelBytes > 1 as u32 {
        let mut r: u16 = *(&*srcPixel.offset((*info).offsetBytesR as isize)
            as *const u8 as *const u16);
        let mut g: u16 = *(&*srcPixel.offset((*info).offsetBytesG as isize)
            as *const u8 as *const u16);
        let mut b: u16 = *(&*srcPixel.offset((*info).offsetBytesB as isize)
            as *const u8 as *const u16);
        let mut a: u16 = (if avifRGBFormatHasAlpha((*src).format) != 0 {
            *(&*srcPixel.offset((*info).offsetBytesA as isize) as *const u8
                as *const u16) as i32
        } else {
            (*info).maxChannel as u16 as i32
        }) as u16;
        if (*src).isFloat != 0 {
            *rgbaPixel.offset(0 as i32 as isize) = avifF16ToFloat(r);
            *rgbaPixel.offset(1 as i32 as isize) = avifF16ToFloat(g);
            *rgbaPixel.offset(2 as i32 as isize) = avifF16ToFloat(b);
            *rgbaPixel.offset(3 as i32 as isize) = if avifRGBFormatHasAlpha(
                (*src).format,
            ) != 0
            {
                avifF16ToFloat(a)
            } else {
                1.0f32
            };
        } else {
            *rgbaPixel.offset(0 as i32 as isize) = r as i32
                as f32 / (*info).maxChannelF;
            *rgbaPixel.offset(1 as i32 as isize) = g as i32
                as f32 / (*info).maxChannelF;
            *rgbaPixel.offset(2 as i32 as isize) = b as i32
                as f32 / (*info).maxChannelF;
            *rgbaPixel.offset(3 as i32 as isize) = a as i32
                as f32 / (*info).maxChannelF;
        }
    } else if (*src).format as u32
        == AVIF_RGB_FORMAT_RGB_565 as i32 as u32
    {
        let mut r_0: u8 = 0;
        let mut g_0: u8 = 0;
        let mut b_0: u8 = 0;
        avifGetRGB565(
            &*srcPixel.offset((*info).offsetBytesR as isize),
            &mut r_0,
            &mut g_0,
            &mut b_0,
        );
        *rgbaPixel.offset(0 as i32 as isize) = r_0 as i32
            as f32 / (*info).maxChannelF;
        *rgbaPixel.offset(1 as i32 as isize) = g_0 as i32
            as f32 / (*info).maxChannelF;
        *rgbaPixel.offset(2 as i32 as isize) = b_0 as i32
            as f32 / (*info).maxChannelF;
        *rgbaPixel.offset(3 as i32 as isize) = 1.0f32;
    } else {
        *rgbaPixel.offset(0 as i32 as isize) = *srcPixel
            .offset((*info).offsetBytesR as isize) as i32
            as f32 / (*info).maxChannelF;
        *rgbaPixel.offset(1 as i32 as isize) = *srcPixel
            .offset((*info).offsetBytesG as isize) as i32
            as f32 / (*info).maxChannelF;
        *rgbaPixel.offset(2 as i32 as isize) = *srcPixel
            .offset((*info).offsetBytesB as isize) as i32
            as f32 / (*info).maxChannelF;
        *rgbaPixel.offset(3 as i32 as isize) = if avifRGBFormatHasAlpha(
            (*src).format,
        ) != 0
        {
            *srcPixel.offset((*info).offsetBytesA as isize) as i32
                as f32 / (*info).maxChannelF
        } else {
            1.0f32
        };
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifSetRGBAPixel")]
pub unsafe extern "C" fn avifSetRGBAPixel(
    mut dst: *const avifRGBImage,
    mut x: u32,
    mut y: u32,
    mut info: *const avifRGBColorSpaceInfo,
    mut rgbaPixel: *const f32,
) {
    let dstPixel: *mut u8 = &mut *((*dst).pixels)
        .offset(
            (y as usize)
                .wrapping_mul((*dst).rowBytes as usize)
                .wrapping_add((x as usize).wrapping_mul((*info).pixelBytes as usize))
                as isize,
        ) as *mut u8;
    let ptrR: *mut u8 = &mut *dstPixel.offset((*info).offsetBytesR as isize)
        as *mut u8;
    let ptrG: *mut u8 = &mut *dstPixel.offset((*info).offsetBytesG as isize)
        as *mut u8;
    let ptrB: *mut u8 = &mut *dstPixel.offset((*info).offsetBytesB as isize)
        as *mut u8;
    let ptrA: *mut u8 = if avifRGBFormatHasAlpha((*dst).format) != 0 {
        &mut *dstPixel.offset((*info).offsetBytesA as isize) as *mut u8
    } else {
        0 as *mut u8
    };
    if (*dst).depth > 8 as u32 {
        if (*dst).isFloat != 0 {
            *(ptrR as *mut u16) = avifFloatToF16(
                *rgbaPixel.offset(0 as i32 as isize),
            );
            *(ptrG as *mut u16) = avifFloatToF16(
                *rgbaPixel.offset(1 as i32 as isize),
            );
            *(ptrB as *mut u16) = avifFloatToF16(
                *rgbaPixel.offset(2 as i32 as isize),
            );
            if !ptrA.is_null() {
                *(ptrA as *mut u16) = avifFloatToF16(
                    *rgbaPixel.offset(3 as i32 as isize),
                );
            }
        } else {
            *(ptrR as *mut u16) = (0.5f32
                + *rgbaPixel.offset(0 as i32 as isize)
                    * (*info).maxChannelF) as u16;
            *(ptrG as *mut u16) = (0.5f32
                + *rgbaPixel.offset(1 as i32 as isize)
                    * (*info).maxChannelF) as u16;
            *(ptrB as *mut u16) = (0.5f32
                + *rgbaPixel.offset(2 as i32 as isize)
                    * (*info).maxChannelF) as u16;
            if !ptrA.is_null() {
                *(ptrA as *mut u16) = (0.5f32
                    + *rgbaPixel.offset(3 as i32 as isize)
                        * (*info).maxChannelF) as u16;
            }
        }
    } else {
        avifStoreRGB8Pixel(
            (*dst).format,
            (0.5f32
                + *rgbaPixel.offset(0 as i32 as isize)
                    * (*info).maxChannelF) as u8,
            (0.5f32
                + *rgbaPixel.offset(1 as i32 as isize)
                    * (*info).maxChannelF) as u8,
            (0.5f32
                + *rgbaPixel.offset(2 as i32 as isize)
                    * (*info).maxChannelF) as u8,
            ptrR,
            ptrG,
            ptrB,
        );
        if !ptrA.is_null() {
            *ptrA = (0.5f32
                + *rgbaPixel.offset(3 as i32 as isize)
                    * (*info).maxChannelF) as u8;
        }
    };
}
