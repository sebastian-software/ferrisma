// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/codec_aom.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifFree")]
    fn avifFree(p: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifResultToString")]
    fn avifResultToString(result: avifResult) -> *const core::ffi::c_char;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifGetPixelFormatInfo")]
    fn avifGetPixelFormatInfo(format: avifPixelFormat, info: *mut avifPixelFormatInfo);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageFreePlanes")]
    fn avifImageFreePlanes(image: *mut avifImage, planes: avifPlanesFlags);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImagePlaneWidth")]
    fn avifImagePlaneWidth(
        image: *const avifImage,
        channel: i32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImagePlaneHeight")]
    fn avifImagePlaneHeight(
        image: *const avifImage,
        channel: i32,
    ) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCalloc")]
    fn avifCalloc(count: usize, size: usize) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifFractionSimplify")]
    fn avifFractionSimplify(f: *mut avifFraction);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCodecEncodeOutputAddSample")]
    fn avifCodecEncodeOutputAddSample(
        encodeOutput: *mut avifCodecEncodeOutput,
        data: *const u8,
        len: usize,
        sync: avifBool,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifDiagnosticsPrintf")]
    fn avifDiagnosticsPrintf(
        diag: *mut avifDiagnostics,
        format: *const core::ffi::c_char,
        ...
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_img_alloc")]
    fn aom_img_alloc(
        img: *mut aom_image_t,
        fmt: aom_img_fmt_t,
        d_w: u32,
        d_h: u32,
        align: u32,
    ) -> *mut aom_image_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_img_free")]
    fn aom_img_free(img: *mut aom_image_t);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_version")]
    fn aom_codec_version() -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_version_str")]
    fn aom_codec_version_str() -> *const core::ffi::c_char;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_err_to_string")]
    fn aom_codec_err_to_string(err: aom_codec_err_t) -> *const core::ffi::c_char;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_error")]
    fn aom_codec_error(ctx: *const aom_codec_ctx_t) -> *const core::ffi::c_char;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_error_detail")]
    fn aom_codec_error_detail(ctx: *const aom_codec_ctx_t) -> *const core::ffi::c_char;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_destroy")]
    fn aom_codec_destroy(ctx: *mut aom_codec_ctx_t) -> aom_codec_err_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_control")]
    fn aom_codec_control(
        ctx: *mut aom_codec_ctx_t,
        ctrl_id: i32,
        ...
    ) -> aom_codec_err_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_set_option")]
    fn aom_codec_set_option(
        ctx: *mut aom_codec_ctx_t,
        name: *const core::ffi::c_char,
        value: *const core::ffi::c_char,
    ) -> aom_codec_err_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_enc_init_ver")]
    fn aom_codec_enc_init_ver(
        ctx: *mut aom_codec_ctx_t,
        iface: *const aom_codec_iface_t,
        cfg: *const aom_codec_enc_cfg_t,
        flags: aom_codec_flags_t,
        ver: i32,
    ) -> aom_codec_err_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_enc_config_default")]
    fn aom_codec_enc_config_default(
        iface: *const aom_codec_iface_t,
        cfg: *mut aom_codec_enc_cfg_t,
        usage: u32,
    ) -> aom_codec_err_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_enc_config_set")]
    fn aom_codec_enc_config_set(
        ctx: *mut aom_codec_ctx_t,
        cfg: *const aom_codec_enc_cfg_t,
    ) -> aom_codec_err_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_encode")]
    fn aom_codec_encode(
        ctx: *mut aom_codec_ctx_t,
        img: *const aom_image_t,
        pts: aom_codec_pts_t,
        duration: core::ffi::c_ulong,
        flags: aom_enc_frame_flags_t,
    ) -> aom_codec_err_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_get_cx_data")]
    fn aom_codec_get_cx_data(
        ctx: *mut aom_codec_ctx_t,
        iter: *mut aom_codec_iter_t,
    ) -> *const aom_codec_cx_pkt_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_av1_cx")]
    fn aom_codec_av1_cx() -> *const aom_codec_iface_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_dec_init_ver")]
    fn aom_codec_dec_init_ver(
        ctx: *mut aom_codec_ctx_t,
        iface: *const aom_codec_iface_t,
        cfg: *const aom_codec_dec_cfg_t,
        flags: aom_codec_flags_t,
        ver: i32,
    ) -> aom_codec_err_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_decode")]
    fn aom_codec_decode(
        ctx: *mut aom_codec_ctx_t,
        data: *const u8,
        data_sz: usize,
        user_priv: *mut core::ffi::c_void,
    ) -> aom_codec_err_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_get_frame")]
    fn aom_codec_get_frame(
        ctx: *mut aom_codec_ctx_t,
        iter: *mut aom_codec_iter_t,
    ) -> *mut aom_image_t;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_aom_codec_av1_dx")]
    fn aom_codec_av1_dx() -> *const aom_codec_iface_t;
    fn strtol(
        __str: *const core::ffi::c_char,
        __endptr: *mut *mut core::ffi::c_char,
        __base: i32,
    ) -> core::ffi::c_long;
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
    fn strcmp(
        __s1: *const core::ffi::c_char,
        __s2: *const core::ffi::c_char,
    ) -> i32;
    fn strncmp(
        __s1: *const core::ffi::c_char,
        __s2: *const core::ffi::c_char,
        __n: usize,
    ) -> i32;
}
#[repr(C)]
pub struct avifEncoderData([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
#[repr(C)]
pub struct aom_codec_priv([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
#[repr(C)]
pub struct aom_codec_iface([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
#[repr(C)]
pub struct aom_metadata_array([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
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
pub struct avifDiagnostics {
    pub error: [core::ffi::c_char; 256],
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
pub type avifSampleTransformRecipe = u32;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B: avifSampleTransformRecipe = 3;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B: avifSampleTransformRecipe = 2;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B: avifSampleTransformRecipe = 1;
pub const AVIF_SAMPLE_TRANSFORM_NONE: avifSampleTransformRecipe = 0;
pub type avifCodecChoice = u32;
pub const AVIF_CODEC_CHOICE_AVM: avifCodecChoice = 6;
pub const AVIF_CODEC_CHOICE_SVT: avifCodecChoice = 5;
pub const AVIF_CODEC_CHOICE_RAV1E: avifCodecChoice = 4;
pub const AVIF_CODEC_CHOICE_LIBGAV1: avifCodecChoice = 3;
pub const AVIF_CODEC_CHOICE_DAV1D: avifCodecChoice = 2;
pub const AVIF_CODEC_CHOICE_AOM: avifCodecChoice = 1;
pub const AVIF_CODEC_CHOICE_AUTO: avifCodecChoice = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifIOStats {
    pub colorOBUSize: usize,
    pub alphaOBUSize: usize,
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
pub struct avifCodecSpecificOption {
    pub key: *mut core::ffi::c_char,
    pub value: *mut core::ffi::c_char,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifScalingMode {
    pub horizontal: avifFraction,
    pub vertical: avifFraction,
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
pub type avifAddImageFlag = u32;
pub const AVIF_ADD_IMAGE_FLAG_SINGLE: avifAddImageFlag = 2;
pub const AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME: avifAddImageFlag = 1;
pub const AVIF_ADD_IMAGE_FLAG_NONE: avifAddImageFlag = 0;
pub type avifAddImageFlags = u32;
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
pub struct avifCodecEncodeOutput {
    pub samples: avifEncodeSampleArray,
}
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
pub type avifCodecDestroyInternalFunc = Option<
    unsafe extern "C" fn(*mut avifCodec) -> (),
>;
pub type avifCodecEncodeFinishFunc = Option<
    unsafe extern "C" fn(*mut avifCodec, *mut avifCodecEncodeOutput) -> avifBool,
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
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifCodecInternal {
    pub decoderInitialized: avifBool,
    pub decoder: aom_codec_ctx_t,
    pub iter: aom_codec_iter_t,
    pub image: *mut aom_image_t,
    pub encoderInitialized: avifBool,
    pub encoder: aom_codec_ctx_t,
    pub cfg: aom_codec_enc_cfg,
    pub formatInfo: avifPixelFormatInfo,
    pub aomFormat: aom_img_fmt_t,
    pub currentLayer: u32,
    pub qualityFirstLayer: i32,
    pub previousFrameUsedTuneIq: avifBool,
}
pub type aom_img_fmt_t = aom_img_fmt;
pub type aom_img_fmt = u32;
pub const AOM_IMG_FMT_I44416: aom_img_fmt = 2310;
pub const AOM_IMG_FMT_I42216: aom_img_fmt = 2309;
pub const AOM_IMG_FMT_YV1216: aom_img_fmt = 2817;
pub const AOM_IMG_FMT_I42016: aom_img_fmt = 2306;
pub const AOM_IMG_FMT_NV12: aom_img_fmt = 263;
pub const AOM_IMG_FMT_I444: aom_img_fmt = 262;
pub const AOM_IMG_FMT_I422: aom_img_fmt = 261;
pub const AOM_IMG_FMT_AOMI420: aom_img_fmt = 260;
pub const AOM_IMG_FMT_AOMYV12: aom_img_fmt = 771;
pub const AOM_IMG_FMT_I420: aom_img_fmt = 258;
pub const AOM_IMG_FMT_YV12: aom_img_fmt = 769;
pub const AOM_IMG_FMT_NONE: aom_img_fmt = 0;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_enc_cfg {
    pub g_usage: u32,
    pub g_threads: u32,
    pub g_profile: u32,
    pub g_w: u32,
    pub g_h: u32,
    pub g_limit: u32,
    pub g_forced_max_frame_width: u32,
    pub g_forced_max_frame_height: u32,
    pub g_bit_depth: aom_bit_depth_t,
    pub g_input_bit_depth: u32,
    pub g_timebase: aom_rational,
    pub g_error_resilient: aom_codec_er_flags_t,
    pub g_pass: aom_enc_pass,
    pub g_lag_in_frames: u32,
    pub rc_dropframe_thresh: u32,
    pub rc_resize_mode: u32,
    pub rc_resize_denominator: u32,
    pub rc_resize_kf_denominator: u32,
    pub rc_superres_mode: aom_superres_mode,
    pub rc_superres_denominator: u32,
    pub rc_superres_kf_denominator: u32,
    pub rc_superres_qthresh: u32,
    pub rc_superres_kf_qthresh: u32,
    pub rc_end_usage: aom_rc_mode,
    pub rc_twopass_stats_in: aom_fixed_buf_t,
    pub rc_firstpass_mb_stats_in: aom_fixed_buf_t,
    pub rc_target_bitrate: u32,
    pub rc_min_quantizer: u32,
    pub rc_max_quantizer: u32,
    pub rc_undershoot_pct: u32,
    pub rc_overshoot_pct: u32,
    pub rc_buf_sz: u32,
    pub rc_buf_initial_sz: u32,
    pub rc_buf_optimal_sz: u32,
    pub rc_2pass_vbr_bias_pct: u32,
    pub rc_2pass_vbr_minsection_pct: u32,
    pub rc_2pass_vbr_maxsection_pct: u32,
    pub fwd_kf_enabled: i32,
    pub kf_mode: aom_kf_mode,
    pub kf_min_dist: u32,
    pub kf_max_dist: u32,
    pub sframe_dist: u32,
    pub sframe_mode: u32,
    pub large_scale_tile: u32,
    pub monochrome: u32,
    pub full_still_picture_hdr: u32,
    pub save_as_annexb: u32,
    pub tile_width_count: i32,
    pub tile_height_count: i32,
    pub tile_widths: [i32; 64],
    pub tile_heights: [i32; 64],
    pub use_fixed_qp_offsets: u32,
    pub fixed_qp_offsets: [i32; 5],
    pub encoder_cfg: cfg_options_t,
}
pub type cfg_options_t = cfg_options;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct cfg_options {
    pub init_by_cfg_file: u32,
    pub super_block_size: u32,
    pub max_partition_size: u32,
    pub min_partition_size: u32,
    pub disable_ab_partition_type: u32,
    pub disable_rect_partition_type: u32,
    pub disable_1to4_partition_type: u32,
    pub disable_flip_idtx: u32,
    pub disable_cdef: u32,
    pub disable_lr: u32,
    pub disable_obmc: u32,
    pub disable_warp_motion: u32,
    pub disable_global_motion: u32,
    pub disable_dist_wtd_comp: u32,
    pub disable_diff_wtd_comp: u32,
    pub disable_inter_intra_comp: u32,
    pub disable_masked_comp: u32,
    pub disable_one_sided_comp: u32,
    pub disable_palette: u32,
    pub disable_intrabc: u32,
    pub disable_cfl: u32,
    pub disable_smooth_intra: u32,
    pub disable_filter_intra: u32,
    pub disable_dual_filter: u32,
    pub disable_intra_angle_delta: u32,
    pub disable_intra_edge_filter: u32,
    pub disable_tx_64x64: u32,
    pub disable_smooth_inter_intra: u32,
    pub disable_inter_inter_wedge: u32,
    pub disable_inter_intra_wedge: u32,
    pub disable_paeth_intra: u32,
    pub disable_trellis_quant: u32,
    pub disable_ref_frame_mv: u32,
    pub reduced_reference_set: u32,
    pub reduced_tx_type_set: u32,
}
pub type aom_kf_mode = u32;
pub const AOM_KF_DISABLED: aom_kf_mode = 0;
pub const AOM_KF_AUTO: aom_kf_mode = 1;
pub const AOM_KF_FIXED: aom_kf_mode = 0;
pub type aom_fixed_buf_t = aom_fixed_buf;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_fixed_buf {
    pub buf: *mut core::ffi::c_void,
    pub sz: usize,
}
pub type aom_rc_mode = u32;
pub const AOM_Q: aom_rc_mode = 3;
pub const AOM_CQ: aom_rc_mode = 2;
pub const AOM_CBR: aom_rc_mode = 1;
pub const AOM_VBR: aom_rc_mode = 0;
pub type aom_superres_mode = u32;
pub const AOM_SUPERRES_AUTO: aom_superres_mode = 4;
pub const AOM_SUPERRES_QTHRESH: aom_superres_mode = 3;
pub const AOM_SUPERRES_RANDOM: aom_superres_mode = 2;
pub const AOM_SUPERRES_FIXED: aom_superres_mode = 1;
pub const AOM_SUPERRES_NONE: aom_superres_mode = 0;
pub type aom_enc_pass = u32;
pub const AOM_RC_LAST_PASS: aom_enc_pass = 2;
pub const AOM_RC_THIRD_PASS: aom_enc_pass = 3;
pub const AOM_RC_SECOND_PASS: aom_enc_pass = 2;
pub const AOM_RC_FIRST_PASS: aom_enc_pass = 1;
pub const AOM_RC_ONE_PASS: aom_enc_pass = 0;
pub type aom_codec_er_flags_t = u32;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_rational {
    pub num: i32,
    pub den: i32,
}
pub type aom_bit_depth_t = aom_bit_depth;
pub type aom_bit_depth = u32;
pub const AOM_BITS_12: aom_bit_depth = 12;
pub const AOM_BITS_10: aom_bit_depth = 10;
pub const AOM_BITS_8: aom_bit_depth = 8;
pub type aom_codec_ctx_t = aom_codec_ctx;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_ctx {
    pub name: *const core::ffi::c_char,
    pub iface: *const aom_codec_iface_t,
    pub err: aom_codec_err_t,
    pub err_detail: *const core::ffi::c_char,
    pub init_flags: aom_codec_flags_t,
    pub config: aomCodecConfig,
    pub priv_0: *mut aom_codec_priv_t,
}
pub type aom_codec_priv_t = aom_codec_priv;
#[derive(Copy, Clone)]
#[repr(C)]
pub union aomCodecConfig {
    pub dec: *const aom_codec_dec_cfg,
    pub enc: *const aom_codec_enc_cfg,
    pub raw: *const core::ffi::c_void,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_dec_cfg {
    pub threads: u32,
    pub w: u32,
    pub h: u32,
    pub allow_lowbitdepth: u32,
}
pub type aom_codec_flags_t = core::ffi::c_long;
pub type aom_codec_err_t = u32;
pub const AOM_CODEC_LIST_END: aom_codec_err_t = 9;
pub const AOM_CODEC_INVALID_PARAM: aom_codec_err_t = 8;
pub const AOM_CODEC_CORRUPT_FRAME: aom_codec_err_t = 7;
pub const AOM_CODEC_UNSUP_FEATURE: aom_codec_err_t = 6;
pub const AOM_CODEC_UNSUP_BITSTREAM: aom_codec_err_t = 5;
pub const AOM_CODEC_INCAPABLE: aom_codec_err_t = 4;
pub const AOM_CODEC_ABI_MISMATCH: aom_codec_err_t = 3;
pub const AOM_CODEC_MEM_ERROR: aom_codec_err_t = 2;
pub const AOM_CODEC_ERROR: aom_codec_err_t = 1;
pub const AOM_CODEC_OK: aom_codec_err_t = 0;
pub type aom_codec_iface_t = aom_codec_iface;
pub type aom_image_t = aom_image;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_image {
    pub fmt: aom_img_fmt_t,
    pub cp: aom_color_primaries_t,
    pub tc: aom_transfer_characteristics_t,
    pub mc: aom_matrix_coefficients_t,
    pub monochrome: i32,
    pub csp: aom_chroma_sample_position_t,
    pub range: aom_color_range_t,
    pub w: u32,
    pub h: u32,
    pub bit_depth: u32,
    pub d_w: u32,
    pub d_h: u32,
    pub r_w: u32,
    pub r_h: u32,
    pub x_chroma_shift: u32,
    pub y_chroma_shift: u32,
    pub planes: [*mut u8; 3],
    pub stride: [i32; 3],
    pub sz: usize,
    pub bps: i32,
    pub temporal_id: i32,
    pub spatial_id: i32,
    pub user_priv: *mut core::ffi::c_void,
    pub img_data: *mut u8,
    pub img_data_owner: i32,
    pub self_allocd: i32,
    pub metadata: *mut aom_metadata_array_t,
    pub fb_priv: *mut core::ffi::c_void,
}
pub type aom_metadata_array_t = aom_metadata_array;
pub type aom_color_range_t = aom_color_range;
pub type aom_color_range = u32;
pub const AOM_CR_FULL_RANGE: aom_color_range = 1;
pub const AOM_CR_STUDIO_RANGE: aom_color_range = 0;
pub type aom_chroma_sample_position_t = aom_chroma_sample_position;
pub type aom_chroma_sample_position = u32;
pub const AOM_CSP_RESERVED: aom_chroma_sample_position = 3;
pub const AOM_CSP_COLOCATED: aom_chroma_sample_position = 2;
pub const AOM_CSP_VERTICAL: aom_chroma_sample_position = 1;
pub const AOM_CSP_UNKNOWN: aom_chroma_sample_position = 0;
pub type aom_matrix_coefficients_t = aom_matrix_coefficients;
pub type aom_matrix_coefficients = u32;
pub const AOM_CICP_MC_YCGCO_RO: aom_matrix_coefficients = 17;
pub const AOM_CICP_MC_YCGCO_RE: aom_matrix_coefficients = 16;
pub const AOM_CICP_MC_IPT_C2: aom_matrix_coefficients = 15;
pub const AOM_CICP_MC_RESERVED_15: aom_matrix_coefficients = 15;
pub const AOM_CICP_MC_ICTCP: aom_matrix_coefficients = 14;
pub const AOM_CICP_MC_CHROMAT_CL: aom_matrix_coefficients = 13;
pub const AOM_CICP_MC_CHROMAT_NCL: aom_matrix_coefficients = 12;
pub const AOM_CICP_MC_SMPTE_2085: aom_matrix_coefficients = 11;
pub const AOM_CICP_MC_BT_2020_CL: aom_matrix_coefficients = 10;
pub const AOM_CICP_MC_BT_2020_NCL: aom_matrix_coefficients = 9;
pub const AOM_CICP_MC_SMPTE_YCGCO: aom_matrix_coefficients = 8;
pub const AOM_CICP_MC_SMPTE_240: aom_matrix_coefficients = 7;
pub const AOM_CICP_MC_BT_601: aom_matrix_coefficients = 6;
pub const AOM_CICP_MC_BT_470_B_G: aom_matrix_coefficients = 5;
pub const AOM_CICP_MC_FCC: aom_matrix_coefficients = 4;
pub const AOM_CICP_MC_RESERVED_3: aom_matrix_coefficients = 3;
pub const AOM_CICP_MC_UNSPECIFIED: aom_matrix_coefficients = 2;
pub const AOM_CICP_MC_BT_709: aom_matrix_coefficients = 1;
pub const AOM_CICP_MC_IDENTITY: aom_matrix_coefficients = 0;
pub type aom_transfer_characteristics_t = aom_transfer_characteristics;
pub type aom_transfer_characteristics = u32;
pub const AOM_CICP_TC_RESERVED_19: aom_transfer_characteristics = 19;
pub const AOM_CICP_TC_HLG: aom_transfer_characteristics = 18;
pub const AOM_CICP_TC_SMPTE_428: aom_transfer_characteristics = 17;
pub const AOM_CICP_TC_SMPTE_2084: aom_transfer_characteristics = 16;
pub const AOM_CICP_TC_BT_2020_12_BIT: aom_transfer_characteristics = 15;
pub const AOM_CICP_TC_BT_2020_10_BIT: aom_transfer_characteristics = 14;
pub const AOM_CICP_TC_SRGB: aom_transfer_characteristics = 13;
pub const AOM_CICP_TC_BT_1361: aom_transfer_characteristics = 12;
pub const AOM_CICP_TC_IEC_61966: aom_transfer_characteristics = 11;
pub const AOM_CICP_TC_LOG_100_SQRT10: aom_transfer_characteristics = 10;
pub const AOM_CICP_TC_LOG_100: aom_transfer_characteristics = 9;
pub const AOM_CICP_TC_LINEAR: aom_transfer_characteristics = 8;
pub const AOM_CICP_TC_SMPTE_240: aom_transfer_characteristics = 7;
pub const AOM_CICP_TC_BT_601: aom_transfer_characteristics = 6;
pub const AOM_CICP_TC_BT_470_B_G: aom_transfer_characteristics = 5;
pub const AOM_CICP_TC_BT_470_M: aom_transfer_characteristics = 4;
pub const AOM_CICP_TC_RESERVED_3: aom_transfer_characteristics = 3;
pub const AOM_CICP_TC_UNSPECIFIED: aom_transfer_characteristics = 2;
pub const AOM_CICP_TC_BT_709: aom_transfer_characteristics = 1;
pub const AOM_CICP_TC_RESERVED_0: aom_transfer_characteristics = 0;
pub type aom_color_primaries_t = aom_color_primaries;
pub type aom_color_primaries = u32;
pub const AOM_CICP_CP_RESERVED_23: aom_color_primaries = 23;
pub const AOM_CICP_CP_EBU_3213: aom_color_primaries = 22;
pub const AOM_CICP_CP_RESERVED_13: aom_color_primaries = 13;
pub const AOM_CICP_CP_SMPTE_432: aom_color_primaries = 12;
pub const AOM_CICP_CP_SMPTE_431: aom_color_primaries = 11;
pub const AOM_CICP_CP_XYZ: aom_color_primaries = 10;
pub const AOM_CICP_CP_BT_2020: aom_color_primaries = 9;
pub const AOM_CICP_CP_GENERIC_FILM: aom_color_primaries = 8;
pub const AOM_CICP_CP_SMPTE_240: aom_color_primaries = 7;
pub const AOM_CICP_CP_BT_601: aom_color_primaries = 6;
pub const AOM_CICP_CP_BT_470_B_G: aom_color_primaries = 5;
pub const AOM_CICP_CP_BT_470_M: aom_color_primaries = 4;
pub const AOM_CICP_CP_RESERVED_3: aom_color_primaries = 3;
pub const AOM_CICP_CP_UNSPECIFIED: aom_color_primaries = 2;
pub const AOM_CICP_CP_BT_709: aom_color_primaries = 1;
pub const AOM_CICP_CP_RESERVED_0: aom_color_primaries = 0;
pub type aom_codec_iter_t = *const core::ffi::c_void;
pub type avifEncoderChange = u32;
pub const AVIF_ENCODER_CHANGE_CODEC_SPECIFIC: avifEncoderChange = 1073741824;
pub const AVIF_ENCODER_CHANGE_SCALING_MODE: avifEncoderChange = 256;
pub const AVIF_ENCODER_CHANGE_QUALITY_ALPHA: avifEncoderChange = 128;
pub const AVIF_ENCODER_CHANGE_QUALITY: avifEncoderChange = 64;
pub const AVIF_ENCODER_CHANGE_TILE_COLS_LOG2: avifEncoderChange = 32;
pub const AVIF_ENCODER_CHANGE_TILE_ROWS_LOG2: avifEncoderChange = 16;
pub const AVIF_ENCODER_CHANGE_MAX_QUANTIZER_ALPHA: avifEncoderChange = 8;
pub const AVIF_ENCODER_CHANGE_MIN_QUANTIZER_ALPHA: avifEncoderChange = 4;
pub const AVIF_ENCODER_CHANGE_MAX_QUANTIZER: avifEncoderChange = 2;
pub const AVIF_ENCODER_CHANGE_MIN_QUANTIZER: avifEncoderChange = 1;
pub type aom_codec_frame_flags_t = u32;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aomCodecFramePacket {
    pub buf: *mut core::ffi::c_void,
    pub sz: usize,
    pub pts: aom_codec_pts_t,
    pub duration: core::ffi::c_ulong,
    pub flags: aom_codec_frame_flags_t,
    pub partition_id: i32,
    pub vis_frame_size: usize,
}
pub type aom_codec_pts_t = i64;
#[derive(Copy, Clone)]
#[repr(C)]
pub union aomCodecPacketData {
    pub frame: aomCodecFramePacket,
    pub twopass_stats: aom_fixed_buf_t,
    pub firstpass_mb_stats: aom_fixed_buf_t,
    pub psnr: aom_psnr_pkt,
    pub raw: aom_fixed_buf_t,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_psnr_pkt {
    pub samples: [u32; 4],
    pub sse: [u64; 4],
    pub psnr: [f64; 4],
    pub samples_hbd: [u32; 4],
    pub sse_hbd: [u64; 4],
    pub psnr_hbd: [f64; 4],
}
pub type aom_codec_cx_pkt_t = aom_codec_cx_pkt;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_codec_cx_pkt {
    pub kind: aom_codec_cx_pkt_kind,
    pub data: aomCodecPacketData,
}
pub type aom_codec_cx_pkt_kind = u32;
pub const AOM_CODEC_CUSTOM_PKT: aom_codec_cx_pkt_kind = 256;
pub const AOM_CODEC_PSNR_PKT: aom_codec_cx_pkt_kind = 3;
pub const AOM_CODEC_FPMB_STATS_PKT: aom_codec_cx_pkt_kind = 2;
pub const AOM_CODEC_STATS_PKT: aom_codec_cx_pkt_kind = 1;
pub const AOM_CODEC_CX_FRAME_PKT: aom_codec_cx_pkt_kind = 0;
pub type aom_enc_frame_flags_t = core::ffi::c_long;
pub const AV1E_SET_ENABLE_RESTORATION: aome_enc_control_id = 59;
pub type aom_scaling_mode_t = aom_scaling_mode;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aom_scaling_mode {
    pub h_scaling_mode: AOM_SCALING_MODE,
    pub v_scaling_mode: AOM_SCALING_MODE,
}
pub type AOM_SCALING_MODE = aom_scaling_mode_1d;
pub type aom_scaling_mode_1d = u32;
pub const AOME_ONETHREE: aom_scaling_mode_1d = 8;
pub const AOME_TWOTHREE: aom_scaling_mode_1d = 7;
pub const AOME_ONETWO: aom_scaling_mode_1d = 6;
pub const AOME_ONEEIGHT: aom_scaling_mode_1d = 5;
pub const AOME_ONEFOUR: aom_scaling_mode_1d = 4;
pub const AOME_THREEFOUR: aom_scaling_mode_1d = 3;
pub const AOME_THREEFIVE: aom_scaling_mode_1d = 2;
pub const AOME_FOURFIVE: aom_scaling_mode_1d = 1;
pub const AOME_NORMAL: aom_scaling_mode_1d = 0;
pub const AOME_SET_SCALEMODE: aome_enc_control_id = 11;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aomScalingModeMapList {
    pub avifMode: avifFraction,
    pub aomMode: AOM_SCALING_MODE,
}
pub const AOME_SET_SPATIAL_LAYER_ID: aome_enc_control_id = 12;
pub const AV1E_SET_LOSSLESS: aome_enc_control_id = 31;
pub const AOME_SET_CQ_LEVEL: aome_enc_control_id = 25;
pub const AV1E_SET_TILE_COLUMNS: aome_enc_control_id = 33;
pub const AV1E_SET_TILE_ROWS: aome_enc_control_id = 34;
pub type aom_codec_enc_cfg_t = aom_codec_enc_cfg;
pub type aom_tune_metric = u32;
pub const AOM_TUNE_SSIMULACRA2: aom_tune_metric = 11;
pub const AOM_TUNE_IQ: aom_tune_metric = 10;
pub const AOM_TUNE_VMAF_SALIENCY_MAP: aom_tune_metric = 9;
pub const AOM_TUNE_BUTTERAUGLI: aom_tune_metric = 8;
pub const AOM_TUNE_VMAF_NEG_MAX_GAIN: aom_tune_metric = 7;
pub const AOM_TUNE_VMAF_MAX_GAIN: aom_tune_metric = 6;
pub const AOM_TUNE_VMAF_WITHOUT_PREPROCESSING: aom_tune_metric = 5;
pub const AOM_TUNE_VMAF_WITH_PREPROCESSING: aom_tune_metric = 4;
pub const AOM_TUNE_SSIM: aom_tune_metric = 1;
pub const AOM_TUNE_PSNR: aom_tune_metric = 0;
pub const AOME_SET_TUNING: aome_enc_control_id = 24;
pub const AV1E_SET_SKIP_POSTPROC_FILTERING: aome_enc_control_id = 157;
pub const AV1E_SET_COLOR_RANGE: aome_enc_control_id = 52;
pub const AV1E_SET_CHROMA_SAMPLE_POSITION: aome_enc_control_id = 48;
pub const AV1E_SET_MATRIX_COEFFICIENTS: aome_enc_control_id = 47;
pub const AV1E_SET_TRANSFER_CHARACTERISTICS: aome_enc_control_id = 46;
pub const AV1E_SET_COLOR_PRIMARIES: aome_enc_control_id = 45;
pub const AOME_SET_CPUUSED: aome_enc_control_id = 13;
pub const AOME_SET_NUMBER_SPATIAL_LAYERS: aome_enc_control_id = 27;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct aomOptionEnumList {
    pub name: *const core::ffi::c_char,
    pub val: i32,
}
pub const AV1D_SET_OPERATING_POINT: aom_dec_control_id = 279;
pub const AV1D_SET_OUTPUT_ALL_LAYERS: aom_dec_control_id = 280;
pub const AOMD_SET_FRAME_SIZE_LIMIT: aom_dec_control_id = 296;
pub type aom_codec_dec_cfg_t = aom_codec_dec_cfg;
pub type aome_enc_control_id = u32;
pub const AV1E_SET_MODE_REF_DELTA_ENABLED: aome_enc_control_id = 176;
pub const AOME_SET_VALIDATE_HBD_INPUT: aome_enc_control_id = 175;
pub const AV1E_GET_GOP_INFO: aome_enc_control_id = 174;
pub const AV1E_SET_EXTERNAL_RATE_CONTROL: aome_enc_control_id = 173;
pub const AV1E_SET_ENABLE_ADAPTIVE_SHARPNESS: aome_enc_control_id = 172;
pub const AV1E_SET_SCREEN_CONTENT_DETECTION_MODE: aome_enc_control_id = 171;
pub const AV1E_SET_ENABLE_LOW_COMPLEXITY_DECODE: aome_enc_control_id = 170;
pub const AV1E_SET_MAX_CONSEC_FRAME_DROP_MS_CBR: aome_enc_control_id = 169;
pub const AV1E_SET_POSTENCODE_DROP_RTC: aome_enc_control_id = 168;
pub const AV1E_GET_HIGH_MOTION_CONTENT_SCREEN_RTC: aome_enc_control_id = 167;
pub const AV1E_SET_AUTO_TILES: aome_enc_control_id = 166;
pub const AV1E_SET_SVC_FRAME_DROP_MODE: aome_enc_control_id = 165;
pub const AV1E_SET_MAX_CONSEC_FRAME_DROP_CBR: aome_enc_control_id = 164;
pub const AV1E_SET_BITRATE_ONE_PASS_CBR: aome_enc_control_id = 163;
pub const AV1E_GET_LUMA_CDEF_STRENGTH: aome_enc_control_id = 162;
pub const AV1E_SET_RATE_DISTRIBUTION_INFO: aome_enc_control_id = 161;
pub const AV1E_ENABLE_RATE_GUIDE_DELTAQ: aome_enc_control_id = 160;
pub const AV1E_SET_QUANTIZER_ONE_PASS: aome_enc_control_id = 159;
pub const AV1E_ENABLE_SB_QP_SWEEP: aome_enc_control_id = 158;
pub const AV1E_GET_NUM_OPERATING_POINTS: aome_enc_control_id = 156;
pub const AV1E_GET_TARGET_SEQ_LEVEL_IDX: aome_enc_control_id = 155;
pub const AV1E_SET_FP_MT_UNIT_TEST: aome_enc_control_id = 154;
pub const AV1E_SET_FP_MT: aome_enc_control_id = 153;
pub const AV1E_SET_RTC_EXTERNAL_RC: aome_enc_control_id = 152;
pub const AV1E_SET_AUTO_INTRA_TOOLS_OFF: aome_enc_control_id = 151;
pub const AOME_GET_LOOPFILTER_LEVEL: aome_enc_control_id = 150;
pub const AV1E_SET_LOOPFILTER_CONTROL: aome_enc_control_id = 149;
pub const AV1E_SET_DELTAQ_STRENGTH: aome_enc_control_id = 148;
pub const AV1E_SET_SVC_REF_FRAME_COMP_PRED: aome_enc_control_id = 147;
pub const AV1E_SET_ENABLE_TX_SIZE_SEARCH: aome_enc_control_id = 146;
pub const AV1E_SET_ENABLE_DIRECTIONAL_INTRA: aome_enc_control_id = 145;
pub const AV1E_SET_EXTERNAL_PARTITION: aome_enc_control_id = 144;
pub const AV1E_SET_PARTITION_INFO_PATH: aome_enc_control_id = 143;
pub const AV1E_SET_DV_COST_UPD_FREQ: aome_enc_control_id = 142;
pub const AV1E_SET_ENABLE_DIAGONAL_INTRA: aome_enc_control_id = 141;
pub const AV1E_SET_ENABLE_DNL_DENOISING: aome_enc_control_id = 140;
pub const AV1E_GET_BASELINE_GF_INTERVAL: aome_enc_control_id = 139;
pub const AV1E_SET_VBR_CORPUS_COMPLEXITY_LAP: aome_enc_control_id = 138;
pub const AV1E_SET_GF_MIN_PYRAMID_HEIGHT: aome_enc_control_id = 137;
pub const AV1E_ENABLE_SB_MULTIPASS_UNIT_TEST: aome_enc_control_id = 136;
pub const AV1E_ENABLE_EXT_TILE_DEBUG: aome_enc_control_id = 135;
pub const AV1E_SET_VMAF_MODEL_PATH: aome_enc_control_id = 134;
pub const AV1E_SET_SVC_REF_FRAME_CONFIG: aome_enc_control_id = 133;
pub const AV1E_SET_SVC_PARAMS: aome_enc_control_id = 132;
pub const AV1E_SET_SVC_LAYER_ID: aome_enc_control_id = 131;
pub const AV1E_SET_MIN_CR: aome_enc_control_id = 130;
pub const AV1E_SET_TIER_MASK: aome_enc_control_id = 129;
pub const AV1E_SET_MV_COST_UPD_FREQ: aome_enc_control_id = 128;
pub const AV1E_SET_MODE_COST_UPD_FREQ: aome_enc_control_id = 127;
pub const AV1E_SET_COEFF_COST_UPD_FREQ: aome_enc_control_id = 126;
pub const AV1E_SET_REDUCED_REFERENCE_SET: aome_enc_control_id = 125;
pub const AV1E_SET_MAX_REFERENCE_FRAMES: aome_enc_control_id = 124;
pub const AV1E_SET_GF_MAX_PYRAMID_HEIGHT: aome_enc_control_id = 123;
pub const AV1E_SET_QUANT_B_ADAPT: aome_enc_control_id = 122;
pub const AV1E_SET_INTRA_DEFAULT_TX_ONLY: aome_enc_control_id = 121;
pub const AV1E_SET_INTER_DCT_ONLY: aome_enc_control_id = 120;
pub const AV1E_SET_INTRA_DCT_ONLY: aome_enc_control_id = 119;
pub const AV1E_SET_REDUCED_TX_TYPE_SET: aome_enc_control_id = 118;
pub const AV1E_SET_CHROMA_SUBSAMPLING_Y: aome_enc_control_id = 117;
pub const AV1E_SET_CHROMA_SUBSAMPLING_X: aome_enc_control_id = 116;
pub const AV1E_SET_DENOISE_BLOCK_SIZE: aome_enc_control_id = 115;
pub const AV1E_SET_DENOISE_NOISE_LEVEL: aome_enc_control_id = 114;
pub const AV1E_SET_FILM_GRAIN_TABLE: aome_enc_control_id = 113;
pub const AV1E_SET_FILM_GRAIN_TEST_VECTOR: aome_enc_control_id = 112;
pub const AV1E_SET_TIMING_INFO_TYPE: aome_enc_control_id = 111;
pub const AV1E_ENABLE_MOTION_VECTOR_UNIT_TEST: aome_enc_control_id = 110;
pub const AV1E_SET_SINGLE_TILE_DECODING: aome_enc_control_id = 109;
pub const AV1E_SET_DELTALF_MODE: aome_enc_control_id = 108;
pub const AV1E_SET_DELTAQ_MODE: aome_enc_control_id = 107;
pub const AV1E_SET_ENABLE_ANGLE_DELTA: aome_enc_control_id = 106;
pub const AV1E_SET_ENABLE_INTRABC: aome_enc_control_id = 105;
pub const AV1E_SET_ENABLE_PALETTE: aome_enc_control_id = 104;
pub const AV1E_SET_ENABLE_OVERLAY: aome_enc_control_id = 103;
pub const AV1E_SET_ENABLE_SUPERRES: aome_enc_control_id = 102;
pub const AV1E_SET_ENABLE_CFL_INTRA: aome_enc_control_id = 101;
pub const AV1E_SET_ENABLE_PAETH_INTRA: aome_enc_control_id = 100;
pub const AV1E_SET_ENABLE_SMOOTH_INTRA: aome_enc_control_id = 99;
pub const AV1E_SET_ENABLE_FILTER_INTRA: aome_enc_control_id = 98;
pub const AV1E_SET_ALLOW_WARPED_MOTION: aome_enc_control_id = 97;
pub const AV1E_SET_ENABLE_WARPED_MOTION: aome_enc_control_id = 96;
pub const AV1E_SET_ENABLE_GLOBAL_MOTION: aome_enc_control_id = 95;
pub const AV1E_SET_ENABLE_INTERINTRA_WEDGE: aome_enc_control_id = 94;
pub const AV1E_SET_ENABLE_INTERINTER_WEDGE: aome_enc_control_id = 93;
pub const AV1E_SET_ENABLE_DIFF_WTD_COMP: aome_enc_control_id = 92;
pub const AV1E_SET_ENABLE_SMOOTH_INTERINTRA: aome_enc_control_id = 91;
pub const AV1E_SET_ENABLE_INTERINTRA_COMP: aome_enc_control_id = 90;
pub const AV1E_SET_ENABLE_ONESIDED_COMP: aome_enc_control_id = 89;
pub const AV1E_SET_ENABLE_MASKED_COMP: aome_enc_control_id = 88;
pub const AV1E_SET_ENABLE_CHROMA_DELTAQ: aome_enc_control_id = 87;
pub const AV1E_SET_ENABLE_DUAL_FILTER: aome_enc_control_id = 86;
pub const AV1E_SET_ALLOW_REF_FRAME_MVS: aome_enc_control_id = 85;
pub const AV1E_SET_ENABLE_REF_FRAME_MVS: aome_enc_control_id = 84;
pub const AV1E_SET_ENABLE_DIST_WTD_COMP: aome_enc_control_id = 83;
pub const AV1E_SET_ENABLE_RECT_TX: aome_enc_control_id = 82;
pub const AV1E_SET_ENABLE_FLIP_IDTX: aome_enc_control_id = 81;
pub const AV1E_SET_ENABLE_TX64: aome_enc_control_id = 80;
pub const AV1E_SET_ENABLE_ORDER_HINT: aome_enc_control_id = 79;
pub const AV1E_SET_ENABLE_INTRA_EDGE_FILTER: aome_enc_control_id = 78;
pub const AV1E_SET_MAX_PARTITION_SIZE: aome_enc_control_id = 77;
pub const AV1E_SET_MIN_PARTITION_SIZE: aome_enc_control_id = 76;
pub const AV1E_SET_ENABLE_1TO4_PARTITIONS: aome_enc_control_id = 75;
pub const AV1E_SET_ENABLE_AB_PARTITIONS: aome_enc_control_id = 74;
pub const AV1E_SET_ENABLE_RECT_PARTITIONS: aome_enc_control_id = 73;
pub const AV1E_SET_MTU: aome_enc_control_id = 71;
pub const AV1E_SET_NUM_TG: aome_enc_control_id = 70;
pub const AV1E_SET_QM_V: aome_enc_control_id = 68;
pub const AV1E_SET_QM_U: aome_enc_control_id = 67;
pub const AV1E_SET_QM_Y: aome_enc_control_id = 66;
pub const AV1E_SET_QM_MAX: aome_enc_control_id = 65;
pub const AV1E_SET_QM_MIN: aome_enc_control_id = 64;
pub const AV1E_SET_ENABLE_QM: aome_enc_control_id = 63;
pub const AV1E_SET_DISABLE_TRELLIS_QUANT: aome_enc_control_id = 62;
pub const AV1E_SET_ENABLE_OBMC: aome_enc_control_id = 61;
pub const AV1E_SET_FORCE_VIDEO_MODE: aome_enc_control_id = 60;
pub const AV1E_SET_ENABLE_CDEF: aome_enc_control_id = 58;
pub const AOME_SET_ENABLEAUTOBWDREF: aome_enc_control_id = 57;
pub const AV1E_SET_SUPERBLOCK_SIZE: aome_enc_control_id = 56;
pub const AV1E_GET_SEQ_LEVEL_IDX: aome_enc_control_id = 55;
pub const AV1E_SET_TARGET_SEQ_LEVEL_IDX: aome_enc_control_id = 54;
pub const AV1E_SET_RENDER_SIZE: aome_enc_control_id = 53;
pub const AV1E_GET_ACTIVEMAP: aome_enc_control_id = 51;
pub const AV1E_SET_MAX_GF_INTERVAL: aome_enc_control_id = 50;
pub const AV1E_SET_MIN_GF_INTERVAL: aome_enc_control_id = 49;
pub const AV1E_SET_CDF_UPDATE_MODE: aome_enc_control_id = 44;
pub const AV1E_SET_TUNE_CONTENT: aome_enc_control_id = 43;
pub const AV1E_SET_NOISE_SENSITIVITY: aome_enc_control_id = 42;
pub const AV1E_SET_FRAME_PERIODIC_BOOST: aome_enc_control_id = 41;
pub const AV1E_SET_AQ_MODE: aome_enc_control_id = 40;
pub const AV1E_SET_S_FRAME_MODE: aome_enc_control_id = 39;
pub const AV1E_SET_ERROR_RESILIENT_MODE: aome_enc_control_id = 38;
pub const AV1E_SET_FRAME_PARALLEL_DECODING: aome_enc_control_id = 37;
pub const AV1E_SET_ENABLE_KEYFRAME_FILTERING: aome_enc_control_id = 36;
pub const AV1E_SET_ENABLE_TPL_MODEL: aome_enc_control_id = 35;
pub const AV1E_SET_ROW_MT: aome_enc_control_id = 32;
pub const AV1E_SET_GF_CBR_BOOST_PCT: aome_enc_control_id = 29;
pub const AV1E_SET_MAX_INTER_BITRATE_PCT: aome_enc_control_id = 28;
pub const AOME_SET_MAX_INTRA_BITRATE_PCT: aome_enc_control_id = 26;
pub const AOME_SET_ARNR_STRENGTH: aome_enc_control_id = 22;
pub const AOME_SET_ARNR_MAXFRAMES: aome_enc_control_id = 21;
pub const AOME_GET_LAST_QUANTIZER_64: aome_enc_control_id = 20;
pub const AOME_GET_LAST_QUANTIZER: aome_enc_control_id = 19;
pub const AOME_SET_STATIC_THRESHOLD: aome_enc_control_id = 17;
pub const AOME_SET_SHARPNESS: aome_enc_control_id = 16;
pub const AOME_SET_ENABLEAUTOALTREF: aome_enc_control_id = 14;
pub const AOME_SET_ACTIVEMAP: aome_enc_control_id = 9;
pub const AOME_SET_ROI_MAP: aome_enc_control_id = 8;
pub const AOME_USE_REFERENCE: aome_enc_control_id = 7;
pub type aom_dec_control_id = u32;
pub const AV1D_GET_MI_INFO: aom_dec_control_id = 295;
pub const AOMD_GET_ORDER_HINT: aom_dec_control_id = 294;
pub const AOMD_GET_BASE_Q_IDX: aom_dec_control_id = 293;
pub const AOMD_GET_SHOW_FRAME_FLAG: aom_dec_control_id = 292;
pub const AOMD_GET_S_FRAME_INFO: aom_dec_control_id = 291;
pub const AOMD_GET_SHOW_EXISTING_FRAME_FLAG: aom_dec_control_id = 290;
pub const AOMD_GET_SB_SIZE: aom_dec_control_id = 289;
pub const AOMD_GET_STILL_PICTURE: aom_dec_control_id = 288;
pub const AOMD_GET_SCREEN_CONTENT_TOOLS_INFO: aom_dec_control_id = 287;
pub const AOMD_GET_TILE_INFO: aom_dec_control_id = 286;
pub const AOMD_GET_ALTREF_PRESENT: aom_dec_control_id = 285;
pub const AOMD_GET_FRAME_FLAGS: aom_dec_control_id = 284;
pub const AOMD_GET_FWD_KF_PRESENT: aom_dec_control_id = 283;
pub const AV1D_SET_SKIP_FILM_GRAIN: aom_dec_control_id = 282;
pub const AV1_SET_INSPECTION_CALLBACK: aom_dec_control_id = 281;
pub const AV1D_SET_IS_ANNEXB: aom_dec_control_id = 278;
pub const AV1D_SET_ROW_MT: aom_dec_control_id = 277;
pub const AV1D_EXT_TILE_DEBUG: aom_dec_control_id = 276;
pub const AV1D_SET_EXT_REF_PTR: aom_dec_control_id = 275;
pub const AV1D_GET_TILE_DATA: aom_dec_control_id = 274;
pub const AV1D_GET_FRAME_HEADER_INFO: aom_dec_control_id = 273;
pub const AV1_SET_TILE_MODE: aom_dec_control_id = 272;
pub const AV1_SET_DECODE_TILE_COL: aom_dec_control_id = 271;
pub const AV1_SET_DECODE_TILE_ROW: aom_dec_control_id = 270;
pub const AOMD_GET_LAST_QUANTIZER: aom_dec_control_id = 269;
pub const AV1_GET_ACCOUNTING: aom_dec_control_id = 268;
pub const AV1_SET_SKIP_LOOP_FILTER: aom_dec_control_id = 267;
pub const AV1_INVERT_TILE_DECODE_ORDER: aom_dec_control_id = 266;
pub const AV1_SET_BYTE_ALIGNMENT: aom_dec_control_id = 265;
pub const AV1D_GET_TILE_COUNT: aom_dec_control_id = 264;
pub const AV1D_GET_TILE_SIZE: aom_dec_control_id = 263;
pub const AV1D_GET_IMG_FORMAT: aom_dec_control_id = 262;
pub const AV1D_GET_BIT_DEPTH: aom_dec_control_id = 261;
pub const AV1D_GET_DISPLAY_SIZE: aom_dec_control_id = 260;
pub const AV1D_GET_FRAME_SIZE: aom_dec_control_id = 259;
pub const AOMD_GET_LAST_REF_USED: aom_dec_control_id = 258;
pub const AOMD_GET_FRAME_CORRUPTED: aom_dec_control_id = 257;
pub const AOMD_GET_LAST_REF_UPDATES: aom_dec_control_id = 256;
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const AVIF_TRUE: i32 = 1 as i32;
pub const AVIF_FALSE: i32 = 0 as i32;
pub const AVIF_QUALITY_LOSSLESS: i32 = 100 as i32;
pub const AVIF_QUANTIZER_LOSSLESS: i32 = 0 as i32;
pub const AVIF_SPEED_DEFAULT: i32 = -(1 as i32);
pub const AVIF_SPATIAL_ID_UNSET: i32 = 0xff as i32;
pub const AOM_IMAGE_ABI_VERSION: i32 = 9 as i32;
pub const AOM_IMG_FMT_HIGHBITDEPTH: i32 = 0x800 as i32;
pub const AOM_CODEC_ABI_VERSION: i32 = 7 as i32
    + AOM_IMAGE_ABI_VERSION;
pub const AOM_FRAME_IS_KEY: u32 = 0x1 as u32;
pub const AOM_ENCODER_ABI_VERSION: i32 = 10 as i32
    + AOM_CODEC_ABI_VERSION + 3 as i32;
pub const AOM_CODEC_USE_HIGHBITDEPTH: i32 = 0x40000 as i32;
pub const AOM_EFLAG_FORCE_KF: i32 = (1 as i32)
    << 0 as i32;
pub const AOM_USAGE_GOOD_QUALITY: u32 = 0 as u32;
pub const AOM_USAGE_REALTIME: u32 = 1;
pub const AOM_USAGE_ALL_INTRA: u32 = 2 as u32;
pub const AOM_EFLAG_NO_REF_GF: i32 = (1 as i32)
    << 19 as i32;
pub const AOM_EFLAG_NO_REF_ARF: i32 = (1 as i32)
    << 20 as i32;
pub const AOM_EFLAG_NO_REF_BWD: i32 = (1 as i32)
    << 21 as i32;
pub const AOM_EFLAG_NO_REF_ARF2: i32 = (1 as i32)
    << 22 as i32;
pub const AOM_EFLAG_NO_UPD_GF: i32 = (1 as i32)
    << 24 as i32;
pub const AOM_EFLAG_NO_UPD_ARF: i32 = (1 as i32)
    << 25 as i32;
pub const AOM_DECODER_ABI_VERSION: i32 = 6 as i32
    + AOM_CODEC_ABI_VERSION;
pub const TWO_LAYER_ALL_INTRA_QUALITY_THRESHOLD: i32 = 10
    as i32;
unsafe extern "C" fn aomCodecDestroyInternal(mut codec: *mut avifCodec) {
    #[cfg(feature = "codec-aom-decode")]
    if (*(*codec).internal).decoderInitialized != 0 {
        aom_codec_destroy(&mut (*(*codec).internal).decoder);
    }
    #[cfg(feature = "codec-aom-encode")]
    if (*(*codec).internal).encoderInitialized != 0 {
        aom_codec_destroy(&mut (*(*codec).internal).encoder);
    }
    avifFree((*codec).internal as *mut core::ffi::c_void);
}
unsafe extern "C" fn aomDiagPrintf(
    mut diag: *mut avifDiagnostics,
    mut func: *const core::ffi::c_char,
    mut ctx: *const aom_codec_ctx_t,
) {
    let mut error: *const core::ffi::c_char = aom_codec_error(ctx);
    let mut error_detail: *const core::ffi::c_char = aom_codec_error_detail(ctx);
    avifDiagnosticsPrintf(
        diag,
        b"%s failed: %s: %s\0" as *const u8 as *const core::ffi::c_char,
        func,
        error,
        if !error_detail.is_null() {
            error_detail
        } else {
            b"no error detail\0" as *const u8 as *const core::ffi::c_char
        },
    );
}
#[cfg(feature = "codec-aom-decode")]
unsafe extern "C" fn aomCodecGetNextImage(
    mut codec: *mut avifCodec,
    mut sample: *const avifDecodeSample,
    mut alpha: avifBool,
    mut isLimitedRangeAlpha: *mut avifBool,
    mut image: *mut avifImage,
) -> avifBool {
    let decoderInterface: *const aom_codec_iface_t = aom_codec_av1_dx()
        as *const aom_codec_iface_t;
    if (*(*codec).internal).decoderInitialized == 0 {
        let mut cfg: aom_codec_dec_cfg_t = aom_codec_dec_cfg {
            threads: 0,
            w: 0,
            h: 0,
            allow_lowbitdepth: 0,
        };
        memset(
            &mut cfg as *mut aom_codec_dec_cfg_t as *mut core::ffi::c_void,
            0 as i32,
            ::core::mem::size_of::<aom_codec_dec_cfg_t>() as usize,
        );
        cfg.threads = (*codec).maxThreads as u32;
        cfg.allow_lowbitdepth = 1 as u32;
        if aom_codec_dec_init_ver(
            &mut (*(*codec).internal).decoder,
            decoderInterface,
            &mut cfg,
            0 as aom_codec_flags_t,
            AOM_DECODER_ABI_VERSION,
        ) as u64 != 0
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_dec_init()\0" as *const u8 as *const core::ffi::c_char,
                &mut (*(*codec).internal).decoder,
            );
            return AVIF_FALSE;
        }
        (*(*codec).internal).decoderInitialized = AVIF_TRUE as avifBool;
        if (*codec).imageSizeLimit != 0 as u32
            && aom_codec_control(
                &mut (*(*codec).internal).decoder as *mut aom_codec_ctx_t,
                AOMD_SET_FRAME_SIZE_LIMIT as i32,
                (*codec).imageSizeLimit,
            ) as u32 != 0
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_control(AOMD_SET_FRAME_SIZE_LIMIT)\0" as *const u8
                    as *const core::ffi::c_char,
                &mut (*(*codec).internal).decoder,
            );
            return AVIF_FALSE;
        }
        if aom_codec_control(
            &mut (*(*codec).internal).decoder as *mut aom_codec_ctx_t,
            AV1D_SET_OUTPUT_ALL_LAYERS as i32,
            (*codec).allLayers,
        ) as u64 != 0
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_control(AV1D_SET_OUTPUT_ALL_LAYERS)\0" as *const u8
                    as *const core::ffi::c_char,
                &mut (*(*codec).internal).decoder,
            );
            return AVIF_FALSE;
        }
        if aom_codec_control(
            &mut (*(*codec).internal).decoder as *mut aom_codec_ctx_t,
            AV1D_SET_OPERATING_POINT as i32,
            (*codec).operatingPoint as i32,
        ) as u64 != 0
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_control(AV1D_SET_OPERATING_POINT)\0" as *const u8
                    as *const core::ffi::c_char,
                &mut (*(*codec).internal).decoder,
            );
            return AVIF_FALSE;
        }
        (*(*codec).internal).iter = 0 as aom_codec_iter_t;
    }
    let mut nextFrame: *mut aom_image_t = 0 as *mut aom_image_t;
    let mut spatialID: u8 = AVIF_SPATIAL_ID_UNSET as u8;
    loop {
        nextFrame = aom_codec_get_frame(
            &mut (*(*codec).internal).decoder,
            &mut (*(*codec).internal).iter,
        );
        if !nextFrame.is_null() {
            if !(spatialID as i32 != AVIF_SPATIAL_ID_UNSET) {
                break;
            }
            if spatialID as i32 == (*nextFrame).spatial_id {
                break;
            }
        } else {
            if sample.is_null() {
                break;
            }
            (*(*codec).internal).iter = 0 as aom_codec_iter_t;
            if aom_codec_decode(
                &mut (*(*codec).internal).decoder,
                (*sample).data.data,
                (*sample).data.size,
                NULL,
            ) as u64 != 0
            {
                aomDiagPrintf(
                    (*codec).diag,
                    b"aom_codec_decode()\0" as *const u8 as *const core::ffi::c_char,
                    &mut (*(*codec).internal).decoder,
                );
                return AVIF_FALSE;
            }
            spatialID = (*sample).spatialID;
            sample = 0 as *const avifDecodeSample;
        }
    }
    if !nextFrame.is_null() {
        (*(*codec).internal).image = nextFrame;
    } else if alpha != 0 && !((*(*codec).internal).image).is_null() {} else {
        return AVIF_FALSE
    }
    let mut isColor: avifBool = (alpha == 0) as i32;
    if isColor != 0 {
        let mut yuvFormat: avifPixelFormat = AVIF_PIXEL_FORMAT_NONE;
        match (*(*(*codec).internal).image).fmt as u32 {
            258 | 2306 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV420;
            }
            261 | 2309 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV422;
            }
            262 | 2310 => {
                yuvFormat = AVIF_PIXEL_FORMAT_YUV444;
            }
            0 | 263 | 769 | 2817 | _ => return AVIF_FALSE,
        }
        if (*(*(*codec).internal).image).monochrome != 0 {
            yuvFormat = AVIF_PIXEL_FORMAT_YUV400;
        }
        (*image).width = (*(*(*codec).internal).image).d_w as u32;
        (*image).height = (*(*(*codec).internal).image).d_h as u32;
        (*image).depth = (*(*(*codec).internal).image).bit_depth as u32;
        (*image).yuvFormat = yuvFormat;
        (*image).yuvRange = (if (*(*(*codec).internal).image).range as u32
            == AOM_CR_STUDIO_RANGE as i32 as u32
        {
            AVIF_RANGE_LIMITED as i32
        } else {
            AVIF_RANGE_FULL as i32
        }) as avifRange;
        (*image).yuvChromaSamplePosition = (*(*(*codec).internal).image).csp
            as avifChromaSamplePosition;
        (*image).colorPrimaries = (*(*(*codec).internal).image).cp as avifColorPrimaries;
        (*image).transferCharacteristics = (*(*(*codec).internal).image).tc
            as avifTransferCharacteristics;
        (*image).matrixCoefficients = (*(*(*codec).internal).image).mc
            as avifMatrixCoefficients;
        avifImageFreePlanes(
            image,
            AVIF_PLANES_YUV as i32 as avifPlanesFlags,
        );
        let mut yuvPlaneCount: i32 = if yuvFormat as u32
            == AVIF_PIXEL_FORMAT_YUV400 as i32 as u32
        {
            1 as i32
        } else {
            3 as i32
        };
        let mut yuvPlane: i32 = 0 as i32;
        while yuvPlane < yuvPlaneCount {
            (*image).yuvPlanes[yuvPlane as usize] = (*(*(*codec).internal).image)
                .planes[yuvPlane as usize] as *mut u8;
            (*image).yuvRowBytes[yuvPlane as usize] = (*(*(*codec).internal).image)
                .stride[yuvPlane as usize] as u32;
            yuvPlane += 1;
        }
        (*image).imageOwnsYUVPlanes = AVIF_FALSE as avifBool;
    } else {
        (*image).width = (*(*(*codec).internal).image).d_w as u32;
        (*image).height = (*(*(*codec).internal).image).d_h as u32;
        (*image).depth = (*(*(*codec).internal).image).bit_depth as u32;
        avifImageFreePlanes(image, AVIF_PLANES_A as i32 as avifPlanesFlags);
        (*image).alphaPlane = (*(*(*codec).internal).image)
            .planes[0 as i32 as usize] as *mut u8;
        (*image).alphaRowBytes = (*(*(*codec).internal).image)
            .stride[0 as i32 as usize] as u32;
        *isLimitedRangeAlpha = ((*(*(*codec).internal).image).range as u32
            == AOM_CR_STUDIO_RANGE as i32 as u32)
            as i32 as avifBool;
        (*image).imageOwnsAlphaPlane = AVIF_FALSE as avifBool;
    }
    return AVIF_TRUE;
}
unsafe extern "C" fn avifImageCalcAOMFmt(
    mut image: *const avifImage,
    mut alpha: avifBool,
) -> aom_img_fmt_t {
    let mut fmt: aom_img_fmt_t = AOM_IMG_FMT_NONE;
    if alpha != 0 {
        fmt = AOM_IMG_FMT_I420;
    } else {
        match (*image).yuvFormat as u32 {
            1 => {
                fmt = AOM_IMG_FMT_I444;
            }
            2 => {
                fmt = AOM_IMG_FMT_I422;
            }
            3 | 4 => {
                fmt = AOM_IMG_FMT_I420;
            }
            0 | 5 | _ => return AOM_IMG_FMT_NONE,
        }
    }
    if (*image).depth > 8 as u32 {
        fmt = ::core::mem::transmute::<
            u32,
            aom_img_fmt_t,
        >(fmt as u32 | AOM_IMG_FMT_HIGHBITDEPTH as u32);
    }
    return fmt;
}
unsafe extern "C" fn aomOptionParseEnum(
    mut str: *const core::ffi::c_char,
    mut enums: *const aomOptionEnumList,
    mut val: *mut i32,
) -> avifBool {
    let mut listptr: *const aomOptionEnumList = 0 as *const aomOptionEnumList;
    let mut rawval: core::ffi::c_long = 0;
    let mut endptr: *mut core::ffi::c_char = 0 as *mut core::ffi::c_char;
    rawval = strtol(str, &mut endptr, 10 as i32);
    if *str.offset(0 as i32 as isize) as i32 != '\0' as i32
        && *endptr.offset(0 as i32 as isize) as i32
            == '\0' as i32
    {
        listptr = enums;
        while !((*listptr).name).is_null() {
            if (*listptr).val as core::ffi::c_long == rawval {
                *val = rawval as i32;
                return AVIF_TRUE;
            }
            listptr = listptr.offset(1);
        }
    }
    listptr = enums;
    while !((*listptr).name).is_null() {
        if strcmp(str, (*listptr).name) == 0 {
            *val = (*listptr).val;
            return AVIF_TRUE;
        }
        listptr = listptr.offset(1);
    }
    return AVIF_FALSE;
}
static mut endUsageEnum: [aomOptionEnumList; 5] = [
    {
        let mut init = aomOptionEnumList {
            name: b"vbr\0" as *const u8 as *const core::ffi::c_char,
            val: AOM_VBR as i32,
        };
        init
    },
    {
        let mut init = aomOptionEnumList {
            name: b"cbr\0" as *const u8 as *const core::ffi::c_char,
            val: AOM_CBR as i32,
        };
        init
    },
    {
        let mut init = aomOptionEnumList {
            name: b"cq\0" as *const u8 as *const core::ffi::c_char,
            val: AOM_CQ as i32,
        };
        init
    },
    {
        let mut init = aomOptionEnumList {
            name: b"q\0" as *const u8 as *const core::ffi::c_char,
            val: AOM_Q as i32,
        };
        init
    },
    {
        let mut init = aomOptionEnumList {
            name: 0 as *const core::ffi::c_char,
            val: 0 as i32,
        };
        init
    },
];
unsafe extern "C" fn avifKeyEqualsName(
    mut key: *const core::ffi::c_char,
    mut name: *const core::ffi::c_char,
    mut alpha: avifBool,
) -> avifBool {
    let mut prefix: *const core::ffi::c_char = if alpha != 0 {
        b"alpha:\0" as *const u8 as *const core::ffi::c_char
    } else {
        b"color:\0" as *const u8 as *const core::ffi::c_char
    };
    let mut prefixLen: usize = 6 as usize;
    let mut shortPrefix: *const core::ffi::c_char = if alpha != 0 {
        b"a:\0" as *const u8 as *const core::ffi::c_char
    } else {
        b"c:\0" as *const u8 as *const core::ffi::c_char
    };
    let mut shortPrefixLen: usize = 2 as usize;
    return (strcmp(key, name) == 0
        || strncmp(key, prefix, prefixLen) == 0
            && strcmp(key.offset(prefixLen as isize), name) == 0
        || strncmp(key, shortPrefix, shortPrefixLen) == 0
            && strcmp(key.offset(shortPrefixLen as isize), name) == 0)
        as i32;
}
static mut tuneIqEnum: [aomOptionEnumList; 2] = [
    {
        let mut init = aomOptionEnumList {
            name: b"iq\0" as *const u8 as *const core::ffi::c_char,
            val: AOM_TUNE_IQ as i32,
        };
        init
    },
    {
        let mut init = aomOptionEnumList {
            name: 0 as *const core::ffi::c_char,
            val: 0 as i32,
        };
        init
    },
];
unsafe extern "C" fn avifAOMOptionsContainExplicitTuning(
    mut codec: *const avifCodec,
    mut alpha: avifBool,
    mut useTuneIq: *mut avifBool,
) -> avifBool {
    *useTuneIq = AVIF_FALSE as avifBool;
    let mut isAnyTuneDefined: avifBool = AVIF_FALSE;
    let mut i: u32 = 0 as u32;
    while i < (*(*codec).csOptions).count {
        let mut entry: *const avifCodecSpecificOption = &mut *((*(*codec).csOptions)
            .entries)
            .offset(i as isize) as *mut avifCodecSpecificOption;
        if avifKeyEqualsName(
            (*entry).key,
            b"tune\0" as *const u8 as *const core::ffi::c_char,
            alpha,
        ) != 0
        {
            isAnyTuneDefined = AVIF_TRUE as avifBool;
            let mut val: i32 = 0;
            if aomOptionParseEnum((*entry).value, core::ptr::addr_of!(tuneIqEnum).cast::<aomOptionEnumList>(), &mut val) != 0 {
                *useTuneIq = AVIF_TRUE as avifBool;
            } else {
                *useTuneIq = AVIF_FALSE as avifBool;
            }
        }
        i = i.wrapping_add(1);
    }
    return isAnyTuneDefined;
}
unsafe extern "C" fn avifProcessAOMOptionsPreInit(
    mut codec: *mut avifCodec,
    mut alpha: avifBool,
    mut cfg: *mut aom_codec_enc_cfg,
) -> avifBool {
    let mut i: u32 = 0 as u32;
    while i < (*(*codec).csOptions).count {
        let mut entry: *const avifCodecSpecificOption = &mut *((*(*codec).csOptions)
            .entries)
            .offset(i as isize) as *mut avifCodecSpecificOption;
        let mut val: i32 = 0;
        if avifKeyEqualsName(
            (*entry).key,
            b"end-usage\0" as *const u8 as *const core::ffi::c_char,
            alpha,
        ) != 0
        {
            if aomOptionParseEnum((*entry).value, core::ptr::addr_of!(endUsageEnum).cast::<aomOptionEnumList>(), &mut val) == 0 {
                avifDiagnosticsPrintf(
                    (*codec).diag,
                    b"Invalid value for end-usage: %s\0" as *const u8
                        as *const core::ffi::c_char,
                    (*entry).value,
                );
                return AVIF_FALSE;
            }
            (*cfg).rc_end_usage = val as aom_rc_mode;
        }
        i = i.wrapping_add(1);
    }
    return AVIF_TRUE;
}
unsafe extern "C" fn avifProcessAOMOptionsPostInit(
    mut codec: *mut avifCodec,
    mut alpha: avifBool,
) -> avifBool {
    let mut i: u32 = 0 as u32;
    while i < (*(*codec).csOptions).count {
        let mut entry: *const avifCodecSpecificOption = &mut *((*(*codec).csOptions)
            .entries)
            .offset(i as isize) as *mut avifCodecSpecificOption;
        let mut otherPrefix: *const core::ffi::c_char = if alpha != 0 {
            b"color:\0" as *const u8 as *const core::ffi::c_char
        } else {
            b"alpha:\0" as *const u8 as *const core::ffi::c_char
        };
        let mut otherPrefixLen: usize = 6 as usize;
        let mut otherShortPrefix: *const core::ffi::c_char = if alpha != 0 {
            b"c:\0" as *const u8 as *const core::ffi::c_char
        } else {
            b"a:\0" as *const u8 as *const core::ffi::c_char
        };
        let mut otherShortPrefixLen: usize = 2 as usize;
        if !(strncmp((*entry).key, otherPrefix, otherPrefixLen) == 0
            || strncmp((*entry).key, otherShortPrefix, otherShortPrefixLen) == 0)
        {
            if !(avifKeyEqualsName(
                (*entry).key,
                b"end-usage\0" as *const u8 as *const core::ffi::c_char,
                alpha,
            ) != 0)
            {
                let mut prefix: *const core::ffi::c_char = if alpha != 0 {
                    b"alpha:\0" as *const u8 as *const core::ffi::c_char
                } else {
                    b"color:\0" as *const u8 as *const core::ffi::c_char
                };
                let mut prefixLen: usize = 6 as usize;
                let mut shortPrefix: *const core::ffi::c_char = if alpha != 0 {
                    b"a:\0" as *const u8 as *const core::ffi::c_char
                } else {
                    b"c:\0" as *const u8 as *const core::ffi::c_char
                };
                let mut shortPrefixLen: usize = 2 as usize;
                let mut key: *const core::ffi::c_char = (*entry).key;
                if strncmp(key, prefix, prefixLen) == 0 {
                    key = key.offset(prefixLen as isize);
                } else if strncmp(key, shortPrefix, shortPrefixLen) == 0 {
                    key = key.offset(shortPrefixLen as isize);
                }
                if aom_codec_set_option(
                    &mut (*(*codec).internal).encoder,
                    key,
                    (*entry).value,
                ) as u32
                    != AOM_CODEC_OK as i32 as u32
                {
                    let mut error_detail: *const core::ffi::c_char = aom_codec_error_detail(
                        &mut (*(*codec).internal).encoder,
                    );
                    avifDiagnosticsPrintf(
                        (*codec).diag,
                        b"aom_codec_set_option(\"%s\", \"%s\") failed: %s: %s\0"
                            as *const u8 as *const core::ffi::c_char,
                        key,
                        (*entry).value,
                        aom_codec_error(&mut (*(*codec).internal).encoder),
                        if !error_detail.is_null() {
                            error_detail
                        } else {
                            b"no error detail\0" as *const u8 as *const core::ffi::c_char
                        },
                    );
                    return AVIF_FALSE;
                }
            }
        }
        i = i.wrapping_add(1);
    }
    return AVIF_TRUE;
}
static mut scalingModeMap: [aomScalingModeMapList; 7] = [
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 1 as i32,
                    d: 1 as i32,
                };
                init
            },
            aomMode: AOME_NORMAL,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 1 as i32,
                    d: 2 as i32,
                };
                init
            },
            aomMode: AOME_ONETWO,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 1 as i32,
                    d: 4 as i32,
                };
                init
            },
            aomMode: AOME_ONEFOUR,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 1 as i32,
                    d: 8 as i32,
                };
                init
            },
            aomMode: AOME_ONEEIGHT,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 3 as i32,
                    d: 4 as i32,
                };
                init
            },
            aomMode: AOME_THREEFOUR,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 3 as i32,
                    d: 5 as i32,
                };
                init
            },
            aomMode: AOME_THREEFIVE,
        };
        init
    },
    {
        let mut init = aomScalingModeMapList {
            avifMode: {
                let mut init = avifFraction {
                    n: 4 as i32,
                    d: 5 as i32,
                };
                init
            },
            aomMode: AOME_FOURFIVE,
        };
        init
    },
];
static mut scalingModeMapSize: i32 = 0;
unsafe extern "C" fn avifFindAOMScalingMode(
    mut avifMode: *const avifFraction,
    mut aomMode: *mut AOM_SCALING_MODE,
) -> avifBool {
    let mut simplifiedFraction: avifFraction = *avifMode;
    avifFractionSimplify(&mut simplifiedFraction);
    let mut i: i32 = 0 as i32;
    while i < scalingModeMapSize {
        if scalingModeMap[i as usize].avifMode.n == simplifiedFraction.n
            && scalingModeMap[i as usize].avifMode.d == simplifiedFraction.d
        {
            *aomMode = scalingModeMap[i as usize].aomMode;
            return AVIF_TRUE;
        }
        i += 1;
    }
    return AVIF_FALSE;
}
unsafe extern "C" fn doesLevelMatch(
    mut width: i32,
    mut height: i32,
    mut levelWidth: i32,
    mut levelHeight: i32,
    mut levelDimMult: i32,
) -> avifBool {
    let levelLumaPels: i64 = levelWidth as i64 * levelHeight as i64;
    let lumaPels: i64 = width as i64 * height as i64;
    return (lumaPels <= levelLumaPels && width <= levelWidth * levelDimMult
        && height <= levelHeight * levelDimMult) as i32;
}
static mut tuneIqQualityToQuantizer: [i32; 101] = [
    63 as i32,
    63 as i32,
    63 as i32,
    62 as i32,
    62 as i32,
    62 as i32,
    61 as i32,
    61 as i32,
    60 as i32,
    60 as i32,
    59 as i32,
    59 as i32,
    58 as i32,
    58 as i32,
    57 as i32,
    57 as i32,
    56 as i32,
    56 as i32,
    55 as i32,
    55 as i32,
    54 as i32,
    54 as i32,
    53 as i32,
    53 as i32,
    52 as i32,
    52 as i32,
    51 as i32,
    51 as i32,
    50 as i32,
    50 as i32,
    49 as i32,
    49 as i32,
    48 as i32,
    48 as i32,
    47 as i32,
    46 as i32,
    46 as i32,
    45 as i32,
    45 as i32,
    44 as i32,
    43 as i32,
    43 as i32,
    42 as i32,
    42 as i32,
    41 as i32,
    40 as i32,
    40 as i32,
    39 as i32,
    39 as i32,
    38 as i32,
    37 as i32,
    37 as i32,
    36 as i32,
    36 as i32,
    35 as i32,
    34 as i32,
    33 as i32,
    33 as i32,
    32 as i32,
    31 as i32,
    30 as i32,
    30 as i32,
    29 as i32,
    28 as i32,
    27 as i32,
    27 as i32,
    26 as i32,
    25 as i32,
    24 as i32,
    24 as i32,
    23 as i32,
    22 as i32,
    21 as i32,
    21 as i32,
    20 as i32,
    19 as i32,
    18 as i32,
    18 as i32,
    17 as i32,
    16 as i32,
    15 as i32,
    15 as i32,
    14 as i32,
    13 as i32,
    12 as i32,
    12 as i32,
    11 as i32,
    10 as i32,
    9 as i32,
    9 as i32,
    8 as i32,
    7 as i32,
    6 as i32,
    6 as i32,
    5 as i32,
    4 as i32,
    3 as i32,
    3 as i32,
    2 as i32,
    1 as i32,
    0 as i32,
];
unsafe extern "C" fn aomQualityToQuantizer(
    mut quality: i32,
    mut isTuneIq: avifBool,
) -> i32 {
    let mut quantizer: i32 = 0;
    if isTuneIq != 0 {
        quantizer = tuneIqQualityToQuantizer[quality as usize];
    } else {
        quantizer = ((100 as i32 - quality) * 63 as i32
            + 50 as i32) / 100 as i32;
    }
    return quantizer;
}
#[cfg(feature = "codec-aom-encode")]
unsafe extern "C" fn aomCodecEncodeImage(
    mut codec: *mut avifCodec,
    mut encoder: *mut avifEncoder,
    mut image: *const avifImage,
    mut alpha: avifBool,
    mut tileRowsLog2: i32,
    mut tileColsLog2: i32,
    mut quality: i32,
    mut encoderChanges: avifEncoderChanges,
    mut disableLaggedOutput: avifBool,
    mut addImageFlags: avifAddImageFlags,
    mut output: *mut avifCodecEncodeOutput,
) -> avifResult {
    if (*encoder).extraLayerCount > 0 as u32
        && (*(*codec).internal).currentLayer == 0 as u32
    {
        (*(*codec).internal).qualityFirstLayer = quality;
    }
    static mut aomVersion_3_14_0: i32 = (3 as i32)
        << 16 as i32 | (14 as i32) << 8 as i32;
    let aomVersion: i32 = aom_codec_version() as i32;
    let mut useAllIntraForLayered: avifBool = (aomVersion < aomVersion_3_14_0
        && (*encoder).extraLayerCount == 1 as u32
        && (*(*codec).internal).qualityFirstLayer
            <= TWO_LAYER_ALL_INTRA_QUALITY_THRESHOLD) as i32;
    let mut useAllIntra: avifBool = (addImageFlags
        & AVIF_ADD_IMAGE_FLAG_SINGLE as i32 as avifAddImageFlags != 0
        || useAllIntraForLayered != 0) as i32;
    let mut aomUsage: u32 = AOM_USAGE_GOOD_QUALITY;
    if useAllIntra != 0 {
        aomUsage = AOM_USAGE_ALL_INTRA;
    }
    let mut aomCpuUsed: i32 = -(1 as i32);
    if (*encoder).speed != AVIF_SPEED_DEFAULT {
        aomCpuUsed = if (*encoder).speed < 0 as i32 {
            0 as i32
        } else if (9 as i32) < (*encoder).speed {
            9 as i32
        } else {
            (*encoder).speed
        };
        if aomCpuUsed >= 7 as i32 {
            if useAllIntra == 0 {
                aomUsage = AOM_USAGE_REALTIME;
            }
        }
    }
    static mut aomVersion_2_0_0: i32 = (2 as i32)
        << 16 as i32;
    if aomVersion <= aomVersion_2_0_0 {
        avifDiagnosticsPrintf(
            (*codec).diag,
            b"a libaom version strictly greater than 2.0.0 is required\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_RESULT_UNKNOWN_ERROR;
    }
    let mut useLibavifDefaultTuneMetric: avifBool = AVIF_FALSE;
    let mut libavifDefaultTuneMetric: aom_tune_metric = AOM_TUNE_PSNR;
    let mut useTuneIq: avifBool = 0;
    if !(avifAOMOptionsContainExplicitTuning(codec, alpha, &mut useTuneIq) != 0) {
        if (*(*codec).internal).encoderInitialized == 0 {
            if quality == AVIF_QUALITY_LOSSLESS {
                useTuneIq = AVIF_FALSE as avifBool;
            } else {
                useLibavifDefaultTuneMetric = AVIF_TRUE as avifBool;
                if alpha != 0 {
                    libavifDefaultTuneMetric = AOM_TUNE_PSNR;
                } else {
                    libavifDefaultTuneMetric = AOM_TUNE_SSIM;
                    static mut aomVersion_3_13_0: i32 = (3
                        as i32) << 16 as i32
                        | (13 as i32) << 8 as i32;
                    if (*image).matrixCoefficients as i32
                        != AVIF_MATRIX_COEFFICIENTS_IDENTITY as i32
                        && (aomUsage == AOM_USAGE_ALL_INTRA
                            && aomVersion >= aomVersion_3_13_0
                            || (*encoder).extraLayerCount > 0 as u32
                                && aomVersion >= aomVersion_3_14_0)
                    {
                        libavifDefaultTuneMetric = AOM_TUNE_IQ;
                    }
                }
                useTuneIq = (libavifDefaultTuneMetric as u32
                    == AOM_TUNE_IQ as i32 as u32)
                    as i32 as avifBool;
            }
        } else {
            useTuneIq = (*(*codec).internal).previousFrameUsedTuneIq;
        }
    }
    (*(*codec).internal).previousFrameUsedTuneIq = useTuneIq;
    let mut cfg: *mut aom_codec_enc_cfg = &mut (*(*codec).internal).cfg;
    let mut quantizerUpdated: avifBool = AVIF_FALSE;
    let quantizer: i32 = aomQualityToQuantizer(quality, useTuneIq)
        as i32;
    encoderChanges &= !(AVIF_ENCODER_CHANGE_SCALING_MODE as i32);
    if (*(*codec).internal).encoderInitialized == 0 {
        (*(*codec).internal).aomFormat = avifImageCalcAOMFmt(image, alpha);
        if (*(*codec).internal).aomFormat as u32
            == AOM_IMG_FMT_NONE as i32 as u32
        {
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        avifGetPixelFormatInfo((*image).yuvFormat, &mut (*(*codec).internal).formatInfo);
        let mut encoderInterface: *const aom_codec_iface_t = aom_codec_av1_cx();
        let mut err: aom_codec_err_t = aom_codec_enc_config_default(
            encoderInterface,
            cfg as *mut aom_codec_enc_cfg_t,
            aomUsage,
        );
        if err as u32
            != AOM_CODEC_OK as i32 as u32
        {
            avifDiagnosticsPrintf(
                (*codec).diag,
                b"aom_codec_enc_config_default() failed: %s\0" as *const u8
                    as *const core::ffi::c_char,
                aom_codec_err_to_string(err),
            );
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        match aomUsage {
            AOM_USAGE_GOOD_QUALITY => {
                (*cfg).rc_end_usage = AOM_Q;
            }
            AOM_USAGE_REALTIME => {
                (*cfg).rc_end_usage = AOM_CBR;
            }
            AOM_USAGE_ALL_INTRA => {
                (*cfg).rc_end_usage = AOM_Q;
            }
            _ => {}
        }
        let mut seqProfile: u8 = 0 as u8;
        if (*image).depth == 12 as u32 {
            seqProfile = 2 as u8;
        } else if alpha != 0 {
            seqProfile = 0 as u8;
        } else {
            match (*image).yuvFormat as u32 {
                1 => {
                    seqProfile = 1 as u8;
                }
                2 => {
                    seqProfile = 2 as u8;
                }
                3 => {
                    seqProfile = 0 as u8;
                }
                4 => {
                    seqProfile = 0 as u8;
                }
                0 | 5 | _ => {}
            }
        }
        (*cfg).g_profile = seqProfile as u32;
        (*cfg).g_bit_depth = (*image).depth as aom_bit_depth_t;
        (*cfg).g_input_bit_depth = (*image).depth as u32;
        (*cfg).g_w = (*image).width as u32;
        (*cfg).g_h = (*image).height as u32;
        (*cfg).g_forced_max_frame_width = (*encoder).width as u32;
        (*cfg).g_forced_max_frame_height = (*encoder).height as u32;
        static mut aomVersion_3_6_0: i32 = (3 as i32)
            << 16 as i32 | (6 as i32) << 8 as i32;
        if aomVersion == aomVersion_3_6_0 {
            if doesLevelMatch(
                (*image).width as i32,
                (*image).height as i32,
                8192 as i32,
                4352 as i32,
                2 as i32,
            ) == 0
                && (doesLevelMatch(
                    (*image).width as i32,
                    (*image).height as i32,
                    16384 as i32,
                    8704 as i32,
                    2 as i32,
                ) != 0
                    || doesLevelMatch(
                        (*image).width as i32,
                        (*image).height as i32,
                        32768 as i32,
                        17408 as i32,
                        2 as i32,
                    ) != 0)
            {
                avifDiagnosticsPrintf(
                    (*codec).diag,
                    b"Detected libaom v3.6.0 bug with large images. Upgrade to libaom v3.6.1 or later.\0"
                        as *const u8 as *const core::ffi::c_char,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
        if addImageFlags
            & AVIF_ADD_IMAGE_FLAG_SINGLE as i32 as avifAddImageFlags != 0
        {
            (*cfg).g_limit = 1 as u32;
        }
        if !(useAllIntra != 0) {
            if (*encoder).keyframeInterval > 0 as i32 {
                (*cfg).kf_max_dist = (*encoder).keyframeInterval as u32;
            }
        }
        if (*encoder).extraLayerCount > 0 as u32 {
            (*cfg).g_limit = ((*encoder).extraLayerCount).wrapping_add(1 as u32)
                as u32;
            (*cfg).g_lag_in_frames = 0 as u32;
            if aomVersion >= aomVersion_3_14_0 {
                if (*cfg).rc_end_usage as u32
                    == AOM_Q as i32 as u32
                {
                    (*cfg).use_fixed_qp_offsets = 2 as u32;
                }
            }
        }
        if disableLaggedOutput != 0 {
            (*cfg).g_lag_in_frames = 0 as u32;
        }
        if ((*encoder).width != 0 || (*encoder).height != 0)
            && (*cfg).g_lag_in_frames > 1 as u32
        {
            (*cfg).g_lag_in_frames = 1 as u32;
        }
        if (*encoder).maxThreads > 1 as i32 {
            (*cfg).g_threads = (if (*encoder).maxThreads < 64 as i32 {
                (*encoder).maxThreads
            } else {
                64 as i32
            }) as u32;
            static mut aomVersion_3_15_2: i32 = (3 as i32)
                << 16 as i32
                | (15 as i32) << 8 as i32
                | 2 as i32;
            if aom_codec_version() < aomVersion_3_15_2 {
                if aomUsage == AOM_USAGE_GOOD_QUALITY
                    && ((*encoder).width != 0 || (*encoder).height != 0)
                {
                    (*cfg).g_threads = 1 as u32;
                }
            }
        }
        if alpha != 0
            || (*image).yuvFormat as u32
                == AVIF_PIXEL_FORMAT_YUV400 as i32 as u32
        {
            (*cfg).monochrome = 1 as u32;
        }
        if avifProcessAOMOptionsPreInit(codec, alpha, cfg) == 0 {
            return AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION;
        }
        let mut minQuantizer: i32 = 0;
        let mut maxQuantizer: i32 = 0;
        if alpha != 0 {
            minQuantizer = (*encoder).minQuantizerAlpha;
            maxQuantizer = (*encoder).maxQuantizerAlpha;
        } else {
            minQuantizer = (*encoder).minQuantizer;
            maxQuantizer = (*encoder).maxQuantizer;
        }
        minQuantizer = if minQuantizer < 0 as i32 {
            0 as i32
        } else if (63 as i32) < minQuantizer {
            63 as i32
        } else {
            minQuantizer
        };
        maxQuantizer = if maxQuantizer < 0 as i32 {
            0 as i32
        } else if (63 as i32) < maxQuantizer {
            63 as i32
        } else {
            maxQuantizer
        };
        if (*cfg).rc_end_usage as u32
            == AOM_VBR as i32 as u32
            || (*cfg).rc_end_usage as u32
                == AOM_CBR as i32 as u32
        {
            if quantizer == AVIF_QUANTIZER_LOSSLESS {
                minQuantizer = AVIF_QUANTIZER_LOSSLESS;
                maxQuantizer = AVIF_QUANTIZER_LOSSLESS;
            } else {
                minQuantizer = if quantizer - 4 as i32 > minQuantizer {
                    quantizer - 4 as i32
                } else {
                    minQuantizer
                };
                maxQuantizer = if (quantizer + 4 as i32) < maxQuantizer {
                    quantizer + 4 as i32
                } else {
                    maxQuantizer
                };
            }
        }
        (*cfg).rc_min_quantizer = minQuantizer as u32;
        (*cfg).rc_max_quantizer = maxQuantizer as u32;
        quantizerUpdated = AVIF_TRUE as avifBool;
        let mut encoderFlags: aom_codec_flags_t = 0 as aom_codec_flags_t;
        if (*image).depth > 8 as u32 {
            encoderFlags |= AOM_CODEC_USE_HIGHBITDEPTH as aom_codec_flags_t;
        }
        if aom_codec_enc_init_ver(
            &mut (*(*codec).internal).encoder,
            encoderInterface,
            cfg,
            encoderFlags,
            AOM_ENCODER_ABI_VERSION,
        ) as u32 != AOM_CODEC_OK as i32 as u32
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_enc_init()\0" as *const u8 as *const core::ffi::c_char,
                &mut (*(*codec).internal).encoder,
            );
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        (*(*codec).internal).encoderInitialized = AVIF_TRUE as avifBool;
        if (*cfg).rc_end_usage as u32
            == AOM_CQ as i32 as u32
            || (*cfg).rc_end_usage as u32
                == AOM_Q as i32 as u32
        {
            aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AOME_SET_CQ_LEVEL as i32,
                quantizer,
            );
        }
        let mut lossless: avifBool = (quantizer == AVIF_QUANTIZER_LOSSLESS)
            as i32;
        if lossless != 0 {
            aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_LOSSLESS as i32,
                1 as i32,
            );
        }
        if tileRowsLog2 != 0 as i32 {
            aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_ROWS as i32,
                tileRowsLog2,
            );
        }
        if tileColsLog2 != 0 as i32 {
            aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_COLUMNS as i32,
                tileColsLog2,
            );
        }
        if (*encoder).extraLayerCount > 0 as u32 {
            let mut layerCount: i32 = ((*encoder).extraLayerCount)
                .wrapping_add(1 as u32) as i32;
            if aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AOME_SET_NUMBER_SPATIAL_LAYERS as i32,
                layerCount,
            ) as u32
                != AOM_CODEC_OK as i32 as u32
            {
                aomDiagPrintf(
                    (*codec).diag,
                    b"aom_codec_control(AOME_SET_NUMBER_SPATIAL_LAYERS)\0" as *const u8
                        as *const core::ffi::c_char,
                    &mut (*(*codec).internal).encoder,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
        if aomCpuUsed != -(1 as i32) {
            if aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AOME_SET_CPUUSED as i32,
                aomCpuUsed,
            ) as u32
                != AOM_CODEC_OK as i32 as u32
            {
                aomDiagPrintf(
                    (*codec).diag,
                    b"aom_codec_control(AOME_SET_CPUUSED)\0" as *const u8
                        as *const core::ffi::c_char,
                    &mut (*(*codec).internal).encoder,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
        if alpha != 0 {
            aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_COLOR_RANGE as i32,
                AOM_CR_FULL_RANGE as i32,
            );
        } else {
            if (*image).colorPrimaries as i32
                != AVIF_COLOR_PRIMARIES_UNSPECIFIED as i32
            {
                aom_codec_control(
                    &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                    AV1E_SET_COLOR_PRIMARIES as i32,
                    (*image).colorPrimaries as i32,
                );
            }
            if (*image).transferCharacteristics as i32
                != AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED as i32
            {
                aom_codec_control(
                    &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                    AV1E_SET_TRANSFER_CHARACTERISTICS as i32,
                    (*image).transferCharacteristics as i32,
                );
            }
            if (*image).matrixCoefficients as i32
                != AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED as i32
            {
                aom_codec_control(
                    &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                    AV1E_SET_MATRIX_COEFFICIENTS as i32,
                    (*image).matrixCoefficients as i32,
                );
            }
            if (*image).yuvChromaSamplePosition as u32
                != AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN as i32
                    as u32
            {
                aom_codec_control(
                    &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                    AV1E_SET_CHROMA_SAMPLE_POSITION as i32,
                    (*image).yuvChromaSamplePosition as i32,
                );
            }
            if (*image).yuvRange as u32
                != AVIF_RANGE_LIMITED as i32 as u32
            {
                aom_codec_control(
                    &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                    AV1E_SET_COLOR_RANGE as i32,
                    (*image).yuvRange as i32,
                );
            }
        }
        if (*cfg).g_usage == AOM_USAGE_ALL_INTRA {
            aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_SKIP_POSTPROC_FILTERING as i32,
                1 as i32,
            );
        }
        if useLibavifDefaultTuneMetric != 0
            && aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AOME_SET_TUNING as i32,
                libavifDefaultTuneMetric as u32,
            ) as u32
                != AOM_CODEC_OK as i32 as u32
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_control(AOME_SET_TUNING)\0" as *const u8
                    as *const core::ffi::c_char,
                &mut (*(*codec).internal).encoder,
            );
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        if avifProcessAOMOptionsPostInit(codec, alpha) == 0 {
            return AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION;
        }
        static mut aomVersion_3_15_2_0: i32 = (3 as i32)
            << 16 as i32 | (15 as i32) << 8 as i32
            | 2 as i32;
        if aomVersion < aomVersion_3_15_2_0 && (*image).depth == 12 as u32 {
            if aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_ENABLE_RESTORATION as i32,
                0 as i32,
            ) as u32
                != AOM_CODEC_OK as i32 as u32
            {
                aomDiagPrintf(
                    (*codec).diag,
                    b"aom_codec_control(AV1E_SET_ENABLE_RESTORATION)\0" as *const u8
                        as *const core::ffi::c_char,
                    &mut (*(*codec).internal).encoder,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
    } else {
        let mut dimensionsChanged: avifBool = AVIF_FALSE;
        if (*cfg).g_w as u32 != (*image).width
            || (*cfg).g_h as u32 != (*image).height
        {
            (*cfg).g_w = (*image).width as u32;
            (*cfg).g_h = (*image).height as u32;
            dimensionsChanged = AVIF_TRUE as avifBool;
        }
        if alpha != 0 {
            if encoderChanges as i32
                & (AVIF_ENCODER_CHANGE_MIN_QUANTIZER_ALPHA as i32
                    | AVIF_ENCODER_CHANGE_MAX_QUANTIZER_ALPHA as i32) != 0
            {
                (*cfg).rc_min_quantizer = (if (*encoder).minQuantizerAlpha
                    < 0 as i32
                {
                    0 as i32
                } else if (63 as i32) < (*encoder).minQuantizerAlpha {
                    63 as i32
                } else {
                    (*encoder).minQuantizerAlpha
                }) as u32;
                (*cfg).rc_max_quantizer = (if (*encoder).maxQuantizerAlpha
                    < 0 as i32
                {
                    0 as i32
                } else if (63 as i32) < (*encoder).maxQuantizerAlpha {
                    63 as i32
                } else {
                    (*encoder).maxQuantizerAlpha
                }) as u32;
                quantizerUpdated = AVIF_TRUE as avifBool;
            }
        } else if encoderChanges as i32
            & (AVIF_ENCODER_CHANGE_MIN_QUANTIZER as i32
                | AVIF_ENCODER_CHANGE_MAX_QUANTIZER as i32) != 0
        {
            (*cfg).rc_min_quantizer = (if (*encoder).minQuantizer < 0 as i32
            {
                0 as i32
            } else if (63 as i32) < (*encoder).minQuantizer {
                63 as i32
            } else {
                (*encoder).minQuantizer
            }) as u32;
            (*cfg).rc_max_quantizer = (if (*encoder).maxQuantizer < 0 as i32
            {
                0 as i32
            } else if (63 as i32) < (*encoder).maxQuantizer {
                63 as i32
            } else {
                (*encoder).maxQuantizer
            }) as u32;
            quantizerUpdated = AVIF_TRUE as avifBool;
        }
        let qualityChangedBit: i32 = if alpha != 0 {
            AVIF_ENCODER_CHANGE_QUALITY_ALPHA as i32 as i32
        } else {
            AVIF_ENCODER_CHANGE_QUALITY as i32 as i32
        };
        if encoderChanges as i32 & qualityChangedBit != 0 {
            if (*cfg).rc_end_usage as u32
                == AOM_VBR as i32 as u32
                || (*cfg).rc_end_usage as u32
                    == AOM_CBR as i32 as u32
            {
                if quantizer == AVIF_QUANTIZER_LOSSLESS {
                    (*cfg).rc_min_quantizer = AVIF_QUANTIZER_LOSSLESS
                        as u32;
                    (*cfg).rc_max_quantizer = AVIF_QUANTIZER_LOSSLESS
                        as u32;
                } else {
                    let mut minQuantizer_0: i32 = 0;
                    let mut maxQuantizer_0: i32 = 0;
                    if alpha != 0 {
                        minQuantizer_0 = (*encoder).minQuantizerAlpha;
                        maxQuantizer_0 = (*encoder).maxQuantizerAlpha;
                    } else {
                        minQuantizer_0 = (*encoder).minQuantizer;
                        maxQuantizer_0 = (*encoder).maxQuantizer;
                    }
                    minQuantizer_0 = if minQuantizer_0 < 0 as i32 {
                        0 as i32
                    } else if (63 as i32) < minQuantizer_0 {
                        63 as i32
                    } else {
                        minQuantizer_0
                    };
                    maxQuantizer_0 = if maxQuantizer_0 < 0 as i32 {
                        0 as i32
                    } else if (63 as i32) < maxQuantizer_0 {
                        63 as i32
                    } else {
                        maxQuantizer_0
                    };
                    (*cfg).rc_min_quantizer = (if quantizer - 4 as i32
                        > minQuantizer_0
                    {
                        quantizer - 4 as i32
                    } else {
                        minQuantizer_0
                    }) as u32;
                    (*cfg).rc_max_quantizer = (if (quantizer + 4 as i32)
                        < maxQuantizer_0
                    {
                        quantizer + 4 as i32
                    } else {
                        maxQuantizer_0
                    }) as u32;
                }
                quantizerUpdated = AVIF_TRUE as avifBool;
            }
        }
        if quantizerUpdated != 0 || dimensionsChanged != 0 {
            let mut err_0: aom_codec_err_t = aom_codec_enc_config_set(
                &mut (*(*codec).internal).encoder,
                cfg,
            );
            if err_0 as u32
                != AOM_CODEC_OK as i32 as u32
            {
                aomDiagPrintf(
                    (*codec).diag,
                    b"aom_codec_enc_config_set()\0" as *const u8
                        as *const core::ffi::c_char,
                    &mut (*(*codec).internal).encoder,
                );
                return AVIF_RESULT_UNKNOWN_ERROR;
            }
        }
        if encoderChanges as i32
            & AVIF_ENCODER_CHANGE_TILE_ROWS_LOG2 as i32 != 0
        {
            aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_ROWS as i32,
                tileRowsLog2,
            );
        }
        if encoderChanges as i32
            & AVIF_ENCODER_CHANGE_TILE_COLS_LOG2 as i32 != 0
        {
            aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_TILE_COLUMNS as i32,
                tileColsLog2,
            );
        }
        if encoderChanges as i32 & qualityChangedBit != 0 {
            if (*cfg).rc_end_usage as u32
                == AOM_CQ as i32 as u32
                || (*cfg).rc_end_usage as u32
                    == AOM_Q as i32 as u32
            {
                aom_codec_control(
                    &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                    AOME_SET_CQ_LEVEL as i32,
                    quantizer,
                );
            }
            let mut lossless_0: avifBool = (quantizer == AVIF_QUANTIZER_LOSSLESS)
                as i32;
            aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_LOSSLESS as i32,
                lossless_0,
            );
        }
        if encoderChanges as i32
            & AVIF_ENCODER_CHANGE_CODEC_SPECIFIC as i32 != 0
        {
            if avifProcessAOMOptionsPostInit(codec, alpha) == 0 {
                return AVIF_RESULT_INVALID_CODEC_SPECIFIC_OPTION;
            }
        }
    }
    if (*(*codec).internal).currentLayer > (*encoder).extraLayerCount {
        avifDiagnosticsPrintf(
            (*codec).diag,
            b"Too many layers sent. Expected %u layers, but got %u layers.\0"
                as *const u8 as *const core::ffi::c_char,
            ((*encoder).extraLayerCount).wrapping_add(1 as u32),
            ((*(*codec).internal).currentLayer).wrapping_add(1 as u32),
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*encoder).extraLayerCount > 0 as u32 {
        aom_codec_control(
            &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
            AOME_SET_SPATIAL_LAYER_ID as i32,
            (*(*codec).internal).currentLayer,
        );
    }
    let mut aomScalingMode: aom_scaling_mode_t = aom_scaling_mode {
        h_scaling_mode: AOME_NORMAL,
        v_scaling_mode: AOME_NORMAL,
    };
    if avifFindAOMScalingMode(
        &mut (*encoder).scalingMode.horizontal,
        &mut aomScalingMode.h_scaling_mode,
    ) == 0
    {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if avifFindAOMScalingMode(
        &mut (*encoder).scalingMode.vertical,
        &mut aomScalingMode.v_scaling_mode,
    ) == 0
    {
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if aomScalingMode.h_scaling_mode as u32
        != AOME_NORMAL as i32 as u32
        || aomScalingMode.v_scaling_mode as u32
            != AOME_NORMAL as i32 as u32
    {
        aom_codec_control(
            &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
            AOME_SET_SCALEMODE as i32,
            &mut aomScalingMode as *mut aom_scaling_mode_t,
        );
        static mut aomVersion_3_13_3: i32 = (3 as i32)
            << 16 as i32 | (13 as i32) << 8 as i32
            | 3 as i32;
        if aomVersion < aomVersion_3_13_3
            && (*encoder).maxThreads > 1 as i32
            && (*encoder).extraLayerCount > 0 as u32
            && (*(*codec).internal).currentLayer == 0 as u32
        {
            aom_codec_control(
                &mut (*(*codec).internal).encoder as *mut aom_codec_ctx_t,
                AV1E_SET_ENABLE_RESTORATION as i32,
                0 as i32,
            );
        }
    }
    let mut aomImage: aom_image_t = aom_image {
        fmt: AOM_IMG_FMT_NONE,
        cp: AOM_CICP_CP_RESERVED_0,
        tc: AOM_CICP_TC_RESERVED_0,
        mc: AOM_CICP_MC_IDENTITY,
        monochrome: 0,
        csp: AOM_CSP_UNKNOWN,
        range: AOM_CR_STUDIO_RANGE,
        w: 0,
        h: 0,
        bit_depth: 0,
        d_w: 0,
        d_h: 0,
        r_w: 0,
        r_h: 0,
        x_chroma_shift: 0,
        y_chroma_shift: 0,
        planes: [0 as *mut u8; 3],
        stride: [0; 3],
        sz: 0,
        bps: 0,
        temporal_id: 0,
        spatial_id: 0,
        user_priv: 0 as *mut core::ffi::c_void,
        img_data: 0 as *mut u8,
        img_data_owner: 0,
        self_allocd: 0,
        metadata: 0 as *mut aom_metadata_array_t,
        fb_priv: 0 as *mut core::ffi::c_void,
    };
    let mut aomImageAllocated: avifBool = ((*image).width == 1 as u32
        || (*image).height == 1 as u32) as i32;
    if aomImageAllocated != 0 {
        aom_img_alloc(
            &mut aomImage,
            (*(*codec).internal).aomFormat,
            (*image).width as u32,
            (*image).height as u32,
            16 as u32,
        );
    } else {
        memset(
            &mut aomImage as *mut aom_image_t as *mut core::ffi::c_void,
            0 as i32,
            ::core::mem::size_of::<aom_image_t>() as usize,
        );
        aomImage.fmt = (*(*codec).internal).aomFormat;
        aomImage.bit_depth = (if (*image).depth > 8 as u32 {
            16 as i32
        } else {
            8 as i32
        }) as u32;
        aomImage.w = (*image).width as u32;
        aomImage.h = (*image).height as u32;
        aomImage.d_w = (*image).width as u32;
        aomImage.d_h = (*image).height as u32;
        let mut bps: u32 = 0;
        if (*(*codec).internal).aomFormat as u32
            == AOM_IMG_FMT_I420 as i32 as u32
        {
            bps = 12 as u32;
        } else if (*(*codec).internal).aomFormat as u32
            == AOM_IMG_FMT_I422 as i32 as u32
        {
            bps = 16 as u32;
        } else if (*(*codec).internal).aomFormat as u32
            == AOM_IMG_FMT_I444 as i32 as u32
        {
            bps = 24 as u32;
        } else if (*(*codec).internal).aomFormat as u32
            == AOM_IMG_FMT_I42016 as i32 as u32
        {
            bps = 24 as u32;
        } else if (*(*codec).internal).aomFormat as u32
            == AOM_IMG_FMT_I42216 as i32 as u32
        {
            bps = 32 as u32;
        } else if (*(*codec).internal).aomFormat as u32
            == AOM_IMG_FMT_I44416 as i32 as u32
        {
            bps = 48 as u32;
        } else {
            bps = 16 as u32;
        }
        aomImage.bps = bps as i32;
        aomImage.x_chroma_shift = (if alpha != 0
            || (*(*codec).internal).formatInfo.monochrome != 0
        {
            1 as i32
        } else {
            (*(*codec).internal).formatInfo.chromaShiftX
        }) as u32;
        aomImage.y_chroma_shift = (if alpha != 0
            || (*(*codec).internal).formatInfo.monochrome != 0
        {
            1 as i32
        } else {
            (*(*codec).internal).formatInfo.chromaShiftY
        }) as u32;
    }
    if alpha != 0 {
        if aomImageAllocated != 0 {
            let bytesPerRow: u32 = ((if (*image).depth > 8 as u32 {
                2 as i32
            } else {
                1 as i32
            }) as u32)
                .wrapping_mul((*image).width);
            let mut j: u32 = 0 as u32;
            while j < (*image).height {
                let mut srcAlphaRow: *const u8 = &mut *((*image).alphaPlane)
                    .offset(
                        (j as usize).wrapping_mul((*image).alphaRowBytes as usize)
                            as isize,
                    ) as *mut u8;
                let mut dstAlphaRow: *mut u8 = &mut *(*(aomImage.planes)
                    .as_mut_ptr()
                    .offset(0 as i32 as isize))
                    .offset(
                        (j as usize)
                            .wrapping_mul(
                                *(aomImage.stride)
                                    .as_mut_ptr()
                                    .offset(0 as i32 as isize) as usize,
                            ) as isize,
                    ) as *mut u8;
                memcpy(
                    dstAlphaRow as *mut core::ffi::c_void,
                    srcAlphaRow as *const core::ffi::c_void,
                    bytesPerRow as usize,
                );
                j = j.wrapping_add(1);
            }
        } else {
            aomImage.planes[0 as i32 as usize] = (*image).alphaPlane
                as *mut u8;
            aomImage.stride[0 as i32 as usize] = (*image).alphaRowBytes
                as i32;
        }
    } else {
        let mut yuvPlaneCount: i32 = 3 as i32;
        if (*image).yuvFormat as u32
            == AVIF_PIXEL_FORMAT_YUV400 as i32 as u32
        {
            yuvPlaneCount = 1 as i32;
        }
        if aomImageAllocated != 0 {
            let mut bytesPerPixel: u32 = (if (*image).depth > 8 as u32 {
                2 as i32
            } else {
                1 as i32
            }) as u32;
            let mut yuvPlane: i32 = 0 as i32;
            while yuvPlane < yuvPlaneCount {
                let mut planeWidth: u32 = avifImagePlaneWidth(image, yuvPlane);
                let mut planeHeight: u32 = avifImagePlaneHeight(image, yuvPlane);
                let mut bytesPerRow_0: u32 = bytesPerPixel.wrapping_mul(planeWidth);
                let mut j_0: u32 = 0 as u32;
                while j_0 < planeHeight {
                    let mut srcRow: *const u8 = &mut *(*((*image).yuvPlanes)
                        .as_ptr()
                        .offset(yuvPlane as isize))
                        .offset(
                            (j_0 as usize)
                                .wrapping_mul(
                                    *((*image).yuvRowBytes).as_ptr().offset(yuvPlane as isize)
                                        as usize,
                                ) as isize,
                        ) as *mut u8;
                    let mut dstRow: *mut u8 = &mut *(*(aomImage.planes)
                        .as_mut_ptr()
                        .offset(yuvPlane as isize))
                        .offset(
                            (j_0 as usize)
                                .wrapping_mul(
                                    *(aomImage.stride).as_mut_ptr().offset(yuvPlane as isize)
                                        as usize,
                                ) as isize,
                        ) as *mut u8;
                    memcpy(
                        dstRow as *mut core::ffi::c_void,
                        srcRow as *const core::ffi::c_void,
                        bytesPerRow_0 as usize,
                    );
                    j_0 = j_0.wrapping_add(1);
                }
                yuvPlane += 1;
            }
        } else {
            let mut yuvPlane_0: i32 = 0 as i32;
            while yuvPlane_0 < yuvPlaneCount {
                aomImage.planes[yuvPlane_0 as usize] = (*image)
                    .yuvPlanes[yuvPlane_0 as usize] as *mut u8;
                aomImage.stride[yuvPlane_0 as usize] = (*image)
                    .yuvRowBytes[yuvPlane_0 as usize] as i32;
                yuvPlane_0 += 1;
            }
        }
    }
    let mut encodeFlags: aom_enc_frame_flags_t = 0 as aom_enc_frame_flags_t;
    if addImageFlags
        & AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME as i32 as avifAddImageFlags
        != 0
    {
        encodeFlags |= AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t;
    }
    if (*(*codec).internal).currentLayer > 0 as u32 {
        encodeFlags
            |= (AOM_EFLAG_NO_REF_GF | AOM_EFLAG_NO_REF_ARF | AOM_EFLAG_NO_REF_BWD
                | AOM_EFLAG_NO_REF_ARF2 | AOM_EFLAG_NO_UPD_GF | AOM_EFLAG_NO_UPD_ARF)
                as aom_enc_frame_flags_t;
    }
    let mut encodeErr: aom_codec_err_t = aom_codec_encode(
        &mut (*(*codec).internal).encoder,
        &mut aomImage,
        0 as aom_codec_pts_t,
        1 as core::ffi::c_ulong,
        encodeFlags,
    );
    if aomImageAllocated != 0 {
        aom_img_free(&mut aomImage);
    }
    if encodeErr as u32
        != AOM_CODEC_OK as i32 as u32
    {
        aomDiagPrintf(
            (*codec).diag,
            b"aom_codec_encode()\0" as *const u8 as *const core::ffi::c_char,
            &mut (*(*codec).internal).encoder,
        );
        return AVIF_RESULT_UNKNOWN_ERROR;
    }
    let mut iter: aom_codec_iter_t = 0 as aom_codec_iter_t;
    loop {
        let mut pkt: *const aom_codec_cx_pkt_t = aom_codec_get_cx_data(
            &mut (*(*codec).internal).encoder,
            &mut iter,
        );
        if pkt.is_null() {
            break;
        }
        if (*pkt).kind as u32
            == AOM_CODEC_CX_FRAME_PKT as i32 as u32
        {
            let result__: avifResult = avifCodecEncodeOutputAddSample(
                output,
                (*pkt).data.frame.buf as *const u8,
                (*pkt).data.frame.sz,
                ((*pkt).data.frame.flags & 0x1 as aom_codec_frame_flags_t) as avifBool,
            ) as avifResult;
            if result__ as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result__;
            }
        }
    }
    if addImageFlags
        & AVIF_ADD_IMAGE_FLAG_SINGLE as i32 as avifAddImageFlags != 0
        || (*encoder).extraLayerCount > 0 as u32
            && (*encoder).extraLayerCount == (*(*codec).internal).currentLayer
    {
        if aomCodecEncodeFinish(codec, output) == 0 {
            return AVIF_RESULT_UNKNOWN_ERROR;
        }
        aom_codec_destroy(&mut (*(*codec).internal).encoder);
        (*(*codec).internal).encoderInitialized = AVIF_FALSE as avifBool;
    }
    if (*encoder).extraLayerCount > 0 as u32 {
        (*(*codec).internal).currentLayer = ((*(*codec).internal).currentLayer)
            .wrapping_add(1);
    }
    return AVIF_RESULT_OK;
}
#[cfg(feature = "codec-aom-encode")]
unsafe extern "C" fn aomCodecEncodeFinish(
    mut codec: *mut avifCodec,
    mut output: *mut avifCodecEncodeOutput,
) -> avifBool {
    if (*(*codec).internal).encoderInitialized == 0 {
        return AVIF_TRUE;
    }
    loop {
        if aom_codec_encode(
            &mut (*(*codec).internal).encoder,
            0 as *const aom_image_t,
            0 as aom_codec_pts_t,
            1 as core::ffi::c_ulong,
            0 as aom_enc_frame_flags_t,
        ) as u32 != AOM_CODEC_OK as i32 as u32
        {
            aomDiagPrintf(
                (*codec).diag,
                b"aom_codec_encode() with img=NULL\0" as *const u8
                    as *const core::ffi::c_char,
                &mut (*(*codec).internal).encoder,
            );
            return AVIF_FALSE;
        }
        let mut gotPacket: avifBool = AVIF_FALSE;
        let mut iter: aom_codec_iter_t = 0 as aom_codec_iter_t;
        loop {
            let mut pkt: *const aom_codec_cx_pkt_t = aom_codec_get_cx_data(
                &mut (*(*codec).internal).encoder,
                &mut iter,
            );
            if pkt.is_null() {
                break;
            }
            if (*pkt).kind as u32
                == AOM_CODEC_CX_FRAME_PKT as i32 as u32
            {
                gotPacket = AVIF_TRUE as avifBool;
                let result: avifResult = avifCodecEncodeOutputAddSample(
                    output,
                    (*pkt).data.frame.buf as *const u8,
                    (*pkt).data.frame.sz,
                    ((*pkt).data.frame.flags
                        & AOM_FRAME_IS_KEY as aom_codec_frame_flags_t) as avifBool,
                ) as avifResult;
                if result as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    avifDiagnosticsPrintf(
                        (*codec).diag,
                        b"avifCodecEncodeOutputAddSample() failed: %s\0" as *const u8
                            as *const core::ffi::c_char,
                        avifResultToString(result),
                    );
                    return AVIF_FALSE;
                }
            }
        }
        if gotPacket == 0 {
            break;
        }
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecVersionAOM")]
pub unsafe extern "C" fn avifCodecVersionAOM() -> *const core::ffi::c_char {
    return aom_codec_version_str();
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecCreateAOM")]
pub unsafe extern "C" fn avifCodecCreateAOM() -> *mut avifCodec {
    let mut codec: *mut avifCodec = avifCalloc(
        1 as usize,
        ::core::mem::size_of::<avifCodec>() as usize,
    ) as *mut avifCodec;
    if codec.is_null() {
        return 0 as *mut avifCodec;
    }
    #[cfg(feature = "codec-aom-decode")]
    {
        (*codec).getNextImage = Some(
            aomCodecGetNextImage
                as unsafe extern "C" fn(
                    *mut avifCodec,
                    *const avifDecodeSample,
                    avifBool,
                    *mut avifBool,
                    *mut avifImage,
                ) -> avifBool,
        ) as avifCodecGetNextImageFunc;
    }
    #[cfg(feature = "codec-aom-encode")]
    {
        (*codec).encodeImage = Some(
            aomCodecEncodeImage
                as unsafe extern "C" fn(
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
        ) as avifCodecEncodeImageFunc;
        (*codec).encodeFinish = Some(
            aomCodecEncodeFinish
                as unsafe extern "C" fn(
                    *mut avifCodec,
                    *mut avifCodecEncodeOutput,
                ) -> avifBool,
        ) as avifCodecEncodeFinishFunc;
    }
    (*codec).destroyInternal = Some(
        aomCodecDestroyInternal as unsafe extern "C" fn(*mut avifCodec) -> (),
    ) as avifCodecDestroyInternalFunc;
    (*codec).internal = avifCalloc(
        1 as usize,
        ::core::mem::size_of::<avifCodecInternal>() as usize,
    ) as *mut avifCodecInternal;
    if ((*codec).internal).is_null() {
        avifFree(codec as *mut core::ffi::c_void);
        return 0 as *mut avifCodec;
    }
    return codec;
}
unsafe extern "C" fn run_static_initializers() {
    scalingModeMapSize = (::core::mem::size_of::<[aomScalingModeMapList; 7]>() as usize)
        .wrapping_div(::core::mem::size_of::<aomScalingModeMapList>() as usize)
        as i32;
}
#[used]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
#[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(libavif_rs_asan, sanitize(address = "off"))]
static INIT_ARRAY: [unsafe extern "C" fn(); 1] = [run_static_initializers];
