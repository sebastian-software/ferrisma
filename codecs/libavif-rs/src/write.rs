// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/write.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifAlloc")]
    fn avifAlloc(size: usize) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifFree")]
    fn avifFree(p: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWDataRealloc")]
    fn avifRWDataRealloc(raw: *mut avifRWData, newSize: usize) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWDataSet")]
    fn avifRWDataSet(
        raw: *mut avifRWData,
        data: *const u8,
        len: usize,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWDataFree")]
    fn avifRWDataFree(raw: *mut avifRWData);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifGetExifTiffHeaderOffset")]
    fn avifGetExifTiffHeaderOffset(
        exif: *const u8,
        exifSize: usize,
        offset: *mut usize,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifDiagnosticsClearError")]
    fn avifDiagnosticsClearError(diag: *mut avifDiagnostics);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCropRectFromCleanApertureBox")]
    fn avifCropRectFromCleanApertureBox(
        cropRect: *mut avifCropRect,
        clap: *const avifCleanApertureBox,
        imageW: u32,
        imageH: u32,
        diag: *mut avifDiagnostics,
    ) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageCreate")]
    fn avifImageCreate(
        width: u32,
        height: u32,
        depth: u32,
        yuvFormat: avifPixelFormat,
    ) -> *mut avifImage;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageCreateEmpty")]
    fn avifImageCreateEmpty() -> *mut avifImage;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageCopy")]
    fn avifImageCopy(
        dstImage: *mut avifImage,
        srcImage: *const avifImage,
        planes: avifPlanesFlags,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageDestroy")]
    fn avifImageDestroy(image: *mut avifImage);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageAllocatePlanes")]
    fn avifImageAllocatePlanes(
        image: *mut avifImage,
        planes: avifPlanesFlags,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCodecName")]
    fn avifCodecName(
        choice: avifCodecChoice,
        requiredFlags: avifCodecFlags,
    ) -> *const core::ffi::c_char;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageUsesU16")]
    fn avifImageUsesU16(image: *const avifImage) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageIsOpaque")]
    fn avifImageIsOpaque(image: *const avifImage) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImagePlane")]
    fn avifImagePlane(
        image: *const avifImage,
        channel: i32,
    ) -> *mut u8;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImagePlaneRowBytes")]
    fn avifImagePlaneRowBytes(
        image: *const avifImage,
        channel: i32,
    ) -> u32;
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
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifHTONL")]
    fn avifHTONL(l: u32) -> u32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifArrayCreate")]
    fn avifArrayCreate(
        arrayStruct: *mut core::ffi::c_void,
        elementSize: u32,
        initialCapacity: u32,
    ) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifArrayPush")]
    fn avifArrayPush(arrayStruct: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifArrayPop")]
    fn avifArrayPop(arrayStruct: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifArrayDestroy")]
    fn avifArrayDestroy(arrayStruct: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifSampleTransformRecipeToExpression")]
    fn avifSampleTransformRecipeToExpression(
        recipe: avifSampleTransformRecipe,
        expression: *mut avifSampleTransformExpression,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageApplyOperations")]
    fn avifImageApplyOperations(
        dstImage: *mut avifImage,
        bitDepth: avifSampleTransformBitDepth,
        numTokens: u32,
        tokens: *const avifSampleTransformToken,
        numInputImageItems: u8,
        inputImageItems: *mut *const avifImage,
        planes: avifPlanesFlags,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifIsAlpha")]
    fn avifIsAlpha(itemCategory: avifItemCategory) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifAreGridDimensionsValid")]
    fn avifAreGridDimensionsValid(
        yuvFormat: avifPixelFormat,
        imageW: u32,
        imageH: u32,
        tileW: u32,
        tileH: u32,
        diag: *mut avifDiagnostics,
    ) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCodecSpecificOptionsCreate")]
    fn avifCodecSpecificOptionsCreate() -> *mut avifCodecSpecificOptions;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCodecSpecificOptionsClear")]
    fn avifCodecSpecificOptionsClear(csOptions: *mut avifCodecSpecificOptions);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCodecSpecificOptionsDestroy")]
    fn avifCodecSpecificOptionsDestroy(csOptions: *mut avifCodecSpecificOptions);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCodecSpecificOptionsSet")]
    fn avifCodecSpecificOptionsSet(
        csOptions: *mut avifCodecSpecificOptions,
        key: *const core::ffi::c_char,
        value: *const core::ffi::c_char,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCodecTypeFromChoice")]
    fn avifCodecTypeFromChoice(
        choice: avifCodecChoice,
        requiredFlags: avifCodecFlags,
    ) -> avifCodecType;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCodecCreate")]
    fn avifCodecCreate(
        choice: avifCodecChoice,
        requiredFlags: avifCodecFlags,
        codec: *mut *mut avifCodec,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifCodecDestroy")]
    fn avifCodecDestroy(codec: *mut avifCodec);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifDiagnosticsPrintf")]
    fn avifDiagnosticsPrintf(
        diag: *mut avifDiagnostics,
        format: *const core::ffi::c_char,
        ...
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamStart")]
    fn avifRWStreamStart(stream: *mut avifRWStream, raw: *mut avifRWData);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamOffset")]
    fn avifRWStreamOffset(stream: *const avifRWStream) -> usize;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamSetOffset")]
    fn avifRWStreamSetOffset(stream: *mut avifRWStream, offset: usize);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamFinishWrite")]
    fn avifRWStreamFinishWrite(stream: *mut avifRWStream);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamWrite")]
    fn avifRWStreamWrite(
        stream: *mut avifRWStream,
        data: *const core::ffi::c_void,
        size: usize,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamWriteChars")]
    fn avifRWStreamWriteChars(
        stream: *mut avifRWStream,
        chars: *const core::ffi::c_char,
        size: usize,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamWriteBox")]
    fn avifRWStreamWriteBox(
        stream: *mut avifRWStream,
        type_0: *const core::ffi::c_char,
        contentSize: usize,
        marker: *mut avifBoxMarker,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamWriteFullBox")]
    fn avifRWStreamWriteFullBox(
        stream: *mut avifRWStream,
        type_0: *const core::ffi::c_char,
        contentSize: usize,
        version: i32,
        flags: u32,
        marker: *mut avifBoxMarker,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamFinishBox")]
    fn avifRWStreamFinishBox(
        stream: *mut avifRWStream,
        marker: avifBoxMarker,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamWriteU8")]
    fn avifRWStreamWriteU8(stream: *mut avifRWStream, v: u8) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamWriteU16")]
    fn avifRWStreamWriteU16(stream: *mut avifRWStream, v: u16) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamWriteU32")]
    fn avifRWStreamWriteU32(stream: *mut avifRWStream, v: u32) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamWriteU64")]
    fn avifRWStreamWriteU64(stream: *mut avifRWStream, v: u64) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamWriteZeros")]
    fn avifRWStreamWriteZeros(
        stream: *mut avifRWStream,
        byteCount: usize,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWStreamWriteBits")]
    fn avifRWStreamWriteBits(
        stream: *mut avifRWStream,
        v: u32,
        bitCount: usize,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifSequenceHeaderParse")]
    fn avifSequenceHeaderParse(
        header: *mut avifSequenceHeader,
        sample: *const avifROData,
        codecType: avifCodecType,
    ) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifGainMapValidateMetadata")]
    fn avifGainMapValidateMetadata(
        gainMap: *const avifGainMap,
        diag: *mut avifDiagnostics,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifSameGainMapMetadata")]
    fn avifSameGainMapMetadata(a: *const avifGainMap, b: *const avifGainMap) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifSameGainMapAltMetadata")]
    fn avifSameGainMapAltMetadata(
        a: *const avifGainMap,
        b: *const avifGainMap,
    ) -> avifBool;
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
    fn strlen(__s: *const core::ffi::c_char) -> usize;
}
#[repr(C)]
pub struct avifCodecInternal([u8; 0], core::marker::PhantomData<(*mut u8, core::marker::PhantomPinned)>);
pub type __darwin_time_t = core::ffi::c_long;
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
pub type avifHeaderFormat = u32;
pub const AVIF_HEADER_FULL: avifHeaderFormat = 0;
pub const AVIF_HEADER_DEFAULT: avifHeaderFormat = 0;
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
pub type avifTransformFlag = u32;
pub const AVIF_TRANSFORM_IMIR: avifTransformFlag = 8;
pub const AVIF_TRANSFORM_IROT: avifTransformFlag = 4;
pub const AVIF_TRANSFORM_CLAP: avifTransformFlag = 2;
pub const AVIF_TRANSFORM_PASP: avifTransformFlag = 1;
pub const AVIF_TRANSFORM_NONE: avifTransformFlag = 0;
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
pub type avifCodecFlag = u32;
pub const AVIF_CODEC_FLAG_CAN_ENCODE: avifCodecFlag = 2;
pub const AVIF_CODEC_FLAG_CAN_DECODE: avifCodecFlag = 1;
pub type avifCodecFlags = u32;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifIOStats {
    pub colorOBUSize: usize,
    pub alphaOBUSize: usize,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderData {
    pub items: avifEncoderItemArray,
    pub frames: avifEncoderFrameArray,
    pub quality: i32,
    pub qualityAlpha: i32,
    pub qualityGainMap: i32,
    pub tileRowsLog2: i32,
    pub tileColsLog2: i32,
    pub lastEncoder: avifEncoder,
    pub lastQuality: i32,
    pub lastQualityAlpha: i32,
    pub lastTileRowsLog2: i32,
    pub lastTileColsLog2: i32,
    pub imageMetadata: *mut avifImage,
    pub altImageMetadata: *mut avifImage,
    pub lastItemID: u32,
    pub primaryItemID: u32,
    pub alternativeItemIDs: avifEncoderItemIdArray,
    pub singleImage: avifBool,
    pub alphaPresent: avifBool,
    pub gainMapSizeBytes: usize,
    pub imageItemType: *const core::ffi::c_char,
    pub configPropName: *const core::ffi::c_char,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderItemIdArray {
    pub itemID: *mut u32,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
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
pub struct avifEncoderFrameArray {
    pub frame: *mut avifEncoderFrame,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderFrame {
    pub durationInTimescales: u64,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderItemArray {
    pub item: *mut avifEncoderItem,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderItem {
    pub id: u32,
    pub type_0: [u8; 4],
    pub codec: *mut avifCodec,
    pub encodeOutput: *mut avifCodecEncodeOutput,
    pub metadataPayload: avifRWData,
    pub av1C: avifCodecConfigurationBox,
    pub cellIndex: u32,
    pub itemCategory: avifItemCategory,
    pub hiddenImage: avifBool,
    pub infeName: *const core::ffi::c_char,
    pub infeNameSize: usize,
    pub infeContentType: *const core::ffi::c_char,
    pub infeContentTypeSize: usize,
    pub mdatFixups: avifOffsetFixupArray,
    pub irefToID: u32,
    pub irefType: *const core::ffi::c_char,
    pub gridCols: u32,
    pub gridRows: u32,
    pub gridWidth: u32,
    pub gridHeight: u32,
    pub extraLayerCount: u32,
    pub dimgFromID: u32,
    pub associations: avifItemPropertyAssociationArray,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemPropertyAssociationArray {
    pub association: *mut avifItemPropertyAssociation,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemPropertyAssociation {
    pub property_index: u8,
    pub essential: avifBool,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifOffsetFixupArray {
    pub fixup: *mut avifOffsetFixup,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifOffsetFixup {
    pub offset: usize,
}
pub type avifItemCategory = u32;
pub const AVIF_ITEM_CATEGORY_COUNT: avifItemCategory = 8;
pub const AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_1_ALPHA: avifItemCategory = 7;
pub const AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA: avifItemCategory = 6;
pub const AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_1_COLOR: avifItemCategory = 5;
pub const AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR: avifItemCategory = 4;
pub const AVIF_ITEM_SAMPLE_TRANSFORM: avifItemCategory = 3;
pub const AVIF_ITEM_GAIN_MAP: avifItemCategory = 2;
pub const AVIF_ITEM_ALPHA: avifItemCategory = 1;
pub const AVIF_ITEM_COLOR: avifItemCategory = 0;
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
pub struct avifCodecEncodeOutput {
    pub samples: avifEncodeSampleArray,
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
pub struct avifEncodeSample {
    pub data: avifRWData,
    pub sync: avifBool,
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
pub type avifAddImageFlags = u32;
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
pub struct avifRWStream {
    pub raw: *mut avifRWData,
    pub offset: usize,
    pub numUsedBitsInPartialByte: usize,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemPropertyDedup {
    pub properties: avifItemPropertyArray,
    pub s: avifRWStream,
    pub buffer: avifRWData,
    pub nextIndex: u8,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemPropertyArray {
    pub property: *mut avifItemProperty,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifItemProperty {
    pub index: u8,
    pub offset: usize,
    pub size: usize,
}
pub type avifBoxMarker = usize;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifEncoderItemReferenceArray {
    pub ref_0: *mut avifEncoderItemReference,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
pub type avifEncoderItemReference = *mut avifEncoderItem;
#[allow(deprecated)]
pub type time_t = libc::time_t;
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
pub type avifCodecType = u32;
pub const AVIF_CODEC_TYPE_AV1: avifCodecType = 1;
pub const AVIF_CODEC_TYPE_UNKNOWN: avifCodecType = 0;
pub const AVIF_ADD_IMAGE_FLAG_SINGLE: avifAddImageFlag = 2;
pub const AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME: avifAddImageFlag = 1;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTransformToken {
    pub type_0: avifSampleTransformTokenType,
    pub constant: i32,
    pub inputImageItemIndex: u8,
}
pub type avifSampleTransformTokenType = u32;
pub const AVIF_SAMPLE_TRANSFORM_RESERVED: avifSampleTransformTokenType = 138;
pub const AVIF_SAMPLE_TRANSFORM_LAST_BINARY_OPERATOR: avifSampleTransformTokenType = 137;
pub const AVIF_SAMPLE_TRANSFORM_MAX: avifSampleTransformTokenType = 137;
pub const AVIF_SAMPLE_TRANSFORM_MIN: avifSampleTransformTokenType = 136;
pub const AVIF_SAMPLE_TRANSFORM_POW: avifSampleTransformTokenType = 135;
pub const AVIF_SAMPLE_TRANSFORM_XOR: avifSampleTransformTokenType = 134;
pub const AVIF_SAMPLE_TRANSFORM_OR: avifSampleTransformTokenType = 133;
pub const AVIF_SAMPLE_TRANSFORM_AND: avifSampleTransformTokenType = 132;
pub const AVIF_SAMPLE_TRANSFORM_QUOTIENT: avifSampleTransformTokenType = 131;
pub const AVIF_SAMPLE_TRANSFORM_PRODUCT: avifSampleTransformTokenType = 130;
pub const AVIF_SAMPLE_TRANSFORM_DIFFERENCE: avifSampleTransformTokenType = 129;
pub const AVIF_SAMPLE_TRANSFORM_SUM: avifSampleTransformTokenType = 128;
pub const AVIF_SAMPLE_TRANSFORM_FIRST_BINARY_OPERATOR: avifSampleTransformTokenType = 128;
pub const AVIF_SAMPLE_TRANSFORM_LAST_UNARY_OPERATOR: avifSampleTransformTokenType = 67;
pub const AVIF_SAMPLE_TRANSFORM_BSR: avifSampleTransformTokenType = 67;
pub const AVIF_SAMPLE_TRANSFORM_NOT: avifSampleTransformTokenType = 66;
pub const AVIF_SAMPLE_TRANSFORM_ABSOLUTE: avifSampleTransformTokenType = 65;
pub const AVIF_SAMPLE_TRANSFORM_NEGATION: avifSampleTransformTokenType = 64;
pub const AVIF_SAMPLE_TRANSFORM_FIRST_UNARY_OPERATOR: avifSampleTransformTokenType = 64;
pub const AVIF_SAMPLE_TRANSFORM_LAST_INPUT_IMAGE_ITEM_INDEX: avifSampleTransformTokenType = 32;
pub const AVIF_SAMPLE_TRANSFORM_FIRST_INPUT_IMAGE_ITEM_INDEX: avifSampleTransformTokenType = 1;
pub const AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX: avifSampleTransformTokenType = 1;
pub const AVIF_SAMPLE_TRANSFORM_CONSTANT: avifSampleTransformTokenType = 0;
pub type avifSampleTransformBitDepth = u32;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_64: avifSampleTransformBitDepth = 3;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32: avifSampleTransformBitDepth = 2;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_16: avifSampleTransformBitDepth = 1;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_8: avifSampleTransformBitDepth = 0;
pub const AVIF_ENCODER_CHANGE_CODEC_SPECIFIC: avifEncoderChange = 1073741824;
pub const AVIF_ENCODER_CHANGE_SCALING_MODE: avifEncoderChange = 256;
pub const AVIF_ENCODER_CHANGE_TILE_COLS_LOG2: avifEncoderChange = 32;
pub const AVIF_ENCODER_CHANGE_TILE_ROWS_LOG2: avifEncoderChange = 16;
pub const AVIF_ENCODER_CHANGE_MAX_QUANTIZER_ALPHA: avifEncoderChange = 8;
pub const AVIF_ENCODER_CHANGE_MIN_QUANTIZER_ALPHA: avifEncoderChange = 4;
pub const AVIF_ENCODER_CHANGE_MAX_QUANTIZER: avifEncoderChange = 2;
pub const AVIF_ENCODER_CHANGE_MIN_QUANTIZER: avifEncoderChange = 1;
pub const AVIF_ENCODER_CHANGE_QUALITY_ALPHA: avifEncoderChange = 128;
pub const AVIF_ENCODER_CHANGE_QUALITY: avifEncoderChange = 64;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifSampleTransformExpression {
    pub tokens: *mut avifSampleTransformToken,
    pub elementSize: u32,
    pub count: u32,
    pub capacity: u32,
}
pub type avifAddImageFlag = u32;
pub const AVIF_ADD_IMAGE_FLAG_NONE: avifAddImageFlag = 0;
pub type avifEncoderChange = u32;
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const UINT16_MAX: i32 = 65535 as i32;
pub const UINT64_MAX: u64 = 18446744073709551615
    as u64;
pub const AVIF_TRUE: i32 = 1 as i32;
pub const AVIF_FALSE: i32 = 0 as i32;
pub const AVIF_DEFAULT_IMAGE_SIZE_LIMIT: i32 = 16384 as i32
    * 16384 as i32;
pub const AVIF_DEFAULT_IMAGE_DIMENSION_LIMIT: i32 = 32768
    as i32;
pub const AVIF_QUALITY_DEFAULT: i32 = -(1 as i32);
pub const AVIF_QUALITY_LOSSLESS: i32 = 100 as i32;
pub const AVIF_QUANTIZER_LOSSLESS: i32 = 0 as i32;
pub const AVIF_QUANTIZER_BEST_QUALITY: i32 = 0 as i32;
pub const AVIF_QUANTIZER_WORST_QUALITY: i32 = 63 as i32;
pub const AVIF_SPEED_DEFAULT: i32 = -(1 as i32);
pub const AVIF_REPETITION_COUNT_INFINITE: i32 = -(1 as i32);
pub const AVIF_MAX_AV1_LAYER_COUNT: i32 = 4 as i32;
pub const AVIF_URN_ALPHA0: [core::ffi::c_char; 44] = unsafe {
    ::core::mem::transmute::<
        [u8; 44],
        [core::ffi::c_char; 44],
    >(*b"urn:mpeg:mpegB:cicp:systems:auxiliary:alpha\0")
};
pub const AVIF_CONTENT_TYPE_XMP: [core::ffi::c_char; 20] = unsafe {
    ::core::mem::transmute::<
        [u8; 20],
        [core::ffi::c_char; 20],
    >(*b"application/rdf+xml\0")
};
pub const AVIF_SPATIAL_ID_UNSET: i32 = 0xff as i32;
pub const AVIF_INDEFINITE_DURATION64: u64 = UINT64_MAX;
static mut alphaURN: [core::ffi::c_char; 44] = AVIF_URN_ALPHA0;
static mut alphaURNSize: usize = unsafe {
    ::core::mem::size_of::<[core::ffi::c_char; 44]>() as usize
};
static mut xmpContentType: [core::ffi::c_char; 20] = AVIF_CONTENT_TYPE_XMP;
static mut xmpContentTypeSize: usize = unsafe {
    ::core::mem::size_of::<[core::ffi::c_char; 20]>() as usize
};
unsafe extern "C" fn floorLog2(mut n: u32) -> i32 {
    let mut count: i32 = 0 as i32;
    while n != 0 as u32 {
        count += 1;
        n >>= 1 as i32;
    }
    return count - 1 as i32;
}
unsafe extern "C" fn splitTilesLog2(
    mut dim1: u32,
    mut dim2: u32,
    mut tilesLog2: i32,
    mut tileDim1Log2: *mut i32,
    mut tileDim2Log2: *mut i32,
) {
    let mut ratio: u32 = dim1.wrapping_div(dim2);
    let mut diffLog2: i32 = floorLog2(ratio);
    let mut subtract: i32 = tilesLog2 - diffLog2;
    if subtract < 0 as i32 {
        subtract = 0 as i32;
    }
    *tileDim2Log2 = subtract / 2 as i32;
    *tileDim1Log2 = tilesLog2 - *tileDim2Log2;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifSetTileConfiguration")]
pub unsafe extern "C" fn avifSetTileConfiguration(
    mut threads: i32,
    mut width: u32,
    mut height: u32,
    mut tileRowsLog2: *mut i32,
    mut tileColsLog2: *mut i32,
) {
    *tileRowsLog2 = 0 as i32;
    *tileColsLog2 = 0 as i32;
    if threads > 1 as i32 {
        let kMinTileArea: u32 = (512 as i32 * 512 as i32)
            as u32;
        let kMaxTiles: u32 = 32 as u32;
        let imageArea: u64 = (width as u64).wrapping_mul(height as u64);
        let mut tiles: u32 = imageArea
            .wrapping_add(kMinTileArea as u64)
            .wrapping_sub(1 as u64)
            .wrapping_div(kMinTileArea as u64) as u32;
        if tiles > kMaxTiles {
            tiles = kMaxTiles;
        }
        if tiles > threads as u32 {
            tiles = threads as u32;
        }
        let mut tilesLog2: i32 = floorLog2(tiles);
        if width >= height {
            splitTilesLog2(width, height, tilesLog2, tileColsLog2, tileRowsLog2);
        } else {
            splitTilesLog2(height, width, tilesLog2, tileRowsLog2, tileColsLog2);
        }
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecEncodeOutputCreate")]
pub unsafe extern "C" fn avifCodecEncodeOutputCreate() -> *mut avifCodecEncodeOutput {
    let mut encodeOutput: *mut avifCodecEncodeOutput = avifAlloc(
        ::core::mem::size_of::<avifCodecEncodeOutput>() as usize,
    ) as *mut avifCodecEncodeOutput;
    if encodeOutput.is_null() {
        return 0 as *mut avifCodecEncodeOutput;
    }
    memset(
        encodeOutput as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifCodecEncodeOutput>() as usize,
    );
    if avifArrayCreate(
        &mut (*encodeOutput).samples as *mut avifEncodeSampleArray
            as *mut core::ffi::c_void,
        ::core::mem::size_of::<avifEncodeSample>() as u32,
        1 as u32,
    ) == 0
    {
        avifCodecEncodeOutputDestroy(encodeOutput);
        return 0 as *mut avifCodecEncodeOutput;
    }
    return encodeOutput;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecEncodeOutputAddSample")]
pub unsafe extern "C" fn avifCodecEncodeOutputAddSample(
    mut encodeOutput: *mut avifCodecEncodeOutput,
    mut data: *const u8,
    mut len: usize,
    mut sync: avifBool,
) -> avifResult {
    let mut sample: *mut avifEncodeSample = avifArrayPush(
        &mut (*encodeOutput).samples as *mut avifEncodeSampleArray
            as *mut core::ffi::c_void,
    ) as *mut avifEncodeSample;
    if sample.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let result: avifResult = avifRWDataSet(&mut (*sample).data, data, len) as avifResult;
    if result as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        avifArrayPop(
            &mut (*encodeOutput).samples as *mut avifEncodeSampleArray
                as *mut core::ffi::c_void,
        );
        return result;
    }
    (*sample).sync = sync;
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecEncodeOutputDestroy")]
pub unsafe extern "C" fn avifCodecEncodeOutputDestroy(
    mut encodeOutput: *mut avifCodecEncodeOutput,
) {
    let mut sampleIndex: u32 = 0 as u32;
    while sampleIndex < (*encodeOutput).samples.count {
        avifRWDataFree(
            &mut (*((*encodeOutput).samples.sample).offset(sampleIndex as isize)).data,
        );
        sampleIndex = sampleIndex.wrapping_add(1);
    }
    avifArrayDestroy(
        &mut (*encodeOutput).samples as *mut avifEncodeSampleArray
            as *mut core::ffi::c_void,
    );
    avifFree(encodeOutput as *mut core::ffi::c_void);
}
unsafe extern "C" fn avifEncoderDataCreate() -> *mut avifEncoderData {
    let mut data: *mut avifEncoderData = avifAlloc(
        ::core::mem::size_of::<avifEncoderData>() as usize,
    ) as *mut avifEncoderData;
    if data.is_null() {
        return 0 as *mut avifEncoderData;
    }
    memset(
        data as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifEncoderData>() as usize,
    );
    (*data).imageMetadata = avifImageCreateEmpty();
    if !((*data).imageMetadata).is_null() {
        (*data).altImageMetadata = avifImageCreateEmpty();
        if !((*data).altImageMetadata).is_null() {
            if !(avifArrayCreate(
                &mut (*data).items as *mut avifEncoderItemArray
                    as *mut core::ffi::c_void,
                ::core::mem::size_of::<avifEncoderItem>() as u32,
                8 as u32,
            ) == 0)
            {
                if !(avifArrayCreate(
                    &mut (*data).frames as *mut avifEncoderFrameArray
                        as *mut core::ffi::c_void,
                    ::core::mem::size_of::<avifEncoderFrame>() as u32,
                    1 as u32,
                ) == 0)
                {
                    if !(avifArrayCreate(
                        &mut (*data).alternativeItemIDs as *mut avifEncoderItemIdArray
                            as *mut core::ffi::c_void,
                        ::core::mem::size_of::<u32>() as u32,
                        1 as u32,
                    ) == 0)
                    {
                        return data;
                    }
                }
            }
        }
    }
    avifEncoderDataDestroy(data);
    return 0 as *mut avifEncoderData;
}
unsafe extern "C" fn avifEncoderDataCreateItem(
    mut data: *mut avifEncoderData,
    mut type_0: *const core::ffi::c_char,
    mut infeName: *const core::ffi::c_char,
    mut infeNameSize: usize,
    mut cellIndex: u32,
    mut itemPtr: *mut *mut avifEncoderItem,
) -> avifResult {
    if !((*data).lastItemID != 4294967295 as u32) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let mut item: *mut avifEncoderItem = avifArrayPush(
        &mut (*data).items as *mut avifEncoderItemArray as *mut core::ffi::c_void,
    ) as *mut avifEncoderItem;
    if item.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*data).lastItemID = ((*data).lastItemID).wrapping_add(1);
    (*item).id = (*data).lastItemID;
    memcpy(
        ((*item).type_0).as_mut_ptr() as *mut core::ffi::c_void,
        type_0 as *const core::ffi::c_void,
        ::core::mem::size_of::<[u8; 4]>() as usize,
    );
    (*item).infeName = infeName;
    (*item).infeNameSize = infeNameSize;
    (*item).encodeOutput = avifCodecEncodeOutputCreate();
    if !((*item).encodeOutput).is_null() {
        (*item).cellIndex = cellIndex;
        if !(avifArrayCreate(
            &mut (*item).mdatFixups as *mut avifOffsetFixupArray
                as *mut core::ffi::c_void,
            ::core::mem::size_of::<avifOffsetFixup>() as u32,
            4 as u32,
        ) == 0)
        {
            if !(avifArrayCreate(
                &mut (*item).associations as *mut avifItemPropertyAssociationArray
                    as *mut core::ffi::c_void,
                ::core::mem::size_of::<avifItemPropertyAssociation>() as u32,
                4 as u32,
            ) == 0)
            {
                *itemPtr = item;
                return AVIF_RESULT_OK;
            }
        }
    }
    if !((*item).encodeOutput).is_null() {
        avifCodecEncodeOutputDestroy((*item).encodeOutput);
    }
    avifArrayDestroy(
        &mut (*item).mdatFixups as *mut avifOffsetFixupArray as *mut core::ffi::c_void,
    );
    (*data).lastItemID = ((*data).lastItemID).wrapping_sub(1);
    avifArrayPop(
        &mut (*data).items as *mut avifEncoderItemArray as *mut core::ffi::c_void,
    );
    return AVIF_RESULT_OUT_OF_MEMORY;
}
unsafe extern "C" fn avifEncoderDataFindItemByID(
    mut data: *mut avifEncoderData,
    mut id: u32,
) -> *mut avifEncoderItem {
    let mut itemIndex: u32 = 0 as u32;
    while itemIndex < (*data).items.count {
        let mut item: *mut avifEncoderItem = &mut *((*data).items.item)
            .offset(itemIndex as isize) as *mut avifEncoderItem;
        if (*item).id == id {
            return item;
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    return 0 as *mut avifEncoderItem;
}
unsafe extern "C" fn avifEncoderDataDestroy(mut data: *mut avifEncoderData) {
    let mut i: u32 = 0 as u32;
    while i < (*data).items.count {
        let mut item: *mut avifEncoderItem = &mut *((*data).items.item)
            .offset(i as isize) as *mut avifEncoderItem;
        if !((*item).codec).is_null() {
            avifCodecDestroy((*item).codec);
        }
        avifCodecEncodeOutputDestroy((*item).encodeOutput);
        avifRWDataFree(&mut (*item).metadataPayload);
        avifArrayDestroy(
            &mut (*item).mdatFixups as *mut avifOffsetFixupArray
                as *mut core::ffi::c_void,
        );
        avifArrayDestroy(
            &mut (*item).associations as *mut avifItemPropertyAssociationArray
                as *mut core::ffi::c_void,
        );
        i = i.wrapping_add(1);
    }
    if !((*data).imageMetadata).is_null() {
        avifImageDestroy((*data).imageMetadata);
    }
    if !((*data).altImageMetadata).is_null() {
        avifImageDestroy((*data).altImageMetadata);
    }
    avifArrayDestroy(
        &mut (*data).items as *mut avifEncoderItemArray as *mut core::ffi::c_void,
    );
    avifArrayDestroy(
        &mut (*data).frames as *mut avifEncoderFrameArray as *mut core::ffi::c_void,
    );
    avifArrayDestroy(
        &mut (*data).alternativeItemIDs as *mut avifEncoderItemIdArray
            as *mut core::ffi::c_void,
    );
    avifFree(data as *mut core::ffi::c_void);
}
unsafe extern "C" fn avifEncoderItemAddMdatFixup(
    mut item: *mut avifEncoderItem,
    mut s: *const avifRWStream,
) -> avifResult {
    let mut fixup: *mut avifOffsetFixup = avifArrayPush(
        &mut (*item).mdatFixups as *mut avifOffsetFixupArray as *mut core::ffi::c_void,
    ) as *mut avifOffsetFixup;
    if fixup.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*fixup).offset = avifRWStreamOffset(s);
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifItemPropertyDedupCreate() -> *mut avifItemPropertyDedup {
    let mut dedup: *mut avifItemPropertyDedup = avifAlloc(
        ::core::mem::size_of::<avifItemPropertyDedup>() as usize,
    ) as *mut avifItemPropertyDedup;
    if dedup.is_null() {
        return 0 as *mut avifItemPropertyDedup;
    }
    memset(
        dedup as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifItemPropertyDedup>() as usize,
    );
    if avifArrayCreate(
        &mut (*dedup).properties as *mut avifItemPropertyArray as *mut core::ffi::c_void,
        ::core::mem::size_of::<avifItemProperty>() as u32,
        8 as u32,
    ) == 0
    {
        avifFree(dedup as *mut core::ffi::c_void);
        return 0 as *mut avifItemPropertyDedup;
    }
    if avifRWDataRealloc(&mut (*dedup).buffer, 2048 as usize) as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        avifArrayDestroy(
            &mut (*dedup).properties as *mut avifItemPropertyArray
                as *mut core::ffi::c_void,
        );
        avifFree(dedup as *mut core::ffi::c_void);
        return 0 as *mut avifItemPropertyDedup;
    }
    return dedup;
}
unsafe extern "C" fn avifItemPropertyDedupDestroy(
    mut dedup: *mut avifItemPropertyDedup,
) {
    avifArrayDestroy(
        &mut (*dedup).properties as *mut avifItemPropertyArray as *mut core::ffi::c_void,
    );
    avifRWDataFree(&mut (*dedup).buffer);
    avifFree(dedup as *mut core::ffi::c_void);
}
unsafe extern "C" fn avifItemPropertyDedupStart(mut dedup: *mut avifItemPropertyDedup) {
    avifRWStreamStart(&mut (*dedup).s, &mut (*dedup).buffer);
}
unsafe extern "C" fn avifItemPropertyDedupFinish(
    mut dedup: *mut avifItemPropertyDedup,
    mut outputStream: *mut avifRWStream,
    mut associations: *mut avifItemPropertyAssociationArray,
    mut essential: avifBool,
) -> avifResult {
    let mut propertyIndex: u8 = 0 as u8;
    let newPropertySize: usize = avifRWStreamOffset(&mut (*dedup).s) as usize;
    let mut i: usize = 0 as usize;
    while i < (*dedup).properties.count as usize {
        let mut property: *mut avifItemProperty = &mut *((*dedup).properties.property)
            .offset(i as isize) as *mut avifItemProperty;
        if (*property).size == newPropertySize
            && memcmp(
                &mut *((*(*outputStream).raw).data).offset((*property).offset as isize)
                    as *mut u8 as *const core::ffi::c_void,
                (*dedup).buffer.data as *const core::ffi::c_void,
                newPropertySize,
            ) == 0
        {
            propertyIndex = (*property).index;
            if !(propertyIndex as i32 != 0 as i32) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            break;
        } else {
            i = i.wrapping_add(1);
        }
    }
    if propertyIndex as i32 == 0 as i32 {
        let mut property_0: *mut avifItemProperty = avifArrayPush(
            &mut (*dedup).properties as *mut avifItemPropertyArray
                as *mut core::ffi::c_void,
        ) as *mut avifItemProperty;
        if property_0.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if !(((*dedup).nextIndex as i32)
            < ((1 as i32) << 7 as i32) - 1 as i32)
        {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        (*dedup).nextIndex = ((*dedup).nextIndex).wrapping_add(1);
        (*property_0).index = (*dedup).nextIndex;
        (*property_0).size = newPropertySize;
        (*property_0).offset = avifRWStreamOffset(outputStream);
        let result__: avifResult = avifRWStreamWrite(
            outputStream,
            (*dedup).buffer.data as *const core::ffi::c_void,
            newPropertySize,
        ) as avifResult;
        if result__ as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result__;
        }
        propertyIndex = (*property_0).index;
    }
    let mut association: *mut avifItemPropertyAssociation = avifArrayPush(
        associations as *mut core::ffi::c_void,
    ) as *mut avifItemPropertyAssociation;
    if association.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*association).property_index = propertyIndex;
    (*association).essential = essential;
    return AVIF_RESULT_OK;
}
static mut noScaling: avifScalingMode = {
    let mut init = avifScalingMode {
        horizontal: {
            let mut init = avifFraction {
                n: 1 as i32,
                d: 1 as i32,
            };
            init
        },
        vertical: {
            let mut init = avifFraction {
                n: 1 as i32,
                d: 1 as i32,
            };
            init
        },
    };
    init
};
unsafe extern "C" fn avifEncoderSizeIsSet(mut encoder: *const avifEncoder) -> avifBool {
    return ((*encoder).width != 0 as u32 || (*encoder).height != 0 as u32)
        as i32;
}
unsafe extern "C" fn avifScalingModeIsNoScaling(
    mut scalingMode: *const avifScalingMode,
) -> avifBool {
    return ((*scalingMode).horizontal.n == (*scalingMode).horizontal.d
        && (*scalingMode).vertical.n == (*scalingMode).vertical.d) as i32;
}
unsafe extern "C" fn avifImageHasEquivalentTransformProperties(
    mut lhs: *const avifImage,
    mut rhs: *const avifImage,
) -> avifBool {
    let lhsTransformFlags: u32 = (*lhs).transformFlags as u32
        & (AVIF_TRANSFORM_PASP as i32
            | AVIF_TRANSFORM_CLAP as i32
            | AVIF_TRANSFORM_IROT as i32
            | AVIF_TRANSFORM_IMIR as i32) as u32;
    let rhsTransformFlags: u32 = (*rhs).transformFlags as u32
        & (AVIF_TRANSFORM_PASP as i32
            | AVIF_TRANSFORM_CLAP as i32
            | AVIF_TRANSFORM_IROT as i32
            | AVIF_TRANSFORM_IMIR as i32) as u32;
    if lhsTransformFlags != rhsTransformFlags {
        return AVIF_FALSE;
    }
    if lhsTransformFlags & AVIF_TRANSFORM_PASP as i32 as u32 != 0
        && ((*lhs).pasp.hSpacing != (*rhs).pasp.hSpacing
            || (*lhs).pasp.vSpacing != (*rhs).pasp.vSpacing)
    {
        return AVIF_FALSE;
    }
    if lhsTransformFlags & AVIF_TRANSFORM_CLAP as i32 as u32 != 0
        && ((*lhs).clap.widthN != (*rhs).clap.widthN
            || (*lhs).clap.widthD != (*rhs).clap.widthD
            || (*lhs).clap.heightN != (*rhs).clap.heightN
            || (*lhs).clap.heightD != (*rhs).clap.heightD
            || (*lhs).clap.horizOffN != (*rhs).clap.horizOffN
            || (*lhs).clap.horizOffD != (*rhs).clap.horizOffD
            || (*lhs).clap.vertOffN != (*rhs).clap.vertOffN
            || (*lhs).clap.vertOffD != (*rhs).clap.vertOffD)
    {
        return AVIF_FALSE;
    }
    if lhsTransformFlags & AVIF_TRANSFORM_IROT as i32 as u32 != 0
        && (*lhs).irot.angle as i32 != (*rhs).irot.angle as i32
    {
        return AVIF_FALSE;
    }
    if lhsTransformFlags & AVIF_TRANSFORM_IMIR as i32 as u32 != 0
        && (*lhs).imir.axis as i32 != (*rhs).imir.axis as i32
    {
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderCreate")]
pub unsafe extern "C" fn avifEncoderCreate() -> *mut avifEncoder {
    let mut encoder: *mut avifEncoder = avifAlloc(
        ::core::mem::size_of::<avifEncoder>() as usize,
    ) as *mut avifEncoder;
    if encoder.is_null() {
        return 0 as *mut avifEncoder;
    }
    memset(
        encoder as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifEncoder>() as usize,
    );
    (*encoder).codecChoice = AVIF_CODEC_CHOICE_AUTO;
    (*encoder).maxThreads = 1 as i32;
    (*encoder).speed = AVIF_SPEED_DEFAULT;
    (*encoder).keyframeInterval = 0 as i32;
    (*encoder).timescale = 1 as u64;
    (*encoder).repetitionCount = AVIF_REPETITION_COUNT_INFINITE;
    (*encoder).quality = AVIF_QUALITY_DEFAULT;
    (*encoder).qualityAlpha = AVIF_QUALITY_DEFAULT;
    (*encoder).qualityGainMap = AVIF_QUALITY_DEFAULT;
    (*encoder).minQuantizer = AVIF_QUANTIZER_BEST_QUALITY;
    (*encoder).maxQuantizer = AVIF_QUANTIZER_WORST_QUALITY;
    (*encoder).minQuantizerAlpha = AVIF_QUANTIZER_BEST_QUALITY;
    (*encoder).maxQuantizerAlpha = AVIF_QUANTIZER_WORST_QUALITY;
    (*encoder).tileRowsLog2 = 0 as i32;
    (*encoder).tileColsLog2 = 0 as i32;
    (*encoder).autoTiling = AVIF_FALSE as avifBool;
    (*encoder).scalingMode = noScaling;
    (*encoder).data = avifEncoderDataCreate() as *mut avifEncoderData;
    (*encoder).csOptions = avifCodecSpecificOptionsCreate()
        as *mut avifCodecSpecificOptions;
    if ((*encoder).data).is_null() || ((*encoder).csOptions).is_null() {
        avifEncoderDestroy(encoder);
        return 0 as *mut avifEncoder;
    }
    (*encoder).headerFormat = AVIF_HEADER_DEFAULT as i32
        as avifHeaderFormatFlags;
    (*encoder).creationTime = 0 as u64;
    (*encoder).modificationTime = 0 as u64;
    (*encoder).sampleTransformRecipe = AVIF_SAMPLE_TRANSFORM_NONE;
    (*encoder).width = 0 as u32;
    (*encoder).height = 0 as u32;
    return encoder;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderDestroy")]
pub unsafe extern "C" fn avifEncoderDestroy(mut encoder: *mut avifEncoder) {
    if !((*encoder).csOptions).is_null() {
        avifCodecSpecificOptionsDestroy(
            (*encoder).csOptions as *mut avifCodecSpecificOptions,
        );
    }
    if !((*encoder).data).is_null() {
        avifEncoderDataDestroy((*encoder).data as *mut avifEncoderData);
    }
    avifFree(encoder as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderSetCodecSpecificOption")]
pub unsafe extern "C" fn avifEncoderSetCodecSpecificOption(
    mut encoder: *mut avifEncoder,
    mut key: *const core::ffi::c_char,
    mut value: *const core::ffi::c_char,
) -> avifResult {
    return avifCodecSpecificOptionsSet(
        (*encoder).csOptions as *mut avifCodecSpecificOptions,
        key,
        value,
    );
}
unsafe extern "C" fn avifEncoderBackupSettings(mut encoder: *mut avifEncoder) {
    let mut lastEncoder: *mut avifEncoder = &mut (*(*encoder).data).lastEncoder;
    (*lastEncoder).data = (*encoder).data;
    (*lastEncoder).codecChoice = (*encoder).codecChoice;
    (*lastEncoder).maxThreads = (*encoder).maxThreads;
    (*lastEncoder).speed = (*encoder).speed;
    (*lastEncoder).keyframeInterval = (*encoder).keyframeInterval;
    (*lastEncoder).timescale = (*encoder).timescale;
    (*lastEncoder).repetitionCount = (*encoder).repetitionCount;
    (*lastEncoder).extraLayerCount = (*encoder).extraLayerCount;
    (*lastEncoder).minQuantizer = (*encoder).minQuantizer;
    (*lastEncoder).maxQuantizer = (*encoder).maxQuantizer;
    (*lastEncoder).minQuantizerAlpha = (*encoder).minQuantizerAlpha;
    (*lastEncoder).maxQuantizerAlpha = (*encoder).maxQuantizerAlpha;
    (*(*encoder).data).lastQuality = (*(*encoder).data).quality;
    (*(*encoder).data).lastQualityAlpha = (*(*encoder).data).qualityAlpha;
    (*(*encoder).data).lastTileRowsLog2 = (*(*encoder).data).tileRowsLog2;
    (*(*encoder).data).lastTileColsLog2 = (*(*encoder).data).tileColsLog2;
    (*lastEncoder).scalingMode = (*encoder).scalingMode;
    (*lastEncoder).sampleTransformRecipe = (*encoder).sampleTransformRecipe;
    (*lastEncoder).width = (*encoder).width;
    (*lastEncoder).height = (*encoder).height;
}
unsafe extern "C" fn avifEncoderDetectChanges(
    mut encoder: *const avifEncoder,
    mut encoderChanges: *mut avifEncoderChanges,
) -> avifBool {
    let mut lastEncoder: *const avifEncoder = &mut (*(*encoder).data).lastEncoder;
    *encoderChanges = 0 as i32 as avifEncoderChanges;
    if ((*lastEncoder).data).is_null() {
        return AVIF_TRUE;
    }
    if (*lastEncoder).codecChoice as u32
        != (*encoder).codecChoice as u32
        || (*lastEncoder).maxThreads != (*encoder).maxThreads
        || (*lastEncoder).speed != (*encoder).speed
        || (*lastEncoder).keyframeInterval != (*encoder).keyframeInterval
        || (*lastEncoder).timescale != (*encoder).timescale
        || (*lastEncoder).repetitionCount != (*encoder).repetitionCount
        || (*lastEncoder).extraLayerCount != (*encoder).extraLayerCount
        || (*lastEncoder).width != (*encoder).width
        || (*lastEncoder).height != (*encoder).height
    {
        return AVIF_FALSE;
    }
    if (*(*encoder).data).lastQuality != (*(*encoder).data).quality {
        *encoderChanges |= AVIF_ENCODER_CHANGE_QUALITY as i32;
    }
    if (*(*encoder).data).lastQualityAlpha != (*(*encoder).data).qualityAlpha {
        *encoderChanges |= AVIF_ENCODER_CHANGE_QUALITY_ALPHA as i32;
    }
    if (*lastEncoder).minQuantizer != (*encoder).minQuantizer {
        *encoderChanges |= AVIF_ENCODER_CHANGE_MIN_QUANTIZER as i32;
    }
    if (*lastEncoder).maxQuantizer != (*encoder).maxQuantizer {
        *encoderChanges |= AVIF_ENCODER_CHANGE_MAX_QUANTIZER as i32;
    }
    if (*lastEncoder).minQuantizerAlpha != (*encoder).minQuantizerAlpha {
        *encoderChanges |= AVIF_ENCODER_CHANGE_MIN_QUANTIZER_ALPHA as i32;
    }
    if (*lastEncoder).maxQuantizerAlpha != (*encoder).maxQuantizerAlpha {
        *encoderChanges |= AVIF_ENCODER_CHANGE_MAX_QUANTIZER_ALPHA as i32;
    }
    if (*(*encoder).data).lastTileRowsLog2 != (*(*encoder).data).tileRowsLog2 {
        *encoderChanges |= AVIF_ENCODER_CHANGE_TILE_ROWS_LOG2 as i32;
    }
    if (*(*encoder).data).lastTileColsLog2 != (*(*encoder).data).tileColsLog2 {
        *encoderChanges |= AVIF_ENCODER_CHANGE_TILE_COLS_LOG2 as i32;
    }
    if memcmp(
        &(*lastEncoder).scalingMode as *const avifScalingMode
            as *const core::ffi::c_void,
        &(*encoder).scalingMode as *const avifScalingMode as *const core::ffi::c_void,
        ::core::mem::size_of::<avifScalingMode>() as usize,
    ) != 0 as i32
    {
        *encoderChanges |= AVIF_ENCODER_CHANGE_SCALING_MODE as i32;
    }
    if (*(*encoder).csOptions).count > 0 as u32 {
        *encoderChanges |= AVIF_ENCODER_CHANGE_CODEC_SPECIFIC as i32;
    }
    if (*lastEncoder).sampleTransformRecipe as u32
        != (*encoder).sampleTransformRecipe as u32
    {
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
unsafe extern "C" fn avifEncoderWriteNclxProperty(
    mut dedupStream: *mut avifRWStream,
    mut outputStream: *mut avifRWStream,
    mut imageMetadata: *const avifImage,
    mut associations: *mut avifItemPropertyAssociationArray,
    mut dedup: *mut avifItemPropertyDedup,
) -> avifResult {
    if !dedup.is_null() {
        avifItemPropertyDedupStart(dedup);
    }
    let mut colr: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteBox(
        dedupStream,
        b"colr\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        &mut colr,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteChars(
        dedupStream,
        b"nclx\0" as *const u8 as *const core::ffi::c_char,
        4 as usize,
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamWriteU16(
        dedupStream,
        (*imageMetadata).colorPrimaries as u16,
    ) as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    let result___2: avifResult = avifRWStreamWriteU16(
        dedupStream,
        (*imageMetadata).transferCharacteristics as u16,
    ) as avifResult;
    if result___2 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___2;
    }
    let result___3: avifResult = avifRWStreamWriteU16(
        dedupStream,
        (*imageMetadata).matrixCoefficients as u16,
    ) as avifResult;
    if result___3 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___3;
    }
    let result___4: avifResult = avifRWStreamWriteBits(
        dedupStream,
        (if (*imageMetadata).yuvRange as u32
            == AVIF_RANGE_FULL as i32 as u32
        {
            1 as i32
        } else {
            0 as i32
        }) as u32,
        1 as usize,
    ) as avifResult;
    if result___4 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___4;
    }
    let result___5: avifResult = avifRWStreamWriteBits(
        dedupStream,
        0 as u32,
        7 as usize,
    ) as avifResult;
    if result___5 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___5;
    }
    let result___6: avifResult = avifRWStreamFinishBox(dedupStream, colr) as avifResult;
    if result___6 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___6;
    }
    if !dedup.is_null() {
        let result___7: avifResult = avifItemPropertyDedupFinish(
            dedup,
            outputStream,
            associations,
            0 as avifBool,
        ) as avifResult;
        if result___7 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___7;
        }
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderWriteColorProperties(
    mut outputStream: *mut avifRWStream,
    mut imageMetadata: *const avifImage,
    mut associations: *mut avifItemPropertyAssociationArray,
    mut dedup: *mut avifItemPropertyDedup,
) -> avifResult {
    let mut dedupStream: *mut avifRWStream = outputStream;
    if !dedup.is_null() {
        if associations.is_null() {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        dedupStream = &mut (*dedup).s;
    }
    if (*imageMetadata).icc.size > 0 as usize {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut colr: avifBoxMarker = 0;
        let result__: avifResult = avifRWStreamWriteBox(
            dedupStream,
            b"colr\0" as *const u8 as *const core::ffi::c_char,
            0 as usize,
            &mut colr,
        ) as avifResult;
        if result__ as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result__;
        }
        let result___0: avifResult = avifRWStreamWriteChars(
            dedupStream,
            b"prof\0" as *const u8 as *const core::ffi::c_char,
            4 as usize,
        ) as avifResult;
        if result___0 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___0;
        }
        let result___1: avifResult = avifRWStreamWrite(
            dedupStream,
            (*imageMetadata).icc.data as *const core::ffi::c_void,
            (*imageMetadata).icc.size,
        ) as avifResult;
        if result___1 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___1;
        }
        let result___2: avifResult = avifRWStreamFinishBox(dedupStream, colr)
            as avifResult;
        if result___2 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___2;
        }
        if !dedup.is_null() {
            let result___3: avifResult = avifItemPropertyDedupFinish(
                dedup,
                outputStream,
                associations,
                0 as avifBool,
            ) as avifResult;
            if result___3 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___3;
            }
        }
    }
    let result___4: avifResult = avifEncoderWriteNclxProperty(
        dedupStream,
        outputStream,
        imageMetadata,
        associations,
        dedup,
    ) as avifResult;
    if result___4 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___4;
    }
    let result___5: avifResult = avifEncoderWritePaspProperty(
        dedupStream,
        outputStream,
        imageMetadata,
        associations,
        dedup,
    ) as avifResult;
    if result___5 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___5;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderWriteContentLightLevelInformation(
    mut outputStream: *mut avifRWStream,
    mut clli: *const avifContentLightLevelInformationBox,
) -> avifResult {
    let result__: avifResult = avifRWStreamWriteBits(
        outputStream,
        (*clli).maxCLL as u32,
        16 as usize,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteBits(
        outputStream,
        (*clli).maxPALL as u32,
        16 as usize,
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderWriteHDRProperties(
    mut dedupStream: *mut avifRWStream,
    mut outputStream: *mut avifRWStream,
    mut imageMetadata: *const avifImage,
    mut associations: *mut avifItemPropertyAssociationArray,
    mut dedup: *mut avifItemPropertyDedup,
) -> avifResult {
    if (*imageMetadata).clli.maxCLL as i32 != 0
        || (*imageMetadata).clli.maxPALL as i32 != 0
    {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut clli: avifBoxMarker = 0;
        let result__: avifResult = avifRWStreamWriteBox(
            dedupStream,
            b"clli\0" as *const u8 as *const core::ffi::c_char,
            0 as usize,
            &mut clli,
        ) as avifResult;
        if result__ as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result__;
        }
        let result___0: avifResult = avifEncoderWriteContentLightLevelInformation(
            dedupStream,
            &(*imageMetadata).clli,
        ) as avifResult;
        if result___0 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___0;
        }
        let result___1: avifResult = avifRWStreamFinishBox(dedupStream, clli)
            as avifResult;
        if result___1 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___1;
        }
        if !dedup.is_null() {
            let result___2: avifResult = avifItemPropertyDedupFinish(
                dedup,
                outputStream,
                associations,
                0 as avifBool,
            ) as avifResult;
            if result___2 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___2;
            }
        }
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderWritePaspProperty(
    mut dedupStream: *mut avifRWStream,
    mut outputStream: *mut avifRWStream,
    mut imageMetadata: *const avifImage,
    mut associations: *mut avifItemPropertyAssociationArray,
    mut dedup: *mut avifItemPropertyDedup,
) -> avifResult {
    if (*imageMetadata).transformFlags
        & AVIF_TRANSFORM_PASP as i32 as avifTransformFlags != 0
    {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut pasp: avifBoxMarker = 0;
        let result__: avifResult = avifRWStreamWriteBox(
            dedupStream,
            b"pasp\0" as *const u8 as *const core::ffi::c_char,
            0 as usize,
            &mut pasp,
        ) as avifResult;
        if result__ as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result__;
        }
        let result___0: avifResult = avifRWStreamWriteU32(
            dedupStream,
            (*imageMetadata).pasp.hSpacing,
        ) as avifResult;
        if result___0 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___0;
        }
        let result___1: avifResult = avifRWStreamWriteU32(
            dedupStream,
            (*imageMetadata).pasp.vSpacing,
        ) as avifResult;
        if result___1 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___1;
        }
        let result___2: avifResult = avifRWStreamFinishBox(dedupStream, pasp)
            as avifResult;
        if result___2 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___2;
        }
        if !dedup.is_null() {
            let result___3: avifResult = avifItemPropertyDedupFinish(
                dedup,
                outputStream,
                associations,
                0 as avifBool,
            ) as avifResult;
            if result___3 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___3;
            }
        }
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderWriteTransformativeProperties(
    mut dedupStream: *mut avifRWStream,
    mut outputStream: *mut avifRWStream,
    mut imageMetadata: *const avifImage,
    mut associations: *mut avifItemPropertyAssociationArray,
    mut dedup: *mut avifItemPropertyDedup,
) -> avifResult {
    if (*imageMetadata).transformFlags
        & AVIF_TRANSFORM_CLAP as i32 as avifTransformFlags != 0
    {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut clap: avifBoxMarker = 0;
        let result__: avifResult = avifRWStreamWriteBox(
            dedupStream,
            b"clap\0" as *const u8 as *const core::ffi::c_char,
            0 as usize,
            &mut clap,
        ) as avifResult;
        if result__ as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result__;
        }
        let result___0: avifResult = avifRWStreamWriteU32(
            dedupStream,
            (*imageMetadata).clap.widthN,
        ) as avifResult;
        if result___0 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___0;
        }
        let result___1: avifResult = avifRWStreamWriteU32(
            dedupStream,
            (*imageMetadata).clap.widthD,
        ) as avifResult;
        if result___1 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___1;
        }
        let result___2: avifResult = avifRWStreamWriteU32(
            dedupStream,
            (*imageMetadata).clap.heightN,
        ) as avifResult;
        if result___2 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___2;
        }
        let result___3: avifResult = avifRWStreamWriteU32(
            dedupStream,
            (*imageMetadata).clap.heightD,
        ) as avifResult;
        if result___3 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___3;
        }
        let result___4: avifResult = avifRWStreamWriteU32(
            dedupStream,
            (*imageMetadata).clap.horizOffN,
        ) as avifResult;
        if result___4 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___4;
        }
        let result___5: avifResult = avifRWStreamWriteU32(
            dedupStream,
            (*imageMetadata).clap.horizOffD,
        ) as avifResult;
        if result___5 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___5;
        }
        let result___6: avifResult = avifRWStreamWriteU32(
            dedupStream,
            (*imageMetadata).clap.vertOffN,
        ) as avifResult;
        if result___6 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___6;
        }
        let result___7: avifResult = avifRWStreamWriteU32(
            dedupStream,
            (*imageMetadata).clap.vertOffD,
        ) as avifResult;
        if result___7 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___7;
        }
        let result___8: avifResult = avifRWStreamFinishBox(dedupStream, clap)
            as avifResult;
        if result___8 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___8;
        }
        if !dedup.is_null() {
            let result___9: avifResult = avifItemPropertyDedupFinish(
                dedup,
                outputStream,
                associations,
                1 as avifBool,
            ) as avifResult;
            if result___9 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___9;
            }
        }
    }
    if (*imageMetadata).transformFlags
        & AVIF_TRANSFORM_IROT as i32 as avifTransformFlags != 0
    {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut irot: avifBoxMarker = 0;
        let result___10: avifResult = avifRWStreamWriteBox(
            dedupStream,
            b"irot\0" as *const u8 as *const core::ffi::c_char,
            0 as usize,
            &mut irot,
        ) as avifResult;
        if result___10 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___10;
        }
        let result___11: avifResult = avifRWStreamWriteBits(
            dedupStream,
            0 as u32,
            6 as usize,
        ) as avifResult;
        if result___11 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___11;
        }
        let result___12: avifResult = avifRWStreamWriteBits(
            dedupStream,
            ((*imageMetadata).irot.angle as i32 & 0x3 as i32)
                as u32,
            2 as usize,
        ) as avifResult;
        if result___12 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___12;
        }
        let result___13: avifResult = avifRWStreamFinishBox(dedupStream, irot)
            as avifResult;
        if result___13 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___13;
        }
        if !dedup.is_null() {
            let result___14: avifResult = avifItemPropertyDedupFinish(
                dedup,
                outputStream,
                associations,
                1 as avifBool,
            ) as avifResult;
            if result___14 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___14;
            }
        }
    }
    if (*imageMetadata).transformFlags
        & AVIF_TRANSFORM_IMIR as i32 as avifTransformFlags != 0
    {
        if !dedup.is_null() {
            avifItemPropertyDedupStart(dedup);
        }
        let mut imir: avifBoxMarker = 0;
        let result___15: avifResult = avifRWStreamWriteBox(
            dedupStream,
            b"imir\0" as *const u8 as *const core::ffi::c_char,
            0 as usize,
            &mut imir,
        ) as avifResult;
        if result___15 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___15;
        }
        let result___16: avifResult = avifRWStreamWriteBits(
            dedupStream,
            0 as u32,
            7 as usize,
        ) as avifResult;
        if result___16 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___16;
        }
        let result___17: avifResult = avifRWStreamWriteBits(
            dedupStream,
            (if (*imageMetadata).imir.axis as i32 != 0 {
                1 as i32
            } else {
                0 as i32
            }) as u32,
            1 as usize,
        ) as avifResult;
        if result___17 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___17;
        }
        let result___18: avifResult = avifRWStreamFinishBox(dedupStream, imir)
            as avifResult;
        if result___18 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___18;
        }
        if !dedup.is_null() {
            let result___19: avifResult = avifItemPropertyDedupFinish(
                dedup,
                outputStream,
                associations,
                1 as avifBool,
            ) as avifResult;
            if result___19 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___19;
            }
        }
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifRWStreamWriteHandlerBox(
    mut s: *mut avifRWStream,
    mut handlerType: *const core::ffi::c_char,
) -> avifResult {
    let mut hdlr: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteFullBox(
        s,
        b"hdlr\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        0 as i32,
        0 as u32,
        &mut hdlr,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteU32(s, 0 as u32) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamWriteChars(
        s,
        handlerType as *const core::ffi::c_char,
        4 as usize,
    ) as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    let result___2: avifResult = avifRWStreamWriteZeros(s, 12 as usize) as avifResult;
    if result___2 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___2;
    }
    let result___3: avifResult = avifRWStreamWriteChars(
        s,
        b"\0" as *const u8 as *const core::ffi::c_char,
        1 as usize,
    ) as avifResult;
    if result___3 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___3;
    }
    let result___4: avifResult = avifRWStreamFinishBox(s, hdlr) as avifResult;
    if result___4 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___4;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderWriteTrackMetaBox(
    mut encoder: *mut avifEncoder,
    mut s: *mut avifRWStream,
) -> avifResult {
    let mut metadataItemCount: u32 = 0 as u32;
    let mut largeItemIDs: avifBool = AVIF_FALSE;
    let mut itemIndex: u32 = 0 as u32;
    while itemIndex < (*(*encoder).data).items.count {
        let mut item: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(itemIndex as isize) as *mut avifEncoderItem;
        if memcmp(
            ((*item).type_0).as_mut_ptr() as *const core::ffi::c_void,
            (*(*encoder).data).imageItemType as *const core::ffi::c_void,
            4 as usize,
        ) != 0 as i32
        {
            metadataItemCount = metadataItemCount.wrapping_add(1);
            largeItemIDs |= ((*item).id > UINT16_MAX as u32) as i32;
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    largeItemIDs |= (metadataItemCount > UINT16_MAX as u32) as i32;
    if metadataItemCount == 0 as u32 {
        return AVIF_RESULT_OK;
    }
    let mut meta: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteFullBox(
        s,
        b"meta\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        0 as i32,
        0 as u32,
        &mut meta,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteHandlerBox(
        s,
        b"pict\0" as *const u8 as *const core::ffi::c_char,
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let mut iloc: avifBoxMarker = 0;
    let result___1: avifResult = avifRWStreamWriteFullBox(
        s,
        b"iloc\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        if largeItemIDs != 0 { 2 as i32 } else { 0 as i32 },
        0 as u32,
        &mut iloc,
    ) as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    let result___2: avifResult = avifRWStreamWriteBits(s, 4 as u32, 4 as usize)
        as avifResult;
    if result___2 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___2;
    }
    let result___3: avifResult = avifRWStreamWriteBits(s, 4 as u32, 4 as usize)
        as avifResult;
    if result___3 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___3;
    }
    let result___4: avifResult = avifRWStreamWriteBits(s, 0 as u32, 4 as usize)
        as avifResult;
    if result___4 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___4;
    }
    let result___5: avifResult = avifRWStreamWriteBits(s, 0 as u32, 4 as usize)
        as avifResult;
    if result___5 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___5;
    }
    if largeItemIDs != 0 {
        let result___6: avifResult = avifRWStreamWriteU32(s, metadataItemCount)
            as avifResult;
        if result___6 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___6;
        }
    } else {
        let result___7: avifResult = avifRWStreamWriteU16(
            s,
            metadataItemCount as u16,
        ) as avifResult;
        if result___7 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___7;
        }
    }
    let mut trakItemIndex: u32 = 0 as u32;
    while trakItemIndex < (*(*encoder).data).items.count {
        let mut item_0: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(trakItemIndex as isize) as *mut avifEncoderItem;
        if !(memcmp(
            ((*item_0).type_0).as_mut_ptr() as *const core::ffi::c_void,
            (*(*encoder).data).imageItemType as *const core::ffi::c_void,
            4 as usize,
        ) == 0 as i32)
        {
            if largeItemIDs != 0 {
                let result___8: avifResult = avifRWStreamWriteU32(s, (*item_0).id)
                    as avifResult;
                if result___8 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___8;
                }
                let result___9: avifResult = avifRWStreamWriteBits(
                    s,
                    0 as u32,
                    12 as usize,
                ) as avifResult;
                if result___9 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___9;
                }
                let result___10: avifResult = avifRWStreamWriteBits(
                    s,
                    0 as u32,
                    4 as usize,
                ) as avifResult;
                if result___10 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___10;
                }
            } else {
                let result___11: avifResult = avifRWStreamWriteU16(
                    s,
                    (*item_0).id as u16,
                ) as avifResult;
                if result___11 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___11;
                }
            }
            let result___12: avifResult = avifRWStreamWriteU16(s, 0 as u16)
                as avifResult;
            if result___12 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___12;
            }
            let result___13: avifResult = avifRWStreamWriteU16(s, 1 as u16)
                as avifResult;
            if result___13 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___13;
            }
            let result___14: avifResult = avifEncoderItemAddMdatFixup(item_0, s)
                as avifResult;
            if result___14 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___14;
            }
            let result___15: avifResult = avifRWStreamWriteU32(s, 0 as u32)
                as avifResult;
            if result___15 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___15;
            }
            let result___16: avifResult = avifRWStreamWriteU32(
                s,
                (*item_0).metadataPayload.size as u32,
            ) as avifResult;
            if result___16 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___16;
            }
        }
        trakItemIndex = trakItemIndex.wrapping_add(1);
    }
    let result___17: avifResult = avifRWStreamFinishBox(s, iloc) as avifResult;
    if result___17 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___17;
    }
    let mut iinf: avifBoxMarker = 0;
    let result___18: avifResult = avifRWStreamWriteFullBox(
        s,
        b"iinf\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        if largeItemIDs != 0 { 1 as i32 } else { 0 as i32 },
        0 as u32,
        &mut iinf,
    ) as avifResult;
    if result___18 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___18;
    }
    if largeItemIDs != 0 {
        let result___19: avifResult = avifRWStreamWriteU32(s, metadataItemCount)
            as avifResult;
        if result___19 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___19;
        }
    } else {
        let result___20: avifResult = avifRWStreamWriteU16(
            s,
            metadataItemCount as u16,
        ) as avifResult;
        if result___20 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___20;
        }
    }
    let mut trakItemIndex_0: u32 = 0 as u32;
    while trakItemIndex_0 < (*(*encoder).data).items.count {
        let mut item_1: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(trakItemIndex_0 as isize) as *mut avifEncoderItem;
        if !(memcmp(
            ((*item_1).type_0).as_mut_ptr() as *const core::ffi::c_void,
            (*(*encoder).data).imageItemType as *const core::ffi::c_void,
            4 as usize,
        ) == 0 as i32)
        {
            if (*item_1).hiddenImage != 0 {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            let mut infe: avifBoxMarker = 0;
            let result___21: avifResult = avifRWStreamWriteFullBox(
                s,
                b"infe\0" as *const u8 as *const core::ffi::c_char,
                0 as usize,
                if largeItemIDs != 0 {
                    3 as i32
                } else {
                    2 as i32
                },
                0 as u32,
                &mut infe,
            ) as avifResult;
            if result___21 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___21;
            }
            if largeItemIDs != 0 {
                let result___22: avifResult = avifRWStreamWriteU32(s, (*item_1).id)
                    as avifResult;
                if result___22 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___22;
                }
            } else {
                let result___23: avifResult = avifRWStreamWriteU16(
                    s,
                    (*item_1).id as u16,
                ) as avifResult;
                if result___23 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___23;
                }
            }
            let result___24: avifResult = avifRWStreamWriteU16(s, 0 as u16)
                as avifResult;
            if result___24 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___24;
            }
            let result___25: avifResult = avifRWStreamWrite(
                s,
                ((*item_1).type_0).as_mut_ptr() as *const core::ffi::c_void,
                4 as usize,
            ) as avifResult;
            if result___25 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___25;
            }
            let result___26: avifResult = avifRWStreamWriteChars(
                s,
                (*item_1).infeName,
                (*item_1).infeNameSize,
            ) as avifResult;
            if result___26 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___26;
            }
            if !((*item_1).infeContentType).is_null()
                && (*item_1).infeContentTypeSize != 0
            {
                let result___27: avifResult = avifRWStreamWriteChars(
                    s,
                    (*item_1).infeContentType,
                    (*item_1).infeContentTypeSize,
                ) as avifResult;
                if result___27 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___27;
                }
            }
            let result___28: avifResult = avifRWStreamFinishBox(s, infe) as avifResult;
            if result___28 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___28;
            }
        }
        trakItemIndex_0 = trakItemIndex_0.wrapping_add(1);
    }
    let result___29: avifResult = avifRWStreamFinishBox(s, iinf) as avifResult;
    if result___29 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___29;
    }
    let result___30: avifResult = avifRWStreamFinishBox(s, meta) as avifResult;
    if result___30 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___30;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifWriteGridPayload(
    mut data: *mut avifRWData,
    mut gridCols: u32,
    mut gridRows: u32,
    mut gridWidth: u32,
    mut gridHeight: u32,
) -> avifResult {
    let mut gridFlags: u8 = (if gridWidth > 65535 as u32
        || gridHeight > 65535 as u32
    {
        1 as i32
    } else {
        0 as i32
    }) as u8;
    let mut s: avifRWStream = avifRWStream {
        raw: 0 as *mut avifRWData,
        offset: 0,
        numUsedBitsInPartialByte: 0,
    };
    avifRWStreamStart(&mut s, data);
    let result__: avifResult = avifRWStreamWriteU8(&mut s, 0 as u8) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteU8(&mut s, gridFlags) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamWriteU8(
        &mut s,
        gridRows.wrapping_sub(1 as u32) as u8,
    ) as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    let result___2: avifResult = avifRWStreamWriteU8(
        &mut s,
        gridCols.wrapping_sub(1 as u32) as u8,
    ) as avifResult;
    if result___2 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___2;
    }
    if gridFlags as i32 & 1 as i32 != 0 {
        let result___3: avifResult = avifRWStreamWriteU32(&mut s, gridWidth)
            as avifResult;
        if result___3 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___3;
        }
        let result___4: avifResult = avifRWStreamWriteU32(&mut s, gridHeight)
            as avifResult;
        if result___4 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___4;
        }
    } else {
        let mut tmpWidth: u16 = gridWidth as u16;
        let mut tmpHeight: u16 = gridHeight as u16;
        let result___5: avifResult = avifRWStreamWriteU16(&mut s, tmpWidth)
            as avifResult;
        if result___5 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___5;
        }
        let result___6: avifResult = avifRWStreamWriteU16(&mut s, tmpHeight)
            as avifResult;
        if result___6 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___6;
        }
    }
    avifRWStreamFinishWrite(&mut s);
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifGainMapIdenticalChannels(
    mut gainMap: *const avifGainMap,
) -> avifBool {
    return ((*gainMap).gainMapMin[0 as i32 as usize].n
        == (*gainMap).gainMapMin[1 as i32 as usize].n
        && (*gainMap).gainMapMin[0 as i32 as usize].n
            == (*gainMap).gainMapMin[2 as i32 as usize].n
        && (*gainMap).gainMapMin[0 as i32 as usize].d
            == (*gainMap).gainMapMin[1 as i32 as usize].d
        && (*gainMap).gainMapMin[0 as i32 as usize].d
            == (*gainMap).gainMapMin[2 as i32 as usize].d
        && (*gainMap).gainMapMax[0 as i32 as usize].n
            == (*gainMap).gainMapMax[1 as i32 as usize].n
        && (*gainMap).gainMapMax[0 as i32 as usize].n
            == (*gainMap).gainMapMax[2 as i32 as usize].n
        && (*gainMap).gainMapMax[0 as i32 as usize].d
            == (*gainMap).gainMapMax[1 as i32 as usize].d
        && (*gainMap).gainMapMax[0 as i32 as usize].d
            == (*gainMap).gainMapMax[2 as i32 as usize].d
        && (*gainMap).gainMapGamma[0 as i32 as usize].n
            == (*gainMap).gainMapGamma[1 as i32 as usize].n
        && (*gainMap).gainMapGamma[0 as i32 as usize].n
            == (*gainMap).gainMapGamma[2 as i32 as usize].n
        && (*gainMap).gainMapGamma[0 as i32 as usize].d
            == (*gainMap).gainMapGamma[1 as i32 as usize].d
        && (*gainMap).gainMapGamma[0 as i32 as usize].d
            == (*gainMap).gainMapGamma[2 as i32 as usize].d
        && (*gainMap).baseOffset[0 as i32 as usize].n
            == (*gainMap).baseOffset[1 as i32 as usize].n
        && (*gainMap).baseOffset[0 as i32 as usize].n
            == (*gainMap).baseOffset[2 as i32 as usize].n
        && (*gainMap).baseOffset[0 as i32 as usize].d
            == (*gainMap).baseOffset[1 as i32 as usize].d
        && (*gainMap).baseOffset[0 as i32 as usize].d
            == (*gainMap).baseOffset[2 as i32 as usize].d
        && (*gainMap).alternateOffset[0 as i32 as usize].n
            == (*gainMap).alternateOffset[1 as i32 as usize].n
        && (*gainMap).alternateOffset[0 as i32 as usize].n
            == (*gainMap).alternateOffset[2 as i32 as usize].n
        && (*gainMap).alternateOffset[0 as i32 as usize].d
            == (*gainMap).alternateOffset[1 as i32 as usize].d
        && (*gainMap).alternateOffset[0 as i32 as usize].d
            == (*gainMap).alternateOffset[2 as i32 as usize].d)
        as i32;
}
unsafe extern "C" fn avifGainMapMetadataSize(
    mut gainMap: *const avifGainMap,
) -> u32 {
    let channelCount: u8 = (if avifGainMapIdenticalChannels(gainMap) != 0 {
        1 as u32
    } else {
        3 as u32
    }) as u8;
    return (::core::mem::size_of::<u16>() as usize)
        .wrapping_mul(2 as usize)
        .wrapping_add(::core::mem::size_of::<u8>() as usize)
        .wrapping_add(
            (::core::mem::size_of::<u32>() as usize).wrapping_mul(4 as usize),
        )
        .wrapping_add(
            (channelCount as usize)
                .wrapping_mul(::core::mem::size_of::<u32>() as usize)
                .wrapping_mul(10 as usize),
        ) as u32;
}
unsafe extern "C" fn avifWriteGainmapMetadata(
    mut s: *mut avifRWStream,
    mut gainMap: *const avifGainMap,
    mut diag: *mut avifDiagnostics,
) -> avifResult {
    let result__: avifResult = avifGainMapValidateMetadata(gainMap, diag) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let offset: usize = avifRWStreamOffset(s) as usize;
    let minimumVersion: u16 = 0 as u16;
    let result___0: avifResult = avifRWStreamWriteBits(
        s,
        minimumVersion as u32,
        16 as usize,
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let writerVersion: u16 = 0 as u16;
    let result___1: avifResult = avifRWStreamWriteBits(
        s,
        writerVersion as u32,
        16 as usize,
    ) as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    if minimumVersion as i32 == 0 as i32 {
        let channelCount: u8 = (if avifGainMapIdenticalChannels(gainMap) != 0 {
            1 as u32
        } else {
            3 as u32
        }) as u8;
        let result___2: avifResult = avifRWStreamWriteBits(
            s,
            (channelCount as i32 == 3 as i32)
                as i32 as u32,
            1 as usize,
        ) as avifResult;
        if result___2 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___2;
        }
        let result___3: avifResult = avifRWStreamWriteBits(
            s,
            (*gainMap).useBaseColorSpace as u32,
            1 as usize,
        ) as avifResult;
        if result___3 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___3;
        }
        let result___4: avifResult = avifRWStreamWriteBits(s, 0 as u32, 6 as usize)
            as avifResult;
        if result___4 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___4;
        }
        let result___5: avifResult = avifRWStreamWriteBits(
            s,
            (*gainMap).baseHdrHeadroom.n,
            32 as usize,
        ) as avifResult;
        if result___5 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___5;
        }
        let result___6: avifResult = avifRWStreamWriteBits(
            s,
            (*gainMap).baseHdrHeadroom.d,
            32 as usize,
        ) as avifResult;
        if result___6 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___6;
        }
        let result___7: avifResult = avifRWStreamWriteBits(
            s,
            (*gainMap).alternateHdrHeadroom.n,
            32 as usize,
        ) as avifResult;
        if result___7 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___7;
        }
        let result___8: avifResult = avifRWStreamWriteBits(
            s,
            (*gainMap).alternateHdrHeadroom.d,
            32 as usize,
        ) as avifResult;
        if result___8 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___8;
        }
        let mut c: i32 = 0 as i32;
        while c < channelCount as i32 {
            let result___9: avifResult = avifRWStreamWriteBits(
                s,
                (*gainMap).gainMapMin[c as usize].n as u32,
                32 as usize,
            ) as avifResult;
            if result___9 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___9;
            }
            let result___10: avifResult = avifRWStreamWriteBits(
                s,
                (*gainMap).gainMapMin[c as usize].d,
                32 as usize,
            ) as avifResult;
            if result___10 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___10;
            }
            let result___11: avifResult = avifRWStreamWriteBits(
                s,
                (*gainMap).gainMapMax[c as usize].n as u32,
                32 as usize,
            ) as avifResult;
            if result___11 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___11;
            }
            let result___12: avifResult = avifRWStreamWriteBits(
                s,
                (*gainMap).gainMapMax[c as usize].d,
                32 as usize,
            ) as avifResult;
            if result___12 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___12;
            }
            let result___13: avifResult = avifRWStreamWriteBits(
                s,
                (*gainMap).gainMapGamma[c as usize].n,
                32 as usize,
            ) as avifResult;
            if result___13 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___13;
            }
            let result___14: avifResult = avifRWStreamWriteBits(
                s,
                (*gainMap).gainMapGamma[c as usize].d,
                32 as usize,
            ) as avifResult;
            if result___14 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___14;
            }
            let result___15: avifResult = avifRWStreamWriteBits(
                s,
                (*gainMap).baseOffset[c as usize].n as u32,
                32 as usize,
            ) as avifResult;
            if result___15 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___15;
            }
            let result___16: avifResult = avifRWStreamWriteBits(
                s,
                (*gainMap).baseOffset[c as usize].d,
                32 as usize,
            ) as avifResult;
            if result___16 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___16;
            }
            let result___17: avifResult = avifRWStreamWriteBits(
                s,
                (*gainMap).alternateOffset[c as usize].n as u32,
                32 as usize,
            ) as avifResult;
            if result___17 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___17;
            }
            let result___18: avifResult = avifRWStreamWriteBits(
                s,
                (*gainMap).alternateOffset[c as usize].d,
                32 as usize,
            ) as avifResult;
            if result___18 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___18;
            }
            c += 1;
        }
    }
    if !(avifRWStreamOffset(s)
        == offset.wrapping_add(avifGainMapMetadataSize(gainMap) as usize))
    {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifWriteToneMappedImagePayload(
    mut data: *mut avifRWData,
    mut gainMap: *const avifGainMap,
    mut diag: *mut avifDiagnostics,
) -> avifResult {
    let mut s: avifRWStream = avifRWStream {
        raw: 0 as *mut avifRWData,
        offset: 0,
        numUsedBitsInPartialByte: 0,
    };
    avifRWStreamStart(&mut s, data);
    let version: u8 = 0 as u8;
    let result__: avifResult = avifRWStreamWriteU8(&mut s, version) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    if version as i32 == 0 as i32 {
        let result___0: avifResult = avifWriteGainmapMetadata(&mut s, gainMap, diag)
            as avifResult;
        if result___0 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___0;
        }
    }
    avifRWStreamFinishWrite(&mut s);
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderGetGainMapSizeBytes")]
pub unsafe extern "C" fn avifEncoderGetGainMapSizeBytes(
    mut encoder: *mut avifEncoder,
) -> usize {
    return (*(*encoder).data).gainMapSizeBytes;
}
unsafe extern "C" fn avifImageCopyAltImageMetadata(
    mut altImageMetadata: *mut avifImage,
    mut imageWithGainMap: *const avifImage,
    mut gridWidth: u32,
    mut gridHeight: u32,
) -> avifResult {
    (*altImageMetadata).width = gridWidth;
    (*altImageMetadata).height = gridHeight;
    let result__: avifResult = avifRWDataSet(
        &mut (*altImageMetadata).icc,
        (*(*imageWithGainMap).gainMap).altICC.data,
        (*(*imageWithGainMap).gainMap).altICC.size,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    (*altImageMetadata).colorPrimaries = (*(*imageWithGainMap).gainMap)
        .altColorPrimaries;
    (*altImageMetadata).transferCharacteristics = (*(*imageWithGainMap).gainMap)
        .altTransferCharacteristics;
    (*altImageMetadata).matrixCoefficients = (*(*imageWithGainMap).gainMap)
        .altMatrixCoefficients;
    (*altImageMetadata).yuvRange = (*(*imageWithGainMap).gainMap).altYUVRange;
    (*altImageMetadata).depth = if (*(*imageWithGainMap).gainMap).altDepth != 0 {
        (*(*imageWithGainMap).gainMap).altDepth
    } else if (*imageWithGainMap).depth > (*(*(*imageWithGainMap).gainMap).image).depth {
        (*imageWithGainMap).depth
    } else {
        (*(*(*imageWithGainMap).gainMap).image).depth
    };
    (*altImageMetadata).yuvFormat = (if (*(*imageWithGainMap).gainMap).altPlaneCount
        == 1 as u32
    {
        AVIF_PIXEL_FORMAT_YUV400 as i32
    } else {
        AVIF_PIXEL_FORMAT_YUV444 as i32
    }) as avifPixelFormat;
    (*altImageMetadata).clli = (*(*imageWithGainMap).gainMap).altCLLI;
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderWriteSampleTransformTokens(
    mut s: *mut avifRWStream,
    mut expression: *const avifSampleTransformExpression,
) -> avifResult {
    if !((*expression).count <= 255 as u32) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let result__: avifResult = avifRWStreamWriteU8(s, (*expression).count as u8)
        as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let mut t: u32 = 0 as u32;
    while t < (*expression).count {
        let mut token: *const avifSampleTransformToken = &mut *((*expression).tokens)
            .offset(t as isize) as *mut avifSampleTransformToken;
        if (*token).type_0 as u32
            == AVIF_SAMPLE_TRANSFORM_CONSTANT as i32 as u32
        {
            let result___0: avifResult = avifRWStreamWriteU8(
                s,
                (*token).type_0 as u8,
            ) as avifResult;
            if result___0 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___0;
            }
            let constant: u32 = (*token).constant as u32;
            let result___1: avifResult = avifRWStreamWriteU32(s, constant) as avifResult;
            if result___1 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___1;
            }
        } else if (*token).type_0 as u32
            == AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX as i32
                as u32
        {
            let result___2: avifResult = avifRWStreamWriteU8(
                s,
                (*token).inputImageItemIndex,
            ) as avifResult;
            if result___2 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___2;
            }
        } else {
            let result___3: avifResult = avifRWStreamWriteU8(
                s,
                (*token).type_0 as u8,
            ) as avifResult;
            if result___3 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___3;
            }
        }
        t = t.wrapping_add(1);
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderWriteSampleTransformPayload(
    mut encoder: *mut avifEncoder,
    mut data: *mut avifRWData,
) -> avifResult {
    let mut s: avifRWStream = avifRWStream {
        raw: 0 as *mut avifRWData,
        offset: 0,
        numUsedBitsInPartialByte: 0,
    };
    avifRWStreamStart(&mut s, data);
    let result__: avifResult = avifRWStreamWriteBits(&mut s, 0 as u32, 2 as usize)
        as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteBits(
        &mut s,
        0 as u32,
        4 as usize,
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamWriteBits(
        &mut s,
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32 as i32 as u32,
        2 as usize,
    ) as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    let mut expression: avifSampleTransformExpression = {
        let mut init = avifSampleTransformExpression {
            tokens: 0 as *mut avifSampleTransformToken,
            elementSize: 0,
            count: 0,
            capacity: 0,
        };
        init
    };
    let result___2: avifResult = avifSampleTransformRecipeToExpression(
        (*encoder).sampleTransformRecipe,
        &mut expression,
    ) as avifResult;
    if result___2 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___2;
    }
    let result: avifResult = avifEncoderWriteSampleTransformTokens(
        &mut s,
        &mut expression,
    ) as avifResult;
    avifArrayDestroy(
        &mut expression as *mut avifSampleTransformExpression as *mut core::ffi::c_void,
    );
    if result as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"Failed to write sample transform metadata for recipe %d\0" as *const u8
                as *const core::ffi::c_char,
            (*encoder).sampleTransformRecipe as i32,
        );
        return result;
    }
    avifRWStreamFinishWrite(&mut s);
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderDataCreateExifItem(
    mut data: *mut avifEncoderData,
    mut exif: *const avifRWData,
) -> avifResult {
    let mut exifTiffHeaderOffset: usize = 0;
    let result: avifResult = avifGetExifTiffHeaderOffset(
        (*exif).data,
        (*exif).size,
        &mut exifTiffHeaderOffset,
    ) as avifResult;
    if result as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result;
    }
    let mut exifItem: *mut avifEncoderItem = 0 as *mut avifEncoderItem;
    let result__: avifResult = avifEncoderDataCreateItem(
        data,
        b"Exif\0" as *const u8 as *const core::ffi::c_char,
        b"Exif\0" as *const u8 as *const core::ffi::c_char,
        5 as usize,
        0 as u32,
        &mut exifItem,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    (*exifItem).irefToID = (*data).primaryItemID;
    (*exifItem).irefType = b"cdsc\0" as *const u8 as *const core::ffi::c_char;
    let offset32bit: u32 = avifHTONL(exifTiffHeaderOffset as u32) as u32;
    let result___0: avifResult = avifRWDataRealloc(
        &mut (*exifItem).metadataPayload,
        (::core::mem::size_of::<u32>() as usize).wrapping_add((*exif).size),
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    memcpy(
        (*exifItem).metadataPayload.data as *mut core::ffi::c_void,
        &offset32bit as *const u32 as *const core::ffi::c_void,
        ::core::mem::size_of::<u32>() as usize,
    );
    memcpy(
        ((*exifItem).metadataPayload.data)
            .offset(::core::mem::size_of::<u32>() as usize as isize)
            as *mut core::ffi::c_void,
        (*exif).data as *const core::ffi::c_void,
        (*exif).size,
    );
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderDataCreateXMPItem(
    mut data: *mut avifEncoderData,
    mut xmp: *const avifRWData,
) -> avifResult {
    let mut xmpItem: *mut avifEncoderItem = 0 as *mut avifEncoderItem;
    let result__: avifResult = avifEncoderDataCreateItem(
        data,
        b"mime\0" as *const u8 as *const core::ffi::c_char,
        b"XMP\0" as *const u8 as *const core::ffi::c_char,
        4 as usize,
        0 as u32,
        &mut xmpItem,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    (*xmpItem).irefToID = (*data).primaryItemID;
    (*xmpItem).irefType = b"cdsc\0" as *const u8 as *const core::ffi::c_char;
    (*xmpItem).infeContentType = core::ptr::addr_of!(xmpContentType).cast::<core::ffi::c_char>();
    (*xmpItem).infeContentTypeSize = xmpContentTypeSize;
    let result___0: avifResult = avifRWDataSet(
        &mut (*xmpItem).metadataPayload,
        (*xmp).data,
        (*xmp).size,
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageCopyAndPad(
    dstImage: *mut avifImage,
    mut srcImage: *const avifImage,
    mut dstWidth: u32,
    mut dstHeight: u32,
) -> avifResult {
    if dstImage.is_null() {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if !((*dstImage).width == 0 && (*dstImage).height == 0) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if !(dstWidth >= (*srcImage).width) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if !(dstHeight >= (*srcImage).height) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let result__: avifResult = avifImageCopy(
        dstImage,
        srcImage,
        0 as avifPlanesFlag as avifPlanesFlags,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    (*dstImage).width = dstWidth;
    (*dstImage).height = dstHeight;
    if !((*srcImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize]).is_null() {
        let result___0: avifResult = avifImageAllocatePlanes(
            dstImage,
            AVIF_PLANES_YUV as i32 as avifPlanesFlags,
        ) as avifResult;
        if result___0 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___0;
        }
    }
    if !((*srcImage).alphaPlane).is_null() {
        let result___1: avifResult = avifImageAllocatePlanes(
            dstImage,
            AVIF_PLANES_A as i32 as avifPlanesFlags,
        ) as avifResult;
        if result___1 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___1;
        }
    }
    let usesU16: avifBool = avifImageUsesU16(srcImage) as avifBool;
    let mut plane: i32 = AVIF_CHAN_Y as i32;
    while plane <= AVIF_CHAN_A as i32 {
        let mut srcRow: *const u8 = avifImagePlane(srcImage, plane);
        let srcRowBytes: u32 = avifImagePlaneRowBytes(srcImage, plane) as u32;
        let srcPlaneWidth: u32 = avifImagePlaneWidth(srcImage, plane) as u32;
        let srcPlaneHeight: u32 = avifImagePlaneHeight(srcImage, plane) as u32;
        let srcPlaneWidthBytes: usize = (srcPlaneWidth as usize) << usesU16;
        let mut dstRow: *mut u8 = avifImagePlane(dstImage, plane);
        let dstRowBytes: u32 = avifImagePlaneRowBytes(dstImage, plane) as u32;
        let dstPlaneWidth: u32 = avifImagePlaneWidth(dstImage, plane) as u32;
        let dstPlaneHeight: u32 = avifImagePlaneHeight(dstImage, plane) as u32;
        let dstPlaneWidthBytes: usize = (dstPlaneWidth as usize) << usesU16;
        let mut j: u32 = 0 as u32;
        while j < srcPlaneHeight {
            memcpy(
                dstRow as *mut core::ffi::c_void,
                srcRow as *const core::ffi::c_void,
                srcPlaneWidthBytes,
            );
            if dstPlaneWidth > srcPlaneWidth {
                if usesU16 != 0 {
                    let mut dstRow16: *mut u16 = dstRow as *mut u16;
                    let mut x: u32 = srcPlaneWidth;
                    while x < dstPlaneWidth {
                        *dstRow16.offset(x as isize) = *dstRow16
                            .offset(srcPlaneWidth.wrapping_sub(1 as u32) as isize);
                        x = x.wrapping_add(1);
                    }
                } else {
                    memset(
                        &mut *dstRow.offset(srcPlaneWidth as isize) as *mut u8
                            as *mut core::ffi::c_void,
                        *dstRow
                            .offset(srcPlaneWidth.wrapping_sub(1 as u32) as isize)
                            as i32,
                        dstPlaneWidth.wrapping_sub(srcPlaneWidth) as usize,
                    );
                }
            }
            srcRow = srcRow.offset(srcRowBytes as isize);
            dstRow = dstRow.offset(dstRowBytes as isize);
            j = j.wrapping_add(1);
        }
        let mut j_0: u32 = srcPlaneHeight;
        while j_0 < dstPlaneHeight {
            memcpy(
                dstRow as *mut core::ffi::c_void,
                dstRow.offset(-(dstRowBytes as isize)) as *const core::ffi::c_void,
                dstPlaneWidthBytes,
            );
            dstRow = dstRow.offset(dstRowBytes as isize);
            j_0 = j_0.wrapping_add(1);
        }
        plane += 1;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifGetQuality(
    mut quality: i32,
    mut minQuantizer: i32,
    mut maxQuantizer: i32,
) -> i32 {
    let mut quantizer: i32 = 0;
    if quality == AVIF_QUALITY_DEFAULT {
        quantizer = (minQuantizer + maxQuantizer) / 2 as i32;
        quantizer = if quantizer < 0 as i32 {
            0 as i32
        } else if (63 as i32) < quantizer {
            63 as i32
        } else {
            quantizer
        };
        quality = ((63 as i32 - quantizer) * 100 as i32
            + 31 as i32) / 63 as i32;
    } else {
        quality = if quality < 0 as i32 {
            0 as i32
        } else if (100 as i32) < quality {
            100 as i32
        } else {
            quality
        };
    }
    return quality;
}
static mut infeNameColor: [core::ffi::c_char; 6] = unsafe {
    ::core::mem::transmute::<[u8; 6], [core::ffi::c_char; 6]>(*b"Color\0")
};
static mut infeNameAlpha: [core::ffi::c_char; 6] = unsafe {
    ::core::mem::transmute::<[u8; 6], [core::ffi::c_char; 6]>(*b"Alpha\0")
};
static mut infeNameGainMap: [core::ffi::c_char; 5] = unsafe {
    ::core::mem::transmute::<[u8; 5], [core::ffi::c_char; 5]>(*b"GMap\0")
};
static mut infeNameSampleTransform: [core::ffi::c_char; 16] = unsafe {
    ::core::mem::transmute::<[u8; 16], [core::ffi::c_char; 16]>(*b"SampleTransform\0")
};
unsafe extern "C" fn getInfeName(
    mut itemCategory: avifItemCategory,
) -> *const core::ffi::c_char {
    if avifIsAlpha(itemCategory) != 0 {
        return core::ptr::addr_of!(infeNameAlpha).cast::<core::ffi::c_char>();
    }
    if itemCategory as u32
        == AVIF_ITEM_GAIN_MAP as i32 as u32
    {
        return core::ptr::addr_of!(infeNameGainMap).cast::<core::ffi::c_char>();
    }
    if itemCategory as u32
        >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32
            as u32
        && itemCategory as u32
            <= (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                - 1 as i32) as u32
    {
        return core::ptr::addr_of!(infeNameSampleTransform).cast::<core::ffi::c_char>();
    }
    return core::ptr::addr_of!(infeNameColor).cast::<core::ffi::c_char>();
}
unsafe extern "C" fn avifEncoderAddImageItems(
    mut encoder: *mut avifEncoder,
    mut gridCols: u32,
    mut gridRows: u32,
    mut gridWidth: u32,
    mut gridHeight: u32,
    mut itemCategory: avifItemCategory,
    mut topLevelItemID: *mut u32,
) -> avifResult {
    let cellCount: u32 = gridCols.wrapping_mul(gridRows);
    let mut infeName: *const core::ffi::c_char = getInfeName(itemCategory);
    let infeNameSize: usize = (strlen(infeName) as usize).wrapping_add(1 as usize);
    if cellCount > 1 as u32 {
        let mut gridItem: *mut avifEncoderItem = 0 as *mut avifEncoderItem;
        let result__: avifResult = avifEncoderDataCreateItem(
            (*encoder).data as *mut avifEncoderData,
            b"grid\0" as *const u8 as *const core::ffi::c_char,
            infeName,
            infeNameSize,
            0 as u32,
            &mut gridItem,
        ) as avifResult;
        if result__ as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result__;
        }
        let result___0: avifResult = avifWriteGridPayload(
            &mut (*gridItem).metadataPayload,
            gridCols,
            gridRows,
            gridWidth,
            gridHeight,
        ) as avifResult;
        if result___0 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___0;
        }
        (*gridItem).itemCategory = itemCategory;
        (*gridItem).gridCols = gridCols;
        (*gridItem).gridRows = gridRows;
        (*gridItem).gridWidth = gridWidth;
        (*gridItem).gridHeight = gridHeight;
        *topLevelItemID = (*gridItem).id;
    }
    let mut cellIndex: u32 = 0 as u32;
    while cellIndex < cellCount {
        let mut item: *mut avifEncoderItem = 0 as *mut avifEncoderItem;
        let result___1: avifResult = avifEncoderDataCreateItem(
            (*encoder).data as *mut avifEncoderData,
            (*(*encoder).data).imageItemType,
            infeName,
            infeNameSize,
            cellIndex,
            &mut item,
        ) as avifResult;
        if result___1 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___1;
        }
        let result___2: avifResult = avifCodecCreate(
            (*encoder).codecChoice,
            AVIF_CODEC_FLAG_CAN_ENCODE as i32 as avifCodecFlags,
            &mut (*item).codec,
        ) as avifResult;
        if result___2 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___2;
        }
        (*(*item).codec).csOptions = (*encoder).csOptions;
        (*(*item).codec).diag = &mut (*encoder).diag;
        (*item).itemCategory = itemCategory;
        (*item).extraLayerCount = (*encoder).extraLayerCount;
        if cellCount > 1 as u32 {
            (*item).dimgFromID = *topLevelItemID;
            (*item).hiddenImage = AVIF_TRUE as avifBool;
        } else {
            *topLevelItemID = (*item).id;
        }
        cellIndex = cellIndex.wrapping_add(1);
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderCreateBitDepthExtensionItems(
    mut encoder: *mut avifEncoder,
    mut gridCols: u32,
    mut gridRows: u32,
    mut gridWidth: u32,
    mut gridHeight: u32,
    mut colorItemID: u32,
) -> avifResult {
    if !((*encoder).sampleTransformRecipe as u32
        == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B as i32
            as u32
        || (*encoder).sampleTransformRecipe as u32
            == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B as i32
                as u32
        || (*encoder).sampleTransformRecipe as u32
            == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B
                as i32 as u32)
    {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let mut sampleTransformItem: *mut avifEncoderItem = 0 as *mut avifEncoderItem;
    let result__: avifResult = avifEncoderDataCreateItem(
        (*encoder).data as *mut avifEncoderData,
        b"sato\0" as *const u8 as *const core::ffi::c_char,
        core::ptr::addr_of!(infeNameSampleTransform).cast::<core::ffi::c_char>(),
        (strlen(core::ptr::addr_of!(infeNameSampleTransform).cast::<core::ffi::c_char>())).wrapping_add(1 as usize),
        0 as u32,
        &mut sampleTransformItem,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = avifEncoderWriteSampleTransformPayload(
        encoder,
        &mut (*sampleTransformItem).metadataPayload,
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    (*sampleTransformItem).itemCategory = AVIF_ITEM_SAMPLE_TRANSFORM;
    let mut sampleTransformItemID: u32 = (*sampleTransformItem).id;
    if !((*(*encoder).data).alternativeItemIDs.count == 0 as u32) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let mut alternativeItemID: *mut u32 = avifArrayPush(
        &mut (*(*encoder).data).alternativeItemIDs as *mut avifEncoderItemIdArray
            as *mut core::ffi::c_void,
    ) as *mut u32;
    if alternativeItemID.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    *alternativeItemID = (*sampleTransformItem).id;
    alternativeItemID = avifArrayPush(
        &mut (*(*encoder).data).alternativeItemIDs as *mut avifEncoderItemIdArray
            as *mut core::ffi::c_void,
    ) as *mut u32;
    if alternativeItemID.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    *alternativeItemID = colorItemID;
    let mut bitDepthExtensionColorItemId: u32 = 0;
    let result___1: avifResult = avifEncoderAddImageItems(
        encoder,
        gridCols,
        gridRows,
        gridWidth,
        gridHeight,
        AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR,
        &mut bitDepthExtensionColorItemId,
    ) as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    let mut bitDepthExtensionColorItem: *mut avifEncoderItem = avifEncoderDataFindItemByID(
        (*encoder).data as *mut avifEncoderData,
        bitDepthExtensionColorItemId,
    );
    (*bitDepthExtensionColorItem).hiddenImage = AVIF_TRUE as avifBool;
    if !(colorItemID < bitDepthExtensionColorItemId) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let mut colorItem: *mut avifEncoderItem = avifEncoderDataFindItemByID(
        (*encoder).data as *mut avifEncoderData,
        colorItemID,
    );
    if colorItem.is_null() {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    if !((*colorItem).dimgFromID == 0 as u32) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    (*colorItem).dimgFromID = sampleTransformItemID;
    (*bitDepthExtensionColorItem).dimgFromID = sampleTransformItemID;
    if (*(*encoder).data).alphaPresent != 0 {
        let mut bitDepthExtensionAlphaItemId: u32 = 0;
        let result___2: avifResult = avifEncoderAddImageItems(
            encoder,
            gridCols,
            gridRows,
            gridWidth,
            gridHeight,
            AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA,
            &mut bitDepthExtensionAlphaItemId,
        ) as avifResult;
        if result___2 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___2;
        }
        let mut bitDepthExtensionAlphaItem: *mut avifEncoderItem = avifEncoderDataFindItemByID(
            (*encoder).data as *mut avifEncoderData,
            bitDepthExtensionAlphaItemId,
        );
        (*bitDepthExtensionAlphaItem).irefType = b"auxl\0" as *const u8
            as *const core::ffi::c_char;
        (*bitDepthExtensionAlphaItem).irefToID = bitDepthExtensionColorItemId;
        if (*(*(*encoder).data).imageMetadata).alphaPremultiplied != 0 {
            bitDepthExtensionColorItem = avifEncoderDataFindItemByID(
                (*encoder).data as *mut avifEncoderData,
                bitDepthExtensionColorItemId,
            );
            (*bitDepthExtensionColorItem).irefType = b"prem\0" as *const u8
                as *const core::ffi::c_char;
            (*bitDepthExtensionColorItem).irefToID = bitDepthExtensionAlphaItemId;
        }
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifImageApplyImgOpConst(
    mut result: *mut avifImage,
    mut inputImageItem: *const avifImage,
    mut op: avifSampleTransformTokenType,
    mut constant: i32,
    mut planes: avifPlanesFlags,
) -> avifResult {
    let tokens: [avifSampleTransformToken; 3] = [
        {
            let mut init = avifSampleTransformToken {
                type_0: AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX,
                constant: 0 as i32,
                inputImageItemIndex: 1 as u8,
            };
            init
        },
        {
            let mut init = avifSampleTransformToken {
                type_0: AVIF_SAMPLE_TRANSFORM_CONSTANT,
                constant: constant,
                inputImageItemIndex: 0 as u8,
            };
            init
        },
        {
            let mut init = avifSampleTransformToken {
                type_0: op as u8 as avifSampleTransformTokenType,
                constant: 0 as i32,
                inputImageItemIndex: 0 as u8,
            };
            init
        },
    ];
    return avifImageApplyOperations(
        result,
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32,
        3 as u32,
        tokens.as_ptr(),
        1 as u8,
        &mut inputImageItem,
        planes,
    );
}
unsafe extern "C" fn avifImageCreateAllocate(
    mut sampleTransformedImage: *mut *mut avifImage,
    mut reference: *const avifImage,
    mut numBits: u32,
    mut planes: avifPlanesFlag,
) -> avifResult {
    *sampleTransformedImage = avifImageCreate(
        (*reference).width,
        (*reference).height,
        numBits,
        (*reference).yuvFormat,
    );
    if (*sampleTransformedImage).is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    return avifImageAllocatePlanes(*sampleTransformedImage, planes as avifPlanesFlags);
}
unsafe extern "C" fn avifEncoderDecodeSatoBaseImage(
    mut encoder: *mut avifEncoder,
    mut cellIndex: u32,
    mut original: *const avifImage,
    mut numBits: u32,
    mut planes: avifPlanesFlag,
    mut codec: *mut *mut avifCodec,
    mut decodedBaseImage: *mut *mut avifImage,
) -> avifResult {
    let mut sample: avifDecodeSample = avifDecodeSample {
        data: avifROData {
            data: 0 as *const u8,
            size: 0,
        },
        ownsData: 0,
        partialData: 0,
        itemID: 0,
        offset: 0,
        size: 0,
        spatialID: 0,
        sync: 0,
    };
    memset(
        &mut sample as *mut avifDecodeSample as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifDecodeSample>() as usize,
    );
    sample.spatialID = AVIF_SPATIAL_ID_UNSET as u8;
    let mut itemIndex: u32 = 0 as u32;
    while itemIndex < (*(*encoder).data).items.count {
        let mut item: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(itemIndex as isize) as *mut avifEncoderItem;
        if !((*item).codec).is_null() {
            if !(((*item).itemCategory as u32
                != AVIF_ITEM_COLOR as i32 as u32
                || planes as u32
                    != AVIF_PLANES_YUV as i32 as u32)
                && ((*item).itemCategory as u32
                    != AVIF_ITEM_ALPHA as i32 as u32
                    || planes as u32
                        != AVIF_PLANES_A as i32 as u32))
            {
                if !((*item).cellIndex != cellIndex) {
                    if ((*item).encodeOutput).is_null() {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    if !((*(*item).encodeOutput).samples.count == 1 as u32) {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    if !((*((*(*item).encodeOutput).samples.sample)
                        .offset(0 as i32 as isize))
                        .data
                        .size != 0 as usize)
                    {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    if !(sample.data.size == 0 as usize) {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    sample.data.data = (*((*(*item).encodeOutput).samples.sample)
                        .offset(0 as i32 as isize))
                        .data
                        .data;
                    sample.data.size = (*((*(*item).encodeOutput).samples.sample)
                        .offset(0 as i32 as isize))
                        .data
                        .size;
                }
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    if !(sample.data.size != 0 as usize) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let result__: avifResult = avifCodecCreate(
        AVIF_CODEC_CHOICE_AUTO,
        AVIF_CODEC_FLAG_CAN_DECODE as i32 as avifCodecFlags,
        codec,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    (**codec).diag = &mut (*encoder).diag;
    (**codec).maxThreads = (*encoder).maxThreads;
    (**codec).imageSizeLimit = AVIF_DEFAULT_IMAGE_SIZE_LIMIT as u32;
    (**codec).imageDimensionLimit = AVIF_DEFAULT_IMAGE_DIMENSION_LIMIT as u32;
    let result___0: avifResult = avifImageCreateAllocate(
        decodedBaseImage,
        original,
        numBits,
        planes,
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let mut isLimitedRangeAlpha: avifBool = AVIF_FALSE;
    if ((**codec).getNextImage)
        .expect(
            "non-null function pointer",
        )(
        *codec,
        &mut sample,
        (planes as u32
            == AVIF_PLANES_A as i32 as u32)
            as i32,
        &mut isLimitedRangeAlpha,
        *decodedBaseImage,
    ) == 0
    {
        return AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderCreateSatoImage(
    mut encoder: *mut avifEncoder,
    mut item: *const avifEncoderItem,
    mut itemWillBeEncodedLosslessly: avifBool,
    mut image: *const avifImage,
    mut sampleTransformedImage: *mut *mut avifImage,
) -> avifResult {
    let planes: avifPlanesFlag = (if avifIsAlpha((*item).itemCategory) != 0 {
        AVIF_PLANES_A as i32
    } else {
        AVIF_PLANES_YUV as i32
    }) as avifPlanesFlag;
    let mut isBase: avifBool = ((*item).itemCategory as u32
        == AVIF_ITEM_COLOR as i32 as u32
        || (*item).itemCategory as u32
            == AVIF_ITEM_ALPHA as i32 as u32)
        as i32;
    if isBase == 0 {
        if !((*item).itemCategory as u32
            >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32
                as u32
            && (*item).itemCategory as u32
                <= (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                        - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                    - 1 as i32) as u32)
        {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
    }
    if (*encoder).sampleTransformRecipe as u32
        == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B as i32
            as u32
    {
        if isBase != 0 {
            let result__: avifResult = avifImageCreateAllocate(
                sampleTransformedImage,
                image,
                8 as u32,
                planes,
            ) as avifResult;
            if result__ as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result__;
            }
            let result___0: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                image,
                AVIF_SAMPLE_TRANSFORM_QUOTIENT,
                256 as i32,
                planes as avifPlanesFlags,
            ) as avifResult;
            if result___0 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___0;
            }
        } else {
            let result___1: avifResult = avifImageCreateAllocate(
                sampleTransformedImage,
                image,
                8 as u32,
                planes,
            ) as avifResult;
            if result___1 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___1;
            }
            let result___2: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                image,
                AVIF_SAMPLE_TRANSFORM_AND,
                255 as i32,
                planes as avifPlanesFlags,
            ) as avifResult;
            if result___2 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___2;
            }
        }
    } else if (*encoder).sampleTransformRecipe as u32
        == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B as i32
            as u32
    {
        if isBase != 0 {
            let result___3: avifResult = avifImageCreateAllocate(
                sampleTransformedImage,
                image,
                12 as u32,
                planes,
            ) as avifResult;
            if result___3 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___3;
            }
            let result___4: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                image,
                AVIF_SAMPLE_TRANSFORM_QUOTIENT,
                16 as i32,
                planes as avifPlanesFlags,
            ) as avifResult;
            if result___4 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___4;
            }
        } else {
            let result___5: avifResult = avifImageCreateAllocate(
                sampleTransformedImage,
                image,
                8 as u32,
                planes,
            ) as avifResult;
            if result___5 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___5;
            }
            let result___6: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                image,
                AVIF_SAMPLE_TRANSFORM_AND,
                15 as i32,
                planes as avifPlanesFlags,
            ) as avifResult;
            if result___6 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___6;
            }
            let result___7: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                *sampleTransformedImage,
                AVIF_SAMPLE_TRANSFORM_PRODUCT,
                16 as i32,
                planes as avifPlanesFlags,
            ) as avifResult;
            if result___7 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___7;
            }
            if itemWillBeEncodedLosslessly == 0 {
                let result___8: avifResult = avifImageApplyImgOpConst(
                    *sampleTransformedImage,
                    *sampleTransformedImage,
                    AVIF_SAMPLE_TRANSFORM_SUM,
                    7 as i32,
                    planes as avifPlanesFlags,
                ) as avifResult;
                if result___8 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___8;
                }
            }
        }
    } else {
        if !((*encoder).sampleTransformRecipe as u32
            == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B
                as i32 as u32)
        {
            return AVIF_RESULT_NOT_IMPLEMENTED;
        }
        if isBase != 0 {
            let result___9: avifResult = avifImageCreateAllocate(
                sampleTransformedImage,
                image,
                12 as u32,
                planes,
            ) as avifResult;
            if result___9 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___9;
            }
            let result___10: avifResult = avifImageApplyImgOpConst(
                *sampleTransformedImage,
                image,
                AVIF_SAMPLE_TRANSFORM_QUOTIENT,
                16 as i32,
                planes as avifPlanesFlags,
            ) as avifResult;
            if result___10 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___10;
            }
        } else {
            let result___11: avifResult = avifImageCreateAllocate(
                sampleTransformedImage,
                image,
                8 as u32,
                planes,
            ) as avifResult;
            if result___11 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___11;
            }
            let mut codec: *mut avifCodec = 0 as *mut avifCodec;
            let mut decodedBaseImage: *mut avifImage = 0 as *mut avifImage;
            let mut result: avifResult = avifEncoderDecodeSatoBaseImage(
                encoder,
                (*item).cellIndex,
                image,
                12 as u32,
                planes,
                &mut codec,
                &mut decodedBaseImage,
            );
            if result as u32
                == AVIF_RESULT_OK as i32 as u32
            {
                let tokens: [avifSampleTransformToken; 7] = [
                    {
                        let mut init = avifSampleTransformToken {
                            type_0: AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX,
                            constant: 0 as i32,
                            inputImageItemIndex: 1 as u8,
                        };
                        init
                    },
                    {
                        let mut init = avifSampleTransformToken {
                            type_0: AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX,
                            constant: 0 as i32,
                            inputImageItemIndex: 2 as u8,
                        };
                        init
                    },
                    {
                        let mut init = avifSampleTransformToken {
                            type_0: AVIF_SAMPLE_TRANSFORM_CONSTANT,
                            constant: 16 as i32,
                            inputImageItemIndex: 0 as u8,
                        };
                        init
                    },
                    {
                        let mut init = avifSampleTransformToken {
                            type_0: AVIF_SAMPLE_TRANSFORM_PRODUCT,
                            constant: 0 as i32,
                            inputImageItemIndex: 0 as u8,
                        };
                        init
                    },
                    {
                        let mut init = avifSampleTransformToken {
                            type_0: AVIF_SAMPLE_TRANSFORM_DIFFERENCE,
                            constant: 0 as i32,
                            inputImageItemIndex: 0 as u8,
                        };
                        init
                    },
                    {
                        let mut init = avifSampleTransformToken {
                            type_0: AVIF_SAMPLE_TRANSFORM_CONSTANT,
                            constant: 128 as i32,
                            inputImageItemIndex: 0 as u8,
                        };
                        init
                    },
                    {
                        let mut init = avifSampleTransformToken {
                            type_0: AVIF_SAMPLE_TRANSFORM_SUM,
                            constant: 0 as i32,
                            inputImageItemIndex: 0 as u8,
                        };
                        init
                    },
                ];
                let mut inputImageItems: [*const avifImage; 2] = [
                    image,
                    decodedBaseImage as *const avifImage,
                ];
                result = avifImageApplyOperations(
                    *sampleTransformedImage,
                    AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32,
                    7 as u32,
                    tokens.as_ptr(),
                    2 as u8,
                    inputImageItems.as_mut_ptr(),
                    planes as avifPlanesFlags,
                );
            }
            if !decodedBaseImage.is_null() {
                avifImageDestroy(decodedBaseImage);
            }
            if !codec.is_null() {
                avifCodecDestroy(codec);
            }
            let result___12: avifResult = result;
            if result___12 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___12;
            }
        }
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderCreateBitDepthExtensionImage(
    mut encoder: *mut avifEncoder,
    mut item: *const avifEncoderItem,
    mut itemWillBeEncodedLosslessly: avifBool,
    mut image: *const avifImage,
    mut sampleTransformedImage: *mut *mut avifImage,
) -> avifResult {
    if !((*image).depth == 16 as u32) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    *sampleTransformedImage = 0 as *mut avifImage;
    let result: avifResult = avifEncoderCreateSatoImage(
        encoder,
        item,
        itemWillBeEncodedLosslessly,
        image,
        sampleTransformedImage,
    ) as avifResult;
    if result as u32
        != AVIF_RESULT_OK as i32 as u32
        && !(*sampleTransformedImage).is_null()
    {
        avifImageDestroy(*sampleTransformedImage);
    }
    return result;
}
unsafe extern "C" fn avifEncoderGetCodecType(
    mut encoder: *const avifEncoder,
) -> avifCodecType {
    return avifCodecTypeFromChoice(
        (*encoder).codecChoice,
        AVIF_CODEC_FLAG_CAN_ENCODE as i32 as avifCodecFlags,
    );
}
unsafe extern "C" fn avifEncoderValidateSize(
    mut encoder: *mut avifEncoder,
    mut gridCols: u32,
    mut gridRows: u32,
    mut firstCell: *const avifImage,
) -> avifResult {
    if avifEncoderSizeIsSet(encoder) == 0 {
        if (*(*encoder).data).items.count == 0 as u32 {
            return AVIF_RESULT_OK;
        }
        if (*firstCell).width != (*(*(*encoder).data).imageMetadata).width
            || (*firstCell).height != (*(*(*encoder).data).imageMetadata).height
        {
            avifDiagnosticsPrintf(
                &mut (*encoder).diag as *mut avifDiagnostics,
                b"All images must have the same width/height unless avifEncoder.width/height is set\0"
                    as *const u8 as *const core::ffi::c_char,
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if (*(*encoder).data).frames.count == (*encoder).extraLayerCount
            && avifScalingModeIsNoScaling(&mut (*encoder).scalingMode) == 0
        {
            avifDiagnosticsPrintf(
                &mut (*encoder).diag as *mut avifDiagnostics,
                b"The last layer must not be scaled, but got scalingMode=(%d/%d, %d/%d)\0"
                    as *const u8 as *const core::ffi::c_char,
                (*encoder).scalingMode.horizontal.n,
                (*encoder).scalingMode.horizontal.d,
                (*encoder).scalingMode.vertical.n,
                (*encoder).scalingMode.vertical.d,
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        return AVIF_RESULT_OK;
    }
    if (*encoder).width == 0 as u32 || (*encoder).height == 0 as u32 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"avifEncoder.width and avifEncoder.height must either both be zero or both be nonzero\0"
                as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if gridCols > 1 as u32 || gridRows > 1 as u32 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"avifEncoder.width/height cannot be set with grid images\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if avifScalingModeIsNoScaling(&mut (*encoder).scalingMode) == 0 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"avifEncoder.width/height cannot be set together with encoder->scalingMode\0"
                as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*encoder).sampleTransformRecipe as u32
        != AVIF_SAMPLE_TRANSFORM_NONE as i32 as u32
    {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"avifEncoder.width/height cannot be set with sample transforms\0"
                as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if !((*firstCell).gainMap).is_null() && !((*(*firstCell).gainMap).image).is_null() {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"avifEncoder.width/height cannot be set with gain maps\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    if (*encoder).extraLayerCount == 0 as u32 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"avifEncoder.width/height can only be set for layered images (extraLayerCount > 0)\0"
                as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if (*encoder).width < (*firstCell).width || (*encoder).height < (*firstCell).height {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"avifEncoder.width/height %ux%u must be at least the coded image size %ux%u\0"
                as *const u8 as *const core::ffi::c_char,
            (*encoder).width,
            (*encoder).height,
            (*firstCell).width,
            (*firstCell).height,
        );
        return AVIF_RESULT_INCOMPATIBLE_IMAGE;
    }
    if (*(*encoder).data).frames.count == (*encoder).extraLayerCount
        && ((*encoder).width != (*firstCell).width
            || (*encoder).height != (*firstCell).height)
    {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"avifEncoder.width/height %ux%u must exactly match the coded size %ux%u of the last layer\0"
                as *const u8 as *const core::ffi::c_char,
            (*encoder).width,
            (*encoder).height,
            (*firstCell).width,
            (*firstCell).height,
        );
        return AVIF_RESULT_INCOMPATIBLE_IMAGE;
    }
    if (*firstCell).transformFlags
        & AVIF_TRANSFORM_CLAP as i32 as avifTransformFlags != 0
    {
        let mut cropRect: avifCropRect = avifCropRect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
        if avifCropRectFromCleanApertureBox(
            &mut cropRect,
            &(*firstCell).clap,
            (*encoder).width,
            (*encoder).height,
            &mut (*encoder).diag,
        ) == 0
        {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
    }
    if (*(*encoder).data).items.count > 0 as u32
        && (*encoder).extraLayerCount > 0 as u32
        && avifImageHasEquivalentTransformProperties(
            firstCell,
            (*(*encoder).data).imageMetadata,
        ) == 0
    {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"When avifEncoder.width/height is set, 'pasp', 'clap', 'irot' and 'imir' must match across layers\0"
                as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_RESULT_INCOMPATIBLE_IMAGE;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderDataShouldForceKeyframeForAlpha(
    mut data: *const avifEncoderData,
    mut colorItem: *const avifEncoderItem,
    mut addImageFlags: avifAddImageFlags,
) -> avifBool {
    if (*data).alphaPresent == 0 {
        return AVIF_FALSE;
    }
    if addImageFlags
        & AVIF_ADD_IMAGE_FLAG_SINGLE as i32 as avifAddImageFlags != 0
    {
        return AVIF_FALSE;
    }
    if (*data).frames.count == 0 as u32 {
        return AVIF_FALSE;
    }
    let colorFramesOutputSoFar: u32 = (*(*colorItem).encodeOutput).samples.count;
    let isLaggedOutput: avifBool = (((*data).frames.count).wrapping_add(1 as u32)
        != colorFramesOutputSoFar) as i32;
    if isLaggedOutput != 0 {
        return AVIF_FALSE;
    }
    return (*((*(*colorItem).encodeOutput).samples.sample)
        .offset(colorFramesOutputSoFar.wrapping_sub(1 as u32) as isize))
        .sync;
}
unsafe extern "C" fn avifGetErrorForItemCategory(
    mut itemCategory: avifItemCategory,
) -> avifResult {
    if itemCategory as u32
        == AVIF_ITEM_GAIN_MAP as i32 as u32
    {
        return AVIF_RESULT_ENCODE_GAIN_MAP_FAILED;
    }
    if itemCategory as u32
        == AVIF_ITEM_SAMPLE_TRANSFORM as i32 as u32
        || itemCategory as u32
            >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32
                as u32
            && itemCategory as u32
                <= (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                        - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)
                    - 1 as i32) as u32
    {
        return AVIF_RESULT_ENCODE_SAMPLE_TRANSFORM_FAILED;
    }
    return (if avifIsAlpha(itemCategory) != 0 {
        AVIF_RESULT_ENCODE_ALPHA_FAILED as i32
    } else {
        AVIF_RESULT_ENCODE_COLOR_FAILED as i32
    }) as avifResult;
}
unsafe extern "C" fn avifGridWidth(
    mut gridCols: u32,
    mut firstCell: *const avifImage,
    mut bottomRightCell: *const avifImage,
) -> u32 {
    return gridCols
        .wrapping_sub(1 as u32)
        .wrapping_mul((*firstCell).width)
        .wrapping_add((*bottomRightCell).width);
}
unsafe extern "C" fn avifGridHeight(
    mut gridRows: u32,
    mut firstCell: *const avifImage,
    mut bottomRightCell: *const avifImage,
) -> u32 {
    return gridRows
        .wrapping_sub(1 as u32)
        .wrapping_mul((*firstCell).height)
        .wrapping_add((*bottomRightCell).height);
}
unsafe extern "C" fn avifValidateGrid(
    mut gridCols: u32,
    mut gridRows: u32,
    mut cellImages: *const *const avifImage,
    mut validateGainMap: avifBool,
    mut diag: *mut avifDiagnostics,
) -> avifResult {
    let cellCount: u32 = gridCols.wrapping_mul(gridRows);
    let mut firstCell: *const avifImage = *cellImages
        .offset(0 as i32 as isize);
    let mut bottomRightCell: *const avifImage = *cellImages
        .offset(cellCount.wrapping_sub(1 as u32) as isize);
    if validateGainMap != 0 {
        if !(!((*firstCell).gainMap).is_null()
            && !((*(*firstCell).gainMap).image).is_null())
        {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        firstCell = (*(*firstCell).gainMap).image;
        if !(!((*bottomRightCell).gainMap).is_null()
            && !((*(*bottomRightCell).gainMap).image).is_null())
        {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        bottomRightCell = (*(*bottomRightCell).gainMap).image;
    }
    let tileWidth: u32 = (*firstCell).width;
    let tileHeight: u32 = (*firstCell).height;
    if tileWidth > 65536 as u32 || tileHeight > 65536 as u32 {
        avifDiagnosticsPrintf(
            diag,
            b"the first %s cell has invalid dimensions for AV1 and AV2: %ux%u\0"
                as *const u8 as *const core::ffi::c_char,
            if validateGainMap != 0 {
                b"gain map\0" as *const u8 as *const core::ffi::c_char
            } else {
                b"image\0" as *const u8 as *const core::ffi::c_char
            },
            tileWidth,
            tileHeight,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let mut cellIndex: u32 = 0 as u32;
    while cellIndex < cellCount {
        let mut cellImage: *const avifImage = *cellImages.offset(cellIndex as isize);
        if validateGainMap != 0 {
            if !(!((*cellImage).gainMap).is_null()
                && !((*(*cellImage).gainMap).image).is_null())
            {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            cellImage = (*(*cellImage).gainMap).image;
        }
        let expectedCellWidth: u32 = if cellIndex
            .wrapping_add(1 as u32)
            .wrapping_rem(gridCols) != 0
        {
            tileWidth
        } else {
            (*bottomRightCell).width
        };
        let expectedCellHeight: u32 = if cellIndex
            < cellCount.wrapping_sub(gridCols)
        {
            tileHeight
        } else {
            (*bottomRightCell).height
        };
        if (*cellImage).width != expectedCellWidth
            || (*cellImage).height != expectedCellHeight
        {
            avifDiagnosticsPrintf(
                diag,
                b"%s cell %u has invalid dimensions: expected %ux%u found %ux%u\0"
                    as *const u8 as *const core::ffi::c_char,
                if validateGainMap != 0 {
                    b"gain map\0" as *const u8 as *const core::ffi::c_char
                } else {
                    b"image\0" as *const u8 as *const core::ffi::c_char
                },
                cellIndex,
                expectedCellWidth,
                expectedCellHeight,
                (*cellImage).width,
                (*cellImage).height,
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if (*cellImage).depth != (*firstCell).depth
            || (*cellImage).yuvFormat as u32
                != (*firstCell).yuvFormat as u32
            || (*cellImage).yuvRange as u32
                != (*firstCell).yuvRange as u32
            || (*cellImage).colorPrimaries as i32
                != (*firstCell).colorPrimaries as i32
            || (*cellImage).transferCharacteristics as i32
                != (*firstCell).transferCharacteristics as i32
            || (*cellImage).matrixCoefficients as i32
                != (*firstCell).matrixCoefficients as i32
            || !((*cellImage).alphaPlane).is_null() as i32
                != !((*firstCell).alphaPlane).is_null() as i32
            || (*cellImage).alphaPremultiplied != (*firstCell).alphaPremultiplied
        {
            avifDiagnosticsPrintf(
                diag,
                b"all grid cells should have the same value for: depth, yuvFormat, yuvRange, colorPrimaries, transferCharacteristics, matrixCoefficients, alphaPlane presence, alphaPremultiplied\0"
                    as *const u8 as *const core::ffi::c_char,
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if (*cellImage).matrixCoefficients as i32
            == AVIF_MATRIX_COEFFICIENTS_IDENTITY as i32
            && (*cellImage).yuvFormat as u32
                != AVIF_PIXEL_FORMAT_YUV444 as i32 as u32
        {
            avifDiagnosticsPrintf(
                diag,
                b"subsampling must be 0 (4:4:4) with identity matrix coefficients\0"
                    as *const u8 as *const core::ffi::c_char,
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if ((*cellImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize]).is_null() {
            return AVIF_RESULT_NO_CONTENT;
        }
        cellIndex = cellIndex.wrapping_add(1);
    }
    if (*bottomRightCell).width > tileWidth || (*bottomRightCell).height > tileHeight {
        avifDiagnosticsPrintf(
            diag,
            b"the last %s cell can be smaller but not larger than the other cells which are %ux%u, found %ux%u\0"
                as *const u8 as *const core::ffi::c_char,
            if validateGainMap != 0 {
                b"gain map\0" as *const u8 as *const core::ffi::c_char
            } else {
                b"image\0" as *const u8 as *const core::ffi::c_char
            },
            tileWidth,
            tileHeight,
            (*bottomRightCell).width,
            (*bottomRightCell).height,
        );
        return AVIF_RESULT_INVALID_IMAGE_GRID;
    }
    let gridWidth: u32 = avifGridWidth(gridCols, firstCell, bottomRightCell)
        as u32;
    let gridHeight: u32 = avifGridHeight(gridRows, firstCell, bottomRightCell)
        as u32;
    if cellCount > 1 as u32
        && avifAreGridDimensionsValid(
            (*firstCell).yuvFormat,
            gridWidth,
            gridHeight,
            tileWidth,
            tileHeight,
            diag,
        ) == 0
    {
        return AVIF_RESULT_INVALID_IMAGE_GRID;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifEncoderAddImageInternal(
    mut encoder: *mut avifEncoder,
    mut gridCols: u32,
    mut gridRows: u32,
    mut cellImages: *const *const avifImage,
    mut durationInTimescales: u64,
    mut addImageFlags: avifAddImageFlags,
) -> avifResult {
    if (avifCodecName(
        (*encoder).codecChoice,
        AVIF_CODEC_FLAG_CAN_ENCODE as i32 as avifCodecFlags,
    ))
        .is_null()
    {
        return AVIF_RESULT_NO_CODEC_AVAILABLE;
    }
    if (*encoder).extraLayerCount >= AVIF_MAX_AV1_LAYER_COUNT as u32 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"extraLayerCount [%u] must be less than %d\0" as *const u8
                as *const core::ffi::c_char,
            (*encoder).extraLayerCount,
            AVIF_MAX_AV1_LAYER_COUNT,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let cellCount: u32 = gridCols.wrapping_mul(gridRows);
    if cellCount == 0 as u32 {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let mut firstCell: *const avifImage = *cellImages
        .offset(0 as i32 as isize);
    let mut bottomRightCell: *const avifImage = *cellImages
        .offset(cellCount.wrapping_sub(1 as u32) as isize);
    if !((*firstCell).depth == 8 as u32 || (*firstCell).depth == 10 as u32
        || (*firstCell).depth == 12 as u32
        || (*firstCell).depth == 16 as u32
            && (*encoder).sampleTransformRecipe as u32
                != AVIF_SAMPLE_TRANSFORM_NONE as i32 as u32)
    {
        return AVIF_RESULT_UNSUPPORTED_DEPTH;
    }
    if !((*firstCell).yuvFormat as u32
        != AVIF_PIXEL_FORMAT_NONE as i32 as u32)
    {
        return AVIF_RESULT_NO_YUV_FORMAT_SELECTED;
    }
    if (*firstCell).width == 0 || (*firstCell).height == 0
        || (*bottomRightCell).width == 0 || (*bottomRightCell).height == 0
    {
        return AVIF_RESULT_NO_CONTENT;
    }
    let result__: avifResult = avifEncoderValidateSize(
        encoder,
        gridCols,
        gridRows,
        firstCell,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = avifValidateGrid(
        gridCols,
        gridRows,
        cellImages,
        0 as avifBool,
        &mut (*encoder).diag,
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let hasGainMap: avifBool = (!((*firstCell).gainMap).is_null()
        && !((*(*firstCell).gainMap).image).is_null()) as i32;
    let mut cellIndex: u32 = 0 as u32;
    while cellIndex < cellCount {
        let mut cellImage: *const avifImage = *cellImages.offset(cellIndex as isize);
        let cellHasGainMap: avifBool = (!((*cellImage).gainMap).is_null()
            && !((*(*cellImage).gainMap).image).is_null()) as i32;
        if cellHasGainMap != hasGainMap {
            avifDiagnosticsPrintf(
                &mut (*encoder).diag as *mut avifDiagnostics,
                b"cells should either all have a gain map image, or none of them should, found a mix\0"
                    as *const u8 as *const core::ffi::c_char,
            );
            return AVIF_RESULT_INVALID_IMAGE_GRID;
        }
        if hasGainMap != 0 {
            if avifSameGainMapAltMetadata((*firstCell).gainMap, (*cellImage).gainMap)
                == 0
            {
                avifDiagnosticsPrintf(
                    &mut (*encoder).diag as *mut avifDiagnostics,
                    b"all cells should have the same alternate image metadata in the gain map\0"
                        as *const u8 as *const core::ffi::c_char,
                );
                return AVIF_RESULT_INVALID_IMAGE_GRID;
            }
            if avifSameGainMapMetadata((*firstCell).gainMap, (*cellImage).gainMap) == 0 {
                avifDiagnosticsPrintf(
                    &mut (*encoder).diag as *mut avifDiagnostics,
                    b"all cells should have the same gain map metadata\0" as *const u8
                        as *const core::ffi::c_char,
                );
                return AVIF_RESULT_INVALID_IMAGE_GRID;
            }
        }
        cellIndex = cellIndex.wrapping_add(1);
    }
    if hasGainMap != 0 {
        if !((*(*(*firstCell).gainMap).image).depth == 8 as u32
            || (*(*(*firstCell).gainMap).image).depth == 10 as u32
            || (*(*(*firstCell).gainMap).image).depth == 12 as u32)
        {
            return AVIF_RESULT_UNSUPPORTED_DEPTH;
        }
        if !((*(*(*firstCell).gainMap).image).yuvFormat as u32
            != AVIF_PIXEL_FORMAT_NONE as i32 as u32)
        {
            return AVIF_RESULT_NO_YUV_FORMAT_SELECTED;
        }
        let result___1: avifResult = avifValidateGrid(
            gridCols,
            gridRows,
            cellImages,
            1 as avifBool,
            &mut (*encoder).diag,
        ) as avifResult;
        if result___1 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___1;
        }
        if (*(*(*firstCell).gainMap).image).colorPrimaries as i32
            != AVIF_COLOR_PRIMARIES_UNSPECIFIED as i32
            || (*(*(*firstCell).gainMap).image).transferCharacteristics
                as i32
                != AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED as i32
        {
            avifDiagnosticsPrintf(
                &mut (*encoder).diag as *mut avifDiagnostics,
                b"the gain map image must have colorPrimaries = 2 and transferCharacteristics = 2\0"
                    as *const u8 as *const core::ffi::c_char,
            );
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
    }
    if (*(*encoder).data).singleImage != 0 {
        return AVIF_RESULT_ENCODE_COLOR_FAILED;
    }
    if addImageFlags
        & AVIF_ADD_IMAGE_FLAG_SINGLE as i32 as avifAddImageFlags != 0
    {
        (*(*encoder).data).singleImage = AVIF_TRUE as avifBool;
        if (*encoder).extraLayerCount > 0 as u32 {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        if (*(*encoder).data).items.count > 0 as u32 {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
    }
    let codecType: avifCodecType = avifEncoderGetCodecType(encoder) as avifCodecType;
    match codecType as u32 {
        1 => {
            (*(*encoder).data).imageItemType = b"av01\0" as *const u8
                as *const core::ffi::c_char;
            (*(*encoder).data).configPropName = b"av1C\0" as *const u8
                as *const core::ffi::c_char;
        }
        _ => return AVIF_RESULT_NO_CODEC_AVAILABLE,
    }
    (*(*encoder).data).quality = avifGetQuality(
        (*encoder).quality,
        (*encoder).minQuantizer,
        (*encoder).maxQuantizer,
    );
    if (*encoder).qualityAlpha == AVIF_QUALITY_DEFAULT
        && (*encoder).minQuantizerAlpha == AVIF_QUANTIZER_BEST_QUALITY
        && (*encoder).maxQuantizerAlpha == AVIF_QUANTIZER_WORST_QUALITY
    {
        (*(*encoder).data).qualityAlpha = (*(*encoder).data).quality;
    } else {
        (*(*encoder).data).qualityAlpha = avifGetQuality(
            (*encoder).qualityAlpha,
            (*encoder).minQuantizerAlpha,
            (*encoder).maxQuantizerAlpha,
        );
    }
    if (*encoder).qualityGainMap == AVIF_QUALITY_DEFAULT {
        (*(*encoder).data).qualityGainMap = (*(*encoder).data).quality;
    } else {
        (*(*encoder).data).qualityGainMap = avifGetQuality(
            (*encoder).qualityGainMap,
            AVIF_QUANTIZER_BEST_QUALITY,
            AVIF_QUANTIZER_WORST_QUALITY,
        );
    }
    (*(*encoder).data).tileRowsLog2 = if (*encoder).tileRowsLog2 < 0 as i32
    {
        0 as i32
    } else if (6 as i32) < (*encoder).tileRowsLog2 {
        6 as i32
    } else {
        (*encoder).tileRowsLog2
    };
    (*(*encoder).data).tileColsLog2 = if (*encoder).tileColsLog2 < 0 as i32
    {
        0 as i32
    } else if (6 as i32) < (*encoder).tileColsLog2 {
        6 as i32
    } else {
        (*encoder).tileColsLog2
    };
    if (*encoder).autoTiling != 0 {
        let threads: i32 = 8 as i32;
        avifSetTileConfiguration(
            threads,
            (*firstCell).width,
            (*firstCell).height,
            &mut (*(*encoder).data).tileRowsLog2,
            &mut (*(*encoder).data).tileColsLog2,
        );
    }
    let mut encoderChanges: avifEncoderChanges = 0;
    if avifEncoderDetectChanges(encoder, &mut encoderChanges) == 0 {
        return AVIF_RESULT_CANNOT_CHANGE_SETTING;
    }
    avifEncoderBackupSettings(encoder);
    if durationInTimescales == 0 as u64 {
        durationInTimescales = 1 as u64;
    }
    if (*(*encoder).data).items.count == 0 as u32 {
        let result___2: avifResult = avifImageCopy(
            (*(*encoder).data).imageMetadata,
            firstCell,
            0 as avifPlanesFlags,
        ) as avifResult;
        if result___2 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___2;
        }
        if avifEncoderSizeIsSet(encoder) != 0 {
            (*(*(*encoder).data).imageMetadata).width = (*encoder).width;
            (*(*(*encoder).data).imageMetadata).height = (*encoder).height;
        }
        let gridWidth: u32 = avifGridWidth(gridCols, firstCell, bottomRightCell)
            as u32;
        let gridHeight: u32 = avifGridHeight(gridRows, firstCell, bottomRightCell)
            as u32;
        if hasGainMap != 0 {
            let result___3: avifResult = avifImageCopyAltImageMetadata(
                (*(*encoder).data).altImageMetadata,
                (*(*encoder).data).imageMetadata,
                gridWidth,
                gridHeight,
            ) as avifResult;
            if result___3 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___3;
            }
        }
        let mut colorItemID: u32 = 0;
        let result___4: avifResult = avifEncoderAddImageItems(
            encoder,
            gridCols,
            gridRows,
            gridWidth,
            gridHeight,
            AVIF_ITEM_COLOR,
            &mut colorItemID,
        ) as avifResult;
        if result___4 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___4;
        }
        (*(*encoder).data).primaryItemID = colorItemID;
        (*(*encoder).data).alphaPresent = ((*firstCell).alphaPlane
            != NULL as *mut u8) as i32 as avifBool;
        if (*(*encoder).data).alphaPresent != 0
            && addImageFlags
                & AVIF_ADD_IMAGE_FLAG_SINGLE as i32 as avifAddImageFlags
                != 0
        {
            (*(*encoder).data).alphaPresent = AVIF_FALSE as avifBool;
            let mut cellIndex_0: u32 = 0 as u32;
            while cellIndex_0 < cellCount {
                let mut cellImage_0: *const avifImage = *cellImages
                    .offset(cellIndex_0 as isize);
                if avifImageIsOpaque(cellImage_0) == 0 {
                    (*(*encoder).data).alphaPresent = AVIF_TRUE as avifBool;
                    break;
                } else {
                    cellIndex_0 = cellIndex_0.wrapping_add(1);
                }
            }
        }
        if (*(*encoder).data).alphaPresent != 0 {
            let mut alphaItemID: u32 = 0;
            let result___5: avifResult = avifEncoderAddImageItems(
                encoder,
                gridCols,
                gridRows,
                gridWidth,
                gridHeight,
                AVIF_ITEM_ALPHA,
                &mut alphaItemID,
            ) as avifResult;
            if result___5 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___5;
            }
            let mut alphaItem: *mut avifEncoderItem = avifEncoderDataFindItemByID(
                (*encoder).data as *mut avifEncoderData,
                alphaItemID,
            );
            if alphaItem.is_null() {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            (*alphaItem).irefType = b"auxl\0" as *const u8 as *const core::ffi::c_char;
            (*alphaItem).irefToID = colorItemID;
            if (*(*(*encoder).data).imageMetadata).alphaPremultiplied != 0 {
                let mut colorItem: *mut avifEncoderItem = avifEncoderDataFindItemByID(
                    (*encoder).data as *mut avifEncoderData,
                    colorItemID,
                );
                if colorItem.is_null() {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                (*colorItem).irefType = b"prem\0" as *const u8
                    as *const core::ffi::c_char;
                (*colorItem).irefToID = alphaItemID;
            }
        }
        if !((*firstCell).gainMap).is_null()
            && !((*(*firstCell).gainMap).image).is_null()
        {
            let mut toneMappedItem: *mut avifEncoderItem = 0 as *mut avifEncoderItem;
            let result___6: avifResult = avifEncoderDataCreateItem(
                (*encoder).data as *mut avifEncoderData,
                b"tmap\0" as *const u8 as *const core::ffi::c_char,
                core::ptr::addr_of!(infeNameGainMap).cast::<core::ffi::c_char>(),
                (strlen(core::ptr::addr_of!(infeNameGainMap).cast::<core::ffi::c_char>())).wrapping_add(1 as usize),
                0 as u32,
                &mut toneMappedItem,
            ) as avifResult;
            if result___6 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___6;
            }
            let result___7: avifResult = avifWriteToneMappedImagePayload(
                &mut (*toneMappedItem).metadataPayload,
                (*firstCell).gainMap,
                &mut (*encoder).diag,
            ) as avifResult;
            if result___7 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___7;
            }
            (*toneMappedItem).itemCategory = AVIF_ITEM_COLOR;
            let mut toneMappedItemID: u32 = (*toneMappedItem).id;
            if !((*(*encoder).data).alternativeItemIDs.count == 0 as u32) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            let mut alternativeItemID: *mut u32 = avifArrayPush(
                &mut (*(*encoder).data).alternativeItemIDs as *mut avifEncoderItemIdArray
                    as *mut core::ffi::c_void,
            ) as *mut u32;
            if alternativeItemID.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            *alternativeItemID = toneMappedItemID;
            alternativeItemID = avifArrayPush(
                &mut (*(*encoder).data).alternativeItemIDs as *mut avifEncoderItemIdArray
                    as *mut core::ffi::c_void,
            ) as *mut u32;
            if alternativeItemID.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            *alternativeItemID = colorItemID;
            let gainMapGridWidth: u32 = avifGridWidth(
                gridCols,
                (*(**cellImages.offset(0 as i32 as isize)).gainMap).image,
                (*(**cellImages
                    .offset(
                        gridCols.wrapping_mul(gridRows).wrapping_sub(1 as u32)
                            as isize,
                    ))
                    .gainMap)
                    .image,
            ) as u32;
            let gainMapGridHeight: u32 = avifGridHeight(
                gridRows,
                (*(**cellImages.offset(0 as i32 as isize)).gainMap).image,
                (*(**cellImages
                    .offset(
                        gridCols.wrapping_mul(gridRows).wrapping_sub(1 as u32)
                            as isize,
                    ))
                    .gainMap)
                    .image,
            ) as u32;
            let mut gainMapItemID: u32 = 0;
            let result___8: avifResult = avifEncoderAddImageItems(
                encoder,
                gridCols,
                gridRows,
                gainMapGridWidth,
                gainMapGridHeight,
                AVIF_ITEM_GAIN_MAP,
                &mut gainMapItemID,
            ) as avifResult;
            if result___8 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___8;
            }
            let mut gainMapItem: *mut avifEncoderItem = avifEncoderDataFindItemByID(
                (*encoder).data as *mut avifEncoderData,
                gainMapItemID,
            );
            if gainMapItem.is_null() {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            (*gainMapItem).hiddenImage = AVIF_TRUE as avifBool;
            if !(colorItemID < gainMapItemID) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            let mut colorItem_0: *mut avifEncoderItem = avifEncoderDataFindItemByID(
                (*encoder).data as *mut avifEncoderData,
                colorItemID,
            );
            if colorItem_0.is_null() {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if !((*colorItem_0).dimgFromID == 0 as u32) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            (*colorItem_0).dimgFromID = toneMappedItemID;
            (*gainMapItem).dimgFromID = toneMappedItemID;
        }
        if (*encoder).sampleTransformRecipe as u32
            == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B as i32
                as u32
            || (*encoder).sampleTransformRecipe as u32
                == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B as i32
                    as u32
            || (*encoder).sampleTransformRecipe as u32
                == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B
                    as i32 as u32
        {
            if !((*firstCell).depth == 16 as u32) {
                return AVIF_RESULT_NOT_IMPLEMENTED;
            }
            if !((*firstCell).gainMap).is_null() {
                return AVIF_RESULT_NOT_IMPLEMENTED;
            }
            let result___9: avifResult = avifEncoderCreateBitDepthExtensionItems(
                encoder,
                gridCols,
                gridRows,
                gridWidth,
                gridHeight,
                colorItemID,
            ) as avifResult;
            if result___9 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___9;
            }
        } else if !((*encoder).sampleTransformRecipe as u32
            == AVIF_SAMPLE_TRANSFORM_NONE as i32 as u32)
        {
            return AVIF_RESULT_NOT_IMPLEMENTED
        }
        if (*firstCell).exif.size > 0 as usize {
            let result: avifResult = avifEncoderDataCreateExifItem(
                (*encoder).data as *mut avifEncoderData,
                &(*firstCell).exif,
            ) as avifResult;
            if result as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result;
            }
        }
        if (*firstCell).xmp.size > 0 as usize {
            let result_0: avifResult = avifEncoderDataCreateXMPItem(
                (*encoder).data as *mut avifEncoderData,
                &(*firstCell).xmp,
            ) as avifResult;
            if result_0 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result_0;
            }
        }
    } else {
        if hasGainMap != 0 {
            avifDiagnosticsPrintf(
                &mut (*encoder).diag as *mut avifDiagnostics,
                b"gain maps are not supported for image sequences or layered images\0"
                    as *const u8 as *const core::ffi::c_char,
            );
            return AVIF_RESULT_NOT_IMPLEMENTED;
        }
        let mut imageMetadata: *const avifImage = (*(*encoder).data).imageMetadata;
        if (*imageMetadata).depth != (*firstCell).depth
            || (*imageMetadata).yuvFormat as u32
                != (*firstCell).yuvFormat as u32
            || (*imageMetadata).yuvRange as u32
                != (*firstCell).yuvRange as u32
            || (*imageMetadata).yuvChromaSamplePosition as u32
                != (*firstCell).yuvChromaSamplePosition as u32
            || (*imageMetadata).colorPrimaries as i32
                != (*firstCell).colorPrimaries as i32
            || (*imageMetadata).transferCharacteristics as i32
                != (*firstCell).transferCharacteristics as i32
            || (*imageMetadata).matrixCoefficients as i32
                != (*firstCell).matrixCoefficients as i32
            || (*imageMetadata).alphaPremultiplied != (*firstCell).alphaPremultiplied
            || (*(*encoder).data).alphaPresent != 0
                && ((*firstCell).alphaPlane).is_null()
        {
            return AVIF_RESULT_INCOMPATIBLE_IMAGE;
        }
    }
    if (*(*encoder).data).frames.count == 1 as u32 {
        if !((*(*encoder).data).items.count > 0 as u32) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        let mut imageMetadata_0: *const avifImage = (*(*encoder).data).imageMetadata;
        if !((*imageMetadata_0).width <= 65535 as u32
            && (*imageMetadata_0).height <= 65535 as u32)
        {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
    }
    let mut itemIndex: u32 = 0 as u32;
    while itemIndex < (*(*encoder).data).items.count {
        let mut item: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(itemIndex as isize) as *mut avifEncoderItem;
        if !((*item).codec).is_null() {
            let mut cellImage_1: *const avifImage = *cellImages
                .offset((*item).cellIndex as isize);
            let mut cellImagePlaceholder: *mut avifImage = 0 as *mut avifImage;
            let mut firstCellImage: *const avifImage = firstCell;
            if (*item).itemCategory as u32
                == AVIF_ITEM_GAIN_MAP as i32 as u32
            {
                if !(!((*cellImage_1).gainMap).is_null()
                    && !((*(*cellImage_1).gainMap).image).is_null())
                {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                cellImage_1 = (*(*cellImage_1).gainMap).image;
                if !(!((*firstCell).gainMap).is_null()
                    && !((*(*firstCell).gainMap).image).is_null())
                {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                firstCellImage = (*(*firstCell).gainMap).image;
            }
            if (*cellImage_1).width != (*firstCellImage).width
                || (*cellImage_1).height != (*firstCellImage).height
            {
                cellImagePlaceholder = avifImageCreateEmpty();
                if cellImagePlaceholder.is_null() {
                    return AVIF_RESULT_OUT_OF_MEMORY;
                }
                let result_1: avifResult = avifImageCopyAndPad(
                    cellImagePlaceholder,
                    cellImage_1,
                    (*firstCellImage).width,
                    (*firstCellImage).height,
                ) as avifResult;
                if result_1 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    avifImageDestroy(cellImagePlaceholder);
                    return result_1;
                }
                cellImage_1 = cellImagePlaceholder;
            }
            let isAlpha: avifBool = avifIsAlpha((*item).itemCategory) as avifBool;
            let mut quality: i32 = if isAlpha != 0 {
                (*(*encoder).data).qualityAlpha
            } else if (*item).itemCategory as u32
                == AVIF_ITEM_GAIN_MAP as i32 as u32
            {
                (*(*encoder).data).qualityGainMap
            } else {
                (*(*encoder).data).quality
            };
            let mut encoderMinQuantizer: *mut i32 = if isAlpha != 0 {
                &mut (*encoder).minQuantizerAlpha
            } else {
                &mut (*encoder).minQuantizer
            };
            let mut encoderMaxQuantizer: *mut i32 = if isAlpha != 0 {
                &mut (*encoder).maxQuantizerAlpha
            } else {
                &mut (*encoder).maxQuantizer
            };
            let originalMinQuantizer: i32 = *encoderMinQuantizer;
            let originalMaxQuantizer: i32 = *encoderMaxQuantizer;
            if (*encoder).sampleTransformRecipe as u32
                != AVIF_SAMPLE_TRANSFORM_NONE as i32 as u32
            {
                if ((*encoder).sampleTransformRecipe as u32
                    == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B
                        as i32 as u32
                    || (*encoder).sampleTransformRecipe as u32
                        == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B
                            as i32 as u32)
                    && ((*item).itemCategory as u32
                        == AVIF_ITEM_COLOR as i32 as u32
                        || (*item).itemCategory as u32
                            == AVIF_ITEM_ALPHA as i32 as u32)
                {
                    quality = AVIF_QUALITY_LOSSLESS;
                    *encoderMinQuantizer = AVIF_QUANTIZER_LOSSLESS;
                    *encoderMaxQuantizer = AVIF_QUANTIZER_LOSSLESS;
                    avifEncoderDetectChanges(encoder, &mut encoderChanges) == 0;
                }
                let itemWillBeEncodedLosslessly: avifBool = (quality
                    == AVIF_QUALITY_LOSSLESS) as i32;
                let mut sampleTransformedImage: *mut avifImage = 0 as *mut avifImage;
                if !cellImagePlaceholder.is_null() {
                    avifImageDestroy(cellImagePlaceholder);
                    cellImagePlaceholder = 0 as *mut avifImage;
                }
                let result___10: avifResult = avifEncoderCreateBitDepthExtensionImage(
                    encoder,
                    item,
                    itemWillBeEncodedLosslessly,
                    cellImage_1,
                    &mut sampleTransformedImage,
                ) as avifResult;
                if result___10 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___10;
                }
                cellImagePlaceholder = sampleTransformedImage;
                cellImage_1 = cellImagePlaceholder;
            }
            let mut encodeResult: avifResult = ((*(*item).codec).encodeImage)
                .expect(
                    "non-null function pointer",
                )(
                (*item).codec as *mut avifCodec,
                encoder,
                cellImage_1,
                isAlpha,
                (*(*encoder).data).tileRowsLog2,
                (*(*encoder).data).tileColsLog2,
                quality,
                encoderChanges,
                (*(*encoder).data).alphaPresent,
                addImageFlags,
                (*item).encodeOutput,
            );
            if *encoderMinQuantizer != originalMinQuantizer
                || *encoderMaxQuantizer != originalMaxQuantizer
            {
                avifEncoderBackupSettings(encoder);
                *encoderMinQuantizer = originalMinQuantizer;
                *encoderMaxQuantizer = originalMaxQuantizer;
            }
            if !cellImagePlaceholder.is_null() {
                avifImageDestroy(cellImagePlaceholder);
            }
            if encodeResult as u32
                == AVIF_RESULT_UNKNOWN_ERROR as i32 as u32
            {
                encodeResult = avifGetErrorForItemCategory((*item).itemCategory);
            }
            let result___11: avifResult = encodeResult;
            if result___11 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___11;
            }
            if itemIndex == 0 as u32
                && avifEncoderDataShouldForceKeyframeForAlpha(
                    (*encoder).data,
                    item,
                    addImageFlags,
                ) != 0
            {
                addImageFlags
                    |= AVIF_ADD_IMAGE_FLAG_FORCE_KEYFRAME as i32
                        as avifAddImageFlags;
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    let mut frame: *mut avifEncoderFrame = avifArrayPush(
        &mut (*(*encoder).data).frames as *mut avifEncoderFrameArray
            as *mut core::ffi::c_void,
    ) as *mut avifEncoderFrame;
    if frame.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*frame).durationInTimescales = durationInTimescales;
    avifCodecSpecificOptionsClear((*encoder).csOptions as *mut avifCodecSpecificOptions);
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderAddImage")]
pub unsafe extern "C" fn avifEncoderAddImage(
    mut encoder: *mut avifEncoder,
    mut image: *const avifImage,
    mut durationInTimescales: u64,
    mut addImageFlags: avifAddImageFlags,
) -> avifResult {
    avifDiagnosticsClearError(&mut (*encoder).diag);
    return avifEncoderAddImageInternal(
        encoder,
        1 as u32,
        1 as u32,
        &mut image,
        durationInTimescales,
        addImageFlags,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderAddImageGrid")]
pub unsafe extern "C" fn avifEncoderAddImageGrid(
    mut encoder: *mut avifEncoder,
    mut gridCols: u32,
    mut gridRows: u32,
    mut cellImages: *const *const avifImage,
    mut addImageFlags: avifAddImageFlags,
) -> avifResult {
    avifDiagnosticsClearError(&mut (*encoder).diag);
    if gridCols == 0 as u32 || gridCols > 256 as u32
        || gridRows == 0 as u32 || gridRows > 256 as u32
        || gridCols.wrapping_mul(gridRows) > 65535 as u32
    {
        return AVIF_RESULT_INVALID_IMAGE_GRID;
    }
    if gridCols.wrapping_mul(gridRows) > 65535 as u32 {
        avifDiagnosticsPrintf(
            &mut (*encoder).diag as *mut avifDiagnostics,
            b"avifEncoderAddImageGrid() failed because a grid cannot have more than 65535 cells due to the 16-bit 'dimg' reference_count field (%u columns x %u rows)\0"
                as *const u8 as *const core::ffi::c_char,
            gridCols,
            gridRows,
        );
        return AVIF_RESULT_INVALID_IMAGE_GRID;
    }
    if (*encoder).extraLayerCount == 0 as u32 {
        addImageFlags
            |= AVIF_ADD_IMAGE_FLAG_SINGLE as i32 as avifAddImageFlags;
    }
    return avifEncoderAddImageInternal(
        encoder,
        gridCols,
        gridRows,
        cellImages,
        1 as u64,
        addImageFlags,
    );
}
unsafe extern "C" fn avifEncoderFindExistingChunk(
    mut s: *mut avifRWStream,
    mut mdatStartOffset: usize,
    mut data: *const u8,
    mut size: usize,
) -> usize {
    let mdatCurrentOffset: usize = avifRWStreamOffset(s) as usize;
    let mdatSearchSize: usize = mdatCurrentOffset.wrapping_sub(mdatStartOffset);
    if mdatSearchSize < size {
        return 0 as usize;
    }
    let mdatEndSearchOffset: usize = mdatCurrentOffset.wrapping_sub(size);
    let mut searchOffset: usize = mdatStartOffset;
    while searchOffset <= mdatEndSearchOffset {
        if memcmp(
            data as *const core::ffi::c_void,
            &mut *((*(*s).raw).data).offset(searchOffset as isize) as *mut u8
                as *const core::ffi::c_void,
            size,
        ) == 0
        {
            return searchOffset;
        }
        searchOffset = searchOffset.wrapping_add(1);
    }
    return 0 as usize;
}
unsafe extern "C" fn avifEncoderWriteMediaDataBox(
    mut encoder: *mut avifEncoder,
    mut s: *mut avifRWStream,
    mut layeredColorItems: *mut avifEncoderItemReferenceArray,
    mut layeredAlphaItems: *mut avifEncoderItemReferenceArray,
) -> avifResult {
    (*encoder).ioStats.colorOBUSize = 0 as usize;
    (*encoder).ioStats.alphaOBUSize = 0 as usize;
    (*(*encoder).data).gainMapSizeBytes = 0 as usize;
    let mut mdat: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteBox(
        s,
        b"mdat\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        &mut mdat,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let mdatStartOffset: usize = avifRWStreamOffset(s) as usize;
    let mut itemPasses: u32 = 0 as u32;
    while itemPasses < 3 as u32 {
        let metadataPass: avifBool = (itemPasses == 0 as u32) as i32;
        let alphaAndGainMapPass: avifBool = (itemPasses == 1 as u32)
            as i32;
        let mut itemIndex: u32 = 0 as u32;
        while itemIndex < (*(*encoder).data).items.count {
            let mut item: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
                .offset(itemIndex as isize) as *mut avifEncoderItem;
            if !((*item).metadataPayload.size == 0 as usize
                && (*(*item).encodeOutput).samples.count == 0 as u32)
            {
                let isMetadata: avifBool = (memcmp(
                    ((*item).type_0).as_mut_ptr() as *const core::ffi::c_void,
                    b"mime\0" as *const u8 as *const core::ffi::c_char
                        as *const core::ffi::c_void,
                    4 as usize,
                ) == 0
                    || memcmp(
                        ((*item).type_0).as_mut_ptr() as *const core::ffi::c_void,
                        b"Exif\0" as *const u8 as *const core::ffi::c_char
                            as *const core::ffi::c_void,
                        4 as usize,
                    ) == 0
                    || memcmp(
                        ((*item).type_0).as_mut_ptr() as *const core::ffi::c_void,
                        b"tmap\0" as *const u8 as *const core::ffi::c_char
                            as *const core::ffi::c_void,
                        4 as usize,
                    ) == 0) as i32;
                if !(metadataPass != isMetadata) {
                    let isAlpha: avifBool = avifIsAlpha((*item).itemCategory)
                        as avifBool;
                    let isAlphaOrGainMap: avifBool = (isAlpha != 0
                        || (*item).itemCategory as u32
                            == AVIF_ITEM_GAIN_MAP as i32
                                as u32) as i32;
                    if !(alphaAndGainMapPass != isAlphaOrGainMap) {
                        if (*encoder).extraLayerCount > 0 as u32
                            && (*(*item).encodeOutput).samples.count > 0 as u32
                        {
                            if !((*(*item).encodeOutput).samples.count
                                == (*item).mdatFixups.count)
                            {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            let mut ref_0: *mut avifEncoderItemReference = avifArrayPush(
                                (if isAlpha != 0 {
                                    layeredAlphaItems
                                } else {
                                    layeredColorItems
                                }) as *mut core::ffi::c_void,
                            ) as *mut avifEncoderItemReference;
                            if ref_0.is_null() {
                                return AVIF_RESULT_OUT_OF_MEMORY;
                            }
                            *ref_0 = item as avifEncoderItemReference;
                        } else {
                            let mut chunkOffset: usize = 0 as usize;
                            if (*(*item).encodeOutput).samples.count == 1 as u32 {
                                let mut sample: *mut avifEncodeSample = &mut *((*(*item)
                                    .encodeOutput)
                                    .samples
                                    .sample)
                                    .offset(0 as i32 as isize)
                                    as *mut avifEncodeSample;
                                chunkOffset = avifEncoderFindExistingChunk(
                                    s,
                                    mdatStartOffset,
                                    (*sample).data.data,
                                    (*sample).data.size,
                                );
                            } else if (*(*item).encodeOutput).samples.count
                                == 0 as u32
                            {
                                chunkOffset = avifEncoderFindExistingChunk(
                                    s,
                                    mdatStartOffset,
                                    (*item).metadataPayload.data,
                                    (*item).metadataPayload.size,
                                );
                            }
                            if chunkOffset == 0 {
                                chunkOffset = avifRWStreamOffset(s);
                                if (*(*item).encodeOutput).samples.count > 0 as u32 {
                                    let mut sampleIndex: u32 = 0 as u32;
                                    while sampleIndex < (*(*item).encodeOutput).samples.count {
                                        let mut sample_0: *mut avifEncodeSample = &mut *((*(*item)
                                            .encodeOutput)
                                            .samples
                                            .sample)
                                            .offset(sampleIndex as isize) as *mut avifEncodeSample;
                                        let result___0: avifResult = avifRWStreamWrite(
                                            s,
                                            (*sample_0).data.data as *const core::ffi::c_void,
                                            (*sample_0).data.size,
                                        ) as avifResult;
                                        if result___0 as u32
                                            != AVIF_RESULT_OK as i32 as u32
                                        {
                                            return result___0;
                                        }
                                        if isAlpha != 0 {
                                            (*encoder).ioStats.alphaOBUSize = ((*encoder)
                                                .ioStats
                                                .alphaOBUSize)
                                                .wrapping_add((*sample_0).data.size);
                                        } else if (*item).itemCategory as u32
                                            == AVIF_ITEM_COLOR as i32 as u32
                                        {
                                            (*encoder).ioStats.colorOBUSize = ((*encoder)
                                                .ioStats
                                                .colorOBUSize)
                                                .wrapping_add((*sample_0).data.size);
                                        } else if (*item).itemCategory as u32
                                            == AVIF_ITEM_GAIN_MAP as i32
                                                as u32
                                        {
                                            (*(*encoder).data).gainMapSizeBytes = ((*(*encoder).data)
                                                .gainMapSizeBytes)
                                                .wrapping_add((*sample_0).data.size);
                                        }
                                        sampleIndex = sampleIndex.wrapping_add(1);
                                    }
                                } else {
                                    let result___1: avifResult = avifRWStreamWrite(
                                        s,
                                        (*item).metadataPayload.data as *const core::ffi::c_void,
                                        (*item).metadataPayload.size,
                                    ) as avifResult;
                                    if result___1 as u32
                                        != AVIF_RESULT_OK as i32 as u32
                                    {
                                        return result___1;
                                    }
                                }
                            }
                            let mut fixupIndex: u32 = 0 as u32;
                            while fixupIndex < (*item).mdatFixups.count {
                                let mut fixup: *mut avifOffsetFixup = &mut *((*item)
                                    .mdatFixups
                                    .fixup)
                                    .offset(fixupIndex as isize) as *mut avifOffsetFixup;
                                let mut prevOffset: usize = avifRWStreamOffset(s);
                                avifRWStreamSetOffset(s, (*fixup).offset);
                                let result___2: avifResult = avifRWStreamWriteU32(
                                    s,
                                    chunkOffset as u32,
                                ) as avifResult;
                                if result___2 as u32
                                    != AVIF_RESULT_OK as i32 as u32
                                {
                                    return result___2;
                                }
                                avifRWStreamSetOffset(s, prevOffset);
                                fixupIndex = fixupIndex.wrapping_add(1);
                            }
                        }
                    }
                }
            }
            itemIndex = itemIndex.wrapping_add(1);
        }
        itemPasses = itemPasses.wrapping_add(1);
    }
    let mut layeredItemCount: u32 = if (*layeredColorItems).count
        > (*layeredAlphaItems).count
    {
        (*layeredColorItems).count
    } else {
        (*layeredAlphaItems).count
    };
    if layeredItemCount > 0 as u32 {
        let mut hasMoreSample: avifBool = 0;
        let mut layerIndex: u32 = 0 as u32;
        loop {
            hasMoreSample = AVIF_FALSE as avifBool;
            let mut itemIndex_0: u32 = 0 as u32;
            while itemIndex_0 < layeredItemCount {
                let mut samplePass: i32 = 0 as i32;
                while samplePass < 2 as i32 {
                    let mut currentItems: *mut avifEncoderItemReferenceArray = if samplePass
                        == 0 as i32
                    {
                        layeredAlphaItems
                    } else {
                        layeredColorItems
                    };
                    if !(itemIndex_0 >= (*currentItems).count) {
                        let mut item_0: *mut avifEncoderItem = *((*currentItems).ref_0)
                            .offset(itemIndex_0 as isize);
                        if !((*(*item_0).encodeOutput).samples.count <= layerIndex) {
                            if (*(*item_0).encodeOutput).samples.count
                                > layerIndex.wrapping_add(1 as u32)
                            {
                                hasMoreSample = AVIF_TRUE as avifBool;
                            }
                            let mut data: *mut avifRWData = &mut (*((*(*item_0)
                                .encodeOutput)
                                .samples
                                .sample)
                                .offset(layerIndex as isize))
                                .data;
                            let mut chunkOffset_0: usize = avifEncoderFindExistingChunk(
                                s,
                                mdatStartOffset,
                                (*data).data,
                                (*data).size,
                            );
                            if chunkOffset_0 == 0 {
                                chunkOffset_0 = avifRWStreamOffset(s);
                                let result___3: avifResult = avifRWStreamWrite(
                                    s,
                                    (*data).data as *const core::ffi::c_void,
                                    (*data).size,
                                ) as avifResult;
                                if result___3 as u32
                                    != AVIF_RESULT_OK as i32 as u32
                                {
                                    return result___3;
                                }
                                if samplePass == 0 as i32 {
                                    (*encoder).ioStats.alphaOBUSize = ((*encoder)
                                        .ioStats
                                        .alphaOBUSize)
                                        .wrapping_add((*data).size);
                                } else {
                                    (*encoder).ioStats.colorOBUSize = ((*encoder)
                                        .ioStats
                                        .colorOBUSize)
                                        .wrapping_add((*data).size);
                                }
                            }
                            let mut prevOffset_0: usize = avifRWStreamOffset(s);
                            avifRWStreamSetOffset(
                                s,
                                (*((*item_0).mdatFixups.fixup).offset(layerIndex as isize))
                                    .offset,
                            );
                            let result___4: avifResult = avifRWStreamWriteU32(
                                s,
                                chunkOffset_0 as u32,
                            ) as avifResult;
                            if result___4 as u32
                                != AVIF_RESULT_OK as i32 as u32
                            {
                                return result___4;
                            }
                            avifRWStreamSetOffset(s, prevOffset_0);
                        }
                    }
                    samplePass += 1;
                }
                itemIndex_0 = itemIndex_0.wrapping_add(1);
            }
            layerIndex = layerIndex.wrapping_add(1);
            if !(hasMoreSample != 0) {
                break;
            }
        }
        if !(layerIndex <= 4 as u32) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
    }
    let result___5: avifResult = avifRWStreamFinishBox(s, mdat) as avifResult;
    if result___5 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___5;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifWriteAltrGroup(
    mut s: *mut avifRWStream,
    mut groupID: u32,
    mut itemIDs: *const avifEncoderItemIdArray,
) -> avifResult {
    let mut grpl: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteBox(
        s,
        b"grpl\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        &mut grpl,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let mut altr: avifBoxMarker = 0;
    let result___0: avifResult = avifRWStreamWriteFullBox(
        s,
        b"altr\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        0 as i32,
        0 as u32,
        &mut altr,
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamWriteU32(s, groupID) as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    let result___2: avifResult = avifRWStreamWriteU32(s, (*itemIDs).count) as avifResult;
    if result___2 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___2;
    }
    let mut i: u32 = 0 as u32;
    while i < (*itemIDs).count {
        let result___3: avifResult = avifRWStreamWriteU32(
            s,
            *((*itemIDs).itemID).offset(i as isize),
        ) as avifResult;
        if result___3 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___3;
        }
        i = i.wrapping_add(1);
    }
    let result___4: avifResult = avifRWStreamFinishBox(s, altr) as avifResult;
    if result___4 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___4;
    }
    let result___5: avifResult = avifRWStreamFinishBox(s, grpl) as avifResult;
    if result___5 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___5;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifRWStreamWriteProperties(
    dedup: *mut avifItemPropertyDedup,
    s: *mut avifRWStream,
    encoder: *const avifEncoder,
    imageMetadata: *const avifImage,
    altImageMetadata: *const avifImage,
) -> avifResult {
    let mut current_block_335: u64;
    let mut itemIndex: u32 = 0 as u32;
    while itemIndex < (*(*encoder).data).items.count {
        let mut item: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(itemIndex as isize) as *mut avifEncoderItem;
        let isGrid: avifBool = ((*item).gridCols > 0 as u32) as i32;
        let mut hasIpmaToWrite: avifBool = (!((*item).codec).is_null() || isGrid != 0)
            as i32;
        let isToneMappedImage: avifBool = (memcmp(
            ((*item).type_0).as_mut_ptr() as *const core::ffi::c_void,
            b"tmap\0" as *const u8 as *const core::ffi::c_char
                as *const core::ffi::c_void,
            4 as usize,
        ) == 0) as i32;
        if isToneMappedImage != 0 {
            hasIpmaToWrite = AVIF_TRUE as avifBool;
        }
        let isSampleTransformImage: avifBool = (memcmp(
            ((*item).type_0).as_mut_ptr() as *const core::ffi::c_void,
            b"sato\0" as *const u8 as *const core::ffi::c_char
                as *const core::ffi::c_void,
            4 as usize,
        ) == 0) as i32;
        if isSampleTransformImage != 0 {
            hasIpmaToWrite = AVIF_TRUE as avifBool;
        }
        (*item).associations.count = 0 as u32;
        if !(hasIpmaToWrite == 0) {
            if (*item).dimgFromID != 0 && (*item).extraLayerCount == 0 as u32 {
                let mut parentItem: *mut avifEncoderItem = avifEncoderDataFindItemByID(
                    (*encoder).data as *mut avifEncoderData,
                    (*item).dimgFromID,
                );
                if !parentItem.is_null()
                    && memcmp(
                        ((*parentItem).type_0).as_mut_ptr() as *const core::ffi::c_void,
                        b"grid\0" as *const u8 as *const core::ffi::c_char
                            as *const core::ffi::c_void,
                        4 as usize,
                    ) == 0
                {
                    let mut foundPreviousCell: avifBool = AVIF_FALSE;
                    let mut dedupIndex: u32 = 0 as u32;
                    while dedupIndex < itemIndex {
                        let mut dedupItem: *mut avifEncoderItem = &mut *((*(*encoder)
                            .data)
                            .items
                            .item)
                            .offset(dedupIndex as isize) as *mut avifEncoderItem;
                        if (*item).dimgFromID == (*dedupItem).dimgFromID
                            && (*dedupItem).extraLayerCount == 0 as u32
                        {
                            (*item).associations.count = 0 as u32;
                            let mut associationIndex: u32 = 0 as u32;
                            while associationIndex < (*dedupItem).associations.count {
                                let mut association: *mut avifItemPropertyAssociation = avifArrayPush(
                                    &mut (*item).associations
                                        as *mut avifItemPropertyAssociationArray
                                        as *mut core::ffi::c_void,
                                ) as *mut avifItemPropertyAssociation;
                                if association.is_null() {
                                    return AVIF_RESULT_OUT_OF_MEMORY;
                                }
                                *association = *((*dedupItem).associations.association)
                                    .offset(associationIndex as isize);
                                associationIndex = associationIndex.wrapping_add(1);
                            }
                            foundPreviousCell = AVIF_TRUE as avifBool;
                            break;
                        } else {
                            dedupIndex = dedupIndex.wrapping_add(1);
                        }
                    }
                    if foundPreviousCell != 0 {
                        current_block_335 = 0;
                    } else {
                        current_block_335 = 1;
                    }
                } else {
                    current_block_335 = 1;
                }
            } else {
                current_block_335 = 1;
            }
            match current_block_335 {
                0 => {}
                _ => {
                    let mut itemMetadata: *const avifImage = imageMetadata;
                    if isToneMappedImage != 0 {
                        itemMetadata = altImageMetadata;
                    } else if (*item).itemCategory as u32
                        == AVIF_ITEM_GAIN_MAP as i32 as u32
                    {
                        if !(!((*itemMetadata).gainMap).is_null()
                            && !((*(*itemMetadata).gainMap).image).is_null())
                        {
                            return AVIF_RESULT_INTERNAL_ERROR;
                        }
                        itemMetadata = (*(*itemMetadata).gainMap).image;
                    }
                    let mut imageWidth: u32 = (*itemMetadata).width;
                    let mut imageHeight: u32 = (*itemMetadata).height;
                    if isGrid != 0 {
                        imageWidth = (*item).gridWidth;
                        imageHeight = (*item).gridHeight;
                    }
                    avifItemPropertyDedupStart(dedup);
                    let mut ispe: avifBoxMarker = 0;
                    let result__: avifResult = avifRWStreamWriteFullBox(
                        &mut (*dedup).s,
                        b"ispe\0" as *const u8 as *const core::ffi::c_char,
                        0 as usize,
                        0 as i32,
                        0 as u32,
                        &mut ispe,
                    ) as avifResult;
                    if result__ as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result__;
                    }
                    let result___0: avifResult = avifRWStreamWriteU32(
                        &mut (*dedup).s,
                        imageWidth,
                    ) as avifResult;
                    if result___0 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___0;
                    }
                    let result___1: avifResult = avifRWStreamWriteU32(
                        &mut (*dedup).s,
                        imageHeight,
                    ) as avifResult;
                    if result___1 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___1;
                    }
                    let result___2: avifResult = avifRWStreamFinishBox(
                        &mut (*dedup).s,
                        ispe,
                    ) as avifResult;
                    if result___2 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___2;
                    }
                    let result___3: avifResult = avifItemPropertyDedupFinish(
                        dedup,
                        s,
                        &mut (*item).associations,
                        0 as avifBool,
                    ) as avifResult;
                    if result___3 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___3;
                    }
                    let mut hasPixi: avifBool = AVIF_TRUE;
                    if isToneMappedImage != 0
                        && (*(*imageMetadata).gainMap).altDepth == 0 as u32
                        && (*(*imageMetadata).gainMap).altPlaneCount == 0 as u32
                    {
                        hasPixi = AVIF_FALSE as avifBool;
                    }
                    let isAlpha: avifBool = avifIsAlpha((*item).itemCategory)
                        as avifBool;
                    let mut depth: u8 = (*itemMetadata).depth as u8;
                    if (*encoder).sampleTransformRecipe as u32
                        == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B
                            as i32 as u32
                        || (*encoder).sampleTransformRecipe as u32
                            == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B
                                as i32 as u32
                        || (*encoder).sampleTransformRecipe as u32
                            == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B
                                as i32 as u32
                    {
                        if (*item).itemCategory as u32
                            == AVIF_ITEM_SAMPLE_TRANSFORM as i32
                                as u32
                        {
                            if !(depth as i32 == 16 as i32) {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                        } else if (*encoder).sampleTransformRecipe as u32
                            == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B
                                as i32 as u32
                        {
                            depth = 8 as u8;
                        } else if (*item).itemCategory as u32
                            == AVIF_ITEM_COLOR as i32 as u32
                            || (*item).itemCategory as u32
                                == AVIF_ITEM_ALPHA as i32 as u32
                        {
                            depth = 12 as u8;
                        } else {
                            if !((*item).itemCategory as u32
                                == AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR
                                    as i32 as u32
                                || (*item).itemCategory as u32
                                    == AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA
                                        as i32 as u32)
                            {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            depth = 8 as u8;
                        }
                    } else if !((*encoder).sampleTransformRecipe as u32
                        == AVIF_SAMPLE_TRANSFORM_NONE as i32
                            as u32)
                    {
                        return AVIF_RESULT_NOT_IMPLEMENTED
                    }
                    if hasPixi != 0 {
                        avifItemPropertyDedupStart(dedup);
                        let mut channelCount: u8 = (if isAlpha != 0
                            || (*itemMetadata).yuvFormat as u32
                                == AVIF_PIXEL_FORMAT_YUV400 as i32
                                    as u32
                        {
                            1 as i32
                        } else {
                            3 as i32
                        }) as u8;
                        let mut pixi: avifBoxMarker = 0;
                        let mut flags: u32 = 0 as u32;
                        let result___4: avifResult = avifRWStreamWriteFullBox(
                            &mut (*dedup).s,
                            b"pixi\0" as *const u8 as *const core::ffi::c_char,
                            0 as usize,
                            0 as i32,
                            flags,
                            &mut pixi,
                        ) as avifResult;
                        if result___4 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___4;
                        }
                        let result___5: avifResult = avifRWStreamWriteU8(
                            &mut (*dedup).s,
                            channelCount,
                        ) as avifResult;
                        if result___5 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___5;
                        }
                        let mut chan: u8 = 0 as u8;
                        while (chan as i32)
                            < channelCount as i32
                        {
                            let result___6: avifResult = avifRWStreamWriteU8(
                                &mut (*dedup).s,
                                depth,
                            ) as avifResult;
                            if result___6 as u32
                                != AVIF_RESULT_OK as i32 as u32
                            {
                                return result___6;
                            }
                            chan = chan.wrapping_add(1);
                        }
                        let result___7: avifResult = avifRWStreamFinishBox(
                            &mut (*dedup).s,
                            pixi,
                        ) as avifResult;
                        if result___7 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___7;
                        }
                        let result___8: avifResult = avifItemPropertyDedupFinish(
                            dedup,
                            s,
                            &mut (*item).associations,
                            0 as avifBool,
                        ) as avifResult;
                        if result___8 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___8;
                        }
                    }
                    if !((*item).codec).is_null() {
                        avifItemPropertyDedupStart(dedup);
                        let result___9: avifResult = writeConfigBox(
                            &mut (*dedup).s,
                            &mut (*item).av1C,
                            (*(*encoder).data).configPropName,
                        ) as avifResult;
                        if result___9 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___9;
                        }
                        let result___10: avifResult = avifItemPropertyDedupFinish(
                            dedup,
                            s,
                            &mut (*item).associations,
                            1 as avifBool,
                        ) as avifResult;
                        if result___10 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___10;
                        }
                    }
                    if isAlpha != 0 {
                        avifItemPropertyDedupStart(dedup);
                        let mut auxC: avifBoxMarker = 0;
                        let result___11: avifResult = avifRWStreamWriteFullBox(
                            &mut (*dedup).s,
                            b"auxC\0" as *const u8 as *const core::ffi::c_char,
                            0 as usize,
                            0 as i32,
                            0 as u32,
                            &mut auxC,
                        ) as avifResult;
                        if result___11 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___11;
                        }
                        let result___12: avifResult = avifRWStreamWriteChars(
                            &mut (*dedup).s,
                            core::ptr::addr_of!(alphaURN).cast::<core::ffi::c_char>(),
                            alphaURNSize,
                        ) as avifResult;
                        if result___12 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___12;
                        }
                        let result___13: avifResult = avifRWStreamFinishBox(
                            &mut (*dedup).s,
                            auxC,
                        ) as avifResult;
                        if result___13 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___13;
                        }
                        let result___14: avifResult = avifItemPropertyDedupFinish(
                            dedup,
                            s,
                            &mut (*item).associations,
                            0 as avifBool,
                        ) as avifResult;
                        if result___14 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___14;
                        }
                    } else if (*item).itemCategory as u32
                        == AVIF_ITEM_COLOR as i32 as u32
                    {
                        let result___15: avifResult = avifEncoderWriteColorProperties(
                            s,
                            itemMetadata,
                            &mut (*item).associations,
                            dedup,
                        ) as avifResult;
                        if result___15 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___15;
                        }
                        let result___16: avifResult = avifEncoderWriteHDRProperties(
                            &mut (*dedup).s,
                            s,
                            itemMetadata,
                            &mut (*item).associations,
                            dedup,
                        ) as avifResult;
                        if result___16 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___16;
                        }
                    } else if (*item).itemCategory as u32
                        == AVIF_ITEM_GAIN_MAP as i32 as u32
                    {
                        let result___17: avifResult = avifEncoderWriteNclxProperty(
                            &mut (*dedup).s,
                            s,
                            itemMetadata,
                            &mut (*item).associations,
                            dedup,
                        ) as avifResult;
                        if result___17 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___17;
                        }
                        let result___18: avifResult = avifEncoderWritePaspProperty(
                            &mut (*dedup).s,
                            s,
                            imageMetadata,
                            &mut (*item).associations,
                            dedup,
                        ) as avifResult;
                        if result___18 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___18;
                        }
                    }
                    if (*item).extraLayerCount > 0 as u32 {
                        avifItemPropertyDedupStart(dedup);
                        let mut a1lx: avifBoxMarker = 0;
                        let result___19: avifResult = avifRWStreamWriteBox(
                            &mut (*dedup).s,
                            b"a1lx\0" as *const u8 as *const core::ffi::c_char,
                            0 as usize,
                            &mut a1lx,
                        ) as avifResult;
                        if result___19 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___19;
                        }
                        let mut layerSize: [u32; 3] = [
                            0 as i32 as u32,
                            0,
                            0,
                        ];
                        let mut largeSize: avifBool = AVIF_FALSE;
                        let mut validLayer: u32 = 0 as u32;
                        while validLayer < (*item).extraLayerCount {
                            let mut size: u32 = (*((*(*item).encodeOutput)
                                .samples
                                .sample)
                                .offset(validLayer as isize))
                                .data
                                .size as u32;
                            layerSize[validLayer as usize] = size;
                            if size > 0xffff as u32 {
                                largeSize = AVIF_TRUE as avifBool;
                            }
                            validLayer = validLayer.wrapping_add(1);
                        }
                        let result___20: avifResult = avifRWStreamWriteBits(
                            &mut (*dedup).s,
                            0 as u32,
                            7 as usize,
                        ) as avifResult;
                        if result___20 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___20;
                        }
                        let result___21: avifResult = avifRWStreamWriteBits(
                            &mut (*dedup).s,
                            (if largeSize != 0 {
                                1 as i32
                            } else {
                                0 as i32
                            }) as u32,
                            1 as usize,
                        ) as avifResult;
                        if result___21 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___21;
                        }
                        let mut layer: u32 = 0 as u32;
                        while layer
                            < (AVIF_MAX_AV1_LAYER_COUNT - 1 as i32)
                                as u32
                        {
                            if largeSize != 0 {
                                let result___22: avifResult = avifRWStreamWriteU32(
                                    &mut (*dedup).s,
                                    layerSize[layer as usize],
                                ) as avifResult;
                                if result___22 as u32
                                    != AVIF_RESULT_OK as i32 as u32
                                {
                                    return result___22;
                                }
                            } else {
                                let result___23: avifResult = avifRWStreamWriteU16(
                                    &mut (*dedup).s,
                                    layerSize[layer as usize] as u16,
                                ) as avifResult;
                                if result___23 as u32
                                    != AVIF_RESULT_OK as i32 as u32
                                {
                                    return result___23;
                                }
                            }
                            layer = layer.wrapping_add(1);
                        }
                        let result___24: avifResult = avifRWStreamFinishBox(
                            &mut (*dedup).s,
                            a1lx,
                        ) as avifResult;
                        if result___24 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___24;
                        }
                        let result___25: avifResult = avifItemPropertyDedupFinish(
                            dedup,
                            s,
                            &mut (*item).associations,
                            0 as avifBool,
                        ) as avifResult;
                        if result___25 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___25;
                        }
                    }
                    let mut i: usize = 0 as usize;
                    while i < (*itemMetadata).numProperties {
                        avifItemPropertyDedupStart(dedup);
                        let mut prop: *const avifImageItemProperty = &mut *((*itemMetadata)
                            .properties)
                            .offset(i as isize) as *mut avifImageItemProperty;
                        let mut propMarker: avifBoxMarker = 0;
                        let result___26: avifResult = avifRWStreamWriteBox(
                            &mut (*dedup).s,
                            ((*prop).boxtype).as_ptr() as *const core::ffi::c_char,
                            0 as usize,
                            &mut propMarker,
                        ) as avifResult;
                        if result___26 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___26;
                        }
                        if memcmp(
                            ((*prop).boxtype).as_ptr() as *const core::ffi::c_void,
                            b"uuid\0" as *const u8 as *const core::ffi::c_char
                                as *const core::ffi::c_void,
                            4 as usize,
                        ) == 0 as i32
                        {
                            let result___27: avifResult = avifRWStreamWrite(
                                &mut (*dedup).s,
                                ((*prop).usertype).as_ptr() as *const core::ffi::c_void,
                                16 as usize,
                            ) as avifResult;
                            if result___27 as u32
                                != AVIF_RESULT_OK as i32 as u32
                            {
                                return result___27;
                            }
                        }
                        let result___28: avifResult = avifRWStreamWrite(
                            &mut (*dedup).s,
                            (*prop).boxPayload.data as *const core::ffi::c_void,
                            (*prop).boxPayload.size,
                        ) as avifResult;
                        if result___28 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___28;
                        }
                        let result___29: avifResult = avifRWStreamFinishBox(
                            &mut (*dedup).s,
                            propMarker,
                        ) as avifResult;
                        if result___29 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___29;
                        }
                        let result___30: avifResult = avifItemPropertyDedupFinish(
                            dedup,
                            s,
                            &mut (*item).associations,
                            0 as avifBool,
                        ) as avifResult;
                        if result___30 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___30;
                        }
                        i = i.wrapping_add(1);
                    }
                    if (*item).itemCategory as u32
                        == AVIF_ITEM_COLOR as i32 as u32
                    {
                        let result___31: avifResult = avifEncoderWriteTransformativeProperties(
                            &mut (*dedup).s,
                            s,
                            itemMetadata,
                            &mut (*item).associations,
                            dedup,
                        ) as avifResult;
                        if result___31 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___31;
                        }
                    } else if (*item).itemCategory as u32
                        == AVIF_ITEM_ALPHA as i32 as u32
                    {
                        let result___32: avifResult = avifEncoderWriteTransformativeProperties(
                            &mut (*dedup).s,
                            s,
                            itemMetadata,
                            &mut (*item).associations,
                            dedup,
                        ) as avifResult;
                        if result___32 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___32;
                        }
                    } else if (*item).itemCategory as u32
                        == AVIF_ITEM_GAIN_MAP as i32 as u32
                    {
                        if (*imageMetadata).transformFlags
                            & AVIF_TRANSFORM_CLAP as i32
                                as avifTransformFlags != 0
                        {
                            if !((*imageMetadata).width != (*itemMetadata).width
                                || (*imageMetadata).height != (*itemMetadata).height)
                            {
                                return AVIF_RESULT_NOT_IMPLEMENTED;
                            }
                        }
                        if !((*itemMetadata).transformFlags
                            == AVIF_TRANSFORM_NONE as i32
                                as avifTransformFlags)
                        {
                            return AVIF_RESULT_ENCODE_GAIN_MAP_FAILED;
                        }
                        let result___33: avifResult = avifEncoderWriteTransformativeProperties(
                            &mut (*dedup).s,
                            s,
                            imageMetadata,
                            &mut (*item).associations,
                            dedup,
                        ) as avifResult;
                        if result___33 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___33;
                        }
                    }
                }
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderFinish")]
pub unsafe extern "C" fn avifEncoderFinish(
    mut encoder: *mut avifEncoder,
    mut output: *mut avifRWData,
) -> avifResult {
    avifDiagnosticsClearError(&mut (*encoder).diag);
    if (*(*encoder).data).items.count == 0 as u32 {
        return AVIF_RESULT_NO_CONTENT;
    }
    let codecType: avifCodecType = avifEncoderGetCodecType(encoder) as avifCodecType;
    if codecType as u32
        == AVIF_CODEC_TYPE_UNKNOWN as i32 as u32
    {
        return AVIF_RESULT_NO_CODEC_AVAILABLE;
    }
    let mut itemIndex: u32 = 0 as u32;
    while itemIndex < (*(*encoder).data).items.count {
        let mut item: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(itemIndex as isize) as *mut avifEncoderItem;
        if !((*item).codec).is_null() {
            if ((*(*item).codec).encodeFinish)
                .expect(
                    "non-null function pointer",
                )((*item).codec as *mut avifCodec, (*item).encodeOutput) == 0
            {
                return avifGetErrorForItemCategory((*item).itemCategory);
            }
            if (*(*item).encodeOutput).samples.count != (*(*encoder).data).frames.count {
                return avifGetErrorForItemCategory((*item).itemCategory);
            }
            if (*item).extraLayerCount > 0 as u32
                && (*(*item).encodeOutput).samples.count
                    != ((*item).extraLayerCount).wrapping_add(1 as u32)
            {
                avifDiagnosticsPrintf(
                    &mut (*encoder).diag as *mut avifDiagnostics,
                    b"Expected %u frames given to avifEncoderAddImage() to encode this layered image according to extraLayerCount, but got %u frames.\0"
                        as *const u8 as *const core::ffi::c_char,
                    ((*item).extraLayerCount).wrapping_add(1 as u32),
                    (*(*item).encodeOutput).samples.count,
                );
                return AVIF_RESULT_INVALID_ARGUMENT;
            }
        }
        itemIndex = itemIndex.wrapping_add(1);
    }
    let mut itemIndex_0: u32 = 0 as u32;
    while itemIndex_0 < (*(*encoder).data).items.count {
        let mut item_0: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(itemIndex_0 as isize) as *mut avifEncoderItem;
        if (*(*item_0).encodeOutput).samples.count > 0 as u32 {
            let mut firstSample: *const avifEncodeSample = &mut *((*(*item_0)
                .encodeOutput)
                .samples
                .sample)
                .offset(0 as i32 as isize) as *mut avifEncodeSample;
            let mut sequenceHeader: avifSequenceHeader = avifSequenceHeader {
                reduced_still_picture_header: 0,
                maxWidth: 0,
                maxHeight: 0,
                bitDepth: 0,
                yuvFormat: AVIF_PIXEL_FORMAT_NONE,
                chromaSamplePosition: AVIF_CHROMA_SAMPLE_POSITION_UNKNOWN,
                colorPrimaries: 0,
                transferCharacteristics: 0,
                matrixCoefficients: 0,
                range: AVIF_RANGE_LIMITED,
                av1C: avifCodecConfigurationBox {
                    seqProfile: 0,
                    seqLevelIdx0: 0,
                    seqTier0: 0,
                    highBitdepth: 0,
                    twelveBit: 0,
                    monochrome: 0,
                    chromaSubsamplingX: 0,
                    chromaSubsamplingY: 0,
                    chromaSamplePosition: 0,
                },
            };
            if avifSequenceHeaderParse(
                &mut sequenceHeader,
                &(*firstSample).data as *const avifRWData as *const avifROData,
                codecType,
            ) == 0
            {
                return avifGetErrorForItemCategory((*item_0).itemCategory);
            }
            (*item_0).av1C = sequenceHeader.av1C;
        }
        itemIndex_0 = itemIndex_0.wrapping_add(1);
    }
    let mut imageMetadata: *const avifImage = (*(*encoder).data).imageMetadata;
    let mut now: u64 = crate::platform::current_time();
    let mut modificationTime: u64 = if (*encoder).modificationTime != 0 as u64
    {
        (*encoder).modificationTime
    } else {
        now
    };
    let mut creationTime: u64 = if (*encoder).creationTime != 0 as u64 {
        (*encoder).creationTime
    } else {
        modificationTime
    };
    creationTime = creationTime.wrapping_add(2082844800 as u64);
    modificationTime = modificationTime.wrapping_add(2082844800 as u64);
    let mut s: avifRWStream = avifRWStream {
        raw: 0 as *mut avifRWData,
        offset: 0,
        numUsedBitsInPartialByte: 0,
    };
    avifRWStreamStart(&mut s, output);
    let isSequence: avifBool = ((*encoder).extraLayerCount == 0 as u32
        && (*(*encoder).data).frames.count > 1 as u32) as i32;
    let mut majorBrand: *const core::ffi::c_char = b"avif\0" as *const u8
        as *const core::ffi::c_char;
    if isSequence != 0 {
        majorBrand = b"avis\0" as *const u8 as *const core::ffi::c_char;
    }
    let mut minorVersion: u32 = 0 as u32;
    let mut useAvioBrand: avifBool = 0;
    if isSequence != 0 {
        useAvioBrand = AVIF_FALSE as avifBool;
        let mut itemIndex_1: u32 = 0 as u32;
        while itemIndex_1 < (*(*encoder).data).items.count {
            let mut item_1: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
                .offset(itemIndex_1 as isize) as *mut avifEncoderItem;
            if !((*(*item_1).encodeOutput).samples.count == 0 as u32) {
                let mut onlySyncSamples: avifBool = AVIF_TRUE;
                let mut sampleIndex: u32 = 0 as u32;
                while sampleIndex < (*(*item_1).encodeOutput).samples.count {
                    if (*((*(*item_1).encodeOutput).samples.sample)
                        .offset(sampleIndex as isize))
                        .sync == 0
                    {
                        onlySyncSamples = AVIF_FALSE as avifBool;
                        break;
                    } else {
                        sampleIndex = sampleIndex.wrapping_add(1);
                    }
                }
                if onlySyncSamples != 0 {
                    useAvioBrand = AVIF_TRUE as avifBool;
                    break;
                }
            }
            itemIndex_1 = itemIndex_1.wrapping_add(1);
        }
    } else {
        useAvioBrand = AVIF_FALSE as avifBool;
    }
    let mut ftyp: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteBox(
        &mut s,
        b"ftyp\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        &mut ftyp,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteChars(&mut s, majorBrand, 4 as usize)
        as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamWriteU32(&mut s, minorVersion)
        as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    let result___2: avifResult = avifRWStreamWriteChars(
        &mut s,
        b"avif\0" as *const u8 as *const core::ffi::c_char,
        4 as usize,
    ) as avifResult;
    if result___2 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___2;
    }
    if useAvioBrand != 0 {
        let result___3: avifResult = avifRWStreamWriteChars(
            &mut s,
            b"avio\0" as *const u8 as *const core::ffi::c_char,
            4 as usize,
        ) as avifResult;
        if result___3 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___3;
        }
    }
    if isSequence != 0 {
        let result___4: avifResult = avifRWStreamWriteChars(
            &mut s,
            b"avis\0" as *const u8 as *const core::ffi::c_char,
            4 as usize,
        ) as avifResult;
        if result___4 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___4;
        }
        let result___5: avifResult = avifRWStreamWriteChars(
            &mut s,
            b"msf1\0" as *const u8 as *const core::ffi::c_char,
            4 as usize,
        ) as avifResult;
        if result___5 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___5;
        }
        let result___6: avifResult = avifRWStreamWriteChars(
            &mut s,
            b"iso8\0" as *const u8 as *const core::ffi::c_char,
            4 as usize,
        ) as avifResult;
        if result___6 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___6;
        }
    }
    let result___7: avifResult = avifRWStreamWriteChars(
        &mut s,
        b"mif1\0" as *const u8 as *const core::ffi::c_char,
        4 as usize,
    ) as avifResult;
    if result___7 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___7;
    }
    let result___8: avifResult = avifRWStreamWriteChars(
        &mut s,
        b"miaf\0" as *const u8 as *const core::ffi::c_char,
        4 as usize,
    ) as avifResult;
    if result___8 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___8;
    }
    if (*imageMetadata).depth == 8 as u32
        || (*imageMetadata).depth == 10 as u32
    {
        if (*imageMetadata).yuvFormat as u32
            == AVIF_PIXEL_FORMAT_YUV420 as i32 as u32
        {
            let result___9: avifResult = avifRWStreamWriteChars(
                &mut s,
                b"MA1B\0" as *const u8 as *const core::ffi::c_char,
                4 as usize,
            ) as avifResult;
            if result___9 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___9;
            }
        } else if (*imageMetadata).yuvFormat as u32
            == AVIF_PIXEL_FORMAT_YUV444 as i32 as u32
        {
            let result___10: avifResult = avifRWStreamWriteChars(
                &mut s,
                b"MA1A\0" as *const u8 as *const core::ffi::c_char,
                4 as usize,
            ) as avifResult;
            if result___10 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___10;
            }
        }
    }
    let mut itemIndex_2: u32 = 0 as u32;
    while itemIndex_2 < (*(*encoder).data).items.count {
        if memcmp(
            ((*((*(*encoder).data).items.item).offset(itemIndex_2 as isize)).type_0)
                .as_mut_ptr() as *const core::ffi::c_void,
            b"tmap\0" as *const u8 as *const core::ffi::c_char
                as *const core::ffi::c_void,
            4 as usize,
        ) == 0
        {
            let result___11: avifResult = avifRWStreamWriteChars(
                &mut s,
                b"tmap\0" as *const u8 as *const core::ffi::c_char,
                4 as usize,
            ) as avifResult;
            if result___11 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___11;
            }
            break;
        } else {
            itemIndex_2 = itemIndex_2.wrapping_add(1);
        }
    }
    let result___12: avifResult = avifRWStreamFinishBox(&mut s, ftyp) as avifResult;
    if result___12 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___12;
    }
    let mut meta: avifBoxMarker = 0;
    let result___13: avifResult = avifRWStreamWriteFullBox(
        &mut s,
        b"meta\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        0 as i32,
        0 as u32,
        &mut meta,
    ) as avifResult;
    if result___13 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___13;
    }
    let result___14: avifResult = avifRWStreamWriteHandlerBox(
        &mut s,
        b"pict\0" as *const u8 as *const core::ffi::c_char,
    ) as avifResult;
    if result___14 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___14;
    }
    let largeItemIDs: avifBool = ((*(*encoder).data).lastItemID > UINT16_MAX as u32
        || (*(*encoder).data).items.count > UINT16_MAX as u32) as i32;
    if (*(*encoder).data).primaryItemID != 0 as u32 {
        if largeItemIDs != 0 {
            let result___15: avifResult = avifRWStreamWriteFullBox(
                &mut s,
                b"pitm\0" as *const u8 as *const core::ffi::c_char,
                ::core::mem::size_of::<u32>() as usize,
                1 as i32,
                0 as u32,
                0 as *mut avifBoxMarker,
            ) as avifResult;
            if result___15 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___15;
            }
            let result___16: avifResult = avifRWStreamWriteU32(
                &mut s,
                (*(*encoder).data).primaryItemID,
            ) as avifResult;
            if result___16 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___16;
            }
        } else {
            let result___17: avifResult = avifRWStreamWriteFullBox(
                &mut s,
                b"pitm\0" as *const u8 as *const core::ffi::c_char,
                ::core::mem::size_of::<u16>() as usize,
                0 as i32,
                0 as u32,
                0 as *mut avifBoxMarker,
            ) as avifResult;
            if result___17 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___17;
            }
            let result___18: avifResult = avifRWStreamWriteU16(
                &mut s,
                (*(*encoder).data).primaryItemID as u16,
            ) as avifResult;
            if result___18 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___18;
            }
        }
    }
    let mut iloc: avifBoxMarker = 0;
    let result___19: avifResult = avifRWStreamWriteFullBox(
        &mut s,
        b"iloc\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        if largeItemIDs != 0 { 2 as i32 } else { 0 as i32 },
        0 as u32,
        &mut iloc,
    ) as avifResult;
    if result___19 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___19;
    }
    let result___20: avifResult = avifRWStreamWriteBits(
        &mut s,
        4 as u32,
        4 as usize,
    ) as avifResult;
    if result___20 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___20;
    }
    let result___21: avifResult = avifRWStreamWriteBits(
        &mut s,
        4 as u32,
        4 as usize,
    ) as avifResult;
    if result___21 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___21;
    }
    let result___22: avifResult = avifRWStreamWriteBits(
        &mut s,
        0 as u32,
        4 as usize,
    ) as avifResult;
    if result___22 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___22;
    }
    let result___23: avifResult = avifRWStreamWriteBits(
        &mut s,
        0 as u32,
        4 as usize,
    ) as avifResult;
    if result___23 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___23;
    }
    if largeItemIDs != 0 {
        let result___24: avifResult = avifRWStreamWriteU32(
            &mut s,
            (*(*encoder).data).items.count,
        ) as avifResult;
        if result___24 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___24;
        }
    } else {
        let result___25: avifResult = avifRWStreamWriteU16(
            &mut s,
            (*(*encoder).data).items.count as u16,
        ) as avifResult;
        if result___25 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___25;
        }
    }
    let mut itemIndex_3: u32 = 0 as u32;
    while itemIndex_3 < (*(*encoder).data).items.count {
        let mut item_2: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(itemIndex_3 as isize) as *mut avifEncoderItem;
        if largeItemIDs != 0 {
            let result___26: avifResult = avifRWStreamWriteU32(&mut s, (*item_2).id)
                as avifResult;
            if result___26 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___26;
            }
            let result___27: avifResult = avifRWStreamWriteBits(
                &mut s,
                0 as u32,
                12 as usize,
            ) as avifResult;
            if result___27 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___27;
            }
            let result___28: avifResult = avifRWStreamWriteBits(
                &mut s,
                0 as u32,
                4 as usize,
            ) as avifResult;
            if result___28 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___28;
            }
        } else {
            let result___29: avifResult = avifRWStreamWriteU16(
                &mut s,
                (*item_2).id as u16,
            ) as avifResult;
            if result___29 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___29;
            }
        }
        let result___30: avifResult = avifRWStreamWriteU16(&mut s, 0 as u16)
            as avifResult;
        if result___30 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___30;
        }
        if (*item_2).extraLayerCount > 0 as u32 {
            let mut layerCount: u32 = ((*item_2).extraLayerCount)
                .wrapping_add(1 as u32);
            let result___31: avifResult = avifRWStreamWriteU16(
                &mut s,
                layerCount as u16,
            ) as avifResult;
            if result___31 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___31;
            }
            let mut i: u32 = 0 as u32;
            while i < layerCount {
                let result___32: avifResult = avifEncoderItemAddMdatFixup(item_2, &mut s)
                    as avifResult;
                if result___32 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___32;
                }
                let result___33: avifResult = avifRWStreamWriteU32(&mut s, 0 as u32)
                    as avifResult;
                if result___33 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___33;
                }
                let result___34: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    (*((*(*item_2).encodeOutput).samples.sample).offset(i as isize))
                        .data
                        .size as u32,
                ) as avifResult;
                if result___34 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___34;
                }
                i = i.wrapping_add(1);
            }
        } else {
            let mut contentSize: u32 = (*item_2).metadataPayload.size as u32;
            if (*(*item_2).encodeOutput).samples.count > 0 as u32 {
                contentSize = (*((*(*item_2).encodeOutput).samples.sample)
                    .offset(0 as i32 as isize))
                    .data
                    .size as u32;
            }
            let result___35: avifResult = avifRWStreamWriteU16(&mut s, 1 as u16)
                as avifResult;
            if result___35 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___35;
            }
            let result___36: avifResult = avifEncoderItemAddMdatFixup(item_2, &mut s)
                as avifResult;
            if result___36 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___36;
            }
            let result___37: avifResult = avifRWStreamWriteU32(&mut s, 0 as u32)
                as avifResult;
            if result___37 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___37;
            }
            let result___38: avifResult = avifRWStreamWriteU32(&mut s, contentSize)
                as avifResult;
            if result___38 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___38;
            }
        }
        itemIndex_3 = itemIndex_3.wrapping_add(1);
    }
    let result___39: avifResult = avifRWStreamFinishBox(&mut s, iloc) as avifResult;
    if result___39 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___39;
    }
    let mut iinf: avifBoxMarker = 0;
    let result___40: avifResult = avifRWStreamWriteFullBox(
        &mut s,
        b"iinf\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        if largeItemIDs != 0 { 1 as i32 } else { 0 as i32 },
        0 as u32,
        &mut iinf,
    ) as avifResult;
    if result___40 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___40;
    }
    if largeItemIDs != 0 {
        let result___41: avifResult = avifRWStreamWriteU32(
            &mut s,
            (*(*encoder).data).items.count,
        ) as avifResult;
        if result___41 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___41;
        }
    } else {
        let result___42: avifResult = avifRWStreamWriteU16(
            &mut s,
            (*(*encoder).data).items.count as u16,
        ) as avifResult;
        if result___42 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___42;
        }
    }
    let mut itemIndex_4: u32 = 0 as u32;
    while itemIndex_4 < (*(*encoder).data).items.count {
        let mut item_3: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(itemIndex_4 as isize) as *mut avifEncoderItem;
        let mut flags: u32 = (if (*item_3).hiddenImage != 0 {
            1 as i32
        } else {
            0 as i32
        }) as u32;
        let mut infe: avifBoxMarker = 0;
        let result___43: avifResult = avifRWStreamWriteFullBox(
            &mut s,
            b"infe\0" as *const u8 as *const core::ffi::c_char,
            0 as usize,
            if largeItemIDs != 0 {
                3 as i32
            } else {
                2 as i32
            },
            flags,
            &mut infe,
        ) as avifResult;
        if result___43 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___43;
        }
        if largeItemIDs != 0 {
            let result___44: avifResult = avifRWStreamWriteU32(&mut s, (*item_3).id)
                as avifResult;
            if result___44 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___44;
            }
        } else {
            let result___45: avifResult = avifRWStreamWriteU16(
                &mut s,
                (*item_3).id as u16,
            ) as avifResult;
            if result___45 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___45;
            }
        }
        let result___46: avifResult = avifRWStreamWriteU16(&mut s, 0 as u16)
            as avifResult;
        if result___46 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___46;
        }
        let result___47: avifResult = avifRWStreamWrite(
            &mut s,
            ((*item_3).type_0).as_mut_ptr() as *const core::ffi::c_void,
            4 as usize,
        ) as avifResult;
        if result___47 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___47;
        }
        let result___48: avifResult = avifRWStreamWriteChars(
            &mut s,
            (*item_3).infeName,
            (*item_3).infeNameSize,
        ) as avifResult;
        if result___48 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___48;
        }
        if memcmp(
            ((*item_3).type_0).as_mut_ptr() as *const core::ffi::c_void,
            b"mime\0" as *const u8 as *const core::ffi::c_char
                as *const core::ffi::c_void,
            4 as usize,
        ) == 0
        {
            let result___49: avifResult = avifRWStreamWriteChars(
                &mut s,
                (*item_3).infeContentType,
                (*item_3).infeContentTypeSize,
            ) as avifResult;
            if result___49 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___49;
            }
        } else if memcmp(
            ((*item_3).type_0).as_mut_ptr() as *const core::ffi::c_void,
            b"uri \0" as *const u8 as *const core::ffi::c_char
                as *const core::ffi::c_void,
            4 as usize,
        ) == 0
        {
            return AVIF_RESULT_NOT_IMPLEMENTED
        }
        let result___50: avifResult = avifRWStreamFinishBox(&mut s, infe) as avifResult;
        if result___50 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___50;
        }
        itemIndex_4 = itemIndex_4.wrapping_add(1);
    }
    let result___51: avifResult = avifRWStreamFinishBox(&mut s, iinf) as avifResult;
    if result___51 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___51;
    }
    let mut iref: avifBoxMarker = 0 as avifBoxMarker;
    let mut itemIndex_5: u32 = 0 as u32;
    while itemIndex_5 < (*(*encoder).data).items.count {
        let mut item_4: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(itemIndex_5 as isize) as *mut avifEncoderItem;
        let mut dimgCount: u16 = 0 as u16;
        let mut dimgIndex: u32 = 0 as u32;
        while dimgIndex < (*(*encoder).data).items.count {
            let mut dimgItem: *mut avifEncoderItem = &mut *((*(*encoder).data)
                .items
                .item)
                .offset(dimgIndex as isize) as *mut avifEncoderItem;
            if (*dimgItem).dimgFromID == (*item_4).id {
                dimgCount = dimgCount.wrapping_add(1);
            }
            dimgIndex = dimgIndex.wrapping_add(1);
        }
        if dimgCount as i32 > 0 as i32 {
            if iref == 0 {
                let result___52: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"iref\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    if largeItemIDs != 0 {
                        1 as i32
                    } else {
                        0 as i32
                    },
                    0 as u32,
                    &mut iref,
                ) as avifResult;
                if result___52 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___52;
                }
            }
            let mut refType: avifBoxMarker = 0;
            let result___53: avifResult = avifRWStreamWriteBox(
                &mut s,
                b"dimg\0" as *const u8 as *const core::ffi::c_char,
                0 as usize,
                &mut refType,
            ) as avifResult;
            if result___53 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___53;
            }
            if largeItemIDs != 0 {
                let result___54: avifResult = avifRWStreamWriteU32(&mut s, (*item_4).id)
                    as avifResult;
                if result___54 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___54;
                }
            } else {
                let result___55: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    (*item_4).id as u16,
                ) as avifResult;
                if result___55 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___55;
                }
            }
            let result___56: avifResult = avifRWStreamWriteU16(&mut s, dimgCount)
                as avifResult;
            if result___56 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___56;
            }
            let mut dimgIndex_0: u32 = 0 as u32;
            while dimgIndex_0 < (*(*encoder).data).items.count {
                let mut dimgItem_0: *mut avifEncoderItem = &mut *((*(*encoder).data)
                    .items
                    .item)
                    .offset(dimgIndex_0 as isize) as *mut avifEncoderItem;
                if (*dimgItem_0).dimgFromID == (*item_4).id {
                    if largeItemIDs != 0 {
                        let result___57: avifResult = avifRWStreamWriteU32(
                            &mut s,
                            (*dimgItem_0).id,
                        ) as avifResult;
                        if result___57 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___57;
                        }
                    } else {
                        let result___58: avifResult = avifRWStreamWriteU16(
                            &mut s,
                            (*dimgItem_0).id as u16,
                        ) as avifResult;
                        if result___58 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            return result___58;
                        }
                    }
                }
                dimgIndex_0 = dimgIndex_0.wrapping_add(1);
            }
            let result___59: avifResult = avifRWStreamFinishBox(&mut s, refType)
                as avifResult;
            if result___59 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___59;
            }
        }
        if (*item_4).irefToID != 0 as u32 {
            if iref == 0 {
                let result___60: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"iref\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    if largeItemIDs != 0 {
                        1 as i32
                    } else {
                        0 as i32
                    },
                    0 as u32,
                    &mut iref,
                ) as avifResult;
                if result___60 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___60;
                }
            }
            let mut refType_0: avifBoxMarker = 0;
            let result___61: avifResult = avifRWStreamWriteBox(
                &mut s,
                (*item_4).irefType,
                0 as usize,
                &mut refType_0,
            ) as avifResult;
            if result___61 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___61;
            }
            if largeItemIDs != 0 {
                let result___62: avifResult = avifRWStreamWriteU32(&mut s, (*item_4).id)
                    as avifResult;
                if result___62 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___62;
                }
                let result___63: avifResult = avifRWStreamWriteU16(&mut s, 1 as u16)
                    as avifResult;
                if result___63 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___63;
                }
                let result___64: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    (*item_4).irefToID,
                ) as avifResult;
                if result___64 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___64;
                }
            } else {
                let result___65: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    (*item_4).id as u16,
                ) as avifResult;
                if result___65 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___65;
                }
                let result___66: avifResult = avifRWStreamWriteU16(&mut s, 1 as u16)
                    as avifResult;
                if result___66 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___66;
                }
                let result___67: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    (*item_4).irefToID as u16,
                ) as avifResult;
                if result___67 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___67;
                }
            }
            let result___68: avifResult = avifRWStreamFinishBox(&mut s, refType_0)
                as avifResult;
            if result___68 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___68;
            }
        }
        itemIndex_5 = itemIndex_5.wrapping_add(1);
    }
    if iref != 0 {
        let result___69: avifResult = avifRWStreamFinishBox(&mut s, iref) as avifResult;
        if result___69 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___69;
        }
    }
    let mut iprp: avifBoxMarker = 0;
    let result___70: avifResult = avifRWStreamWriteBox(
        &mut s,
        b"iprp\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        &mut iprp,
    ) as avifResult;
    if result___70 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___70;
    }
    let mut dedup: *mut avifItemPropertyDedup = avifItemPropertyDedupCreate();
    if dedup.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let mut ipco: avifBoxMarker = 0;
    let result___71: avifResult = avifRWStreamWriteBox(
        &mut s,
        b"ipco\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        &mut ipco,
    ) as avifResult;
    if result___71 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___71;
    }
    let mut altImageMetadata: *mut avifImage = 0 as *mut avifImage;
    altImageMetadata = (*(*encoder).data).altImageMetadata;
    let mut result: avifResult = avifRWStreamWriteProperties(
        dedup,
        &mut s,
        encoder,
        imageMetadata,
        altImageMetadata,
    );
    avifItemPropertyDedupDestroy(dedup);
    dedup = 0 as *mut avifItemPropertyDedup;
    let result___72: avifResult = result;
    if result___72 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___72;
    }
    let result___73: avifResult = avifRWStreamFinishBox(&mut s, ipco) as avifResult;
    if result___73 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___73;
    }
    let mut ipma: avifBoxMarker = 0;
    let result___74: avifResult = avifRWStreamWriteFullBox(
        &mut s,
        b"ipma\0" as *const u8 as *const core::ffi::c_char,
        0 as usize,
        if largeItemIDs != 0 { 1 as i32 } else { 0 as i32 },
        0 as u32,
        &mut ipma,
    ) as avifResult;
    if result___74 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___74;
    }
    let mut ipmaCount: u32 = 0 as u32;
    let mut itemIndex_6: u32 = 0 as u32;
    while itemIndex_6 < (*(*encoder).data).items.count {
        let mut item_5: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(itemIndex_6 as isize) as *mut avifEncoderItem;
        if (*item_5).associations.count > 0 as u32 {
            if !(ipmaCount < 4294967295 as u32) {
                return AVIF_RESULT_INVALID_ARGUMENT;
            }
            ipmaCount = ipmaCount.wrapping_add(1);
        }
        itemIndex_6 = itemIndex_6.wrapping_add(1);
    }
    let result___75: avifResult = avifRWStreamWriteU32(&mut s, ipmaCount) as avifResult;
    if result___75 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___75;
    }
    let mut itemIndex_7: u32 = 0 as u32;
    while itemIndex_7 < (*(*encoder).data).items.count {
        let mut item_6: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
            .offset(itemIndex_7 as isize) as *mut avifEncoderItem;
        if !((*item_6).associations.count == 0 as u32) {
            if largeItemIDs != 0 {
                let result___76: avifResult = avifRWStreamWriteU32(&mut s, (*item_6).id)
                    as avifResult;
                if result___76 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___76;
                }
            } else {
                let result___77: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    (*item_6).id as u16,
                ) as avifResult;
                if result___77 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___77;
                }
            }
            if !((*item_6).associations.count
                < ((1 as i32) << 8 as i32) as u32)
            {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            let result___78: avifResult = avifRWStreamWriteU8(
                &mut s,
                (*item_6).associations.count as u8,
            ) as avifResult;
            if result___78 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___78;
            }
            let mut i_0: u32 = 0 as u32;
            while i_0 < (*item_6).associations.count {
                let mut association: *const avifItemPropertyAssociation = &mut *((*item_6)
                    .associations
                    .association)
                    .offset(i_0 as isize) as *mut avifItemPropertyAssociation;
                let result___79: avifResult = avifRWStreamWriteBits(
                    &mut s,
                    (if (*association).essential != 0 {
                        1 as i32
                    } else {
                        0 as i32
                    }) as u32,
                    1 as usize,
                ) as avifResult;
                if result___79 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___79;
                }
                if !((*association).property_index as i32
                    <= ((1 as i32) << 7 as i32)
                        - 1 as i32)
                {
                    return AVIF_RESULT_INTERNAL_ERROR;
                }
                let result___80: avifResult = avifRWStreamWriteBits(
                    &mut s,
                    (*association).property_index as u32,
                    7 as usize,
                ) as avifResult;
                if result___80 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___80;
                }
                i_0 = i_0.wrapping_add(1);
            }
        }
        itemIndex_7 = itemIndex_7.wrapping_add(1);
    }
    let result___81: avifResult = avifRWStreamFinishBox(&mut s, ipma) as avifResult;
    if result___81 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___81;
    }
    let result___82: avifResult = avifRWStreamFinishBox(&mut s, iprp) as avifResult;
    if result___82 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___82;
    }
    if (*(*encoder).data).alternativeItemIDs.count != 0 {
        if !((*(*encoder).data).lastItemID < 4294967295 as u32) {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        (*(*encoder).data).lastItemID = ((*(*encoder).data).lastItemID).wrapping_add(1);
        let groupID: u32 = (*(*encoder).data).lastItemID;
        let result___83: avifResult = avifWriteAltrGroup(
            &mut s,
            groupID,
            &mut (*(*encoder).data).alternativeItemIDs,
        ) as avifResult;
        if result___83 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___83;
        }
    }
    let result___84: avifResult = avifRWStreamFinishBox(&mut s, meta) as avifResult;
    if result___84 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___84;
    }
    if isSequence != 0 {
        static mut unityMatrix: [[u8; 4]; 9] = [
            [
                0 as i32 as u8,
                0x1 as i32 as u8,
                0 as i32 as u8,
                0 as i32 as u8,
            ],
            [0 as i32 as u8, 0, 0, 0],
            [0 as i32 as u8, 0, 0, 0],
            [0 as i32 as u8, 0, 0, 0],
            [
                0 as i32 as u8,
                0x1 as i32 as u8,
                0 as i32 as u8,
                0 as i32 as u8,
            ],
            [0 as i32 as u8, 0, 0, 0],
            [0 as i32 as u8, 0, 0, 0],
            [0 as i32 as u8, 0, 0, 0],
            [
                0x40 as i32 as u8,
                0 as i32 as u8,
                0 as i32 as u8,
                0 as i32 as u8,
            ],
        ];
        if (*encoder).repetitionCount < 0 as i32
            && (*encoder).repetitionCount != AVIF_REPETITION_COUNT_INFINITE
        {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        let mut framesDurationInTimescales: u64 = 0 as u64;
        let mut frameIndex: u32 = 0 as u32;
        while frameIndex < (*(*encoder).data).frames.count {
            let mut frame: *const avifEncoderFrame = &mut *((*(*encoder).data)
                .frames
                .frame)
                .offset(frameIndex as isize) as *mut avifEncoderFrame;
            framesDurationInTimescales = framesDurationInTimescales
                .wrapping_add((*frame).durationInTimescales);
            frameIndex = frameIndex.wrapping_add(1);
        }
        let mut durationInTimescales: u64 = 0;
        if (*encoder).repetitionCount == AVIF_REPETITION_COUNT_INFINITE {
            durationInTimescales = AVIF_INDEFINITE_DURATION64 as u64;
        } else {
            let mut loopCount: u64 = ((*encoder).repetitionCount
                + 1 as i32) as u64;
            if !(framesDurationInTimescales != 0 as u64) {
                return AVIF_RESULT_INTERNAL_ERROR;
            }
            if loopCount
                > (UINT64_MAX as u64).wrapping_div(framesDurationInTimescales)
            {
                return AVIF_RESULT_INVALID_ARGUMENT;
            }
            durationInTimescales = framesDurationInTimescales.wrapping_mul(loopCount);
        }
        let mut moov: avifBoxMarker = 0;
        let result___85: avifResult = avifRWStreamWriteBox(
            &mut s,
            b"moov\0" as *const u8 as *const core::ffi::c_char,
            0 as usize,
            &mut moov,
        ) as avifResult;
        if result___85 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___85;
        }
        let mut mvhd: avifBoxMarker = 0;
        let result___86: avifResult = avifRWStreamWriteFullBox(
            &mut s,
            b"mvhd\0" as *const u8 as *const core::ffi::c_char,
            0 as usize,
            1 as i32,
            0 as u32,
            &mut mvhd,
        ) as avifResult;
        if result___86 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___86;
        }
        let result___87: avifResult = avifRWStreamWriteU64(&mut s, creationTime)
            as avifResult;
        if result___87 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___87;
        }
        let result___88: avifResult = avifRWStreamWriteU64(&mut s, modificationTime)
            as avifResult;
        if result___88 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___88;
        }
        let result___89: avifResult = avifRWStreamWriteU32(
            &mut s,
            (*encoder).timescale as u32,
        ) as avifResult;
        if result___89 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___89;
        }
        let result___90: avifResult = avifRWStreamWriteU64(&mut s, durationInTimescales)
            as avifResult;
        if result___90 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___90;
        }
        let result___91: avifResult = avifRWStreamWriteU32(&mut s, 0x10000 as u32)
            as avifResult;
        if result___91 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___91;
        }
        let result___92: avifResult = avifRWStreamWriteU16(&mut s, 0x100 as u16)
            as avifResult;
        if result___92 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___92;
        }
        let result___93: avifResult = avifRWStreamWriteU16(&mut s, 0 as u16)
            as avifResult;
        if result___93 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___93;
        }
        let result___94: avifResult = avifRWStreamWriteZeros(&mut s, 8 as usize)
            as avifResult;
        if result___94 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___94;
        }
        let result___95: avifResult = avifRWStreamWrite(
            &mut s,
            core::ptr::addr_of!(unityMatrix).cast::<[u8; 4]>() as *const core::ffi::c_void,
            ::core::mem::size_of::<[[u8; 4]; 9]>() as usize,
        ) as avifResult;
        if result___95 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___95;
        }
        let result___96: avifResult = avifRWStreamWriteZeros(&mut s, 24 as usize)
            as avifResult;
        if result___96 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___96;
        }
        let result___97: avifResult = avifRWStreamWriteU32(
            &mut s,
            (*(*encoder).data).items.count,
        ) as avifResult;
        if result___97 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___97;
        }
        let result___98: avifResult = avifRWStreamFinishBox(&mut s, mvhd) as avifResult;
        if result___98 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___98;
        }
        let mut itemIndex_8: u32 = 0 as u32;
        while itemIndex_8 < (*(*encoder).data).items.count {
            let mut item_7: *mut avifEncoderItem = &mut *((*(*encoder).data).items.item)
                .offset(itemIndex_8 as isize) as *mut avifEncoderItem;
            if !((*(*item_7).encodeOutput).samples.count == 0 as u32) {
                let mut syncSamplesCount: u32 = 0 as u32;
                let mut sampleIndex_0: u32 = 0 as u32;
                while sampleIndex_0 < (*(*item_7).encodeOutput).samples.count {
                    let mut sample: *mut avifEncodeSample = &mut *((*(*item_7)
                        .encodeOutput)
                        .samples
                        .sample)
                        .offset(sampleIndex_0 as isize) as *mut avifEncodeSample;
                    if (*sample).sync != 0 {
                        syncSamplesCount = syncSamplesCount.wrapping_add(1);
                    }
                    sampleIndex_0 = sampleIndex_0.wrapping_add(1);
                }
                let mut trak: avifBoxMarker = 0;
                let result___99: avifResult = avifRWStreamWriteBox(
                    &mut s,
                    b"trak\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    &mut trak,
                ) as avifResult;
                if result___99 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___99;
                }
                let mut tkhd: avifBoxMarker = 0;
                let result___100: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"tkhd\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    1 as i32,
                    1 as u32,
                    &mut tkhd,
                ) as avifResult;
                if result___100 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___100;
                }
                let result___101: avifResult = avifRWStreamWriteU64(&mut s, creationTime)
                    as avifResult;
                if result___101 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___101;
                }
                let result___102: avifResult = avifRWStreamWriteU64(
                    &mut s,
                    modificationTime,
                ) as avifResult;
                if result___102 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___102;
                }
                let result___103: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    itemIndex_8.wrapping_add(1 as u32),
                ) as avifResult;
                if result___103 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___103;
                }
                let result___104: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    0 as u32,
                ) as avifResult;
                if result___104 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___104;
                }
                let result___105: avifResult = avifRWStreamWriteU64(
                    &mut s,
                    durationInTimescales,
                ) as avifResult;
                if result___105 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___105;
                }
                let result___106: avifResult = avifRWStreamWriteZeros(
                    &mut s,
                    (::core::mem::size_of::<u32>() as usize)
                        .wrapping_mul(2 as usize),
                ) as avifResult;
                if result___106 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___106;
                }
                let result___107: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    0 as u16,
                ) as avifResult;
                if result___107 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___107;
                }
                let result___108: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    0 as u16,
                ) as avifResult;
                if result___108 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___108;
                }
                let result___109: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    0 as u16,
                ) as avifResult;
                if result___109 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___109;
                }
                let result___110: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    0 as u16,
                ) as avifResult;
                if result___110 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___110;
                }
                let result___111: avifResult = avifRWStreamWrite(
                    &mut s,
                    core::ptr::addr_of!(unityMatrix).cast::<[u8; 4]>() as *const core::ffi::c_void,
                    ::core::mem::size_of::<[[u8; 4]; 9]>() as usize,
                ) as avifResult;
                if result___111 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___111;
                }
                let result___112: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    (*imageMetadata).width << 16 as i32,
                ) as avifResult;
                if result___112 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___112;
                }
                let result___113: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    (*imageMetadata).height << 16 as i32,
                ) as avifResult;
                if result___113 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___113;
                }
                let result___114: avifResult = avifRWStreamFinishBox(&mut s, tkhd)
                    as avifResult;
                if result___114 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___114;
                }
                if (*item_7).irefToID != 0 as u32 {
                    let mut tref: avifBoxMarker = 0;
                    let result___115: avifResult = avifRWStreamWriteBox(
                        &mut s,
                        b"tref\0" as *const u8 as *const core::ffi::c_char,
                        0 as usize,
                        &mut tref,
                    ) as avifResult;
                    if result___115 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___115;
                    }
                    let mut refType_1: avifBoxMarker = 0;
                    let result___116: avifResult = avifRWStreamWriteBox(
                        &mut s,
                        (*item_7).irefType,
                        0 as usize,
                        &mut refType_1,
                    ) as avifResult;
                    if result___116 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___116;
                    }
                    let result___117: avifResult = avifRWStreamWriteU32(
                        &mut s,
                        (*item_7).irefToID,
                    ) as avifResult;
                    if result___117 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___117;
                    }
                    let result___118: avifResult = avifRWStreamFinishBox(
                        &mut s,
                        refType_1,
                    ) as avifResult;
                    if result___118 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___118;
                    }
                    let result___119: avifResult = avifRWStreamFinishBox(&mut s, tref)
                        as avifResult;
                    if result___119 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___119;
                    }
                }
                let mut edts: avifBoxMarker = 0;
                let result___120: avifResult = avifRWStreamWriteBox(
                    &mut s,
                    b"edts\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    &mut edts,
                ) as avifResult;
                if result___120 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___120;
                }
                let mut elstFlags: u32 = ((*encoder).repetitionCount
                    != 0 as i32) as i32 as u32;
                let mut elst: avifBoxMarker = 0;
                let result___121: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"elst\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    1 as i32,
                    elstFlags,
                    &mut elst,
                ) as avifResult;
                if result___121 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___121;
                }
                let result___122: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    1 as u32,
                ) as avifResult;
                if result___122 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___122;
                }
                let result___123: avifResult = avifRWStreamWriteU64(
                    &mut s,
                    framesDurationInTimescales,
                ) as avifResult;
                if result___123 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___123;
                }
                let result___124: avifResult = avifRWStreamWriteU64(
                    &mut s,
                    0 as u64,
                ) as avifResult;
                if result___124 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___124;
                }
                let result___125: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    1 as u16,
                ) as avifResult;
                if result___125 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___125;
                }
                let result___126: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    0 as u16,
                ) as avifResult;
                if result___126 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___126;
                }
                let result___127: avifResult = avifRWStreamFinishBox(&mut s, elst)
                    as avifResult;
                if result___127 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___127;
                }
                let result___128: avifResult = avifRWStreamFinishBox(&mut s, edts)
                    as avifResult;
                if result___128 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___128;
                }
                if (*item_7).itemCategory as u32
                    != AVIF_ITEM_ALPHA as i32 as u32
                {
                    let result___129: avifResult = avifEncoderWriteTrackMetaBox(
                        encoder,
                        &mut s,
                    ) as avifResult;
                    if result___129 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___129;
                    }
                }
                let mut mdia: avifBoxMarker = 0;
                let result___130: avifResult = avifRWStreamWriteBox(
                    &mut s,
                    b"mdia\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    &mut mdia,
                ) as avifResult;
                if result___130 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___130;
                }
                let mut mdhd: avifBoxMarker = 0;
                let result___131: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"mdhd\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    1 as i32,
                    0 as u32,
                    &mut mdhd,
                ) as avifResult;
                if result___131 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___131;
                }
                let result___132: avifResult = avifRWStreamWriteU64(&mut s, creationTime)
                    as avifResult;
                if result___132 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___132;
                }
                let result___133: avifResult = avifRWStreamWriteU64(
                    &mut s,
                    modificationTime,
                ) as avifResult;
                if result___133 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___133;
                }
                let result___134: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    (*encoder).timescale as u32,
                ) as avifResult;
                if result___134 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___134;
                }
                let result___135: avifResult = avifRWStreamWriteU64(
                    &mut s,
                    framesDurationInTimescales,
                ) as avifResult;
                if result___135 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___135;
                }
                let result___136: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    21956 as u16,
                ) as avifResult;
                if result___136 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___136;
                }
                let result___137: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    0 as u16,
                ) as avifResult;
                if result___137 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___137;
                }
                let result___138: avifResult = avifRWStreamFinishBox(&mut s, mdhd)
                    as avifResult;
                if result___138 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___138;
                }
                let result___139: avifResult = avifRWStreamWriteHandlerBox(
                    &mut s,
                    if (*item_7).itemCategory as u32
                        == AVIF_ITEM_ALPHA as i32 as u32
                    {
                        b"auxv\0" as *const u8 as *const core::ffi::c_char
                    } else {
                        b"pict\0" as *const u8 as *const core::ffi::c_char
                    },
                ) as avifResult;
                if result___139 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___139;
                }
                let mut minf: avifBoxMarker = 0;
                let result___140: avifResult = avifRWStreamWriteBox(
                    &mut s,
                    b"minf\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    &mut minf,
                ) as avifResult;
                if result___140 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___140;
                }
                let mut vmhd: avifBoxMarker = 0;
                let result___141: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"vmhd\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    0 as i32,
                    1 as u32,
                    &mut vmhd,
                ) as avifResult;
                if result___141 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___141;
                }
                let result___142: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    0 as u16,
                ) as avifResult;
                if result___142 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___142;
                }
                let result___143: avifResult = avifRWStreamWriteZeros(
                    &mut s,
                    6 as usize,
                ) as avifResult;
                if result___143 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___143;
                }
                let result___144: avifResult = avifRWStreamFinishBox(&mut s, vmhd)
                    as avifResult;
                if result___144 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___144;
                }
                let mut dinf: avifBoxMarker = 0;
                let result___145: avifResult = avifRWStreamWriteBox(
                    &mut s,
                    b"dinf\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    &mut dinf,
                ) as avifResult;
                if result___145 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___145;
                }
                let mut dref: avifBoxMarker = 0;
                let result___146: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"dref\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    0 as i32,
                    0 as u32,
                    &mut dref,
                ) as avifResult;
                if result___146 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___146;
                }
                let result___147: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    1 as u32,
                ) as avifResult;
                if result___147 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___147;
                }
                let result___148: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"url \0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    0 as i32,
                    1 as u32,
                    0 as *mut avifBoxMarker,
                ) as avifResult;
                if result___148 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___148;
                }
                let result___149: avifResult = avifRWStreamFinishBox(&mut s, dref)
                    as avifResult;
                if result___149 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___149;
                }
                let result___150: avifResult = avifRWStreamFinishBox(&mut s, dinf)
                    as avifResult;
                if result___150 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___150;
                }
                let mut stbl: avifBoxMarker = 0;
                let result___151: avifResult = avifRWStreamWriteBox(
                    &mut s,
                    b"stbl\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    &mut stbl,
                ) as avifResult;
                if result___151 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___151;
                }
                let mut stsd: avifBoxMarker = 0;
                let result___152: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"stsd\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    0 as i32,
                    0 as u32,
                    &mut stsd,
                ) as avifResult;
                if result___152 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___152;
                }
                let result___153: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    1 as u32,
                ) as avifResult;
                if result___153 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___153;
                }
                let mut imageItem: avifBoxMarker = 0;
                let result___154: avifResult = avifRWStreamWriteBox(
                    &mut s,
                    (*(*encoder).data).imageItemType,
                    0 as usize,
                    &mut imageItem,
                ) as avifResult;
                if result___154 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___154;
                }
                let result___155: avifResult = avifRWStreamWriteZeros(
                    &mut s,
                    6 as usize,
                ) as avifResult;
                if result___155 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___155;
                }
                let result___156: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    1 as u16,
                ) as avifResult;
                if result___156 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___156;
                }
                let result___157: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    0 as u16,
                ) as avifResult;
                if result___157 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___157;
                }
                let result___158: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    0 as u16,
                ) as avifResult;
                if result___158 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___158;
                }
                let result___159: avifResult = avifRWStreamWriteZeros(
                    &mut s,
                    (::core::mem::size_of::<u32>() as usize)
                        .wrapping_mul(3 as usize),
                ) as avifResult;
                if result___159 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___159;
                }
                let result___160: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    (*imageMetadata).width as u16,
                ) as avifResult;
                if result___160 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___160;
                }
                let result___161: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    (*imageMetadata).height as u16,
                ) as avifResult;
                if result___161 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___161;
                }
                let result___162: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    0x480000 as u32,
                ) as avifResult;
                if result___162 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___162;
                }
                let result___163: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    0x480000 as u32,
                ) as avifResult;
                if result___163 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___163;
                }
                let result___164: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    0 as u32,
                ) as avifResult;
                if result___164 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___164;
                }
                let result___165: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    1 as u16,
                ) as avifResult;
                if result___165 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___165;
                }
                let result___166: avifResult = avifRWStreamWriteChars(
                    &mut s,
                    b"\nAOM Coding\0" as *const u8 as *const core::ffi::c_char,
                    11 as usize,
                ) as avifResult;
                if result___166 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___166;
                }
                let result___167: avifResult = avifRWStreamWriteZeros(
                    &mut s,
                    (32 as i32 - 11 as i32) as usize,
                ) as avifResult;
                if result___167 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___167;
                }
                let result___168: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    0x18 as u16,
                ) as avifResult;
                if result___168 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___168;
                }
                let result___169: avifResult = avifRWStreamWriteU16(
                    &mut s,
                    0xffff as i32 as u16,
                ) as avifResult;
                if result___169 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___169;
                }
                let result___170: avifResult = writeConfigBox(
                    &mut s,
                    &mut (*item_7).av1C,
                    (*(*encoder).data).configPropName,
                ) as avifResult;
                if result___170 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___170;
                }
                if (*item_7).itemCategory as u32
                    == AVIF_ITEM_COLOR as i32 as u32
                {
                    let result___171: avifResult = avifEncoderWriteColorProperties(
                        &mut s,
                        imageMetadata,
                        0 as *mut avifItemPropertyAssociationArray,
                        0 as *mut avifItemPropertyDedup,
                    ) as avifResult;
                    if result___171 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___171;
                    }
                    let result___172: avifResult = avifEncoderWriteHDRProperties(
                        0 as *mut avifRWStream,
                        &mut s,
                        imageMetadata,
                        0 as *mut avifItemPropertyAssociationArray,
                        0 as *mut avifItemPropertyDedup,
                    ) as avifResult;
                    if result___172 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___172;
                    }
                    let result___173: avifResult = avifEncoderWriteTransformativeProperties(
                        0 as *mut avifRWStream,
                        &mut s,
                        imageMetadata,
                        0 as *mut avifItemPropertyAssociationArray,
                        0 as *mut avifItemPropertyDedup,
                    ) as avifResult;
                    if result___173 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___173;
                    }
                }
                let mut ccst: avifBoxMarker = 0;
                let result___174: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"ccst\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    0 as i32,
                    0 as u32,
                    &mut ccst,
                ) as avifResult;
                if result___174 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___174;
                }
                let result___175: avifResult = avifRWStreamWriteBits(
                    &mut s,
                    0 as u32,
                    1 as usize,
                ) as avifResult;
                if result___175 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___175;
                }
                let result___176: avifResult = avifRWStreamWriteBits(
                    &mut s,
                    1 as u32,
                    1 as usize,
                ) as avifResult;
                if result___176 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___176;
                }
                let result___177: avifResult = avifRWStreamWriteBits(
                    &mut s,
                    15 as u32,
                    4 as usize,
                ) as avifResult;
                if result___177 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___177;
                }
                let result___178: avifResult = avifRWStreamWriteBits(
                    &mut s,
                    0 as u32,
                    26 as usize,
                ) as avifResult;
                if result___178 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___178;
                }
                let result___179: avifResult = avifRWStreamFinishBox(&mut s, ccst)
                    as avifResult;
                if result___179 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___179;
                }
                if (*item_7).itemCategory as u32
                    == AVIF_ITEM_ALPHA as i32 as u32
                {
                    let mut auxi: avifBoxMarker = 0;
                    let result___180: avifResult = avifRWStreamWriteFullBox(
                        &mut s,
                        b"auxi\0" as *const u8 as *const core::ffi::c_char,
                        0 as usize,
                        0 as i32,
                        0 as u32,
                        &mut auxi,
                    ) as avifResult;
                    if result___180 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___180;
                    }
                    let result___181: avifResult = avifRWStreamWriteChars(
                        &mut s,
                        core::ptr::addr_of!(alphaURN).cast::<core::ffi::c_char>(),
                        alphaURNSize,
                    ) as avifResult;
                    if result___181 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___181;
                    }
                    let result___182: avifResult = avifRWStreamFinishBox(&mut s, auxi)
                        as avifResult;
                    if result___182 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___182;
                    }
                }
                let result___183: avifResult = avifRWStreamFinishBox(&mut s, imageItem)
                    as avifResult;
                if result___183 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___183;
                }
                let result___184: avifResult = avifRWStreamFinishBox(&mut s, stsd)
                    as avifResult;
                if result___184 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___184;
                }
                let mut stts: avifBoxMarker = 0;
                let result___185: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"stts\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    0 as i32,
                    0 as u32,
                    &mut stts,
                ) as avifResult;
                if result___185 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___185;
                }
                let mut sttsEntryCountOffset: usize = avifRWStreamOffset(&mut s);
                let mut sttsEntryCount: u32 = 0 as u32;
                let result___186: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    0 as u32,
                ) as avifResult;
                if result___186 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___186;
                }
                let mut current_block_1341: u64;
                let mut sampleCount: u32 = 0 as u32;
                let mut frameIndex_0: u32 = 0 as u32;
                while frameIndex_0 < (*(*encoder).data).frames.count {
                    let mut frame_0: *mut avifEncoderFrame = &mut *((*(*encoder).data)
                        .frames
                        .frame)
                        .offset(frameIndex_0 as isize) as *mut avifEncoderFrame;
                    sampleCount = sampleCount.wrapping_add(1);
                    if frameIndex_0
                        < ((*(*encoder).data).frames.count).wrapping_sub(1 as u32)
                    {
                        let mut nextFrame: *mut avifEncoderFrame = &mut *((*(*encoder)
                            .data)
                            .frames
                            .frame)
                            .offset(frameIndex_0.wrapping_add(1 as u32) as isize)
                            as *mut avifEncoderFrame;
                        if (*frame_0).durationInTimescales
                            == (*nextFrame).durationInTimescales
                        {
                            current_block_1341 = 2;
                        } else {
                            current_block_1341 = 3;
                        }
                    } else {
                        current_block_1341 = 3;
                    }
                    match current_block_1341 {
                        3 => {
                            let result___187: avifResult = avifRWStreamWriteU32(
                                &mut s,
                                sampleCount,
                            ) as avifResult;
                            if result___187 as u32
                                != AVIF_RESULT_OK as i32 as u32
                            {
                                return result___187;
                            }
                            let result___188: avifResult = avifRWStreamWriteU32(
                                &mut s,
                                (*frame_0).durationInTimescales as u32,
                            ) as avifResult;
                            if result___188 as u32
                                != AVIF_RESULT_OK as i32 as u32
                            {
                                return result___188;
                            }
                            sampleCount = 0 as u32;
                            sttsEntryCount = sttsEntryCount.wrapping_add(1);
                        }
                        _ => {}
                    }
                    frameIndex_0 = frameIndex_0.wrapping_add(1);
                }
                let mut prevOffset: usize = avifRWStreamOffset(&mut s);
                avifRWStreamSetOffset(&mut s, sttsEntryCountOffset);
                let result___189: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    sttsEntryCount,
                ) as avifResult;
                if result___189 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___189;
                }
                avifRWStreamSetOffset(&mut s, prevOffset);
                let result___190: avifResult = avifRWStreamFinishBox(&mut s, stts)
                    as avifResult;
                if result___190 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___190;
                }
                let mut stsc: avifBoxMarker = 0;
                let result___191: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"stsc\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    0 as i32,
                    0 as u32,
                    &mut stsc,
                ) as avifResult;
                if result___191 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___191;
                }
                let result___192: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    1 as u32,
                ) as avifResult;
                if result___192 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___192;
                }
                let result___193: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    1 as u32,
                ) as avifResult;
                if result___193 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___193;
                }
                let result___194: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    (*(*item_7).encodeOutput).samples.count,
                ) as avifResult;
                if result___194 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___194;
                }
                let result___195: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    1 as u32,
                ) as avifResult;
                if result___195 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___195;
                }
                let result___196: avifResult = avifRWStreamFinishBox(&mut s, stsc)
                    as avifResult;
                if result___196 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___196;
                }
                let mut stsz: avifBoxMarker = 0;
                let result___197: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"stsz\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    0 as i32,
                    0 as u32,
                    &mut stsz,
                ) as avifResult;
                if result___197 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___197;
                }
                let result___198: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    0 as u32,
                ) as avifResult;
                if result___198 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___198;
                }
                let result___199: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    (*(*item_7).encodeOutput).samples.count,
                ) as avifResult;
                if result___199 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___199;
                }
                let mut sampleIndex_1: u32 = 0 as u32;
                while sampleIndex_1 < (*(*item_7).encodeOutput).samples.count {
                    let mut sample_0: *mut avifEncodeSample = &mut *((*(*item_7)
                        .encodeOutput)
                        .samples
                        .sample)
                        .offset(sampleIndex_1 as isize) as *mut avifEncodeSample;
                    let result___200: avifResult = avifRWStreamWriteU32(
                        &mut s,
                        (*sample_0).data.size as u32,
                    ) as avifResult;
                    if result___200 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___200;
                    }
                    sampleIndex_1 = sampleIndex_1.wrapping_add(1);
                }
                let result___201: avifResult = avifRWStreamFinishBox(&mut s, stsz)
                    as avifResult;
                if result___201 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___201;
                }
                let mut stco: avifBoxMarker = 0;
                let result___202: avifResult = avifRWStreamWriteFullBox(
                    &mut s,
                    b"stco\0" as *const u8 as *const core::ffi::c_char,
                    0 as usize,
                    0 as i32,
                    0 as u32,
                    &mut stco,
                ) as avifResult;
                if result___202 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___202;
                }
                let result___203: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    1 as u32,
                ) as avifResult;
                if result___203 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___203;
                }
                let result___204: avifResult = avifEncoderItemAddMdatFixup(
                    item_7,
                    &mut s,
                ) as avifResult;
                if result___204 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___204;
                }
                let result___205: avifResult = avifRWStreamWriteU32(
                    &mut s,
                    1 as u32,
                ) as avifResult;
                if result___205 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___205;
                }
                let result___206: avifResult = avifRWStreamFinishBox(&mut s, stco)
                    as avifResult;
                if result___206 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___206;
                }
                let mut hasNonSyncSample: avifBool = AVIF_FALSE;
                let mut sampleIndex_2: u32 = 0 as u32;
                while sampleIndex_2 < (*(*item_7).encodeOutput).samples.count {
                    if (*((*(*item_7).encodeOutput).samples.sample)
                        .offset(sampleIndex_2 as isize))
                        .sync == 0
                    {
                        hasNonSyncSample = AVIF_TRUE as avifBool;
                        break;
                    } else {
                        sampleIndex_2 = sampleIndex_2.wrapping_add(1);
                    }
                }
                if hasNonSyncSample != 0 {
                    let mut stss: avifBoxMarker = 0;
                    let result___207: avifResult = avifRWStreamWriteFullBox(
                        &mut s,
                        b"stss\0" as *const u8 as *const core::ffi::c_char,
                        0 as usize,
                        0 as i32,
                        0 as u32,
                        &mut stss,
                    ) as avifResult;
                    if result___207 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___207;
                    }
                    let result___208: avifResult = avifRWStreamWriteU32(
                        &mut s,
                        syncSamplesCount,
                    ) as avifResult;
                    if result___208 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___208;
                    }
                    let mut sampleIndex_3: u32 = 0 as u32;
                    while sampleIndex_3 < (*(*item_7).encodeOutput).samples.count {
                        let mut sample_1: *mut avifEncodeSample = &mut *((*(*item_7)
                            .encodeOutput)
                            .samples
                            .sample)
                            .offset(sampleIndex_3 as isize) as *mut avifEncodeSample;
                        if (*sample_1).sync != 0 {
                            let result___209: avifResult = avifRWStreamWriteU32(
                                &mut s,
                                sampleIndex_3.wrapping_add(1 as u32),
                            ) as avifResult;
                            if result___209 as u32
                                != AVIF_RESULT_OK as i32 as u32
                            {
                                return result___209;
                            }
                        }
                        sampleIndex_3 = sampleIndex_3.wrapping_add(1);
                    }
                    let result___210: avifResult = avifRWStreamFinishBox(&mut s, stss)
                        as avifResult;
                    if result___210 as u32
                        != AVIF_RESULT_OK as i32 as u32
                    {
                        return result___210;
                    }
                }
                let result___211: avifResult = avifRWStreamFinishBox(&mut s, stbl)
                    as avifResult;
                if result___211 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___211;
                }
                let result___212: avifResult = avifRWStreamFinishBox(&mut s, minf)
                    as avifResult;
                if result___212 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___212;
                }
                let result___213: avifResult = avifRWStreamFinishBox(&mut s, mdia)
                    as avifResult;
                if result___213 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___213;
                }
                let result___214: avifResult = avifRWStreamFinishBox(&mut s, trak)
                    as avifResult;
                if result___214 as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    return result___214;
                }
            }
            itemIndex_8 = itemIndex_8.wrapping_add(1);
        }
        let result___215: avifResult = avifRWStreamFinishBox(&mut s, moov) as avifResult;
        if result___215 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___215;
        }
    }
    let mut layeredColorItems: avifEncoderItemReferenceArray = avifEncoderItemReferenceArray {
        ref_0: 0 as *mut avifEncoderItemReference,
        elementSize: 0,
        count: 0,
        capacity: 0,
    };
    let mut layeredAlphaItems: avifEncoderItemReferenceArray = avifEncoderItemReferenceArray {
        ref_0: 0 as *mut avifEncoderItemReference,
        elementSize: 0,
        count: 0,
        capacity: 0,
    };
    if avifArrayCreate(
        &mut layeredColorItems as *mut avifEncoderItemReferenceArray
            as *mut core::ffi::c_void,
        ::core::mem::size_of::<avifEncoderItemReference>() as u32,
        1 as u32,
    ) == 0
    {
        result = AVIF_RESULT_OUT_OF_MEMORY;
    }
    if avifArrayCreate(
        &mut layeredAlphaItems as *mut avifEncoderItemReferenceArray
            as *mut core::ffi::c_void,
        ::core::mem::size_of::<avifEncoderItemReference>() as u32,
        1 as u32,
    ) == 0
    {
        result = AVIF_RESULT_OUT_OF_MEMORY;
    }
    if result as u32
        == AVIF_RESULT_OK as i32 as u32
    {
        result = avifEncoderWriteMediaDataBox(
            encoder,
            &mut s,
            &mut layeredColorItems,
            &mut layeredAlphaItems,
        );
    }
    avifArrayDestroy(
        &mut layeredColorItems as *mut avifEncoderItemReferenceArray
            as *mut core::ffi::c_void,
    );
    avifArrayDestroy(
        &mut layeredAlphaItems as *mut avifEncoderItemReferenceArray
            as *mut core::ffi::c_void,
    );
    let result___216: avifResult = result;
    if result___216 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___216;
    }
    avifRWStreamFinishWrite(&mut s);
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifEncoderWrite")]
pub unsafe extern "C" fn avifEncoderWrite(
    mut encoder: *mut avifEncoder,
    mut image: *const avifImage,
    mut output: *mut avifRWData,
) -> avifResult {
    let mut addImageResult: avifResult = avifEncoderAddImage(
        encoder,
        image,
        1 as u64,
        AVIF_ADD_IMAGE_FLAG_SINGLE as i32 as avifAddImageFlags,
    );
    if addImageResult as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return addImageResult;
    }
    return avifEncoderFinish(encoder, output);
}
unsafe extern "C" fn writeCodecConfig(
    mut s: *mut avifRWStream,
    mut cfg: *const avifCodecConfigurationBox,
) -> avifResult {
    let av1COffset: usize = (*s).offset;
    let result__: avifResult = avifRWStreamWriteBits(s, 1 as u32, 1 as usize)
        as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = avifRWStreamWriteBits(s, 1 as u32, 7 as usize)
        as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamWriteBits(
        s,
        (*cfg).seqProfile as u32,
        3 as usize,
    ) as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    let result___2: avifResult = avifRWStreamWriteBits(
        s,
        (*cfg).seqLevelIdx0 as u32,
        5 as usize,
    ) as avifResult;
    if result___2 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___2;
    }
    let result___3: avifResult = avifRWStreamWriteBits(
        s,
        (*cfg).seqTier0 as u32,
        1 as usize,
    ) as avifResult;
    if result___3 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___3;
    }
    let result___4: avifResult = avifRWStreamWriteBits(
        s,
        (*cfg).highBitdepth as u32,
        1 as usize,
    ) as avifResult;
    if result___4 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___4;
    }
    let result___5: avifResult = avifRWStreamWriteBits(
        s,
        (*cfg).twelveBit as u32,
        1 as usize,
    ) as avifResult;
    if result___5 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___5;
    }
    let result___6: avifResult = avifRWStreamWriteBits(
        s,
        (*cfg).monochrome as u32,
        1 as usize,
    ) as avifResult;
    if result___6 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___6;
    }
    let result___7: avifResult = avifRWStreamWriteBits(
        s,
        (*cfg).chromaSubsamplingX as u32,
        1 as usize,
    ) as avifResult;
    if result___7 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___7;
    }
    let result___8: avifResult = avifRWStreamWriteBits(
        s,
        (*cfg).chromaSubsamplingY as u32,
        1 as usize,
    ) as avifResult;
    if result___8 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___8;
    }
    let result___9: avifResult = avifRWStreamWriteBits(
        s,
        (*cfg).chromaSamplePosition as u32,
        2 as usize,
    ) as avifResult;
    if result___9 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___9;
    }
    let result___10: avifResult = avifRWStreamWriteBits(s, 0 as u32, 3 as usize)
        as avifResult;
    if result___10 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___10;
    }
    let result___11: avifResult = avifRWStreamWriteBits(s, 0 as u32, 1 as usize)
        as avifResult;
    if result___11 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___11;
    }
    let result___12: avifResult = avifRWStreamWriteBits(s, 0 as u32, 4 as usize)
        as avifResult;
    if result___12 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___12;
    }
    if !(((*s).offset).wrapping_sub(av1COffset) == 4 as usize) {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn writeConfigBox(
    mut s: *mut avifRWStream,
    mut cfg: *const avifCodecConfigurationBox,
    mut configPropName: *const core::ffi::c_char,
) -> avifResult {
    let mut configBox: avifBoxMarker = 0;
    let result__: avifResult = avifRWStreamWriteBox(
        s,
        configPropName,
        0 as usize,
        &mut configBox,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = writeCodecConfig(s, cfg) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let result___1: avifResult = avifRWStreamFinishBox(s, configBox) as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    return AVIF_RESULT_OK;
}
