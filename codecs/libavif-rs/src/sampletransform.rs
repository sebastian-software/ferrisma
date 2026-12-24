// Copyright 2024 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/sampletransform.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifAlloc")]
    fn avifAlloc(size: usize) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifFree")]
    fn avifFree(p: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageUsesU16")]
    fn avifImageUsesU16(image: *const avifImage) -> avifBool;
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
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifArrayCreate")]
    fn avifArrayCreate(
        arrayStruct: *mut core::ffi::c_void,
        elementSize: u32,
        initialCapacity: u32,
    ) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifArrayPush")]
    fn avifArrayPush(arrayStruct: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifArrayDestroy")]
    fn avifArrayDestroy(arrayStruct: *mut core::ffi::c_void);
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
pub type avifSampleTransformRecipe = u32;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B: avifSampleTransformRecipe = 3;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B: avifSampleTransformRecipe = 2;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B: avifSampleTransformRecipe = 1;
pub const AVIF_SAMPLE_TRANSFORM_NONE: avifSampleTransformRecipe = 0;
pub type avifSampleTransformBitDepth = u32;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_64: avifSampleTransformBitDepth = 3;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32: avifSampleTransformBitDepth = 2;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_16: avifSampleTransformBitDepth = 1;
pub const AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_8: avifSampleTransformBitDepth = 0;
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
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const INT32_MAX: i32 = 2147483647 as i32;
pub const INT32_MIN: i32 = -INT32_MAX - 1 as i32;
pub const AVIF_TRUE: i32 = 1 as i32;
pub const AVIF_FALSE: i32 = 0 as i32;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifSampleTransformExpressionIsValid")]
pub unsafe extern "C" fn avifSampleTransformExpressionIsValid(
    mut tokens: *const avifSampleTransformExpression,
    mut numInputImageItems: u32,
) -> avifBool {
    let mut stackSize: u32 = 0 as u32;
    let mut t: u32 = 0 as u32;
    while t < (*tokens).count {
        let mut token: *const avifSampleTransformToken = &mut *((*tokens).tokens)
            .offset(t as isize) as *mut avifSampleTransformToken;
        if !(((*token).type_0 as u32)
            < AVIF_SAMPLE_TRANSFORM_RESERVED as i32 as u32)
        {
            return AVIF_FALSE;
        }
        if (*token).type_0 as u32
            == AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX as i32
                as u32
        {
            if !((*token).inputImageItemIndex as i32
                != 0 as i32)
            {
                return AVIF_FALSE;
            }
            if !((*token).inputImageItemIndex as u32 <= numInputImageItems) {
                return AVIF_FALSE;
            }
        }
        if ((*token).type_0 as u32)
            < AVIF_SAMPLE_TRANSFORM_FIRST_UNARY_OPERATOR as i32
                as u32
        {
            stackSize = stackSize.wrapping_add(1);
        } else if ((*token).type_0 as u32)
            < AVIF_SAMPLE_TRANSFORM_FIRST_BINARY_OPERATOR as i32
                as u32
        {
            if !(stackSize >= 1 as u32) {
                return AVIF_FALSE;
            }
        } else {
            if !(stackSize >= 2 as u32) {
                return AVIF_FALSE;
            }
            stackSize = stackSize.wrapping_sub(1);
        }
        t = t.wrapping_add(1);
    }
    if !(stackSize == 1 as u32) {
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifSampleTransformExpressionIsEquivalentTo")]
pub unsafe extern "C" fn avifSampleTransformExpressionIsEquivalentTo(
    mut a: *const avifSampleTransformExpression,
    mut b: *const avifSampleTransformExpression,
) -> avifBool {
    if (*a).count != (*b).count {
        return AVIF_FALSE;
    }
    let mut t: u32 = 0 as u32;
    while t < (*a).count {
        let mut aToken: *const avifSampleTransformToken = &mut *((*a).tokens)
            .offset(t as isize) as *mut avifSampleTransformToken;
        let mut bToken: *const avifSampleTransformToken = &mut *((*b).tokens)
            .offset(t as isize) as *mut avifSampleTransformToken;
        if (*aToken).type_0 as u32 != (*bToken).type_0 as u32
            || (*aToken).type_0 as u32
                == AVIF_SAMPLE_TRANSFORM_CONSTANT as i32
                    as u32 && (*aToken).constant != (*bToken).constant
        {
            return AVIF_FALSE;
        }
        t = t.wrapping_add(1);
    }
    return AVIF_TRUE;
}
unsafe extern "C" fn avifPushConstant(
    mut expression: *mut avifSampleTransformExpression,
    mut constant: i32,
) -> avifBool {
    let mut token: *mut avifSampleTransformToken = avifArrayPush(
        expression as *mut core::ffi::c_void,
    ) as *mut avifSampleTransformToken;
    if token.is_null() {
        return AVIF_FALSE;
    }
    (*token).type_0 = AVIF_SAMPLE_TRANSFORM_CONSTANT;
    (*token).constant = constant;
    return AVIF_TRUE;
}
unsafe extern "C" fn avifPushInputImageItem(
    mut expression: *mut avifSampleTransformExpression,
    mut inputImageItemIndex: u8,
) -> avifBool {
    let mut token: *mut avifSampleTransformToken = avifArrayPush(
        expression as *mut core::ffi::c_void,
    ) as *mut avifSampleTransformToken;
    if token.is_null() {
        return AVIF_FALSE;
    }
    (*token).type_0 = AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX;
    (*token).inputImageItemIndex = inputImageItemIndex;
    return AVIF_TRUE;
}
unsafe extern "C" fn avifPushOperator(
    mut expression: *mut avifSampleTransformExpression,
    mut operator: avifSampleTransformTokenType,
) -> avifBool {
    let mut token: *mut avifSampleTransformToken = avifArrayPush(
        expression as *mut core::ffi::c_void,
    ) as *mut avifSampleTransformToken;
    if token.is_null() {
        return AVIF_FALSE;
    }
    (*token).type_0 = operator as u8 as avifSampleTransformTokenType;
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifSampleTransformRecipeToExpression")]
pub unsafe extern "C" fn avifSampleTransformRecipeToExpression(
    mut recipe: avifSampleTransformRecipe,
    mut expression: *mut avifSampleTransformExpression,
) -> avifResult {
    if recipe as u32
        == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B as i32
            as u32
    {
        if avifArrayCreate(
            expression as *mut core::ffi::c_void,
            ::core::mem::size_of::<avifSampleTransformToken>() as u32,
            5 as u32,
        ) == 0
        {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if avifPushConstant(expression, 256 as i32) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 1 as u8) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_PRODUCT) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 2 as u8) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_OR) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        return AVIF_RESULT_OK;
    }
    if recipe as u32
        == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B as i32
            as u32
    {
        if avifArrayCreate(
            expression as *mut core::ffi::c_void,
            ::core::mem::size_of::<avifSampleTransformToken>() as u32,
            7 as u32,
        ) == 0
        {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if avifPushConstant(expression, 16 as i32) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 1 as u8) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_PRODUCT) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 2 as u8) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushConstant(expression, 16 as i32) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_QUOTIENT) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_SUM) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        return AVIF_RESULT_OK;
    }
    if recipe as u32
        == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B
            as i32 as u32
    {
        if avifArrayCreate(
            expression as *mut core::ffi::c_void,
            ::core::mem::size_of::<avifSampleTransformToken>() as u32,
            7 as u32,
        ) == 0
        {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        if avifPushConstant(expression, 16 as i32) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 1 as u8) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_PRODUCT) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushInputImageItem(expression, 2 as u8) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_SUM) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushConstant(expression, 128 as i32) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        if avifPushOperator(expression, AVIF_SAMPLE_TRANSFORM_DIFFERENCE) == 0 {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        return AVIF_RESULT_OK;
    }
    return AVIF_RESULT_INVALID_ARGUMENT;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifSampleTransformExpressionToRecipe")]
