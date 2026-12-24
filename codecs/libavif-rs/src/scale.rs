// Copyright 2021 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/scale.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifFree")]
    fn avifFree(p: *mut core::ffi::c_void);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifResultToString")]
    fn avifResultToString(result: avifResult) -> *const core::ffi::c_char;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifDiagnosticsClearError")]
    fn avifDiagnosticsClearError(diag: *mut avifDiagnostics);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifImageAllocatePlanes")]
    fn avifImageAllocatePlanes(
        image: *mut avifImage,
        planes: avifPlanesFlags,
    ) -> avifResult;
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
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifDimensionsTooLarge")]
    fn avifDimensionsTooLarge(
        width: u32,
        height: u32,
        imageSizeLimit: u32,
        imageDimensionLimit: u32,
    ) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifDiagnosticsPrintf")]
    fn avifDiagnosticsPrintf(
        diag: *mut avifDiagnostics,
        format: *const core::ffi::c_char,
        ...
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScalePlane")]
    fn ScalePlane(
        src: *const u8,
        src_stride: i32,
        src_width: i32,
        src_height: i32,
        dst: *mut u8,
        dst_stride: i32,
        dst_width: i32,
        dst_height: i32,
        filtering: FilterMode,
    ) -> i32;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_ScalePlane_12")]
    fn ScalePlane_12(
        src: *const u16,
        src_stride: i32,
        src_width: i32,
        src_height: i32,
        dst: *mut u16,
        dst_stride: i32,
        dst_width: i32,
        dst_height: i32,
        filtering: FilterMode,
    ) -> i32;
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
pub type FilterMode = u32;
pub const kFilterBox: FilterMode = 3;
pub const kFilterBilinear: FilterMode = 2;
pub const kFilterLinear: FilterMode = 1;
pub const kFilterNone: FilterMode = 0;
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const AVIF_FALSE: i32 = 0 as i32;
pub const AVIF_DEFAULT_IMAGE_SIZE_LIMIT: i32 = 16384 as i32
    * 16384 as i32;
pub const AVIF_DEFAULT_IMAGE_DIMENSION_LIMIT: i32 = 32768
    as i32;
pub const AVIF_PLANE_COUNT_YUV: i32 = 3 as i32;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageScaleWithLimit")]
pub unsafe extern "C" fn avifImageScaleWithLimit(
    mut image: *mut avifImage,
    mut dstWidth: u32,
    mut dstHeight: u32,
    mut imageSizeLimit: u32,
    mut imageDimensionLimit: u32,
    mut diag: *mut avifDiagnostics,
) -> avifResult {
    let mut current_block: u64;
    if (*image).width == dstWidth && (*image).height == dstHeight {
        return AVIF_RESULT_OK;
    }
    if dstWidth == 0 as u32 || dstHeight == 0 as u32 {
        avifDiagnosticsPrintf(
            diag,
            b"avifImageScaleWithLimit requested invalid dst dimensions [%ux%u]\0"
                as *const u8 as *const core::ffi::c_char,
            dstWidth,
            dstHeight,
        );
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if avifDimensionsTooLarge(dstWidth, dstHeight, imageSizeLimit, imageDimensionLimit)
        != 0
    {
        avifDiagnosticsPrintf(
            diag,
            b"avifImageScaleWithLimit requested dst dimensions that are too large [%ux%u]\0"
                as *const u8 as *const core::ffi::c_char,
            dstWidth,
            dstHeight,
        );
        return AVIF_RESULT_NOT_IMPLEMENTED;
    }
    let mut srcYUVPlanes: [*mut u8; 3] = [0 as *mut u8; 3];
    let mut srcYUVRowBytes: [u32; 3] = [0; 3];
    let mut i: i32 = 0 as i32;
    while i < AVIF_PLANE_COUNT_YUV {
        srcYUVPlanes[i as usize] = (*image).yuvPlanes[i as usize];
        (*image).yuvPlanes[i as usize] = 0 as *mut u8;
        srcYUVRowBytes[i as usize] = (*image).yuvRowBytes[i as usize];
        (*image).yuvRowBytes[i as usize] = 0 as u32;
        i += 1;
    }
    let srcImageOwnsYUVPlanes: avifBool = (*image).imageOwnsYUVPlanes;
    (*image).imageOwnsYUVPlanes = AVIF_FALSE as avifBool;
    let mut srcAlphaPlane: *mut u8 = (*image).alphaPlane;
    (*image).alphaPlane = 0 as *mut u8;
    let mut srcAlphaRowBytes: u32 = (*image).alphaRowBytes;
    (*image).alphaRowBytes = 0 as u32;
    let srcImageOwnsAlphaPlane: avifBool = (*image).imageOwnsAlphaPlane;
    (*image).imageOwnsAlphaPlane = AVIF_FALSE as avifBool;
    let srcWidth: u32 = (*image).width;
    let srcHeight: u32 = (*image).height;
    let srcUVWidth: u32 = avifImagePlaneWidth(
        image,
        AVIF_CHAN_U as i32,
    ) as u32;
    let srcUVHeight: u32 = avifImagePlaneHeight(
        image,
        AVIF_CHAN_U as i32,
    ) as u32;
    (*image).width = dstWidth;
    (*image).height = dstHeight;
    let mut result: avifResult = AVIF_RESULT_OK;
    if !(srcYUVPlanes[0 as i32 as usize]).is_null()
        || !srcAlphaPlane.is_null()
    {
        if srcWidth > 16384 as u32 {
            avifDiagnosticsPrintf(
                diag,
                b"avifImageScaleWithLimit requested invalid width scale for libyuv [%u -> %u]\0"
                    as *const u8 as *const core::ffi::c_char,
                srcWidth,
                dstWidth,
            );
            result = AVIF_RESULT_NOT_IMPLEMENTED;
            current_block = 0;
        } else if srcHeight > 16384 as u32 {
            avifDiagnosticsPrintf(
                diag,
                b"avifImageScaleWithLimit requested invalid height scale for libyuv [%u -> %u]\0"
                    as *const u8 as *const core::ffi::c_char,
                srcHeight,
                dstHeight,
            );
            result = AVIF_RESULT_NOT_IMPLEMENTED;
            current_block = 0;
        } else {
            current_block = 1;
        }
    } else {
        current_block = 1;
    }
    match current_block {
        1 => {
            if !(srcYUVPlanes[0 as i32 as usize]).is_null() {
                let allocationResult: avifResult = avifImageAllocatePlanes(
                    image,
                    AVIF_PLANES_YUV as i32 as avifPlanesFlags,
                ) as avifResult;
                if allocationResult as u32
                    != AVIF_RESULT_OK as i32 as u32
                {
                    avifDiagnosticsPrintf(
                        diag,
                        b"Allocation of YUV planes failed: %s\0" as *const u8
                            as *const core::ffi::c_char,
                        avifResultToString(allocationResult),
                    );
                    result = AVIF_RESULT_OUT_OF_MEMORY;
                    current_block = 0;
                } else {
                    let mut i_0: i32 = 0 as i32;
                    loop {
                        if !(i_0 < AVIF_PLANE_COUNT_YUV) {
                            current_block = 2;
                            break;
                        }
                        if !(srcYUVPlanes[i_0 as usize]).is_null() {
                            let srcW: u32 = if i_0
                                == AVIF_CHAN_Y as i32
                            {
                                srcWidth
                            } else {
                                srcUVWidth
                            };
                            let srcH: u32 = if i_0
                                == AVIF_CHAN_Y as i32
                            {
                                srcHeight
                            } else {
                                srcUVHeight
                            };
                            let dstW: u32 = avifImagePlaneWidth(image, i_0)
                                as u32;
                            let dstH: u32 = avifImagePlaneHeight(image, i_0)
                                as u32;
                            if (*image).depth > 8 as u32 {
                                let srcPlane: *mut u16 = srcYUVPlanes[i_0 as usize]
                                    as *mut u16;
                                let srcStride: u32 = (srcYUVRowBytes[i_0 as usize])
                                    .wrapping_div(2 as u32);
                                let dstPlane: *mut u16 = (*image)
                                    .yuvPlanes[i_0 as usize] as *mut u16;
                                let dstStride: u32 = ((*image)
                                    .yuvRowBytes[i_0 as usize])
                                    .wrapping_div(2 as u32);
                                let failure: i32 = ScalePlane_12(
                                    srcPlane,
                                    srcStride as i32,
                                    srcW as i32,
                                    srcH as i32,
                                    dstPlane,
                                    dstStride as i32,
                                    dstW as i32,
                                    dstH as i32,
                                    kFilterBox,
                                ) as i32;
                                if failure != 0 {
                                    avifDiagnosticsPrintf(
                                        diag,
                                        b"ScalePlane_12() failed (%d)\0" as *const u8
                                            as *const core::ffi::c_char,
                                        failure,
                                    );
                                    result = (if failure == 1 as i32 {
                                        AVIF_RESULT_OUT_OF_MEMORY as i32
                                    } else {
                                        AVIF_RESULT_UNKNOWN_ERROR as i32
                                    }) as avifResult;
                                    current_block = 0;
                                    break;
                                }
                            } else {
                                let srcPlane_0: *mut u8 = srcYUVPlanes[i_0 as usize];
                                let srcStride_0: u32 = srcYUVRowBytes[i_0 as usize];
                                let dstPlane_0: *mut u8 = (*image)
                                    .yuvPlanes[i_0 as usize];
                                let dstStride_0: u32 = (*image)
                                    .yuvRowBytes[i_0 as usize];
                                let failure_0: i32 = ScalePlane(
                                    srcPlane_0,
                                    srcStride_0 as i32,
                                    srcW as i32,
                                    srcH as i32,
                                    dstPlane_0,
                                    dstStride_0 as i32,
                                    dstW as i32,
                                    dstH as i32,
                                    kFilterBox,
                                ) as i32;
                                if failure_0 != 0 {
                                    avifDiagnosticsPrintf(
                                        diag,
                                        b"ScalePlane() failed (%d)\0" as *const u8
                                            as *const core::ffi::c_char,
                                        failure_0,
                                    );
                                    result = (if failure_0 == 1 as i32 {
                                        AVIF_RESULT_OUT_OF_MEMORY as i32
                                    } else {
                                        AVIF_RESULT_UNKNOWN_ERROR as i32
                                    }) as avifResult;
                                    current_block = 0;
                                    break;
                                }
                            }
                        }
                        i_0 += 1;
                    }
                }
            } else {
                current_block = 2;
            }
            match current_block {
                0 => {}
                _ => {
                    if !srcAlphaPlane.is_null() {
                        let allocationResult_0: avifResult = avifImageAllocatePlanes(
                            image,
                            AVIF_PLANES_A as i32 as avifPlanesFlags,
                        ) as avifResult;
                        if allocationResult_0 as u32
                            != AVIF_RESULT_OK as i32 as u32
                        {
                            avifDiagnosticsPrintf(
                                diag,
                                b"Allocation of alpha plane failed: %s\0" as *const u8
                                    as *const core::ffi::c_char,
                                avifResultToString(allocationResult_0),
                            );
                            result = AVIF_RESULT_OUT_OF_MEMORY;
                        } else if (*image).depth > 8 as u32 {
                            let srcPlane_1: *mut u16 = srcAlphaPlane
                                as *mut u16;
                            let srcStride_1: u32 = srcAlphaRowBytes
                                .wrapping_div(2 as u32);
                            let dstPlane_1: *mut u16 = (*image).alphaPlane
                                as *mut u16;
                            let dstStride_1: u32 = ((*image).alphaRowBytes)
                                .wrapping_div(2 as u32);
                            let failure_1: i32 = ScalePlane_12(
                                srcPlane_1,
                                srcStride_1 as i32,
                                srcWidth as i32,
                                srcHeight as i32,
                                dstPlane_1,
                                dstStride_1 as i32,
                                dstWidth as i32,
                                dstHeight as i32,
                                kFilterBox,
                            ) as i32;
                            if failure_1 != 0 {
                                avifDiagnosticsPrintf(
                                    diag,
                                    b"ScalePlane_12() failed (%d)\0" as *const u8
                                        as *const core::ffi::c_char,
                                    failure_1,
                                );
                                result = (if failure_1 == 1 as i32 {
                                    AVIF_RESULT_OUT_OF_MEMORY as i32
                                } else {
                                    AVIF_RESULT_UNKNOWN_ERROR as i32
                                }) as avifResult;
                            }
                        } else {
                            let srcPlane_2: *mut u8 = srcAlphaPlane;
                            let srcStride_2: u32 = srcAlphaRowBytes;
                            let dstPlane_2: *mut u8 = (*image).alphaPlane;
                            let dstStride_2: u32 = (*image).alphaRowBytes;
                            let failure_2: i32 = ScalePlane(
                                srcPlane_2,
                                srcStride_2 as i32,
                                srcWidth as i32,
                                srcHeight as i32,
                                dstPlane_2,
                                dstStride_2 as i32,
                                dstWidth as i32,
                                dstHeight as i32,
                                kFilterBox,
                            ) as i32;
                            if failure_2 != 0 {
                                avifDiagnosticsPrintf(
                                    diag,
                                    b"ScalePlane() failed (%d)\0" as *const u8
                                        as *const core::ffi::c_char,
                                    failure_2,
                                );
                                result = (if failure_2 == 1 as i32 {
                                    AVIF_RESULT_OUT_OF_MEMORY as i32
                                } else {
                                    AVIF_RESULT_UNKNOWN_ERROR as i32
                                }) as avifResult;
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
    if !(srcYUVPlanes[0 as i32 as usize]).is_null()
        && srcImageOwnsYUVPlanes != 0
    {
        let mut i_1: i32 = 0 as i32;
        while i_1 < AVIF_PLANE_COUNT_YUV {
            avifFree(srcYUVPlanes[i_1 as usize] as *mut core::ffi::c_void);
            i_1 += 1;
        }
    }
    if !srcAlphaPlane.is_null() && srcImageOwnsAlphaPlane != 0 {
        avifFree(srcAlphaPlane as *mut core::ffi::c_void);
    }
    return result;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageScale")]
pub unsafe extern "C" fn avifImageScale(
    mut image: *mut avifImage,
    mut dstWidth: u32,
    mut dstHeight: u32,
    mut diag: *mut avifDiagnostics,
) -> avifResult {
    avifDiagnosticsClearError(diag);
    return avifImageScaleWithLimit(
        image,
        dstWidth,
        dstHeight,
        AVIF_DEFAULT_IMAGE_SIZE_LIMIT as u32,
        AVIF_DEFAULT_IMAGE_DIMENSION_LIMIT as u32,
        diag,
    );
}
