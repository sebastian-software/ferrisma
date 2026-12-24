// Copyright 2022 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/reformat_libsharpyuv.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_SharpYuvOptionsInitInternal")]
    fn SharpYuvOptionsInitInternal(
        _: *const SharpYuvConversionMatrix,
        _: *mut SharpYuvOptions,
        _: i32,
    ) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_SharpYuvConvertWithOptions")]
    fn SharpYuvConvertWithOptions(
        r_ptr: *const core::ffi::c_void,
        g_ptr: *const core::ffi::c_void,
        b_ptr: *const core::ffi::c_void,
        rgb_step: i32,
        rgb_stride: i32,
        rgb_bit_depth: i32,
        y_ptr: *mut core::ffi::c_void,
        y_stride: i32,
        u_ptr: *mut core::ffi::c_void,
        u_stride: i32,
        v_ptr: *mut core::ffi::c_void,
        v_stride: i32,
        yuv_bit_depth: i32,
        width: i32,
        height: i32,
        options: *const SharpYuvOptions,
    ) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_SharpYuvComputeConversionMatrix")]
    fn SharpYuvComputeConversionMatrix(
        yuv_color_space: *const SharpYuvColorSpace,
        matrix: *mut SharpYuvConversionMatrix,
    );
}
pub type avifBool = i32;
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
pub const AVIF_TRANSFER_CHARACTERISTICS_HLG: avifTransferCharacteristics = 18;
pub const AVIF_TRANSFER_CHARACTERISTICS_SMPTE428: avifTransferCharacteristics = 17;
pub const AVIF_TRANSFER_CHARACTERISTICS_SMPTE2084: avifTransferCharacteristics = 16;
pub const AVIF_TRANSFER_CHARACTERISTICS_PQ: avifTransferCharacteristics = 16;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT2020_12BIT: avifTransferCharacteristics = 15;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT2020_10BIT: avifTransferCharacteristics = 14;
pub const AVIF_TRANSFER_CHARACTERISTICS_SRGB: avifTransferCharacteristics = 13;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT1361: avifTransferCharacteristics = 12;
pub const AVIF_TRANSFER_CHARACTERISTICS_IEC61966: avifTransferCharacteristics = 11;
pub const AVIF_TRANSFER_CHARACTERISTICS_LOG100_SQRT10: avifTransferCharacteristics = 10;
pub const AVIF_TRANSFER_CHARACTERISTICS_LOG100: avifTransferCharacteristics = 9;
pub const AVIF_TRANSFER_CHARACTERISTICS_LINEAR: avifTransferCharacteristics = 8;
pub const AVIF_TRANSFER_CHARACTERISTICS_SMPTE240: avifTransferCharacteristics = 7;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT601: avifTransferCharacteristics = 6;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT470BG: avifTransferCharacteristics = 5;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT470M: avifTransferCharacteristics = 4;
pub const AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED: avifTransferCharacteristics = 2;
pub const AVIF_TRANSFER_CHARACTERISTICS_BT709: avifTransferCharacteristics = 1;
pub const AVIF_TRANSFER_CHARACTERISTICS_UNKNOWN: avifTransferCharacteristics = 0;
pub type avifTransferCharacteristics = u16;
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
pub type avifReformatMode = u32;
pub const AVIF_REFORMAT_MODE_YCGCO_RO: avifReformatMode = 4;
pub const AVIF_REFORMAT_MODE_YCGCO_RE: avifReformatMode = 3;
pub const AVIF_REFORMAT_MODE_YCGCO: avifReformatMode = 2;
pub const AVIF_REFORMAT_MODE_IDENTITY: avifReformatMode = 1;
pub const AVIF_REFORMAT_MODE_YUV_COEFFICIENTS: avifReformatMode = 0;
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
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SharpYuvOptions {
    pub yuv_matrix: *const SharpYuvConversionMatrix,
    pub transfer_type: SharpYuvTransferFunctionType,
}
pub type SharpYuvTransferFunctionType = u32;
pub const kSharpYuvTransferFunctionNum: SharpYuvTransferFunctionType = 19;
pub const kSharpYuvTransferFunctionHlg: SharpYuvTransferFunctionType = 18;
pub const kSharpYuvTransferFunctionSmpte428: SharpYuvTransferFunctionType = 17;
pub const kSharpYuvTransferFunctionSmpte2084: SharpYuvTransferFunctionType = 16;
pub const kSharpYuvTransferFunctionBt2020_12Bit: SharpYuvTransferFunctionType = 15;
pub const kSharpYuvTransferFunctionBt2020_10Bit: SharpYuvTransferFunctionType = 14;
pub const kSharpYuvTransferFunctionSrgb: SharpYuvTransferFunctionType = 13;
pub const kSharpYuvTransferFunctionBt1361: SharpYuvTransferFunctionType = 12;
pub const kSharpYuvTransferFunctionIec61966: SharpYuvTransferFunctionType = 11;
pub const kSharpYuvTransferFunctionLog100_Sqrt10: SharpYuvTransferFunctionType = 10;
pub const kSharpYuvTransferFunctionLog100: SharpYuvTransferFunctionType = 9;
pub const kSharpYuvTransferFunctionLinear: SharpYuvTransferFunctionType = 8;
pub const kSharpYuvTransferFunctionSmpte240: SharpYuvTransferFunctionType = 7;
pub const kSharpYuvTransferFunctionBt601: SharpYuvTransferFunctionType = 6;
pub const kSharpYuvTransferFunctionBt470Bg: SharpYuvTransferFunctionType = 5;
pub const kSharpYuvTransferFunctionBt470M: SharpYuvTransferFunctionType = 4;
pub const kSharpYuvTransferFunctionBt709: SharpYuvTransferFunctionType = 1;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SharpYuvConversionMatrix {
    pub rgb_to_y: [i32; 4],
    pub rgb_to_u: [i32; 4],
    pub rgb_to_v: [i32; 4],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct SharpYuvColorSpace {
    pub kr: f32,
    pub kb: f32,
    pub bit_depth: i32,
    pub range: SharpYuvRange,
}
pub type SharpYuvRange = u32;
pub const kSharpYuvRangeLimited: SharpYuvRange = 1;
pub const kSharpYuvRangeFull: SharpYuvRange = 0;
pub const SHARPYUV_VERSION: i32 = (0 as i32)
    << 24 as i32 | (4 as i32) << 16 as i32
    | 2 as i32;
#[inline]
unsafe extern "C" fn SharpYuvOptionsInit(
    mut yuv_matrix: *const SharpYuvConversionMatrix,
    mut options: *mut SharpYuvOptions,
) -> i32 {
    return SharpYuvOptionsInitInternal(yuv_matrix, options, SHARPYUV_VERSION);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageRGBToYUVLibSharpYUV")]
pub unsafe extern "C" fn avifImageRGBToYUVLibSharpYUV(
    mut image: *mut avifImage,
    mut rgb: *const avifRGBImage,
    mut state: *const avifReformatState,
) -> avifResult {
    if (*rgb).width > INT_MAX as u32 || (*rgb).height > INT_MAX as u32
        || (*rgb).rowBytes > INT_MAX as u32
        || (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize]
            > INT_MAX as u32
    {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let colorSpace: SharpYuvColorSpace = {
        let mut init = SharpYuvColorSpace {
            kr: (*state).yuv.kr,
            kb: (*state).yuv.kb,
            bit_depth: (*image).depth as i32,
            range: (if (*state).yuv.range as u32
                == AVIF_RANGE_LIMITED as i32 as u32
            {
                kSharpYuvRangeLimited as i32
            } else {
                kSharpYuvRangeFull as i32
            }) as SharpYuvRange,
        };
        init
    };
    let mut matrix: SharpYuvConversionMatrix = SharpYuvConversionMatrix {
        rgb_to_y: [0; 4],
        rgb_to_u: [0; 4],
        rgb_to_v: [0; 4],
    };
    SharpYuvComputeConversionMatrix(&colorSpace, &mut matrix);
    let mut options: SharpYuvOptions = SharpYuvOptions {
        yuv_matrix: 0 as *const SharpYuvConversionMatrix,
        transfer_type: 0 as SharpYuvTransferFunctionType,
    };
    SharpYuvOptionsInit(&mut matrix, &mut options);
    if (*image).transferCharacteristics as i32
        != AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED as i32
    {
        options.transfer_type = (*image).transferCharacteristics
            as SharpYuvTransferFunctionType;
    }
    let sharpyuvRes: i32 = SharpYuvConvertWithOptions(
        &mut *((*rgb).pixels).offset((*state).rgb.offsetBytesR as isize) as *mut u8
            as *const core::ffi::c_void,
        &mut *((*rgb).pixels).offset((*state).rgb.offsetBytesG as isize) as *mut u8
            as *const core::ffi::c_void,
        &mut *((*rgb).pixels).offset((*state).rgb.offsetBytesB as isize) as *mut u8
            as *const core::ffi::c_void,
        (*state).rgb.pixelBytes as i32,
        (*rgb).rowBytes as i32,
        (*rgb).depth as i32,
        (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize]
            as *mut core::ffi::c_void,
        (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize]
            as i32,
        (*image).yuvPlanes[AVIF_CHAN_U as i32 as usize]
            as *mut core::ffi::c_void,
        (*image).yuvRowBytes[AVIF_CHAN_U as i32 as usize]
            as i32,
        (*image).yuvPlanes[AVIF_CHAN_V as i32 as usize]
            as *mut core::ffi::c_void,
        (*image).yuvRowBytes[AVIF_CHAN_V as i32 as usize]
            as i32,
        (*image).depth as i32,
        (*rgb).width as i32,
        (*rgb).height as i32,
        &mut options,
    ) as i32;
    if sharpyuvRes == 0 {
        return AVIF_RESULT_REFORMAT_FAILED;
    }
    return AVIF_RESULT_OK;
}
pub const __INT_MAX__: i32 = 2147483647 as i32;
pub const INT_MAX: i32 = __INT_MAX__;