pub unsafe extern "C" fn avifSampleTransformExpressionToRecipe(
    mut expression: *const avifSampleTransformExpression,
    mut recipe: *mut avifSampleTransformRecipe,
) -> avifResult {
    *recipe = AVIF_SAMPLE_TRANSFORM_NONE;
    let kAllRecipes: [avifSampleTransformRecipe; 3] = [
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_8B_8B,
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_4B,
        AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_EXTENSION_12B_8B_OVERLAP_4B,
    ];
    let mut i: usize = 0 as usize;
    while i
        < (::core::mem::size_of::<[avifSampleTransformRecipe; 3]>() as usize)
            .wrapping_div(::core::mem::size_of::<avifSampleTransformRecipe>() as usize)
    {
        let mut candidateRecipe: avifSampleTransformRecipe = kAllRecipes[i as usize];
        let mut candidateExpression: avifSampleTransformExpression = {
            let mut init = avifSampleTransformExpression {
                tokens: 0 as *mut avifSampleTransformToken,
                elementSize: 0,
                count: 0,
                capacity: 0,
            };
            init
        };
        let result__: avifResult = avifSampleTransformRecipeToExpression(
            candidateRecipe,
            &mut candidateExpression,
        ) as avifResult;
        if result__ as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result__;
        }
        let equivalence: avifBool = avifSampleTransformExpressionIsEquivalentTo(
            expression,
            &mut candidateExpression,
        ) as avifBool;
        avifArrayDestroy(
            &mut candidateExpression as *mut avifSampleTransformExpression
                as *mut core::ffi::c_void,
        );
        if equivalence != 0 {
            *recipe = candidateRecipe;
            return AVIF_RESULT_OK;
        }
        i = i.wrapping_add(1);
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn avifSampleTransformClamp32b(mut value: i64) -> i32 {
    return if value <= INT32_MIN as i64 {
        INT32_MIN as i32
    } else if value >= INT32_MAX as i64 {
        INT32_MAX as i32
    } else {
        value as i32
    };
}
unsafe extern "C" fn avifSampleTransformOperation32bOneOperand(
    mut operand: i32,
    mut operator: u8,
) -> i32 {
    match operator as i32 {
        64 => return avifSampleTransformClamp32b(-(operand as i64)),
        65 => {
            return if operand >= 0 as i32 {
                operand
            } else {
                avifSampleTransformClamp32b(-(operand as i64))
            };
        }
        66 => return !operand,
        67 => {
            if operand <= 0 as i32 {
                return 0 as i32;
            }
            let mut log2: i32 = 0 as i32;
            operand >>= 1 as i32;
            while operand != 0 as i32 {
                operand >>= 1 as i32;
                log2 += 1;
            }
            return log2;
        }
        _ => {}
    }
    return 0 as i32;
}
unsafe extern "C" fn avifSampleTransformOperation32bTwoOperands(
    mut leftOperand: i32,
    mut rightOperand: i32,
    mut operator: u8,
) -> i32 {
    match operator as i32 {
        128 => {
            return avifSampleTransformClamp32b(
                leftOperand as i64 + rightOperand as i64,
            );
        }
        129 => {
            return avifSampleTransformClamp32b(
                leftOperand as i64 - rightOperand as i64,
            );
        }
        130 => {
            return avifSampleTransformClamp32b(
                leftOperand as i64 * rightOperand as i64,
            );
        }
        131 => {
            return if rightOperand == 0 as i32 {
                leftOperand
            } else {
                avifSampleTransformClamp32b(
                    leftOperand as i64 / rightOperand as i64,
                )
            };
        }
        132 => return leftOperand & rightOperand,
        133 => return leftOperand | rightOperand,
        134 => return leftOperand ^ rightOperand,
        135 => {
            if leftOperand == 0 as i32 || leftOperand == 1 as i32 {
                return leftOperand;
            }
            if leftOperand == -(1 as i32) {
                return if rightOperand % 2 as i32 == 0 as i32 {
                    1 as i32
                } else {
                    -(1 as i32)
                };
            }
            if rightOperand == 0 as i32 {
                return 1 as i32;
            }
            if rightOperand == 1 as i32 {
                return leftOperand;
            }
            if rightOperand < 0 as i32 {
                return 0 as i32;
            }
            let mut result: i64 = leftOperand as i64;
            let mut i: i32 = 1 as i32;
            while i < rightOperand {
                result *= leftOperand as i64;
                if result < INT32_MIN as i64 || result > INT32_MAX as i64 {
                    return if leftOperand > 0 as i32
                        || rightOperand % 2 as i32 == 0 as i32
                    {
                        INT32_MAX as i32
                    } else {
                        INT32_MIN as i32
                    };
                }
                i += 1;
            }
            return result as i32;
        }
        136 => {
            return if leftOperand <= rightOperand { leftOperand } else { rightOperand };
        }
        137 => {
            return if leftOperand <= rightOperand { rightOperand } else { leftOperand };
        }
        _ => {}
    }
    return 0 as i32;
}
unsafe extern "C" fn avifImageApplyExpression32b(
    mut dstImage: *mut avifImage,
    mut expression: *const avifSampleTransformExpression,
    mut inputImageItems: *mut *const avifImage,
    mut planes: avifPlanesFlags,
    mut stack: *mut i32,
    mut stackCapacity: u32,
) -> avifResult {
    let minValue: i32 = 0 as i32;
    let maxValue: i32 = ((1 as i32) << (*dstImage).depth) - 1 as i32;
    let skipColor: avifBool = (planes
        & AVIF_PLANES_YUV as i32 as avifPlanesFlags == 0)
        as i32;
    let skipAlpha: avifBool = (planes
        & AVIF_PLANES_A as i32 as avifPlanesFlags == 0) as i32;
    let mut c: i32 = AVIF_CHAN_Y as i32;
    while c <= AVIF_CHAN_A as i32 {
        let alpha: avifBool = (c == AVIF_CHAN_A as i32) as i32;
        if !(skipColor != 0 && alpha == 0 || skipAlpha != 0 && alpha != 0) {
            let planeWidth: u32 = avifImagePlaneWidth(dstImage, c) as u32;
            let planeHeight: u32 = avifImagePlaneHeight(dstImage, c) as u32;
            let mut y: u32 = 0 as u32;
            while y < planeHeight {
                let mut x: u32 = 0 as u32;
                while x < planeWidth {
                    let mut stackSize: u32 = 0 as u32;
                    let mut t: u32 = 0 as u32;
                    while t < (*expression).count {
                        let mut token: *const avifSampleTransformToken = &mut *((*expression)
                            .tokens)
                            .offset(t as isize) as *mut avifSampleTransformToken;
                        if (*token).type_0 as u32
                            == AVIF_SAMPLE_TRANSFORM_CONSTANT as i32
                                as u32
                        {
                            if !(stackSize < stackCapacity) {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            let fresh0 = stackSize;
                            stackSize = stackSize.wrapping_add(1);
                            *stack.offset(fresh0 as isize) = (*token).constant;
                        } else if (*token).type_0 as u32
                            == AVIF_SAMPLE_TRANSFORM_INPUT_IMAGE_ITEM_INDEX
                                as i32 as u32
                        {
                            let mut image: *const avifImage = *inputImageItems
                                .offset(
                                    ((*token).inputImageItemIndex as i32
                                        - 1 as i32) as isize,
                                );
                            let mut row: *const u8 = avifImagePlane(image, c);
                            if row.is_null() {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            row = row
                                .offset(
                                    (avifImagePlaneRowBytes(image, c) as usize)
                                        .wrapping_mul(y as usize) as isize,
                                );
                            if !(stackSize < stackCapacity) {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            let fresh1 = stackSize;
                            stackSize = stackSize.wrapping_add(1);
                            *stack.offset(fresh1 as isize) = (if avifImageUsesU16(image)
                                != 0
                            {
                                *(row as *const u16).offset(x as isize)
                                    as i32
                            } else {
                                *row.offset(x as isize) as i32
                            }) as i32;
                        } else if (*token).type_0 as u32
                            == AVIF_SAMPLE_TRANSFORM_NEGATION as i32
                                as u32
                            || (*token).type_0 as u32
                                == AVIF_SAMPLE_TRANSFORM_ABSOLUTE as i32
                                    as u32
                            || (*token).type_0 as u32
                                == AVIF_SAMPLE_TRANSFORM_NOT as i32
                                    as u32
                            || (*token).type_0 as u32
                                == AVIF_SAMPLE_TRANSFORM_BSR as i32
                                    as u32
                        {
                            if !(stackSize >= 1 as u32) {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            *stack
                                .offset(stackSize.wrapping_sub(1 as u32) as isize) = avifSampleTransformOperation32bOneOperand(
                                *stack
                                    .offset(stackSize.wrapping_sub(1 as u32) as isize),
                                (*token).type_0 as u8,
                            );
                        } else {
                            if !(stackSize >= 2 as u32) {
                                return AVIF_RESULT_INTERNAL_ERROR;
                            }
                            *stack
                                .offset(stackSize.wrapping_sub(2 as u32) as isize) = avifSampleTransformOperation32bTwoOperands(
                                *stack
                                    .offset(stackSize.wrapping_sub(2 as u32) as isize),
                                *stack
                                    .offset(stackSize.wrapping_sub(1 as u32) as isize),
                                (*token).type_0 as u8,
                            );
                            stackSize = stackSize.wrapping_sub(1);
                        }
                        t = t.wrapping_add(1);
                    }
                    if !(stackSize == 1 as u32) {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    *stack.offset(0 as i32 as isize) = if *stack
                        .offset(0 as i32 as isize) < minValue
                    {
                        minValue
                    } else if maxValue < *stack.offset(0 as i32 as isize) {
                        maxValue
                    } else {
                        *stack.offset(0 as i32 as isize)
                    };
                    let mut row_0: *mut u8 = avifImagePlane(dstImage, c);
                    if row_0.is_null() {
                        return AVIF_RESULT_INTERNAL_ERROR;
                    }
                    row_0 = row_0
                        .offset(
                            (avifImagePlaneRowBytes(dstImage, c) as usize)
                                .wrapping_mul(y as usize) as isize,
                        );
                    if avifImageUsesU16(dstImage) != 0 {
                        *(row_0 as *mut u16).offset(x as isize) = *stack
                            .offset(0 as i32 as isize) as u16;
                    } else {
                        *row_0.offset(x as isize) = *stack
                            .offset(0 as i32 as isize) as u8;
                    }
                    x = x.wrapping_add(1);
                }
                y = y.wrapping_add(1);
            }
        }
        c += 1;
    }
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageApplyExpression")]
pub unsafe extern "C" fn avifImageApplyExpression(
    mut dstImage: *mut avifImage,
    mut bitDepth: avifSampleTransformBitDepth,
    mut expression: *const avifSampleTransformExpression,
    mut numInputImageItems: u8,
    mut inputImageItems: *mut *const avifImage,
    mut planes: avifPlanesFlags,
) -> avifResult {
    if avifSampleTransformExpressionIsValid(expression, numInputImageItems as u32)
        == 0
    {
        return AVIF_RESULT_INTERNAL_ERROR;
    }
    let skipColor: avifBool = (planes
        & AVIF_PLANES_YUV as i32 as avifPlanesFlags == 0)
        as i32;
    let skipAlpha: avifBool = (planes
        & AVIF_PLANES_A as i32 as avifPlanesFlags == 0) as i32;
    let mut c: i32 = AVIF_CHAN_Y as i32;
    while c <= AVIF_CHAN_A as i32 {
        let alpha: avifBool = (c == AVIF_CHAN_A as i32) as i32;
        if !(skipColor != 0 && alpha == 0 || skipAlpha != 0 && alpha != 0) {
            let planeWidth: u32 = avifImagePlaneWidth(dstImage, c) as u32;
            let planeHeight: u32 = avifImagePlaneHeight(dstImage, c) as u32;
            let mut i: u32 = 0 as u32;
            while i < numInputImageItems as u32 {
                if !(avifImagePlaneWidth(*inputImageItems.offset(i as isize), c)
                    == planeWidth)
                {
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                if !(avifImagePlaneHeight(*inputImageItems.offset(i as isize), c)
                    == planeHeight)
                {
                    return AVIF_RESULT_BMFF_PARSE_FAILED;
                }
                i = i.wrapping_add(1);
            }
        }
        c += 1;
    }
    if bitDepth as u32
        == AVIF_SAMPLE_TRANSFORM_BIT_DEPTH_32 as i32 as u32
    {
        let mut stackCapacity: u32 = ((*expression).count)
            .wrapping_div(2 as u32)
            .wrapping_add(1 as u32);
        let mut stack: *mut i32 = avifAlloc(
            (stackCapacity as usize)
                .wrapping_mul(::core::mem::size_of::<i32>() as usize),
        ) as *mut i32;
        if stack.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let result: avifResult = avifImageApplyExpression32b(
            dstImage,
            expression,
            inputImageItems,
            planes,
            stack,
            stackCapacity,
        ) as avifResult;
        avifFree(stack as *mut core::ffi::c_void);
        return result;
    }
    return AVIF_RESULT_NOT_IMPLEMENTED;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageApplyOperations")]
pub unsafe extern "C" fn avifImageApplyOperations(
    mut dstImage: *mut avifImage,
    mut bitDepth: avifSampleTransformBitDepth,
    mut numTokens: u32,
    mut tokens: *const avifSampleTransformToken,
    mut numInputImageItems: u8,
    mut inputImageItems: *mut *const avifImage,
    mut planes: avifPlanesFlags,
) -> avifResult {
    let mut expression: avifSampleTransformExpression = {
        let mut init = avifSampleTransformExpression {
            tokens: 0 as *mut avifSampleTransformToken,
            elementSize: 0,
            count: 0,
            capacity: 0,
        };
        init
    };
    if avifArrayCreate(
        &mut expression as *mut avifSampleTransformExpression as *mut core::ffi::c_void,
        ::core::mem::size_of::<avifSampleTransformToken>() as u32,
        numTokens,
    ) == 0
    {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    let mut t: u32 = 0 as u32;
    while t < numTokens {
        let mut token: *mut avifSampleTransformToken = avifArrayPush(
            &mut expression as *mut avifSampleTransformExpression
                as *mut core::ffi::c_void,
        ) as *mut avifSampleTransformToken;
        if token.is_null() {
            return AVIF_RESULT_INTERNAL_ERROR;
        }
        *token = *tokens.offset(t as isize);
        t = t.wrapping_add(1);
    }
    let result: avifResult = avifImageApplyExpression(
        dstImage,
        bitDepth,
        &mut expression,
        numInputImageItems,
        inputImageItems,
        planes,
    ) as avifResult;
    avifArrayDestroy(
        &mut expression as *mut avifSampleTransformExpression as *mut core::ffi::c_void,
    );
    return result;
}
