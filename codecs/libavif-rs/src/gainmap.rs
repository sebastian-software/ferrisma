// Copyright 2023 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/gainmap.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifAlloc")]
    fn avifAlloc(size: usize) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifFree")]
    fn avifFree(p: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWDataSet")]
    fn avifRWDataSet(
        raw: *mut avifRWData,
        data: *const u8,
        len: usize,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifDiagnosticsClearError")]
    fn avifDiagnosticsClearError(diag: *mut avifDiagnostics);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifDoubleToSignedFraction")]
    fn avifDoubleToSignedFraction(
        v: f64,
        fraction: *mut avifSignedFraction,
    ) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifDoubleToUnsignedFraction")]
    fn avifDoubleToUnsignedFraction(
        v: f64,
        fraction: *mut avifUnsignedFraction,
    ) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageCreateEmpty")]
    fn avifImageCreateEmpty() -> *mut avifImage;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageSetViewRect")]
    fn avifImageSetViewRect(
        dstImage: *mut avifImage,
        srcImage: *const avifImage,
        rect: *const avifCropRect,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageDestroy")]
    fn avifImageDestroy(image: *mut avifImage);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageFreePlanes")]
    fn avifImageFreePlanes(image: *mut avifImage, planes: avifPlanesFlags);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageScale")]
    fn avifImageScale(
        image: *mut avifImage,
        dstWidth: u32,
        dstHeight: u32,
        diag: *mut avifDiagnostics,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRGBImageSetDefaults")]
    fn avifRGBImageSetDefaults(rgb: *mut avifRGBImage, image: *const avifImage);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRGBImageAllocatePixels")]
    fn avifRGBImageAllocatePixels(rgb: *mut avifRGBImage) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRGBImageFreePixels")]
    fn avifRGBImageFreePixels(rgb: *mut avifRGBImage);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageRGBToYUV")]
    fn avifImageRGBToYUV(image: *mut avifImage, rgb: *const avifRGBImage) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageYUVToRGB")]
    fn avifImageYUVToRGB(image: *const avifImage, rgb: *mut avifRGBImage) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCalloc")]
    fn avifCalloc(count: usize, size: usize) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRoundf")]
    fn avifRoundf(v: f32) -> f32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifTransferCharacteristicsGetGammaToLinearFunction")]
    fn avifTransferCharacteristicsGetGammaToLinearFunction(
        atc: avifTransferCharacteristics,
    ) -> avifTransferFunction;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifTransferCharacteristicsGetLinearToGammaFunction")]
    fn avifTransferCharacteristicsGetLinearToGammaFunction(
        atc: avifTransferCharacteristics,
    ) -> avifTransferFunction;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifColorPrimariesComputeYCoeffs")]
    fn avifColorPrimariesComputeYCoeffs(
        colorPrimaries: avifColorPrimaries,
        coeffs: *mut f32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifColorPrimariesComputeRGBToRGBMatrix")]
    fn avifColorPrimariesComputeRGBToRGBMatrix(
        srcColorPrimaries: avifColorPrimaries,
        dstColorPrimaries: avifColorPrimaries,
        coeffs: *mut [f64; 3],
    ) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifLinearRGBConvertColorSpace")]
    fn avifLinearRGBConvertColorSpace(
        rgb: *mut f32,
        coeffs: *mut [f64; 3],
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifGetRGBColorSpaceInfo")]
    fn avifGetRGBColorSpaceInfo(
        rgb: *const avifRGBImage,
        info: *mut avifRGBColorSpaceInfo,
    ) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifGetRGBAPixel")]
    fn avifGetRGBAPixel(
        src: *const avifRGBImage,
        x: u32,
        y: u32,
        info: *const avifRGBColorSpaceInfo,
        rgbaPixel: *mut f32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifSetRGBAPixel")]
    fn avifSetRGBAPixel(
        dst: *const avifRGBImage,
        x: u32,
        y: u32,
        info: *const avifRGBColorSpaceInfo,
        rgbaPixel: *const f32,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifDiagnosticsPrintf")]
    fn avifDiagnosticsPrintf(
        diag: *mut avifDiagnostics,
        format: *const core::ffi::c_char,
        ...
    );
    fn exp2f(_: f32) -> f32;
    fn log2f(_: f32) -> f32;
    fn powf(_: f32, _: f32) -> f32;
    fn ceilf(_: f32) -> f32;
    fn fmaxf(_: f32, _: f32) -> f32;
    fn fminf(_: f32, _: f32) -> f32;
    fn memcmp(
        __s1: *const core::ffi::c_void,
        __s2: *const core::ffi::c_void,
        __n: usize,
    ) -> i32;
    fn memcpy(
        __dst: *mut core::ffi::c_void,
        __src: *const core::ffi::c_void,
        __n: usize,
    ) -> *mut core::ffi::c_void;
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
pub type avifChromaSamplePosition = u32;
pub const AVIF_CHROMA_SAMPLE_POSITION_RESERVED: avifChromaSamplePosition = 3;
pub const AVIF_CHROMA_SAMPLE_POSITION_COLOCATED: avifChromaSamplePosition = 2;
pub const AVIF_CHROMA_SAMPLE_POSITION_VERTICAL: avifChromaSamplePosition = 1;
pub const AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN: avifChromaSamplePosition = 0;
pub type avifRange = u32;
pub const AVIF_RANGE_FULL: avifRange = 1;
pub const AVIF_RANGE_LIMITED: avifRange = 0;
pub const AVIF_COLOR_PRIMARIES_EBU3213: avifColorPrimaries = 22;
pub const AVIF_COLOR_PRIMARIES_DCI_P3: avifColorPrimaries = 12;
pub const AVIF_COLOR_PRIMARIES_SMPTE432: avifColorPrimaries = 12;
pub const AVIF_COLOR_PRIMARIES_SMPTE431: avifColorPrimaries = 11;
pub const AVIF_COLOR_PRIMARIES_XYZ: avifColorPrimaries = 10;
pub const AVIF_COLOR_PRIMARIES_BT2100: avifColorPrimaries = 9;
pub const AVIF_COLOR_PRIMARIES_BT2020: avifColorPrimaries = 9;
pub const AVIF_COLOR_PRIMARIES_GENERIC_FILM: avifColorPrimaries = 8;
pub const AVIF_COLOR_PRIMARIES_SMPTE240: avifColorPrimaries = 7;
pub const AVIF_COLOR_PRIMARIES_BT601: avifColorPrimaries = 6;
pub const AVIF_COLOR_PRIMARIES_BT470BG: avifColorPrimaries = 5;
pub const AVIF_COLOR_PRIMARIES_BT470M: avifColorPrimaries = 4;
pub const AVIF_COLOR_PRIMARIES_UNSPECIFIED: avifColorPrimaries = 2;
pub const AVIF_COLOR_PRIMARIES_IEC61966_2_4: avifColorPrimaries = 1;
pub const AVIF_COLOR_PRIMARIES_SRGB: avifColorPrimaries = 1;
pub const AVIF_COLOR_PRIMARIES_BT709: avifColorPrimaries = 1;
pub const AVIF_COLOR_PRIMARIES_UNKNOWN: avifColorPrimaries = 0;
pub type avifColorPrimaries = u16;
pub type avifTransferCharacteristics = u16;
pub type avifMatrixCoefficients = u16;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifDiagnostics {
    pub error: [core::ffi::c_char; 256],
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
pub type avifTransferFunction = Option<
    unsafe extern "C" fn(f32) -> f32,
>;
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const UINTPTR_MAX: usize = usize::MAX;
pub const SIZE_MAX: usize = UINTPTR_MAX;
pub const AVIF_TRUE: i32 = 1 as i32;
pub const AVIF_FALSE: i32 = 0 as i32;
#[inline(always)]
unsafe extern "C" fn __inline_isnanf(mut __x: f32) -> i32 {
    return (__x != __x) as i32;
}
#[inline(always)]
unsafe extern "C" fn __inline_isnand(mut __x: f64) -> i32 {
    return (__x != __x) as i32;
}
#[inline(always)]
unsafe extern "C" fn __inline_isnanl(mut __x: f64) -> i32 {
    return (__x != __x) as i32;
}
unsafe extern "C" fn avifNanSafeClamp(
    mut val: f32,
) -> f32 {
    return fminf(1.0f32, fmaxf(0.0f32, val));
}
unsafe extern "C" fn avifGainMapSetEncodingDefaults(mut gainMap: *mut avifGainMap) {
    let mut i: i32 = 0 as i32;
    while i < 3 as i32 {
        (*gainMap).gainMapMin[i as usize] = {
            let mut init = avifSignedFraction {
                n: 1 as i32,
                d: 1 as u32,
            };
            init
        };
        (*gainMap).gainMapMax[i as usize] = {
            let mut init = avifSignedFraction {
                n: 1 as i32,
                d: 1 as u32,
            };
            init
        };
        (*gainMap).baseOffset[i as usize] = {
            let mut init = avifSignedFraction {
                n: 1 as i32,
                d: 64 as u32,
            };
            init
        };
        (*gainMap).alternateOffset[i as usize] = {
            let mut init = avifSignedFraction {
                n: 1 as i32,
                d: 64 as u32,
            };
            init
        };
        (*gainMap).gainMapGamma[i as usize] = {
            let mut init = avifUnsignedFraction {
                n: 1 as u32,
                d: 1 as u32,
            };
            init
        };
        i += 1;
    }
    (*gainMap).baseHdrHeadroom = {
        let mut init = avifUnsignedFraction {
            n: 0 as u32,
            d: 1 as u32,
        };
        init
    };
    (*gainMap).alternateHdrHeadroom = {
        let mut init = avifUnsignedFraction {
            n: 1 as u32,
            d: 1 as u32,
        };
        init
    };
    (*gainMap).useBaseColorSpace = AVIF_TRUE as avifBool;
}
unsafe extern "C" fn avifSignedFractionToFloat(
    mut f: avifSignedFraction,
) -> f32 {
    if f.d == 0 as u32 {
        return 0.0f32;
    }
    return f.n as f32 / f.d as f32;
}
unsafe extern "C" fn avifUnsignedFractionToFloat(
    mut f: avifUnsignedFraction,
) -> f32 {
    if f.d == 0 as u32 {
        return 0.0f32;
    }
    return f.n as f32 / f.d as f32;
}
unsafe extern "C" fn avifGetGainMapWeight(
    mut hdrHeadroom: f32,
    mut gainMap: *const avifGainMap,
) -> f32 {
    let baseHdrHeadroom: f32 = avifUnsignedFractionToFloat(
        (*gainMap).baseHdrHeadroom,
    ) as f32;
    let alternateHdrHeadroom: f32 = avifUnsignedFractionToFloat(
        (*gainMap).alternateHdrHeadroom,
    ) as f32;
    if baseHdrHeadroom == alternateHdrHeadroom {
        return 0.0f32;
    }
    let w: f32 = if (hdrHeadroom - baseHdrHeadroom)
        / (alternateHdrHeadroom - baseHdrHeadroom) < 0.0f32
    {
        0.0f32
    } else if 1.0f32
        < (hdrHeadroom - baseHdrHeadroom) / (alternateHdrHeadroom - baseHdrHeadroom)
    {
        1.0f32
    } else {
        (hdrHeadroom - baseHdrHeadroom) / (alternateHdrHeadroom - baseHdrHeadroom)
    };
    return if alternateHdrHeadroom < baseHdrHeadroom { -w } else { w };
}
#[inline]
unsafe extern "C" fn lerp(
    mut a: f32,
    mut b: f32,
    mut w: f32,
) -> f32 {
    return (1.0f32 - w) * a + w * b;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBImageApplyGainMap")]
pub unsafe extern "C" fn avifRGBImageApplyGainMap(
    mut baseImage: *const avifRGBImage,
    mut baseColorPrimaries: avifColorPrimaries,
    mut baseTransferCharacteristics: avifTransferCharacteristics,
    mut gainMap: *const avifGainMap,
    mut hdrHeadroom: f32,
    mut outputColorPrimaries: avifColorPrimaries,
    mut outputTransferCharacteristics: avifTransferCharacteristics,
    mut toneMappedImage: *mut avifRGBImage,
    mut clli: *mut avifContentLightLevelInformationBox,
    mut diag: *mut avifDiagnostics,
) -> avifResult {
    let mut baseRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    let mut toneMappedPixelRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    let mut gammaToLinear: avifTransferFunction = None;
    let mut linearToGamma: avifTransferFunction = None;
    let mut inputConversionCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
    let mut outputConversionCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
    let mut gainMapImage: *const avifImage = 0 as *const avifImage;
    let mut gainMapRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    let mut rgbMaxLinear: f32 = 0.;
    let mut rgbSumLinear: f32 = 0.;
    let mut gammaInv: [f32; 3] = [0.; 3];
    let mut gainMapMin: [f32; 3] = [0.; 3];
    let mut gainMapMax: [f32; 3] = [0.; 3];
    let mut baseOffset: [f32; 3] = [0.; 3];
    let mut alternateOffset: [f32; 3] = [0.; 3];
    let mut current_block: u64;
    avifDiagnosticsClearError(diag);
    if hdrHeadroom < 0.0f32 {
        avifDiagnosticsPrintf(
            diag,
            b"hdrHeadroom should be >= 0, got %f\0" as *const u8
                as *const core::ffi::c_char,
            hdrHeadroom as f64,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if baseImage.is_null() || gainMap.is_null() || toneMappedImage.is_null() {
        avifDiagnosticsPrintf(
            diag,
            b"NULL input image\0" as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if ((*gainMap).image).is_null() {
        avifDiagnosticsPrintf(
            diag,
            b"gainMap->image is null (gain map image not decoded?)\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let result__: avifResult = avifGainMapValidateMetadata(gainMap, diag) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let width: u32 = (*baseImage).width;
    let height: u32 = (*baseImage).height;
    let useBaseColorSpace: avifBool = (*gainMap).useBaseColorSpace;
    let gainMapMathPrimaries: avifColorPrimaries = (if useBaseColorSpace != 0
        || (*gainMap).altColorPrimaries as i32
            == AVIF_COLOR_PRIMARIES_UNSPECIFIED as i32
    {
        baseColorPrimaries as i32
    } else {
        (*gainMap).altColorPrimaries as i32
    }) as avifColorPrimaries;
    let needsInputColorConversion: avifBool = (baseColorPrimaries as i32
        != gainMapMathPrimaries as i32) as i32;
    let needsOutputColorConversion: avifBool = (gainMapMathPrimaries as i32
        != outputColorPrimaries as i32) as i32;
    let mut rescaledGainMap: *mut avifImage = 0 as *mut avifImage;
    let mut rgbGainMap: avifRGBImage = avifRGBImage {
        width: 0,
        height: 0,
        depth: 0,
        format: AVIF_RGB_FORMAT_RGB,
        chromaUpsampling: AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
        chromaDownsampling: AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        avoidLibYUV: 0,
        ignoreAlpha: 0,
        alphaPremultiplied: 0,
        isFloat: 0,
        maxThreads: 0,
        pixels: 0 as *mut u8,
        rowBytes: 0,
    };
    memset(
        &mut rgbGainMap as *mut avifRGBImage as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifRGBImage>() as usize,
    );
    let mut res: avifResult = AVIF_RESULT_OK;
    (*toneMappedImage).width = width;
    (*toneMappedImage).height = height;
    let result___0: avifResult = avifRGBImageAllocatePixels(toneMappedImage)
        as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let weight: f32 = avifGetGainMapWeight(hdrHeadroom, gainMap)
        as f32;
    if weight == 0.0f32
        && outputTransferCharacteristics as i32
            == baseTransferCharacteristics as i32
        && outputColorPrimaries as i32
            == baseColorPrimaries as i32
        && (*baseImage).format as u32
            == (*toneMappedImage).format as u32
        && (*baseImage).depth == (*toneMappedImage).depth
        && (*baseImage).isFloat == (*toneMappedImage).isFloat
        && (*baseImage).rowBytes == (*toneMappedImage).rowBytes
    {
        memcpy(
            (*toneMappedImage).pixels as *mut core::ffi::c_void,
            (*baseImage).pixels as *const core::ffi::c_void,
            ((*baseImage).rowBytes as usize).wrapping_mul((*baseImage).height as usize),
        );
    } else {
        baseRGBInfo = avifRGBColorSpaceInfo {
            channelBytes: 0,
            pixelBytes: 0,
            offsetBytesR: 0,
            offsetBytesG: 0,
            offsetBytesB: 0,
            offsetBytesA: 0,
            offsetBytesGray: 0,
            maxChannel: 0,
            maxChannelF: 0.,
        };
        toneMappedPixelRGBInfo = avifRGBColorSpaceInfo {
            channelBytes: 0,
            pixelBytes: 0,
            offsetBytesR: 0,
            offsetBytesG: 0,
            offsetBytesB: 0,
            offsetBytesA: 0,
            offsetBytesGray: 0,
            maxChannel: 0,
            maxChannelF: 0.,
        };
        if avifGetRGBColorSpaceInfo(baseImage, &mut baseRGBInfo) == 0
            || avifGetRGBColorSpaceInfo(toneMappedImage, &mut toneMappedPixelRGBInfo)
                == 0
        {
            avifDiagnosticsPrintf(
                diag,
                b"Unsupported RGB color space\0" as *const u8 as *const core::ffi::c_char,
            );
            res = AVIF_RESULT_NOT_IMPLEMENTED;
        } else {
            gammaToLinear = avifTransferCharacteristicsGetGammaToLinearFunction(
                baseTransferCharacteristics,
            ) as avifTransferFunction;
            linearToGamma = avifTransferCharacteristicsGetLinearToGammaFunction(
                outputTransferCharacteristics,
            ) as avifTransferFunction;
            if weight == 0.0f32 {
                let primariesDiffer: avifBool = (baseColorPrimaries as i32
                    != outputColorPrimaries as i32) as i32;
                let mut conversionCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
                if primariesDiffer != 0
                    && avifColorPrimariesComputeRGBToRGBMatrix(
                        baseColorPrimaries,
                        outputColorPrimaries,
                        conversionCoeffs.as_mut_ptr(),
                    ) == 0
                {
                    avifDiagnosticsPrintf(
                        diag,
                        b"Unsupported RGB color space conversion\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                    res = AVIF_RESULT_NOT_IMPLEMENTED;
                } else {
                    let mut j: u32 = 0 as u32;
                    while j < height {
                        let mut i: u32 = 0 as u32;
                        while i < width {
                            let mut basePixelRGBA: [f32; 4] = [0.; 4];
                            avifGetRGBAPixel(
                                baseImage,
                                i,
                                j,
                                &mut baseRGBInfo,
                                basePixelRGBA.as_mut_ptr(),
                            );
                            if outputTransferCharacteristics as i32
                                != baseTransferCharacteristics as i32
                                || primariesDiffer != 0
                            {
                                let mut c: i32 = 0 as i32;
                                while c < 3 as i32 {
                                    basePixelRGBA[c as usize] = gammaToLinear
                                        .expect(
                                            "non-null function pointer",
                                        )(basePixelRGBA[c as usize]);
                                    c += 1;
                                }
                                if primariesDiffer != 0 {
                                    avifLinearRGBConvertColorSpace(
                                        basePixelRGBA.as_mut_ptr(),
                                        conversionCoeffs.as_mut_ptr(),
                                    );
                                }
                                let mut c_0: i32 = 0 as i32;
                                while c_0 < 3 as i32 {
                                    basePixelRGBA[c_0 as usize] = avifNanSafeClamp(
                                        linearToGamma
                                            .expect(
                                                "non-null function pointer",
                                            )(basePixelRGBA[c_0 as usize]),
                                    );
                                    c_0 += 1;
                                }
                            }
                            avifSetRGBAPixel(
                                toneMappedImage,
                                i,
                                j,
                                &mut toneMappedPixelRGBInfo,
                                basePixelRGBA.as_mut_ptr() as *const f32,
                            );
                            i = i.wrapping_add(1);
                        }
                        j = j.wrapping_add(1);
                    }
                }
            } else {
                inputConversionCoeffs = [[0.; 3]; 3];
                outputConversionCoeffs = [[0.; 3]; 3];
                if needsInputColorConversion != 0
                    && avifColorPrimariesComputeRGBToRGBMatrix(
                        baseColorPrimaries,
                        gainMapMathPrimaries,
                        inputConversionCoeffs.as_mut_ptr(),
                    ) == 0
                {
                    avifDiagnosticsPrintf(
                        diag,
                        b"Unsupported RGB color space conversion\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                    res = AVIF_RESULT_NOT_IMPLEMENTED;
                } else if needsOutputColorConversion != 0
                    && avifColorPrimariesComputeRGBToRGBMatrix(
                        gainMapMathPrimaries,
                        outputColorPrimaries,
                        outputConversionCoeffs.as_mut_ptr(),
                    ) == 0
                {
                    avifDiagnosticsPrintf(
                        diag,
                        b"Unsupported RGB color space conversion\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                    res = AVIF_RESULT_NOT_IMPLEMENTED;
                } else {
                    if (*(*gainMap).image).width != width
                        || (*(*gainMap).image).height != height
                    {
                        rescaledGainMap = avifImageCreateEmpty();
                        if rescaledGainMap.is_null() {
                            res = AVIF_RESULT_OUT_OF_MEMORY;
                            current_block = 0;
                        } else {
                            let rect: avifCropRect = {
                                let mut init = avifCropRect {
                                    x: 0 as u32,
                                    y: 0 as u32,
                                    width: (*(*gainMap).image).width,
                                    height: (*(*gainMap).image).height,
                                };
                                init
                            };
                            res = avifImageSetViewRect(
                                rescaledGainMap,
                                (*gainMap).image,
                                &rect,
                            );
                            if res as u32
                                != AVIF_RESULT_OK as i32 as u32
                            {
                                current_block = 0;
                            } else {
                                res = avifImageScale(rescaledGainMap, width, height, diag);
                                if res as u32
                                    != AVIF_RESULT_OK as i32 as u32
                                {
                                    current_block = 0;
                                } else {
                                    current_block = 1;
                                }
                            }
                        }
                    } else {
                        current_block = 1;
                    }
                    match current_block {
                        0 => {}
                        _ => {
                            gainMapImage = if !rescaledGainMap.is_null() {
                                rescaledGainMap as *mut avifImage
                            } else {
                                (*gainMap).image
                            };
                            avifRGBImageSetDefaults(&mut rgbGainMap, gainMapImage);
                            res = avifRGBImageAllocatePixels(&mut rgbGainMap);
                            if !(res as u32
                                != AVIF_RESULT_OK as i32 as u32)
                            {
                                res = avifImageYUVToRGB(gainMapImage, &mut rgbGainMap);
                                if !(res as u32
                                    != AVIF_RESULT_OK as i32 as u32)
                                {
                                    gainMapRGBInfo = avifRGBColorSpaceInfo {
                                        channelBytes: 0,
                                        pixelBytes: 0,
                                        offsetBytesR: 0,
                                        offsetBytesG: 0,
                                        offsetBytesB: 0,
                                        offsetBytesA: 0,
                                        offsetBytesGray: 0,
                                        maxChannel: 0,
                                        maxChannelF: 0.,
                                    };
                                    if avifGetRGBColorSpaceInfo(
                                        &mut rgbGainMap,
                                        &mut gainMapRGBInfo,
                                    ) == 0
                                    {
                                        avifDiagnosticsPrintf(
                                            diag,
                                            b"Unsupported RGB color space\0" as *const u8
                                                as *const core::ffi::c_char,
                                        );
                                        res = AVIF_RESULT_NOT_IMPLEMENTED;
                                    } else {
                                        rgbMaxLinear = 0 as i32 as f32;
                                        rgbSumLinear = 0 as i32 as f32;
                                        gammaInv = [
                                            1.0f32
                                                / avifUnsignedFractionToFloat(
                                                    (*gainMap).gainMapGamma[0 as i32 as usize],
                                                ),
                                            1.0f32
                                                / avifUnsignedFractionToFloat(
                                                    (*gainMap).gainMapGamma[1 as i32 as usize],
                                                ),
                                            1.0f32
                                                / avifUnsignedFractionToFloat(
                                                    (*gainMap).gainMapGamma[2 as i32 as usize],
                                                ),
                                        ];
                                        gainMapMin = [
                                            avifSignedFractionToFloat(
                                                (*gainMap).gainMapMin[0 as i32 as usize],
                                            ),
                                            avifSignedFractionToFloat(
                                                (*gainMap).gainMapMin[1 as i32 as usize],
                                            ),
                                            avifSignedFractionToFloat(
                                                (*gainMap).gainMapMin[2 as i32 as usize],
                                            ),
                                        ];
                                        gainMapMax = [
                                            avifSignedFractionToFloat(
                                                (*gainMap).gainMapMax[0 as i32 as usize],
                                            ),
                                            avifSignedFractionToFloat(
                                                (*gainMap).gainMapMax[1 as i32 as usize],
                                            ),
                                            avifSignedFractionToFloat(
                                                (*gainMap).gainMapMax[2 as i32 as usize],
                                            ),
                                        ];
                                        baseOffset = [
                                            avifSignedFractionToFloat(
                                                (*gainMap).baseOffset[0 as i32 as usize],
                                            ),
                                            avifSignedFractionToFloat(
                                                (*gainMap).baseOffset[1 as i32 as usize],
                                            ),
                                            avifSignedFractionToFloat(
                                                (*gainMap).baseOffset[2 as i32 as usize],
                                            ),
                                        ];
                                        alternateOffset = [
                                            avifSignedFractionToFloat(
                                                (*gainMap).alternateOffset[0 as i32 as usize],
                                            ),
                                            avifSignedFractionToFloat(
                                                (*gainMap).alternateOffset[1 as i32 as usize],
                                            ),
                                            avifSignedFractionToFloat(
                                                (*gainMap).alternateOffset[2 as i32 as usize],
                                            ),
                                        ];
                                        let mut j_0: u32 = 0 as u32;
                                        's_398: loop {
                                            if !(j_0 < height) {
                                                current_block = 2;
                                                break;
                                            }
                                            let mut i_0: u32 = 0 as u32;
                                            while i_0 < width {
                                                let mut basePixelRGBA_0: [f32; 4] = [0.; 4];
                                                avifGetRGBAPixel(
                                                    baseImage,
                                                    i_0,
                                                    j_0,
                                                    &mut baseRGBInfo,
                                                    basePixelRGBA_0.as_mut_ptr(),
                                                );
                                                let mut gainMapRGBA: [f32; 4] = [0.; 4];
                                                avifGetRGBAPixel(
                                                    &mut rgbGainMap,
                                                    i_0,
                                                    j_0,
                                                    &mut gainMapRGBInfo,
                                                    gainMapRGBA.as_mut_ptr(),
                                                );
                                                let mut toneMappedPixelRGBA: [f32; 4] = [0.; 4];
                                                let mut pixelRgbMaxLinear: f32 = 0.0f32;
                                                let mut c_1: i32 = 0 as i32;
                                                while c_1 < 3 as i32 {
                                                    basePixelRGBA_0[c_1 as usize] = gammaToLinear
                                                        .expect(
                                                            "non-null function pointer",
                                                        )(basePixelRGBA_0[c_1 as usize]);
                                                    c_1 += 1;
                                                }
                                                if needsInputColorConversion != 0 {
                                                    avifLinearRGBConvertColorSpace(
                                                        basePixelRGBA_0.as_mut_ptr(),
                                                        inputConversionCoeffs.as_mut_ptr(),
                                                    );
                                                }
                                                let mut c_2: i32 = 0 as i32;
                                                while c_2 < 3 as i32 {
                                                    let baseLinear: f32 = basePixelRGBA_0[c_2
                                                        as usize];
                                                    let gainMapValue: f32 = gainMapRGBA[c_2
                                                        as usize];
                                                    let gainMapLog2: f32 = lerp(
                                                        gainMapMin[c_2 as usize],
                                                        gainMapMax[c_2 as usize],
                                                        powf(gainMapValue, gammaInv[c_2 as usize]),
                                                    ) as f32;
                                                    let toneMappedLinear: f32 = (baseLinear
                                                        + baseOffset[c_2 as usize])
                                                        * exp2f(gainMapLog2 * weight) as f32
                                                        - alternateOffset[c_2 as usize];
                                                    if toneMappedLinear > rgbMaxLinear {
                                                        rgbMaxLinear = toneMappedLinear;
                                                    }
                                                    if toneMappedLinear > pixelRgbMaxLinear {
                                                        pixelRgbMaxLinear = toneMappedLinear;
                                                    }
                                                    toneMappedPixelRGBA[c_2 as usize] = toneMappedLinear;
                                                    c_2 += 1;
                                                }
                                                if needsOutputColorConversion != 0 {
                                                    avifLinearRGBConvertColorSpace(
                                                        toneMappedPixelRGBA.as_mut_ptr(),
                                                        outputConversionCoeffs.as_mut_ptr(),
                                                    );
                                                }
                                                let mut c_3: i32 = 0 as i32;
                                                while c_3 < 3 as i32 {
                                                    if if ::core::mem::size_of::<f32>() as usize
                                                        == ::core::mem::size_of::<f32>() as usize
                                                    {
                                                        __inline_isnanf(toneMappedPixelRGBA[c_3 as usize])
                                                    } else if ::core::mem::size_of::<f32>()
                                                        as usize
                                                        == ::core::mem::size_of::<f64>() as usize
                                                    {
                                                        __inline_isnand(
                                                            toneMappedPixelRGBA[c_3 as usize] as f64,
                                                        )
                                                    } else {
                                                        __inline_isnanl(
                                                            toneMappedPixelRGBA[c_3 as usize] as f64,
                                                        )
                                                    } != 0
                                                    {
                                                        avifDiagnosticsPrintf(
                                                            diag,
                                                            b"Degenerate gain map parameters produce NaN at pixel (%u, %u)\0"
                                                                as *const u8 as *const core::ffi::c_char,
                                                            i_0,
                                                            j_0,
                                                        );
                                                        res = AVIF_RESULT_INVALID_TONE_MAPPED_IMAGE;
                                                        current_block = 0;
                                                        break 's_398;
                                                    } else {
                                                        toneMappedPixelRGBA[c_3 as usize] = avifNanSafeClamp(
                                                            linearToGamma
                                                                .expect(
                                                                    "non-null function pointer",
                                                                )(toneMappedPixelRGBA[c_3 as usize]),
                                                        );
                                                        c_3 += 1;
                                                    }
                                                }
                                                toneMappedPixelRGBA[3 as i32 as usize] = basePixelRGBA_0[3
                                                    as i32 as usize];
                                                rgbSumLinear += pixelRgbMaxLinear;
                                                avifSetRGBAPixel(
                                                    toneMappedImage,
                                                    i_0,
                                                    j_0,
                                                    &mut toneMappedPixelRGBInfo,
                                                    toneMappedPixelRGBA.as_mut_ptr()
                                                        as *const f32,
                                                );
                                                i_0 = i_0.wrapping_add(1);
                                            }
                                            j_0 = j_0.wrapping_add(1);
                                        }
                                        match current_block {
                                            0 => {}
                                            _ => {
                                                if !clli.is_null() {
                                                    (*clli).maxCLL = (if avifRoundf(rgbMaxLinear * 203.0f32)
                                                        < 0.0f32
                                                    {
                                                        0.0f32
                                                    } else if (65535 as i32 as f32)
                                                        < avifRoundf(rgbMaxLinear * 203.0f32)
                                                    {
                                                        65535 as i32 as f32
                                                    } else {
                                                        avifRoundf(rgbMaxLinear * 203.0f32)
                                                    }) as u16;
                                                    let rgbAverageLinear: f32 = rgbSumLinear
                                                        / (width as usize).wrapping_mul(height as usize)
                                                            as f32;
                                                    (*clli).maxPALL = (if avifRoundf(
                                                        rgbAverageLinear * 203.0f32,
                                                    ) < 0.0f32
                                                    {
                                                        0.0f32
                                                    } else if (65535 as i32 as f32)
                                                        < avifRoundf(rgbAverageLinear * 203.0f32)
                                                    {
                                                        65535 as i32 as f32
                                                    } else {
                                                        avifRoundf(rgbAverageLinear * 203.0f32)
                                                    }) as u16;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    avifRGBImageFreePixels(&mut rgbGainMap);
    if !rescaledGainMap.is_null() {
        avifImageDestroy(rescaledGainMap);
    }
    if res as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        avifRGBImageFreePixels(toneMappedImage);
    }
    return res;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageApplyGainMap")]
pub unsafe extern "C" fn avifImageApplyGainMap(
    mut baseImage: *const avifImage,
    mut gainMap: *const avifGainMap,
    mut hdrHeadroom: f32,
    mut outputColorPrimaries: avifColorPrimaries,
    mut outputTransferCharacteristics: avifTransferCharacteristics,
    mut toneMappedImage: *mut avifRGBImage,
    mut clli: *mut avifContentLightLevelInformationBox,
    mut diag: *mut avifDiagnostics,
) -> avifResult {
    avifDiagnosticsClearError(diag);
    if (*baseImage).icc.size > 0 as usize || (*gainMap).altICC.size > 0 as usize {
        avifDiagnosticsPrintf(
            diag,
            b"Tone mapping for images with ICC profiles is not supported\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut baseImageRgb: avifRGBImage = avifRGBImage {
        width: 0,
        height: 0,
        depth: 0,
        format: AVIF_RGB_FORMAT_RGB,
        chromaUpsampling: AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
        chromaDownsampling: AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        avoidLibYUV: 0,
        ignoreAlpha: 0,
        alphaPremultiplied: 0,
        isFloat: 0,
        maxThreads: 0,
        pixels: 0 as *mut u8,
        rowBytes: 0,
    };
    avifRGBImageSetDefaults(&mut baseImageRgb, baseImage);
    let result__: avifResult = avifRGBImageAllocatePixels(&mut baseImageRgb)
        as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let mut res: avifResult = avifImageYUVToRGB(baseImage, &mut baseImageRgb);
    if !(res as u32
        != AVIF_RESULT_OK as i32 as u32)
    {
        res = avifRGBImageApplyGainMap(
            &mut baseImageRgb,
            (*baseImage).colorPrimaries,
            (*baseImage).transferCharacteristics,
            gainMap,
            hdrHeadroom,
            outputColorPrimaries,
            outputTransferCharacteristics,
            toneMappedImage,
            clli,
            diag,
        );
    }
    avifRGBImageFreePixels(&mut baseImageRgb);
    return res;
}
unsafe extern "C" fn avifValueToBucketIdx(
    mut v: f32,
    mut bucketMin: f32,
    mut bucketMax: f32,
    mut numBuckets: i32,
) -> i32 {
    v = if v < bucketMin { bucketMin } else if bucketMax < v { bucketMax } else { v };
    return if (avifRoundf(
        (v - bucketMin) / (bucketMax - bucketMin) * numBuckets as f32,
    ) as i32) < numBuckets - 1 as i32
    {
        avifRoundf(
            (v - bucketMin) / (bucketMax - bucketMin) * numBuckets as f32,
        ) as i32
    } else {
        numBuckets - 1 as i32
    };
}
unsafe extern "C" fn avifBucketIdxToValue(
    mut idx: i32,
    mut bucketMin: f32,
    mut bucketMax: f32,
    mut numBuckets: i32,
) -> f32 {
    return idx as f32 * (bucketMax - bucketMin)
        / numBuckets as f32 + bucketMin;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifFindMinMaxWithoutOutliers")]
pub unsafe extern "C" fn avifFindMinMaxWithoutOutliers(
    mut gainMapF: *const f32,
    mut numPixels: usize,
    mut rangeMin: *mut f32,
    mut rangeMax: *mut f32,
) -> avifResult {
    let bucketSize: f32 = 0.01f32;
    let maxOutliersRatio: f32 = 0.001f32;
    let maxOutliersOnEachSide: i32 = avifRoundf(
        numPixels as f32 * maxOutliersRatio / 2.0f32,
    ) as i32;
    let mut min: f32 = *gainMapF.offset(0 as i32 as isize);
    let mut max: f32 = *gainMapF.offset(0 as i32 as isize);
    let mut i: usize = 1 as usize;
    while i < numPixels {
        min = if min < *gainMapF.offset(i as isize) {
            min
        } else {
            *gainMapF.offset(i as isize)
        };
        max = if max > *gainMapF.offset(i as isize) {
            max
        } else {
            *gainMapF.offset(i as isize)
        };
        i = i.wrapping_add(1);
    }
    *rangeMin = min;
    *rangeMax = max;
    if max - min <= bucketSize * 2 as i32 as f32
        || maxOutliersOnEachSide == 0 as i32
    {
        return AVIF_RESULT_OK;
    }
    let maxNumBuckets: i32 = 10000 as i32;
    let numBuckets: i32 = if (ceilf((max - min) / bucketSize)
        as i32) < maxNumBuckets
    {
        ceilf((max - min) / bucketSize) as i32
    } else {
        maxNumBuckets
    };
    let mut histogram: *mut i32 = avifCalloc(
        numBuckets as usize,
        ::core::mem::size_of::<i32>() as usize,
    ) as *mut i32;
    if histogram.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let mut i_0: usize = 0 as usize;
    while i_0 < numPixels {
        let ref mut fresh0 = *histogram
            .offset(
                avifValueToBucketIdx(
                    *gainMapF.offset(i_0 as isize),
                    min,
                    max,
                    numBuckets,
                ) as isize,
            );
        *fresh0 += 1;
        i_0 = i_0.wrapping_add(1);
    }
    let mut leftOutliers: i32 = 0 as i32;
    let mut i_1: i32 = 0 as i32;
    while i_1 < numBuckets {
        leftOutliers += *histogram.offset(i_1 as isize);
        if leftOutliers > maxOutliersOnEachSide {
            break;
        }
        if *histogram.offset(i_1 as isize) == 0 as i32 {
            *rangeMin = avifBucketIdxToValue(
                i_1 + 1 as i32,
                min,
                max,
                numBuckets,
            );
        }
        i_1 += 1;
    }
    let mut rightOutliers: i32 = 0 as i32;
    let mut i_2: i32 = numBuckets - 1 as i32;
    while i_2 >= 0 as i32 {
        rightOutliers += *histogram.offset(i_2 as isize);
        if rightOutliers > maxOutliersOnEachSide {
            break;
        }
        if *histogram.offset(i_2 as isize) == 0 as i32 {
            *rangeMax = avifBucketIdxToValue(i_2, min, max, numBuckets);
        }
        i_2 -= 1;
    }
    avifFree(histogram as *mut core::ffi::c_void);
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGainMapValidateMetadata")]
pub unsafe extern "C" fn avifGainMapValidateMetadata(
    mut gainMap: *const avifGainMap,
    mut diag: *mut avifDiagnostics,
) -> avifResult {
    let mut i: i32 = 0 as i32;
    while i < 3 as i32 {
        if (*gainMap).gainMapMin[i as usize].d == 0 as u32
            || (*gainMap).gainMapMax[i as usize].d == 0 as u32
            || (*gainMap).gainMapGamma[i as usize].d == 0 as u32
            || (*gainMap).baseOffset[i as usize].d == 0 as u32
            || (*gainMap).alternateOffset[i as usize].d == 0 as u32
        {
            avifDiagnosticsPrintf(
                diag,
                b"Per-channel denominator is 0 in gain map metadata\0" as *const u8
                    as *const core::ffi::c_char,
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if ((*gainMap).gainMapMax[i as usize].n as i64
            * (*gainMap).gainMapMin[i as usize].d as i64)
            < (*gainMap).gainMapMin[i as usize].n as i64
                * (*gainMap).gainMapMax[i as usize].d as i64
        {
            avifDiagnosticsPrintf(
                diag,
                b"Per-channel max is less than per-channel min in gain map metadata\0"
                    as *const u8 as *const core::ffi::c_char,
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if (*gainMap).gainMapGamma[i as usize].n == 0 as u32 {
            avifDiagnosticsPrintf(
                diag,
                b"Per-channel gamma is 0 in gain map metadata\0" as *const u8
                    as *const core::ffi::c_char,
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        i += 1;
    }
    if (*gainMap).baseHdrHeadroom.d == 0 as u32
        || (*gainMap).alternateHdrHeadroom.d == 0 as u32
    {
        avifDiagnosticsPrintf(
            diag,
            b"Headroom denominator is 0 in gain map metadata\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*gainMap).useBaseColorSpace != 0 as i32
        && (*gainMap).useBaseColorSpace != 1 as i32
    {
        avifDiagnosticsPrintf(
            diag,
            b"useBaseColorSpace is %d in gain map metadata\0" as *const u8
                as *const core::ffi::c_char,
            (*gainMap).useBaseColorSpace,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifSameGainMapMetadata")]
pub unsafe extern "C" fn avifSameGainMapMetadata(
    mut a: *const avifGainMap,
    mut b: *const avifGainMap,
) -> avifBool {
    if (*a).baseHdrHeadroom.n != (*b).baseHdrHeadroom.n
        || (*a).baseHdrHeadroom.d != (*b).baseHdrHeadroom.d
        || (*a).alternateHdrHeadroom.n != (*b).alternateHdrHeadroom.n
        || (*a).alternateHdrHeadroom.d != (*b).alternateHdrHeadroom.d
    {
        return AVIF_FALSE;
    }
    let mut c: i32 = 0 as i32;
    while c < 3 as i32 {
        if (*a).gainMapMin[c as usize].n != (*b).gainMapMin[c as usize].n
            || (*a).gainMapMin[c as usize].d != (*b).gainMapMin[c as usize].d
            || (*a).gainMapMax[c as usize].n != (*b).gainMapMax[c as usize].n
            || (*a).gainMapMax[c as usize].d != (*b).gainMapMax[c as usize].d
            || (*a).gainMapGamma[c as usize].n != (*b).gainMapGamma[c as usize].n
            || (*a).gainMapGamma[c as usize].d != (*b).gainMapGamma[c as usize].d
            || (*a).baseOffset[c as usize].n != (*b).baseOffset[c as usize].n
            || (*a).baseOffset[c as usize].d != (*b).baseOffset[c as usize].d
            || (*a).alternateOffset[c as usize].n != (*b).alternateOffset[c as usize].n
            || (*a).alternateOffset[c as usize].d != (*b).alternateOffset[c as usize].d
        {
            return AVIF_FALSE;
        }
        c += 1;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifSameGainMapAltMetadata")]
pub unsafe extern "C" fn avifSameGainMapAltMetadata(
    mut a: *const avifGainMap,
    mut b: *const avifGainMap,
) -> avifBool {
    if (*a).altICC.size != (*b).altICC.size
        || (*a).altICC.size > 0 as usize
            && memcmp(
                (*a).altICC.data as *const core::ffi::c_void,
                (*b).altICC.data as *const core::ffi::c_void,
                (*a).altICC.size,
            ) != 0 as i32
        || (*a).altColorPrimaries as i32
            != (*b).altColorPrimaries as i32
        || (*a).altTransferCharacteristics as i32
            != (*b).altTransferCharacteristics as i32
        || (*a).altMatrixCoefficients as i32
            != (*b).altMatrixCoefficients as i32
        || (*a).altYUVRange as u32 != (*b).altYUVRange as u32
        || (*a).altDepth != (*b).altDepth || (*a).altPlaneCount != (*b).altPlaneCount
        || (*a).altCLLI.maxCLL as i32
            != (*b).altCLLI.maxCLL as i32
        || (*a).altCLLI.maxPALL as i32
            != (*b).altCLLI.maxPALL as i32
    {
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
static mut kEpsilon: f32 = 1e-10f32;
unsafe extern "C" fn avifChooseColorSpaceForGainMapMath(
    mut basePrimaries: avifColorPrimaries,
    mut altPrimaries: avifColorPrimaries,
    mut gainMapMathColorSpace: *mut avifColorPrimaries,
) -> avifResult {
    if basePrimaries as i32 == altPrimaries as i32 {
        *gainMapMathColorSpace = basePrimaries;
        return AVIF_RESULT_OK;
    }
    let mut rgba: [f32; 4] = [
        0 as i32 as f32,
        0.,
        0.,
        0.,
    ];
    let mut baseToAltCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
    let mut altToBaseCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
    if avifColorPrimariesComputeRGBToRGBMatrix(
        basePrimaries,
        altPrimaries,
        baseToAltCoeffs.as_mut_ptr(),
    ) == 0
        || avifColorPrimariesComputeRGBToRGBMatrix(
            altPrimaries,
            basePrimaries,
            altToBaseCoeffs.as_mut_ptr(),
        ) == 0
    {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut baseColorspaceChannelMin: f32 = 0 as i32
        as f32;
    let mut altColorspaceChannelMin: f32 = 0 as i32
        as f32;
    let mut c: i32 = 0 as i32;
    while c < 3 as i32 {
        rgba[2 as i32 as usize] = 0 as i32
            as f32;
        rgba[1 as i32 as usize] = rgba[2 as i32 as usize];
        rgba[0 as i32 as usize] = rgba[1 as i32 as usize];
        rgba[c as usize] = 1.0f32;
        avifLinearRGBConvertColorSpace(rgba.as_mut_ptr(), altToBaseCoeffs.as_mut_ptr());
        let mut i: i32 = 0 as i32;
        while i < 3 as i32 {
            baseColorspaceChannelMin = if baseColorspaceChannelMin < rgba[i as usize] {
                baseColorspaceChannelMin
            } else {
                rgba[i as usize]
            };
            i += 1;
        }
        rgba[2 as i32 as usize] = 0 as i32
            as f32;
        rgba[1 as i32 as usize] = rgba[2 as i32 as usize];
        rgba[0 as i32 as usize] = rgba[1 as i32 as usize];
        rgba[c as usize] = 1.0f32;
        avifLinearRGBConvertColorSpace(rgba.as_mut_ptr(), baseToAltCoeffs.as_mut_ptr());
        let mut i_0: i32 = 0 as i32;
        while i_0 < 3 as i32 {
            altColorspaceChannelMin = if altColorspaceChannelMin < rgba[i_0 as usize] {
                altColorspaceChannelMin
            } else {
                rgba[i_0 as usize]
            };
            i_0 += 1;
        }
        c += 1;
    }
    *gainMapMathColorSpace = (if altColorspaceChannelMin <= baseColorspaceChannelMin {
        basePrimaries as i32
    } else {
        altPrimaries as i32
    }) as avifColorPrimaries;
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBImageComputeGainMap")]
pub unsafe extern "C" fn avifRGBImageComputeGainMap(
    mut baseRgbImage: *const avifRGBImage,
    mut baseColorPrimaries: avifColorPrimaries,
    mut baseTransferCharacteristics: avifTransferCharacteristics,
    mut altRgbImage: *const avifRGBImage,
    mut altColorPrimaries: avifColorPrimaries,
    mut altTransferCharacteristics: avifTransferCharacteristics,
    mut gainMap: *mut avifGainMap,
    mut diag: *mut avifDiagnostics,
) -> avifResult {
    let mut gainMapChannelSize: usize = 0;
    let mut singleChannel: avifBool = 0;
    let mut numGainMapChannels: i32 = 0;
    let mut baseGammaToLinear: Option<
        unsafe extern "C" fn(f32) -> f32,
    > = None;
    let mut altGammaToLinear: Option<
        unsafe extern "C" fn(f32) -> f32,
    > = None;
    let mut yCoeffs: [f32; 3] = [0.; 3];
    let mut rgbConversionCoeffs: [[f64; 3]; 3] = [[0.; 3]; 3];
    let mut baseOffset: [f32; 3] = [0.; 3];
    let mut alternateOffset: [f32; 3] = [0.; 3];
    let mut baseMax: f32 = 0.;
    let mut altMax: f32 = 0.;
    let mut baseHeadroom: f64 = 0.;
    let mut alternateHeadroom: f64 = 0.;
    let mut gainMapMinLog2: [f32; 3] = [0.; 3];
    let mut gainMapMaxLog2: [f32; 3] = [0.; 3];
    let mut requestedWidth: u32 = 0;
    let mut requestedHeight: u32 = 0;
    let mut gainMapRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    let mut current_block: u64;
    avifDiagnosticsClearError(diag);
    if !(!baseRgbImage.is_null() && !altRgbImage.is_null() && !gainMap.is_null()
        && !((*gainMap).image).is_null())
    {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*baseRgbImage).width != (*altRgbImage).width
        || (*baseRgbImage).height != (*altRgbImage).height
    {
        avifDiagnosticsPrintf(
            diag,
            b"Both images should have the same dimensions\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*(*gainMap).image).width == 0 as u32
        || (*(*gainMap).image).height == 0 as u32
        || (*(*gainMap).image).depth == 0 as u32
        || (*(*gainMap).image).yuvFormat as u32
            <= AVIF_PIXEL_FORMAT_NONE as i32 as u32
        || (*(*gainMap).image).yuvFormat as u32
            >= AVIF_PIXEL_FORMAT_COUNT as i32 as u32
    {
        avifDiagnosticsPrintf(
            diag,
            b"gainMap->image should be non null with desired width, height, depth and yuvFormat set\0"
                as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let colorSpacesDiffer: avifBool = (baseColorPrimaries as i32
        != altColorPrimaries as i32) as i32;
    let mut gainMapMathPrimaries: avifColorPrimaries = 0;
    let result__: avifResult = avifChooseColorSpaceForGainMapMath(
        baseColorPrimaries,
        altColorPrimaries,
        &mut gainMapMathPrimaries,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let width: u32 = (*baseRgbImage).width;
    let height: u32 = (*baseRgbImage).height;
    let mut baseRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    let mut altRGBInfo: avifRGBColorSpaceInfo = avifRGBColorSpaceInfo {
        channelBytes: 0,
        pixelBytes: 0,
        offsetBytesR: 0,
        offsetBytesG: 0,
        offsetBytesB: 0,
        offsetBytesA: 0,
        offsetBytesGray: 0,
        maxChannel: 0,
        maxChannelF: 0.,
    };
    if avifGetRGBColorSpaceInfo(baseRgbImage, &mut baseRGBInfo) == 0
        || avifGetRGBColorSpaceInfo(altRgbImage, &mut altRGBInfo) == 0
    {
        avifDiagnosticsPrintf(
            diag,
            b"Unsupported RGB color space\0" as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut gainMapF: [*mut f32; 3] = [
        0 as *mut f32,
        0 as *mut f32,
        0 as *mut f32,
    ];
    let mut gainMapRGB: avifRGBImage = avifRGBImage {
        width: 0,
        height: 0,
        depth: 0,
        format: AVIF_RGB_FORMAT_RGB,
        chromaUpsampling: AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
        chromaDownsampling: AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        avoidLibYUV: 0,
        ignoreAlpha: 0,
        alphaPremultiplied: 0,
        isFloat: 0,
        maxThreads: 0,
        pixels: 0 as *mut u8,
        rowBytes: 0,
    };
    memset(
        &mut gainMapRGB as *mut avifRGBImage as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifRGBImage>() as usize,
    );
    let mut gainMapImage: *mut avifImage = (*gainMap).image as *mut avifImage;
    let mut res: avifResult = AVIF_RESULT_OK;
    let numPixels: usize = (width as usize).wrapping_mul(height as usize);
    if numPixels
        > (SIZE_MAX as usize)
            .wrapping_div(::core::mem::size_of::<f32>() as usize)
    {
        res = AVIF_RESULT_INVALID_ARGUMENT;
    } else {
        gainMapChannelSize = numPixels
            .wrapping_mul(::core::mem::size_of::<f32>() as usize);
        singleChannel = ((*(*gainMap).image).yuvFormat as u32
            == AVIF_PIXEL_FORMAT_YUV400 as i32 as u32)
            as i32;
        numGainMapChannels = if singleChannel != 0 {
            1 as i32
        } else {
            3 as i32
        };
        let mut c: i32 = 0 as i32;
        loop {
            if !(c < numGainMapChannels) {
                current_block = 3;
                break;
            }
            gainMapF[c as usize] = avifAlloc(gainMapChannelSize)
                as *mut f32;
            if (gainMapF[c as usize]).is_null() {
                res = AVIF_RESULT_OUT_OF_MEMORY;
                current_block = 4;
                break;
            } else {
                c += 1;
            }
        }
        match current_block {
            4 => {}
            _ => {
                avifGainMapSetEncodingDefaults(gainMap);
                (*gainMap).useBaseColorSpace = (gainMapMathPrimaries as i32
                    == baseColorPrimaries as i32) as i32
                    as avifBool;
                baseGammaToLinear = avifTransferCharacteristicsGetGammaToLinearFunction(
                    baseTransferCharacteristics,
                )
                    as Option<
                        unsafe extern "C" fn(f32) -> f32,
                    >;
                altGammaToLinear = avifTransferCharacteristicsGetGammaToLinearFunction(
                    altTransferCharacteristics,
                )
                    as Option<
                        unsafe extern "C" fn(f32) -> f32,
                    >;
                yCoeffs = [0.; 3];
                avifColorPrimariesComputeYCoeffs(
                    gainMapMathPrimaries,
                    yCoeffs.as_mut_ptr(),
                );
                rgbConversionCoeffs = [[0.; 3]; 3];
                if colorSpacesDiffer != 0 {
                    if (*gainMap).useBaseColorSpace != 0 {
                        if avifColorPrimariesComputeRGBToRGBMatrix(
                            altColorPrimaries,
                            baseColorPrimaries,
                            rgbConversionCoeffs.as_mut_ptr(),
                        ) == 0
                        {
                            avifDiagnosticsPrintf(
                                diag,
                                b"Unsupported RGB color space conversion\0" as *const u8
                                    as *const core::ffi::c_char,
                            );
                            res = AVIF_RESULT_NOT_IMPLEMENTED;
                            current_block = 4;
                        } else {
                            current_block = 5;
                        }
                    } else if avifColorPrimariesComputeRGBToRGBMatrix(
                        baseColorPrimaries,
                        altColorPrimaries,
                        rgbConversionCoeffs.as_mut_ptr(),
                    ) == 0
                    {
                        avifDiagnosticsPrintf(
                            diag,
                            b"Unsupported RGB color space conversion\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                        res = AVIF_RESULT_NOT_IMPLEMENTED;
                        current_block = 4;
                    } else {
                        current_block = 5;
                    }
                } else {
                    current_block = 5;
                }
                match current_block {
                    4 => {}
                    _ => {
                        baseOffset = [
                            avifSignedFractionToFloat(
                                (*gainMap).baseOffset[0 as i32 as usize],
                            ),
                            avifSignedFractionToFloat(
                                (*gainMap).baseOffset[1 as i32 as usize],
                            ),
                            avifSignedFractionToFloat(
                                (*gainMap).baseOffset[2 as i32 as usize],
                            ),
                        ];
                        alternateOffset = [
                            avifSignedFractionToFloat(
                                (*gainMap).alternateOffset[0 as i32 as usize],
                            ),
                            avifSignedFractionToFloat(
                                (*gainMap).alternateOffset[1 as i32 as usize],
                            ),
                            avifSignedFractionToFloat(
                                (*gainMap).alternateOffset[2 as i32 as usize],
                            ),
                        ];
                        if colorSpacesDiffer != 0 {
                            let mut rgba: [f32; 4] = [0.0f32, 0., 0., 0.];
                            let mut channelMin: [f32; 3] = [
                                0.0f32,
                                0.,
                                0.,
                            ];
                            let mut j: u32 = 0 as u32;
                            while j < height {
                                let mut i: u32 = 0 as u32;
                                while i < width {
                                    avifGetRGBAPixel(
                                        if (*gainMap).useBaseColorSpace != 0 {
                                            altRgbImage
                                        } else {
                                            baseRgbImage
                                        },
                                        i,
                                        j,
                                        if (*gainMap).useBaseColorSpace != 0 {
                                            &mut altRGBInfo
                                        } else {
                                            &mut baseRGBInfo
                                        },
                                        rgba.as_mut_ptr(),
                                    );
                                    let mut c_0: i32 = 0 as i32;
                                    while c_0 < 3 as i32 {
                                        if (*gainMap).useBaseColorSpace != 0 {
                                            rgba[c_0 as usize] = altGammaToLinear
                                                .expect("non-null function pointer")(rgba[c_0 as usize]);
                                        } else {
                                            rgba[c_0 as usize] = baseGammaToLinear
                                                .expect("non-null function pointer")(rgba[c_0 as usize]);
                                        }
                                        c_0 += 1;
                                    }
                                    avifLinearRGBConvertColorSpace(
                                        rgba.as_mut_ptr(),
                                        rgbConversionCoeffs.as_mut_ptr(),
                                    );
                                    let mut c_1: i32 = 0 as i32;
                                    while c_1 < 3 as i32 {
                                        channelMin[c_1 as usize] = if channelMin[c_1 as usize]
                                            < rgba[c_1 as usize]
                                        {
                                            channelMin[c_1 as usize]
                                        } else {
                                            rgba[c_1 as usize]
                                        };
                                        c_1 += 1;
                                    }
                                    i = i.wrapping_add(1);
                                }
                                j = j.wrapping_add(1);
                            }
                            let mut c_2: i32 = 0 as i32;
                            while c_2 < 3 as i32 {
                                let maxOffset: f32 = 0.1f32;
                                if channelMin[c_2 as usize] < -kEpsilon {
                                    if (*gainMap).useBaseColorSpace != 0 {
                                        alternateOffset[c_2 as usize] = if alternateOffset[c_2
                                            as usize] - channelMin[c_2 as usize] < maxOffset
                                        {
                                            alternateOffset[c_2 as usize] - channelMin[c_2 as usize]
                                        } else {
                                            maxOffset
                                        };
                                    } else {
                                        baseOffset[c_2 as usize] = if baseOffset[c_2 as usize]
                                            - channelMin[c_2 as usize] < maxOffset
                                        {
                                            baseOffset[c_2 as usize] - channelMin[c_2 as usize]
                                        } else {
                                            maxOffset
                                        };
                                    }
                                }
                                c_2 += 1;
                            }
                        }
                        baseMax = 1.0f32;
                        altMax = 1.0f32;
                        let mut j_0: u32 = 0 as u32;
                        while j_0 < height {
                            let mut i_0: u32 = 0 as u32;
                            while i_0 < width {
                                let mut baseRGBA: [f32; 4] = [0.; 4];
                                avifGetRGBAPixel(
                                    baseRgbImage,
                                    i_0,
                                    j_0,
                                    &mut baseRGBInfo,
                                    baseRGBA.as_mut_ptr(),
                                );
                                let mut altRGBA: [f32; 4] = [0.; 4];
                                avifGetRGBAPixel(
                                    altRgbImage,
                                    i_0,
                                    j_0,
                                    &mut altRGBInfo,
                                    altRGBA.as_mut_ptr(),
                                );
                                let mut c_3: i32 = 0 as i32;
                                while c_3 < 3 as i32 {
                                    baseRGBA[c_3 as usize] = baseGammaToLinear
                                        .expect(
                                            "non-null function pointer",
                                        )(baseRGBA[c_3 as usize]);
                                    altRGBA[c_3 as usize] = altGammaToLinear
                                        .expect("non-null function pointer")(altRGBA[c_3 as usize]);
                                    c_3 += 1;
                                }
                                if colorSpacesDiffer != 0 {
                                    if (*gainMap).useBaseColorSpace != 0 {
                                        avifLinearRGBConvertColorSpace(
                                            altRGBA.as_mut_ptr(),
                                            rgbConversionCoeffs.as_mut_ptr(),
                                        );
                                    } else {
                                        avifLinearRGBConvertColorSpace(
                                            baseRGBA.as_mut_ptr(),
                                            rgbConversionCoeffs.as_mut_ptr(),
                                        );
                                    }
                                }
                                let mut c_4: i32 = 0 as i32;
                                while c_4 < numGainMapChannels {
                                    let mut base: f32 = baseRGBA[c_4 as usize];
                                    let mut alt: f32 = altRGBA[c_4 as usize];
                                    if singleChannel != 0 {
                                        base = yCoeffs[0 as i32 as usize]
                                            * baseRGBA[0 as i32 as usize]
                                            + yCoeffs[1 as i32 as usize]
                                                * baseRGBA[1 as i32 as usize]
                                            + yCoeffs[2 as i32 as usize]
                                                * baseRGBA[2 as i32 as usize];
                                        alt = yCoeffs[0 as i32 as usize]
                                            * altRGBA[0 as i32 as usize]
                                            + yCoeffs[1 as i32 as usize]
                                                * altRGBA[1 as i32 as usize]
                                            + yCoeffs[2 as i32 as usize]
                                                * altRGBA[2 as i32 as usize];
                                    }
                                    if base > baseMax {
                                        baseMax = base;
                                    }
                                    if alt > altMax {
                                        altMax = alt;
                                    }
                                    let ratio: f32 = (alt
                                        + alternateOffset[c_4 as usize])
                                        / (base + baseOffset[c_4 as usize]);
                                    let ratioLog2: f32 = log2f(
                                        if ratio > kEpsilon { ratio } else { kEpsilon },
                                    ) as f32;
                                    *(gainMapF[c_4 as usize])
                                        .offset(
                                            (j_0 as usize)
                                                .wrapping_mul(width as usize)
                                                .wrapping_add(i_0 as usize) as isize,
                                        ) = ratioLog2;
                                    c_4 += 1;
                                }
                                i_0 = i_0.wrapping_add(1);
                            }
                            j_0 = j_0.wrapping_add(1);
                        }
                        baseHeadroom = log2f(
                            if baseMax > kEpsilon { baseMax } else { kEpsilon },
                        ) as f64;
                        alternateHeadroom = log2f(
                            if altMax > kEpsilon { altMax } else { kEpsilon },
                        ) as f64;
                        if avifDoubleToUnsignedFraction(
                            baseHeadroom,
                            &mut (*gainMap).baseHdrHeadroom,
                        ) == 0
                            || avifDoubleToUnsignedFraction(
                                alternateHeadroom,
                                &mut (*gainMap).alternateHdrHeadroom,
                            ) == 0
                        {
                            res = AVIF_RESULT_INVALID_ARGUMENT;
                        } else {
                            if alternateHeadroom < baseHeadroom {
                                let mut c_5: i32 = 0 as i32;
                                while c_5 < numGainMapChannels {
                                    let mut j_1: u32 = 0 as u32;
                                    while j_1 < height {
                                        let mut i_1: u32 = 0 as u32;
                                        while i_1 < width {
                                            *(gainMapF[c_5 as usize])
                                                .offset(
                                                    (j_1 as usize)
                                                        .wrapping_mul(width as usize)
                                                        .wrapping_add(i_1 as usize) as isize,
                                                ) *= -1.0f32;
                                            i_1 = i_1.wrapping_add(1);
                                        }
                                        j_1 = j_1.wrapping_add(1);
                                    }
                                    c_5 += 1;
                                }
                            }
                            gainMapMinLog2 = [0.0f32, 0.0f32, 0.0f32];
                            gainMapMaxLog2 = [0.0f32, 0.0f32, 0.0f32];
                            let mut c_6: i32 = 0 as i32;
                            loop {
                                if !(c_6 < numGainMapChannels) {
                                    current_block = 6;
                                    break;
                                }
                                res = avifFindMinMaxWithoutOutliers(
                                    gainMapF[c_6 as usize],
                                    numPixels,
                                    &mut *gainMapMinLog2.as_mut_ptr().offset(c_6 as isize),
                                    &mut *gainMapMaxLog2.as_mut_ptr().offset(c_6 as isize),
                                );
                                if res as u32
                                    != AVIF_RESULT_OK as i32 as u32
                                {
                                    current_block = 4;
                                    break;
                                }
                                c_6 += 1;
                            }
                            match current_block {
                                4 => {}
                                _ => {
                                    let mut c_7: i32 = 0 as i32;
                                    loop {
                                        if !(c_7 < 3 as i32) {
                                            current_block = 7;
                                            break;
                                        }
                                        if avifDoubleToSignedFraction(
                                            gainMapMinLog2[(if singleChannel != 0 {
                                                0 as i32
                                            } else {
                                                c_7
                                            }) as usize] as f64,
                                            &mut *((*gainMap).gainMapMin)
                                                .as_mut_ptr()
                                                .offset(c_7 as isize),
                                        ) == 0
                                            || avifDoubleToSignedFraction(
                                                gainMapMaxLog2[(if singleChannel != 0 {
                                                    0 as i32
                                                } else {
                                                    c_7
                                                }) as usize] as f64,
                                                &mut *((*gainMap).gainMapMax)
                                                    .as_mut_ptr()
                                                    .offset(c_7 as isize),
                                            ) == 0
                                            || avifDoubleToSignedFraction(
                                                alternateOffset[c_7 as usize] as f64,
                                                &mut *((*gainMap).alternateOffset)
                                                    .as_mut_ptr()
                                                    .offset(c_7 as isize),
                                            ) == 0
                                            || avifDoubleToSignedFraction(
                                                baseOffset[c_7 as usize] as f64,
                                                &mut *((*gainMap).baseOffset)
                                                    .as_mut_ptr()
                                                    .offset(c_7 as isize),
                                            ) == 0
                                        {
                                            res = AVIF_RESULT_INVALID_ARGUMENT;
                                            current_block = 4;
                                            break;
                                        } else {
                                            c_7 += 1;
                                        }
                                    }
                                    match current_block {
                                        4 => {}
                                        _ => {
                                            let mut c_8: i32 = 0 as i32;
                                            while c_8 < numGainMapChannels {
                                                let range: f32 = if gainMapMaxLog2[c_8
                                                    as usize] - gainMapMinLog2[c_8 as usize] > 0.0f32
                                                {
                                                    gainMapMaxLog2[c_8 as usize] - gainMapMinLog2[c_8 as usize]
                                                } else {
                                                    0.0f32
                                                };
                                                if range == 0.0f32 {
                                                    let mut j_2: u32 = 0 as u32;
                                                    while j_2 < height {
                                                        let mut i_2: u32 = 0 as u32;
                                                        while i_2 < width {
                                                            *(gainMapF[c_8 as usize])
                                                                .offset(
                                                                    (j_2 as usize)
                                                                        .wrapping_mul(width as usize)
                                                                        .wrapping_add(i_2 as usize) as isize,
                                                                ) = 0.0f32;
                                                            i_2 = i_2.wrapping_add(1);
                                                        }
                                                        j_2 = j_2.wrapping_add(1);
                                                    }
                                                } else {
                                                    let gainMapGamma: f32 = avifUnsignedFractionToFloat(
                                                        (*gainMap).gainMapGamma[c_8 as usize],
                                                    ) as f32;
                                                    let mut j_3: u32 = 0 as u32;
                                                    while j_3 < height {
                                                        let mut i_3: u32 = 0 as u32;
                                                        while i_3 < width {
                                                            let mut v: f32 = *(gainMapF[c_8 as usize])
                                                                .offset(
                                                                    (j_3 as usize)
                                                                        .wrapping_mul(width as usize)
                                                                        .wrapping_add(i_3 as usize) as isize,
                                                                );
                                                            v = if v < gainMapMinLog2[c_8 as usize] {
                                                                gainMapMinLog2[c_8 as usize]
                                                            } else if gainMapMaxLog2[c_8 as usize] < v {
                                                                gainMapMaxLog2[c_8 as usize]
                                                            } else {
                                                                v
                                                            };
                                                            v = powf(
                                                                (v - gainMapMinLog2[c_8 as usize]) / range,
                                                                gainMapGamma,
                                                            );
                                                            *(gainMapF[c_8 as usize])
                                                                .offset(
                                                                    (j_3 as usize)
                                                                        .wrapping_mul(width as usize)
                                                                        .wrapping_add(i_3 as usize) as isize,
                                                                ) = avifNanSafeClamp(v);
                                                            i_3 = i_3.wrapping_add(1);
                                                        }
                                                        j_3 = j_3.wrapping_add(1);
                                                    }
                                                }
                                                c_8 += 1;
                                            }
                                            requestedWidth = (*gainMapImage).width;
                                            requestedHeight = (*gainMapImage).height;
                                            (*gainMapImage).width = width;
                                            (*gainMapImage).height = height;
                                            avifImageFreePlanes(
                                                gainMapImage,
                                                AVIF_PLANES_ALL as i32 as avifPlanesFlags,
                                            );
                                            avifRGBImageSetDefaults(&mut gainMapRGB, gainMapImage);
                                            res = avifRGBImageAllocatePixels(&mut gainMapRGB);
                                            if !(res as u32
                                                != AVIF_RESULT_OK as i32 as u32)
                                            {
                                                gainMapRGBInfo = avifRGBColorSpaceInfo {
                                                    channelBytes: 0,
                                                    pixelBytes: 0,
                                                    offsetBytesR: 0,
                                                    offsetBytesG: 0,
                                                    offsetBytesB: 0,
                                                    offsetBytesA: 0,
                                                    offsetBytesGray: 0,
                                                    maxChannel: 0,
                                                    maxChannelF: 0.,
                                                };
                                                if avifGetRGBColorSpaceInfo(
                                                    &mut gainMapRGB,
                                                    &mut gainMapRGBInfo,
                                                ) == 0
                                                {
                                                    avifDiagnosticsPrintf(
                                                        diag,
                                                        b"Unsupported RGB color space\0" as *const u8
                                                            as *const core::ffi::c_char,
                                                    );
                                                    res = AVIF_RESULT_NOT_IMPLEMENTED;
                                                } else {
                                                    let mut j_4: u32 = 0 as u32;
                                                    while j_4 < height {
                                                        let mut i_4: u32 = 0 as u32;
                                                        while i_4 < width {
                                                            let offset: usize = (j_4 as usize)
                                                                .wrapping_mul(width as usize)
                                                                .wrapping_add(i_4 as usize);
                                                            let r: f32 = *(gainMapF[0 as i32
                                                                as usize])
                                                                .offset(offset as isize);
                                                            let g: f32 = if singleChannel != 0 {
                                                                r
                                                            } else {
                                                                *(gainMapF[1 as i32 as usize])
                                                                    .offset(offset as isize)
                                                            };
                                                            let b: f32 = if singleChannel != 0 {
                                                                r
                                                            } else {
                                                                *(gainMapF[2 as i32 as usize])
                                                                    .offset(offset as isize)
                                                            };
                                                            let rgbaPixel: [f32; 4] = [r, g, b, 1.0f32];
                                                            avifSetRGBAPixel(
                                                                &mut gainMapRGB,
                                                                i_4,
                                                                j_4,
                                                                &mut gainMapRGBInfo,
                                                                rgbaPixel.as_ptr(),
                                                            );
                                                            i_4 = i_4.wrapping_add(1);
                                                        }
                                                        j_4 = j_4.wrapping_add(1);
                                                    }
                                                    res = avifImageRGBToYUV(gainMapImage, &mut gainMapRGB);
                                                    if !(res as u32
                                                        != AVIF_RESULT_OK as i32 as u32)
                                                    {
                                                        if requestedWidth != (*gainMapImage).width
                                                            || requestedHeight != (*gainMapImage).height
                                                        {
                                                            res = avifImageScale(
                                                                (*gainMap).image as *mut avifImage,
                                                                requestedWidth,
                                                                requestedHeight,
                                                                diag,
                                                            );
                                                            res as u32
                                                                != AVIF_RESULT_OK as i32 as u32;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let mut c_9: i32 = 0 as i32;
    while c_9 < 3 as i32 {
        avifFree(gainMapF[c_9 as usize] as *mut core::ffi::c_void);
        c_9 += 1;
    }
    avifRGBImageFreePixels(&mut gainMapRGB);
    if res as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        avifImageFreePlanes(
            gainMapImage,
            AVIF_PLANES_ALL as i32 as avifPlanesFlags,
        );
    }
    return res;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageComputeGainMap")]
pub unsafe extern "C" fn avifImageComputeGainMap(
    mut baseImage: *const avifImage,
    mut altImage: *const avifImage,
    mut gainMap: *mut avifGainMap,
    mut diag: *mut avifDiagnostics,
) -> avifResult {
    avifDiagnosticsClearError(diag);
    if baseImage.is_null() || altImage.is_null() || gainMap.is_null() {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*baseImage).icc.size > 0 as usize || (*altImage).icc.size > 0 as usize {
        avifDiagnosticsPrintf(
            diag,
            b"Computing gain maps for images with ICC profiles is not supported\0"
                as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if (*baseImage).width != (*altImage).width
        || (*baseImage).height != (*altImage).height
    {
        avifDiagnosticsPrintf(
            diag,
            b"Image dimensions don't match, got %dx%d and %dx%d\0" as *const u8
                as *const core::ffi::c_char,
            (*baseImage).width,
            (*baseImage).height,
            (*altImage).width,
            (*altImage).height,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let mut res: avifResult = AVIF_RESULT_OK;
    let mut baseImageRgb: avifRGBImage = avifRGBImage {
        width: 0,
        height: 0,
        depth: 0,
        format: AVIF_RGB_FORMAT_RGB,
        chromaUpsampling: AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
        chromaDownsampling: AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        avoidLibYUV: 0,
        ignoreAlpha: 0,
        alphaPremultiplied: 0,
        isFloat: 0,
        maxThreads: 0,
        pixels: 0 as *mut u8,
        rowBytes: 0,
    };
    avifRGBImageSetDefaults(&mut baseImageRgb, baseImage);
    let mut altImageRgb: avifRGBImage = avifRGBImage {
        width: 0,
        height: 0,
        depth: 0,
        format: AVIF_RGB_FORMAT_RGB,
        chromaUpsampling: AVIF_CHROMA_UPSAMPLING_AUTOMATIC,
        chromaDownsampling: AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC,
        avoidLibYUV: 0,
        ignoreAlpha: 0,
        alphaPremultiplied: 0,
        isFloat: 0,
        maxThreads: 0,
        pixels: 0 as *mut u8,
        rowBytes: 0,
    };
    avifRGBImageSetDefaults(&mut altImageRgb, altImage);
    let result__: avifResult = avifRGBImageAllocatePixels(&mut baseImageRgb)
        as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    res = avifImageYUVToRGB(baseImage, &mut baseImageRgb);
    if !(res as u32
        != AVIF_RESULT_OK as i32 as u32)
    {
        res = avifRGBImageAllocatePixels(&mut altImageRgb);
        if !(res as u32
            != AVIF_RESULT_OK as i32 as u32)
        {
            res = avifImageYUVToRGB(altImage, &mut altImageRgb);
            if !(res as u32
                != AVIF_RESULT_OK as i32 as u32)
            {
                res = avifRGBImageComputeGainMap(
                    &mut baseImageRgb,
                    (*baseImage).colorPrimaries,
                    (*baseImage).transferCharacteristics,
                    &mut altImageRgb,
                    (*altImage).colorPrimaries,
                    (*altImage).transferCharacteristics,
                    gainMap,
                    diag,
                );
                if !(res as u32
                    != AVIF_RESULT_OK as i32 as u32)
                {
                    let result___0: avifResult = avifRWDataSet(
                        &mut (*gainMap).altICC,
                        (*altImage).icc.data,
                        (*altImage).icc.size,
                    ) as avifResult;
                    if result___0 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___0;
                    }
                    (*gainMap).altColorPrimaries = (*altImage).colorPrimaries;
                    (*gainMap).altTransferCharacteristics = (*altImage)
                        .transferCharacteristics;
                    (*gainMap).altMatrixCoefficients = (*altImage).matrixCoefficients;
                    (*gainMap).altDepth = (*altImage).depth;
                    (*gainMap).altPlaneCount = (if (*altImage).yuvFormat
                        as u32
                        == AVIF_PIXEL_FORMAT_YUV400 as i32
                            as u32
                    {
                        1 as i32
                    } else {
                        3 as i32
                    }) as u32;
                    (*gainMap).altCLLI = (*altImage).clli;
                }
            }
        }
    }
    avifRGBImageFreePixels(&mut baseImageRgb);
    avifRGBImageFreePixels(&mut altImageRgb);
    return res;
}
