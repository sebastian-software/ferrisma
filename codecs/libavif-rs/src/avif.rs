// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/avif.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use crate::codec_aom::{avifCodecCreateAOM, avifCodecVersionAOM};
use crate::codec_dav1d::{avifCodecCreateDav1d, avifCodecVersionDav1d};
use crate::diag::{avifDiagnosticsClearError, avifDiagnosticsPrintf};
use crate::mem::{avifAlloc, avifCalloc, avifFree};
use crate::properties::{avifIsKnownPropertyType, avifIsValidUUID};
use crate::rawdata::{avifRWDataFree, avifRWDataSet};
use crate::utils::{avifArrayCreate, avifArrayDestroy, avifArrayPush, avifFractionAdd, avifFractionSub};
use libc::{memcpy, memmove, memset, strcmp, strlen};

pub type versionFunc = Option<unsafe extern "C" fn() -> *const core::ffi::c_char>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct AvailableCodec {
    pub choice: avifCodecChoice,
    pub type_0: avifCodecType,
    pub name: *const core::ffi::c_char,
    pub version: versionFunc,
    pub create: avifCodecCreateFunc,
    pub flags: u32,
}
pub type avifCodecCreateFunc = Option<unsafe extern "C" fn() -> *mut avifCodec>;
pub const AVIF_VERSION_STRING: [core::ffi::c_char; 6] = unsafe {
    ::core::mem::transmute::<[u8; 6], [core::ffi::c_char; 6]>(*b"1.4.2\0")
};
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifVersion")]
pub unsafe extern "C" fn avifVersion() -> *const core::ffi::c_char {
    return AVIF_VERSION_STRING.as_ptr();
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifPixelFormatToString")]
pub unsafe extern "C" fn avifPixelFormatToString(
    mut format: avifPixelFormat,
) -> *const core::ffi::c_char {
    match format as u32 {
        1 => return b"YUV444\0" as *const u8 as *const core::ffi::c_char,
        3 => return b"YUV420\0" as *const u8 as *const core::ffi::c_char,
        2 => return b"YUV422\0" as *const u8 as *const core::ffi::c_char,
        4 => return b"YUV400\0" as *const u8 as *const core::ffi::c_char,
        0 | 5 | _ => {}
    }
    return b"Unknown\0" as *const u8 as *const core::ffi::c_char;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGetPixelFormatInfo")]
pub unsafe extern "C" fn avifGetPixelFormatInfo(
    mut format: avifPixelFormat,
    mut info: *mut avifPixelFormatInfo,
) {
    memset(
        info as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifPixelFormatInfo>() as usize,
    );
    match format as u32 {
        1 => {
            (*info).chromaShiftX = 0 as i32;
            (*info).chromaShiftY = 0 as i32;
        }
        2 => {
            (*info).chromaShiftX = 1 as i32;
            (*info).chromaShiftY = 0 as i32;
        }
        3 => {
            (*info).chromaShiftX = 1 as i32;
            (*info).chromaShiftY = 1 as i32;
        }
        4 => {
            (*info).monochrome = AVIF_TRUE;
            (*info).chromaShiftX = 1 as i32;
            (*info).chromaShiftY = 1 as i32;
        }
        0 | 5 | _ => {}
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifResultToString")]
pub unsafe extern "C" fn avifResultToString(
    mut result: avifResult,
) -> *const core::ffi::c_char {
    match result as u32 {
        0 => return b"OK\0" as *const u8 as *const core::ffi::c_char,
        2 => return b"Invalid ftyp\0" as *const u8 as *const core::ffi::c_char,
        3 => return b"No content\0" as *const u8 as *const core::ffi::c_char,
        4 => return b"No YUV format selected\0" as *const u8 as *const core::ffi::c_char,
        5 => return b"Reformat failed\0" as *const u8 as *const core::ffi::c_char,
        6 => return b"Unsupported depth\0" as *const u8 as *const core::ffi::c_char,
        7 => {
            return b"Encoding of color planes failed\0" as *const u8
                as *const core::ffi::c_char;
        }
        8 => {
            return b"Encoding of alpha plane failed\0" as *const u8
                as *const core::ffi::c_char;
        }
        9 => return b"BMFF parsing failed\0" as *const u8 as *const core::ffi::c_char,
        10 => {
            return b"Missing or empty image item\0" as *const u8
                as *const core::ffi::c_char;
        }
        11 => {
            return b"Decoding of color planes failed\0" as *const u8
                as *const core::ffi::c_char;
        }
        12 => {
            return b"Decoding of alpha plane failed\0" as *const u8
                as *const core::ffi::c_char;
        }
        13 => {
            return b"Color and alpha planes size mismatch\0" as *const u8
                as *const core::ffi::c_char;
        }
        14 => {
            return b"Plane sizes don't match ispe values\0" as *const u8
                as *const core::ffi::c_char;
        }
        15 => return b"No codec available\0" as *const u8 as *const core::ffi::c_char,
        16 => return b"No images remaining\0" as *const u8 as *const core::ffi::c_char,
        17 => return b"Invalid Exif payload\0" as *const u8 as *const core::ffi::c_char,
        18 => return b"Invalid image grid\0" as *const u8 as *const core::ffi::c_char,
        19 => {
            return b"Invalid codec-specific option\0" as *const u8
                as *const core::ffi::c_char;
        }
        20 => return b"Truncated data\0" as *const u8 as *const core::ffi::c_char,
        21 => return b"IO not set\0" as *const u8 as *const core::ffi::c_char,
        22 => return b"IO Error\0" as *const u8 as *const core::ffi::c_char,
        23 => return b"Waiting on IO\0" as *const u8 as *const core::ffi::c_char,
        24 => return b"Invalid argument\0" as *const u8 as *const core::ffi::c_char,
        25 => return b"Not implemented\0" as *const u8 as *const core::ffi::c_char,
        26 => return b"Out of memory\0" as *const u8 as *const core::ffi::c_char,
        27 => {
            return b"Cannot change some setting during encoding\0" as *const u8
                as *const core::ffi::c_char;
        }
        28 => {
            return b"The image is incompatible with already encoded images\0"
                as *const u8 as *const core::ffi::c_char;
        }
        29 => return b"Internal error\0" as *const u8 as *const core::ffi::c_char,
        30 => {
            return b"Encoding of gain map planes failed\0" as *const u8
                as *const core::ffi::c_char;
        }
        31 => {
            return b"Decoding of gain map planes failed\0" as *const u8
                as *const core::ffi::c_char;
        }
        32 => {
            return b"Invalid tone mapped image item\0" as *const u8
                as *const core::ffi::c_char;
        }
        33 => {
            return b"Encoding of sample transformed image failed\0" as *const u8
                as *const core::ffi::c_char;
        }
        34 => {
            return b"Decoding of sample transformed image failed\0" as *const u8
                as *const core::ffi::c_char;
        }
        1 | _ => {}
    }
    return b"Unknown Error\0" as *const u8 as *const core::ffi::c_char;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifProgressiveStateToString")]
pub unsafe extern "C" fn avifProgressiveStateToString(
    mut progressiveState: avifProgressiveState,
) -> *const core::ffi::c_char {
    match progressiveState as u32 {
        0 => return b"Unavailable\0" as *const u8 as *const core::ffi::c_char,
        1 => return b"Available\0" as *const u8 as *const core::ffi::c_char,
        2 => return b"Active\0" as *const u8 as *const core::ffi::c_char,
        _ => {}
    }
    return b"Unknown\0" as *const u8 as *const core::ffi::c_char;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageSetDefaults")]
pub unsafe extern "C" fn avifImageSetDefaults(mut image: *mut avifImage) {
    memset(
        image as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifImage>() as usize,
    );
    (*image).yuvRange = AVIF_RANGE_FULL;
    (*image).colorPrimaries = AVIF_COLOR_PRIMARIES_UNSPECIFIED as i32
        as avifColorPrimaries;
    (*image).transferCharacteristics = AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED
        as i32 as avifTransferCharacteristics;
    (*image).matrixCoefficients = AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED
        as i32 as avifMatrixCoefficients;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageCreate")]
pub unsafe extern "C" fn avifImageCreate(
    mut width: u32,
    mut height: u32,
    mut depth: u32,
    mut yuvFormat: avifPixelFormat,
) -> *mut avifImage {
    if !(depth <= 16 as u32) {
        return 0 as *mut avifImage;
    }
    if !(yuvFormat as i32 >= AVIF_PIXEL_FORMAT_NONE as i32
        && (yuvFormat as u32)
            < AVIF_PIXEL_FORMAT_COUNT as i32 as u32)
    {
        return 0 as *mut avifImage;
    }
    let mut image: *mut avifImage = avifAlloc(
        ::core::mem::size_of::<avifImage>() as usize,
    ) as *mut avifImage;
    if image.is_null() {
        return 0 as *mut avifImage;
    }
    avifImageSetDefaults(image);
    (*image).width = width;
    (*image).height = height;
    (*image).depth = depth;
    (*image).yuvFormat = yuvFormat;
    return image;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageCreateEmpty")]
pub unsafe extern "C" fn avifImageCreateEmpty() -> *mut avifImage {
    return avifImageCreate(
        0 as u32,
        0 as u32,
        0 as u32,
        AVIF_PIXEL_FORMAT_NONE,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageCopyNoAlloc")]
pub unsafe extern "C" fn avifImageCopyNoAlloc(
    mut dstImage: *mut avifImage,
    mut srcImage: *const avifImage,
) {
    (*dstImage).width = (*srcImage).width;
    (*dstImage).height = (*srcImage).height;
    (*dstImage).depth = (*srcImage).depth;
    (*dstImage).yuvFormat = (*srcImage).yuvFormat;
    (*dstImage).yuvRange = (*srcImage).yuvRange;
    (*dstImage).yuvChromaSamplePosition = (*srcImage).yuvChromaSamplePosition;
    (*dstImage).alphaPremultiplied = (*srcImage).alphaPremultiplied;
    (*dstImage).colorPrimaries = (*srcImage).colorPrimaries;
    (*dstImage).transferCharacteristics = (*srcImage).transferCharacteristics;
    (*dstImage).matrixCoefficients = (*srcImage).matrixCoefficients;
    (*dstImage).clli = (*srcImage).clli;
    (*dstImage).transformFlags = (*srcImage).transformFlags;
    (*dstImage).pasp = (*srcImage).pasp;
    (*dstImage).clap = (*srcImage).clap;
    (*dstImage).irot = (*srcImage).irot;
    (*dstImage).imir = (*srcImage).imir;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageCopySamples")]
pub unsafe extern "C" fn avifImageCopySamples(
    mut dstImage: *mut avifImage,
    mut srcImage: *const avifImage,
    mut planes: avifPlanesFlags,
) {
    planes & AVIF_PLANES_YUV as i32 as avifPlanesFlags != 0;
    let bytesPerPixel: usize = (if avifImageUsesU16(srcImage) != 0 {
        2 as i32
    } else {
        1 as i32
    }) as usize;
    let skipColor: avifBool = (planes
        & AVIF_PLANES_YUV as i32 as avifPlanesFlags == 0)
        as i32;
    let skipAlpha: avifBool = (planes
        & AVIF_PLANES_A as i32 as avifPlanesFlags == 0) as i32;
    let mut c: i32 = AVIF_CHAN_Y as i32;
    while c <= AVIF_CHAN_A as i32 {
        let alpha: avifBool = (c == AVIF_CHAN_A as i32) as i32;
        if !(skipColor != 0 && alpha == 0 || skipAlpha != 0 && alpha != 0) {
            let planeWidth: u32 = avifImagePlaneWidth(srcImage, c) as u32;
            let planeHeight: u32 = avifImagePlaneHeight(srcImage, c) as u32;
            let mut srcRow: *const u8 = avifImagePlane(srcImage, c);
            let mut dstRow: *mut u8 = avifImagePlane(dstImage, c);
            let srcRowBytes: u32 = avifImagePlaneRowBytes(srcImage, c) as u32;
            let dstRowBytes: u32 = avifImagePlaneRowBytes(dstImage, c) as u32;
            if !srcRow.is_null() {
                let planeWidthBytes: usize = (planeWidth as usize)
                    .wrapping_mul(bytesPerPixel);
                let mut y: u32 = 0 as u32;
                while y < planeHeight {
                    memcpy(
                        dstRow as *mut core::ffi::c_void,
                        srcRow as *const core::ffi::c_void,
                        planeWidthBytes,
                    );
                    srcRow = srcRow.offset(srcRowBytes as isize);
                    dstRow = dstRow.offset(dstRowBytes as isize);
                    y = y.wrapping_add(1);
                }
            }
        }
        c += 1;
    }
}
unsafe extern "C" fn avifImageCopyProperties(
    mut dstImage: *mut avifImage,
    mut srcImage: *const avifImage,
) -> avifResult {
    let mut i: usize = 0 as usize;
    while i < (*dstImage).numProperties {
        avifRWDataFree(&mut (*((*dstImage).properties).offset(i as isize)).boxPayload);
        i = i.wrapping_add(1);
    }
    avifFree((*dstImage).properties as *mut core::ffi::c_void);
    (*dstImage).properties = 0 as *mut avifImageItemProperty;
    (*dstImage).numProperties = 0 as usize;
    if (*srcImage).numProperties != 0 as usize {
        (*dstImage).properties = avifCalloc(
            (*srcImage).numProperties,
            ::core::mem::size_of::<avifImageItemProperty>() as usize,
        ) as *mut avifImageItemProperty;
        if ((*dstImage).properties).is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        (*dstImage).numProperties = (*srcImage).numProperties;
        let mut i_0: usize = 0 as usize;
        while i_0 < (*srcImage).numProperties {
            memcpy(
                ((*((*dstImage).properties).offset(i_0 as isize)).boxtype).as_mut_ptr()
                    as *mut core::ffi::c_void,
                ((*((*srcImage).properties).offset(i_0 as isize)).boxtype).as_mut_ptr()
                    as *const core::ffi::c_void,
                ::core::mem::size_of::<[u8; 4]>() as usize,
            );
            memcpy(
                ((*((*dstImage).properties).offset(i_0 as isize)).usertype).as_mut_ptr()
                    as *mut core::ffi::c_void,
                ((*((*srcImage).properties).offset(i_0 as isize)).usertype).as_mut_ptr()
                    as *const core::ffi::c_void,
                ::core::mem::size_of::<[u8; 16]>() as usize,
            );
            let result__: avifResult = avifRWDataSet(
                &mut (*((*dstImage).properties).offset(i_0 as isize)).boxPayload,
                (*((*srcImage).properties).offset(i_0 as isize)).boxPayload.data,
                (*((*srcImage).properties).offset(i_0 as isize)).boxPayload.size,
            ) as avifResult;
            if result__ as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result__;
            }
            i_0 = i_0.wrapping_add(1);
        }
    }
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageCopy")]
pub unsafe extern "C" fn avifImageCopy(
    mut dstImage: *mut avifImage,
    mut srcImage: *const avifImage,
    mut planes: avifPlanesFlags,
) -> avifResult {
    if !(dstImage != srcImage as *mut avifImage) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    avifImageFreePlanes(
        dstImage,
        AVIF_PLANES_ALL as i32 as avifPlanesFlags,
    );
    avifImageCopyNoAlloc(dstImage, srcImage);
    let result__: avifResult = avifImageSetProfileICC(
        dstImage,
        (*srcImage).icc.data,
        (*srcImage).icc.size,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    let result___0: avifResult = avifRWDataSet(
        &mut (*dstImage).exif,
        (*srcImage).exif.data,
        (*srcImage).exif.size,
    ) as avifResult;
    if result___0 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___0;
    }
    let result___1: avifResult = avifImageSetMetadataXMP(
        dstImage,
        (*srcImage).xmp.data,
        (*srcImage).xmp.size,
    ) as avifResult;
    if result___1 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___1;
    }
    let result___2: avifResult = avifImageCopyProperties(dstImage, srcImage)
        as avifResult;
    if result___2 as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result___2;
    }
    if planes & AVIF_PLANES_YUV as i32 as avifPlanesFlags != 0
        && !((*srcImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize]).is_null()
    {
        if (*srcImage).yuvFormat as u32
            != AVIF_PIXEL_FORMAT_YUV400 as i32 as u32
            && (((*srcImage).yuvPlanes[AVIF_CHAN_U as i32 as usize])
                .is_null()
                || ((*srcImage).yuvPlanes[AVIF_CHAN_V as i32 as usize])
                    .is_null())
        {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        let allocationResult: avifResult = avifImageAllocatePlanes(
            dstImage,
            AVIF_PLANES_YUV as i32 as avifPlanesFlags,
        ) as avifResult;
        if allocationResult as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return allocationResult;
        }
    }
    if planes & AVIF_PLANES_A as i32 as avifPlanesFlags != 0
        && !((*srcImage).alphaPlane).is_null()
    {
        let allocationResult_0: avifResult = avifImageAllocatePlanes(
            dstImage,
            AVIF_PLANES_A as i32 as avifPlanesFlags,
        ) as avifResult;
        if allocationResult_0 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return allocationResult_0;
        }
    }
    avifImageCopySamples(dstImage, srcImage, planes);
    if !((*srcImage).gainMap).is_null() {
        if ((*dstImage).gainMap).is_null() {
            (*dstImage).gainMap = avifGainMapCreate();
            if ((*dstImage).gainMap).is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
        }
        let mut c: i32 = 0 as i32;
        while c < 3 as i32 {
            (*(*dstImage).gainMap).gainMapMin[c as usize] = (*(*srcImage).gainMap)
                .gainMapMin[c as usize];
            (*(*dstImage).gainMap).gainMapMax[c as usize] = (*(*srcImage).gainMap)
                .gainMapMax[c as usize];
            (*(*dstImage).gainMap).gainMapGamma[c as usize] = (*(*srcImage).gainMap)
                .gainMapGamma[c as usize];
            (*(*dstImage).gainMap).baseOffset[c as usize] = (*(*srcImage).gainMap)
                .baseOffset[c as usize];
            (*(*dstImage).gainMap).alternateOffset[c as usize] = (*(*srcImage).gainMap)
                .alternateOffset[c as usize];
            c += 1;
        }
        (*(*dstImage).gainMap).baseHdrHeadroom = (*(*srcImage).gainMap).baseHdrHeadroom;
        (*(*dstImage).gainMap).alternateHdrHeadroom = (*(*srcImage).gainMap)
            .alternateHdrHeadroom;
        (*(*dstImage).gainMap).useBaseColorSpace = (*(*srcImage).gainMap)
            .useBaseColorSpace;
        let result___3: avifResult = avifRWDataSet(
            &mut (*(*dstImage).gainMap).altICC,
            (*(*srcImage).gainMap).altICC.data,
            (*(*srcImage).gainMap).altICC.size,
        ) as avifResult;
        if result___3 as u32
            != AVIF_RESULT_OK as i32 as u32
        {
            return result___3;
        }
        (*(*dstImage).gainMap).altColorPrimaries = (*(*srcImage).gainMap)
            .altColorPrimaries;
        (*(*dstImage).gainMap).altTransferCharacteristics = (*(*srcImage).gainMap)
            .altTransferCharacteristics;
        (*(*dstImage).gainMap).altMatrixCoefficients = (*(*srcImage).gainMap)
            .altMatrixCoefficients;
        (*(*dstImage).gainMap).altDepth = (*(*srcImage).gainMap).altDepth;
        (*(*dstImage).gainMap).altPlaneCount = (*(*srcImage).gainMap).altPlaneCount;
        (*(*dstImage).gainMap).altCLLI = (*(*srcImage).gainMap).altCLLI;
        if !((*(*srcImage).gainMap).image).is_null() {
            if ((*(*dstImage).gainMap).image).is_null() {
                (*(*dstImage).gainMap).image = avifImageCreateEmpty() as *mut avifImage;
                if ((*(*dstImage).gainMap).image).is_null() {
                    return AVIF_RESULT_OUT_OF_MEMORY;
                }
            }
            let result___4: avifResult = avifImageCopy(
                (*(*dstImage).gainMap).image as *mut avifImage,
                (*(*srcImage).gainMap).image,
                planes,
            ) as avifResult;
            if result___4 as u32
                != AVIF_RESULT_OK as i32 as u32
            {
                return result___4;
            }
        } else if !((*(*dstImage).gainMap).image).is_null() {
            avifImageDestroy((*(*dstImage).gainMap).image as *mut avifImage);
            (*(*dstImage).gainMap).image = 0 as *mut avifImage;
        }
    } else if !((*dstImage).gainMap).is_null() {
        avifGainMapDestroy((*dstImage).gainMap);
        (*dstImage).gainMap = 0 as *mut avifGainMap;
    }
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageSetViewRect")]
pub unsafe extern "C" fn avifImageSetViewRect(
    mut dstImage: *mut avifImage,
    mut srcImage: *const avifImage,
    mut rect: *const avifCropRect,
) -> avifResult {
    if !(dstImage != srcImage as *mut avifImage) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let mut formatInfo: avifPixelFormatInfo = avifPixelFormatInfo {
        monochrome: 0,
        chromaShiftX: 0,
        chromaShiftY: 0,
    };
    avifGetPixelFormatInfo((*srcImage).yuvFormat, &mut formatInfo);
    if (*rect).width > (*srcImage).width || (*rect).height > (*srcImage).height
        || (*rect).x > ((*srcImage).width).wrapping_sub((*rect).width)
        || (*rect).y > ((*srcImage).height).wrapping_sub((*rect).height)
    {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if formatInfo.monochrome == 0
        && ((*rect).x & formatInfo.chromaShiftX as u32 != 0
            || (*rect).y & formatInfo.chromaShiftY as u32 != 0)
    {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    avifImageFreePlanes(
        dstImage,
        AVIF_PLANES_ALL as i32 as avifPlanesFlags,
    );
    avifImageCopyNoAlloc(dstImage, srcImage);
    (*dstImage).width = (*rect).width;
    (*dstImage).height = (*rect).height;
    let pixelBytes: u32 = (if (*srcImage).depth > 8 as u32 {
        2 as i32
    } else {
        1 as i32
    }) as u32;
    if !((*srcImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize]).is_null() {
        let mut yuvPlane: i32 = AVIF_CHAN_Y as i32;
        while yuvPlane <= AVIF_CHAN_V as i32 {
            if (*srcImage).yuvRowBytes[yuvPlane as usize] != 0 {
                let planeX: usize = (if yuvPlane == AVIF_CHAN_Y as i32 {
                    (*rect).x
                } else {
                    (*rect).x >> formatInfo.chromaShiftX
                }) as usize;
                let planeY: usize = (if yuvPlane == AVIF_CHAN_Y as i32 {
                    (*rect).y
                } else {
                    (*rect).y >> formatInfo.chromaShiftY
                }) as usize;
                (*dstImage).yuvPlanes[yuvPlane as usize] = ((*srcImage)
                    .yuvPlanes[yuvPlane as usize])
                    .offset(
                        planeY
                            .wrapping_mul(
                                (*srcImage).yuvRowBytes[yuvPlane as usize] as usize,
                            ) as isize,
                    )
                    .offset(planeX.wrapping_mul(pixelBytes as usize) as isize);
                (*dstImage).yuvRowBytes[yuvPlane as usize] = (*srcImage)
                    .yuvRowBytes[yuvPlane as usize];
            }
            yuvPlane += 1;
        }
    }
    if !((*srcImage).alphaPlane).is_null() {
        (*dstImage).alphaPlane = ((*srcImage).alphaPlane)
            .offset(
                ((*rect).y as usize).wrapping_mul((*srcImage).alphaRowBytes as usize)
                    as isize,
            )
            .offset(((*rect).x as usize).wrapping_mul(pixelBytes as usize) as isize);
        (*dstImage).alphaRowBytes = (*srcImage).alphaRowBytes;
    }
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageDestroy")]
pub unsafe extern "C" fn avifImageDestroy(mut image: *mut avifImage) {
    if !((*image).gainMap).is_null() {
        avifGainMapDestroy((*image).gainMap);
    }
    avifImageFreePlanes(image, AVIF_PLANES_ALL as i32 as avifPlanesFlags);
    avifRWDataFree(&mut (*image).icc);
    avifRWDataFree(&mut (*image).exif);
    avifRWDataFree(&mut (*image).xmp);
    let mut i: usize = 0 as usize;
    while i < (*image).numProperties {
        avifRWDataFree(&mut (*((*image).properties).offset(i as isize)).boxPayload);
        i = i.wrapping_add(1);
    }
    avifFree((*image).properties as *mut core::ffi::c_void);
    (*image).properties = 0 as *mut avifImageItemProperty;
    (*image).numProperties = 0 as usize;
    avifFree(image as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageSetProfileICC")]
pub unsafe extern "C" fn avifImageSetProfileICC(
    mut image: *mut avifImage,
    mut icc: *const u8,
    mut iccSize: usize,
) -> avifResult {
    return avifRWDataSet(&mut (*image).icc, icc, iccSize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageSetMetadataXMP")]
pub unsafe extern "C" fn avifImageSetMetadataXMP(
    mut image: *mut avifImage,
    mut xmp: *const u8,
    mut xmpSize: usize,
) -> avifResult {
    return avifRWDataSet(&mut (*image).xmp, xmp, xmpSize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImagePushProperty")]
pub unsafe extern "C" fn avifImagePushProperty(
    mut image: *mut avifImage,
    mut boxtype: *const u8,
    mut usertype: *const u8,
    mut boxPayload: *const u8,
    mut boxPayloadSize: usize,
) -> avifResult {
    if !((*image).numProperties
        < (18446744073709551615 as usize)
            .wrapping_div(::core::mem::size_of::<avifImageItemProperty>() as usize))
    {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let numProperties: usize = ((*image).numProperties).wrapping_add(1 as usize);
    let properties: *mut avifImageItemProperty = avifAlloc(
        numProperties
            .wrapping_mul(::core::mem::size_of::<avifImageItemProperty>() as usize),
    ) as *mut avifImageItemProperty;
    if properties.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    if (*image).numProperties != 0 as usize {
        memcpy(
            properties as *mut core::ffi::c_void,
            (*image).properties as *const core::ffi::c_void,
            ((*image).numProperties)
                .wrapping_mul(::core::mem::size_of::<avifImageItemProperty>() as usize),
        );
    }
    avifFree((*image).properties as *mut core::ffi::c_void);
    (*image).properties = properties;
    (*image).numProperties = numProperties;
    let property: *mut avifImageItemProperty = &mut *((*image).properties)
        .offset(((*image).numProperties).wrapping_sub(1 as usize) as isize)
        as *mut avifImageItemProperty;
    memset(
        property as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifImageItemProperty>() as usize,
    );
    memcpy(
        ((*property).boxtype).as_mut_ptr() as *mut core::ffi::c_void,
        boxtype as *const core::ffi::c_void,
        ::core::mem::size_of::<[u8; 4]>() as usize,
    );
    memcpy(
        ((*property).usertype).as_mut_ptr() as *mut core::ffi::c_void,
        usertype as *const core::ffi::c_void,
        ::core::mem::size_of::<[u8; 16]>() as usize,
    );
    let result__: avifResult = avifRWDataSet(
        &mut (*property).boxPayload,
        boxPayload,
        boxPayloadSize,
    ) as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageAddOpaqueProperty")]
pub unsafe extern "C" fn avifImageAddOpaqueProperty(
    mut image: *mut avifImage,
    mut boxtype: *const u8,
    mut data: *const u8,
    mut dataSize: usize,
) -> avifResult {
    let uuid: [u8; 16] = [
        0 as i32 as u8,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    if avifIsKnownPropertyType(boxtype) != 0 {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    return avifImagePushProperty(image, boxtype, uuid.as_ptr(), data, dataSize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageAddUUIDProperty")]
pub unsafe extern "C" fn avifImageAddUUIDProperty(
    mut image: *mut avifImage,
    mut uuid: *const u8,
    mut data: *const u8,
    mut dataSize: usize,
) -> avifResult {
    let boxtype: [u8; 4] = [
        'u' as i32 as u8,
        'u' as i32 as u8,
        'i' as i32 as u8,
        'd' as i32 as u8,
    ];
    if avifIsValidUUID(uuid) == 0 {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    return avifImagePushProperty(image, boxtype.as_ptr(), uuid, data, dataSize);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageAllocatePlanes")]
pub unsafe extern "C" fn avifImageAllocatePlanes(
    mut image: *mut avifImage,
    mut planes: avifPlanesFlags,
) -> avifResult {
    if (*image).width == 0 as u32 || (*image).height == 0 as u32
        || (*image).depth == 0 as u32 || (*image).depth > 16 as u32
    {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let channelSize: u32 = (if avifImageUsesU16(image) != 0 {
        2 as i32
    } else {
        1 as i32
    }) as u32;
    if (*image).width > u32::MAX.wrapping_div(channelSize) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let fullRowBytes: u32 = channelSize.wrapping_mul((*image).width);
    if (*image).height as isize
        > isize::MAX / fullRowBytes as isize
    {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let fullSize: usize = (fullRowBytes as usize)
        .wrapping_mul((*image).height as usize);
    if planes & AVIF_PLANES_YUV as i32 as avifPlanesFlags != 0
        && (*image).yuvFormat as u32
            != AVIF_PIXEL_FORMAT_NONE as i32 as u32
    {
        let mut info: avifPixelFormatInfo = avifPixelFormatInfo {
            monochrome: 0,
            chromaShiftX: 0,
            chromaShiftY: 0,
        };
        avifGetPixelFormatInfo((*image).yuvFormat, &mut info);
        (*image).imageOwnsYUVPlanes = AVIF_TRUE;
        if ((*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize]).is_null() {
            (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize] = avifAlloc(
                fullSize,
            ) as *mut u8;
            if ((*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize]).is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] = fullRowBytes;
        }
        if info.monochrome == 0 {
            let shiftedW: u32 = (((*image).width as u64)
                .wrapping_add(info.chromaShiftX as u64) >> info.chromaShiftX)
                as u32;
            let shiftedH: u32 = (((*image).height as u64)
                .wrapping_add(info.chromaShiftY as u64) >> info.chromaShiftY)
                as u32;
            let uvRowBytes: u32 = channelSize.wrapping_mul(shiftedW);
            let uvSize: usize = (uvRowBytes as usize).wrapping_mul(shiftedH as usize);
            let mut uvPlane: i32 = AVIF_CHAN_U as i32;
            while uvPlane <= AVIF_CHAN_V as i32 {
                if ((*image).yuvPlanes[uvPlane as usize]).is_null() {
                    (*image).yuvPlanes[uvPlane as usize] = avifAlloc(uvSize)
                        as *mut u8;
                    if ((*image).yuvPlanes[uvPlane as usize]).is_null() {
                        return AVIF_RESULT_OUT_OF_MEMORY;
                    }
                    (*image).yuvRowBytes[uvPlane as usize] = uvRowBytes;
                }
                uvPlane += 1;
            }
        }
    }
    if planes & AVIF_PLANES_A as i32 as avifPlanesFlags != 0 {
        (*image).imageOwnsAlphaPlane = AVIF_TRUE;
        if ((*image).alphaPlane).is_null() {
            (*image).alphaPlane = avifAlloc(fullSize) as *mut u8;
            if ((*image).alphaPlane).is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            (*image).alphaRowBytes = fullRowBytes;
        }
    }
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageFreePlanes")]
pub unsafe extern "C" fn avifImageFreePlanes(
    mut image: *mut avifImage,
    mut planes: avifPlanesFlags,
) {
    if planes & AVIF_PLANES_YUV as i32 as avifPlanesFlags != 0
        && (*image).yuvFormat as u32
            != AVIF_PIXEL_FORMAT_NONE as i32 as u32
    {
        if (*image).imageOwnsYUVPlanes != 0 {
            avifFree(
                (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize]
                    as *mut core::ffi::c_void,
            );
            avifFree(
                (*image).yuvPlanes[AVIF_CHAN_U as i32 as usize]
                    as *mut core::ffi::c_void,
            );
            avifFree(
                (*image).yuvPlanes[AVIF_CHAN_V as i32 as usize]
                    as *mut core::ffi::c_void,
            );
        }
        (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize] = 0 as *mut u8;
        (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] = 0 as u32;
        (*image).yuvPlanes[AVIF_CHAN_U as i32 as usize] = 0 as *mut u8;
        (*image).yuvRowBytes[AVIF_CHAN_U as i32 as usize] = 0 as u32;
        (*image).yuvPlanes[AVIF_CHAN_V as i32 as usize] = 0 as *mut u8;
        (*image).yuvRowBytes[AVIF_CHAN_V as i32 as usize] = 0 as u32;
        (*image).imageOwnsYUVPlanes = AVIF_FALSE;
    }
    if planes & AVIF_PLANES_A as i32 as avifPlanesFlags != 0 {
        if (*image).imageOwnsAlphaPlane != 0 {
            avifFree((*image).alphaPlane as *mut core::ffi::c_void);
        }
        (*image).alphaPlane = 0 as *mut u8;
        (*image).alphaRowBytes = 0 as u32;
        (*image).imageOwnsAlphaPlane = AVIF_FALSE;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageStealPlanes")]
pub unsafe extern "C" fn avifImageStealPlanes(
    mut dstImage: *mut avifImage,
    mut srcImage: *mut avifImage,
    mut planes: avifPlanesFlags,
) {
    avifImageFreePlanes(dstImage, planes);
    if planes & AVIF_PLANES_YUV as i32 as avifPlanesFlags != 0 {
        (*dstImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize] = (*srcImage)
            .yuvPlanes[AVIF_CHAN_Y as i32 as usize];
        (*dstImage).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] = (*srcImage)
            .yuvRowBytes[AVIF_CHAN_Y as i32 as usize];
        (*dstImage).yuvPlanes[AVIF_CHAN_U as i32 as usize] = (*srcImage)
            .yuvPlanes[AVIF_CHAN_U as i32 as usize];
        (*dstImage).yuvRowBytes[AVIF_CHAN_U as i32 as usize] = (*srcImage)
            .yuvRowBytes[AVIF_CHAN_U as i32 as usize];
        (*dstImage).yuvPlanes[AVIF_CHAN_V as i32 as usize] = (*srcImage)
            .yuvPlanes[AVIF_CHAN_V as i32 as usize];
        (*dstImage).yuvRowBytes[AVIF_CHAN_V as i32 as usize] = (*srcImage)
            .yuvRowBytes[AVIF_CHAN_V as i32 as usize];
        (*srcImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize] = 0
            as *mut u8;
        (*srcImage).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] = 0
            as u32;
        (*srcImage).yuvPlanes[AVIF_CHAN_U as i32 as usize] = 0
            as *mut u8;
        (*srcImage).yuvRowBytes[AVIF_CHAN_U as i32 as usize] = 0
            as u32;
        (*srcImage).yuvPlanes[AVIF_CHAN_V as i32 as usize] = 0
            as *mut u8;
        (*srcImage).yuvRowBytes[AVIF_CHAN_V as i32 as usize] = 0
            as u32;
        (*dstImage).yuvFormat = (*srcImage).yuvFormat;
        (*dstImage).imageOwnsYUVPlanes = (*srcImage).imageOwnsYUVPlanes;
        (*srcImage).imageOwnsYUVPlanes = AVIF_FALSE;
    }
    if planes & AVIF_PLANES_A as i32 as avifPlanesFlags != 0 {
        (*dstImage).alphaPlane = (*srcImage).alphaPlane;
        (*dstImage).alphaRowBytes = (*srcImage).alphaRowBytes;
        (*srcImage).alphaPlane = 0 as *mut u8;
        (*srcImage).alphaRowBytes = 0 as u32;
        (*dstImage).imageOwnsAlphaPlane = (*srcImage).imageOwnsAlphaPlane;
        (*srcImage).imageOwnsAlphaPlane = AVIF_FALSE;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageUsesU16")]
pub unsafe extern "C" fn avifImageUsesU16(mut image: *const avifImage) -> avifBool {
    return ((*image).depth > 8 as u32) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageIsOpaque")]
pub unsafe extern "C" fn avifImageIsOpaque(mut image: *const avifImage) -> avifBool {
    if ((*image).alphaPlane).is_null() {
        return AVIF_TRUE;
    }
    let opaqueValue: u32 = ((1 as u32) << (*image).depth)
        .wrapping_sub(1 as u32);
    let mut row: *const u8 = (*image).alphaPlane;
    let mut y: u32 = 0 as u32;
    while y < (*image).height {
        if avifImageUsesU16(image) != 0 {
            let mut row16: *const u16 = row as *const u16;
            let mut x: u32 = 0 as u32;
            while x < (*image).width {
                if *row16.offset(x as isize) as u32 != opaqueValue {
                    return AVIF_FALSE;
                }
                x = x.wrapping_add(1);
            }
        } else {
            let mut x_0: u32 = 0 as u32;
            while x_0 < (*image).width {
                if *row.offset(x_0 as isize) as u32 != opaqueValue {
                    return AVIF_FALSE;
                }
                x_0 = x_0.wrapping_add(1);
            }
        }
        row = row.offset((*image).alphaRowBytes as isize);
        y = y.wrapping_add(1);
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImagePlane")]
pub unsafe extern "C" fn avifImagePlane(
    mut image: *const avifImage,
    mut channel: i32,
) -> *mut u8 {
    if channel == AVIF_CHAN_Y as i32
        || channel == AVIF_CHAN_U as i32
        || channel == AVIF_CHAN_V as i32
    {
        return (*image).yuvPlanes[channel as usize];
    }
    if channel == AVIF_CHAN_A as i32 {
        return (*image).alphaPlane;
    }
    return 0 as *mut u8;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImagePlaneRowBytes")]
pub unsafe extern "C" fn avifImagePlaneRowBytes(
    mut image: *const avifImage,
    mut channel: i32,
) -> u32 {
    if channel == AVIF_CHAN_Y as i32
        || channel == AVIF_CHAN_U as i32
        || channel == AVIF_CHAN_V as i32
    {
        return (*image).yuvRowBytes[channel as usize];
    }
    if channel == AVIF_CHAN_A as i32 {
        return (*image).alphaRowBytes;
    }
    return 0 as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImagePlaneWidth")]
pub unsafe extern "C" fn avifImagePlaneWidth(
    mut image: *const avifImage,
    mut channel: i32,
) -> u32 {
    if channel == AVIF_CHAN_Y as i32 {
        return (*image).width;
    }
    if channel == AVIF_CHAN_U as i32
        || channel == AVIF_CHAN_V as i32
    {
        let mut formatInfo: avifPixelFormatInfo = avifPixelFormatInfo {
            monochrome: 0,
            chromaShiftX: 0,
            chromaShiftY: 0,
        };
        avifGetPixelFormatInfo((*image).yuvFormat, &mut formatInfo);
        if formatInfo.monochrome != 0 {
            return 0 as u32;
        }
        return ((*image).width).wrapping_add(formatInfo.chromaShiftX as u32)
            >> formatInfo.chromaShiftX;
    }
    if channel == AVIF_CHAN_A as i32 && !((*image).alphaPlane).is_null() {
        return (*image).width;
    }
    return 0 as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImagePlaneHeight")]
pub unsafe extern "C" fn avifImagePlaneHeight(
    mut image: *const avifImage,
    mut channel: i32,
) -> u32 {
    if channel == AVIF_CHAN_Y as i32 {
        return (*image).height;
    }
    if channel == AVIF_CHAN_U as i32
        || channel == AVIF_CHAN_V as i32
    {
        let mut formatInfo: avifPixelFormatInfo = avifPixelFormatInfo {
            monochrome: 0,
            chromaShiftX: 0,
            chromaShiftY: 0,
        };
        avifGetPixelFormatInfo((*image).yuvFormat, &mut formatInfo);
        if formatInfo.monochrome != 0 {
            return 0 as u32;
        }
        return ((*image).height).wrapping_add(formatInfo.chromaShiftY as u32)
            >> formatInfo.chromaShiftY;
    }
    if channel == AVIF_CHAN_A as i32 && !((*image).alphaPlane).is_null() {
        return (*image).height;
    }
    return 0 as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifDimensionsTooLarge")]
pub unsafe extern "C" fn avifDimensionsTooLarge(
    mut width: u32,
    mut height: u32,
    mut imageSizeLimit: u32,
    mut imageDimensionLimit: u32,
) -> avifBool {
    if imageSizeLimit != 0 as u32 && width > imageSizeLimit.wrapping_div(height) {
        return AVIF_TRUE;
    }
    if imageDimensionLimit != 0 as u32
        && (width > imageDimensionLimit || height > imageDimensionLimit)
    {
        return AVIF_TRUE;
    }
    return AVIF_FALSE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecDestroy")]
pub unsafe extern "C" fn avifCodecDestroy(mut codec: *mut avifCodec) {
    if !codec.is_null() && ((*codec).destroyInternal).is_some() {
        ((*codec).destroyInternal)
            .expect("non-null function pointer")(codec as *mut avifCodec);
    }
    avifFree(codec as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBFormatIsGray")]
pub unsafe extern "C" fn avifRGBFormatIsGray(mut format: avifRGBFormat) -> avifBool {
    return (format as u32
        == AVIF_RGB_FORMAT_GRAY as i32 as u32
        || format as u32
            == AVIF_RGB_FORMAT_GRAYA as i32 as u32
        || format as u32
            == AVIF_RGB_FORMAT_AGRAY as i32 as u32)
        as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBFormatHasAlpha")]
pub unsafe extern "C" fn avifRGBFormatHasAlpha(mut format: avifRGBFormat) -> avifBool {
    return (format as u32
        != AVIF_RGB_FORMAT_RGB as i32 as u32
        && format as u32
            != AVIF_RGB_FORMAT_BGR as i32 as u32
        && format as u32
            != AVIF_RGB_FORMAT_RGB_565 as i32 as u32
        && format as u32
            != AVIF_RGB_FORMAT_GRAY as i32 as u32)
        as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBFormatChannelCount")]
pub unsafe extern "C" fn avifRGBFormatChannelCount(
    mut format: avifRGBFormat,
) -> u32 {
    if format as u32
        == AVIF_RGB_FORMAT_GRAY as i32 as u32
    {
        return 1 as u32;
    }
    if format as u32
        == AVIF_RGB_FORMAT_GRAYA as i32 as u32
        || format as u32
            == AVIF_RGB_FORMAT_AGRAY as i32 as u32
    {
        return 2 as u32;
    }
    return (if avifRGBFormatHasAlpha(format) != 0 {
        4 as i32
    } else {
        3 as i32
    }) as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBImagePixelSize")]
pub unsafe extern "C" fn avifRGBImagePixelSize(
    mut rgb: *const avifRGBImage,
) -> u32 {
    if (*rgb).format as u32
        == AVIF_RGB_FORMAT_RGB_565 as i32 as u32
    {
        return 2 as u32;
    }
    return (avifRGBFormatChannelCount((*rgb).format))
        .wrapping_mul(
            (if (*rgb).depth > 8 as u32 {
                2 as i32
            } else {
                1 as i32
            }) as u32,
        );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBImageSetDefaults")]
pub unsafe extern "C" fn avifRGBImageSetDefaults(
    mut rgb: *mut avifRGBImage,
    mut image: *const avifImage,
) {
    (*rgb).width = (*image).width;
    (*rgb).height = (*image).height;
    (*rgb).depth = (*image).depth;
    (*rgb).format = AVIF_RGB_FORMAT_RGBA;
    (*rgb).chromaUpsampling = AVIF_CHROMA_UPSAMPLING_AUTOMATIC;
    (*rgb).chromaDownsampling = AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC;
    (*rgb).avoidLibYUV = AVIF_FALSE;
    (*rgb).ignoreAlpha = AVIF_FALSE;
    (*rgb).pixels = 0 as *mut u8;
    (*rgb).rowBytes = 0 as u32;
    (*rgb).alphaPremultiplied = AVIF_FALSE;
    (*rgb).isFloat = AVIF_FALSE;
    (*rgb).maxThreads = 1 as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBImageAllocatePixels")]
pub unsafe extern "C" fn avifRGBImageAllocatePixels(
    mut rgb: *mut avifRGBImage,
) -> avifResult {
    avifRGBImageFreePixels(rgb);
    if (*rgb).width == 0 as u32 || (*rgb).height == 0 as u32 {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let pixelSize: u32 = avifRGBImagePixelSize(rgb) as u32;
    if (*rgb).width > u32::MAX.wrapping_div(pixelSize) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let rowBytes: u32 = ((*rgb).width).wrapping_mul(pixelSize);
    if (*rgb).height as isize > isize::MAX / rowBytes as isize {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    (*rgb).pixels = avifAlloc((rowBytes as usize).wrapping_mul((*rgb).height as usize))
        as *mut u8;
    if ((*rgb).pixels).is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*rgb).rowBytes = rowBytes;
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBImageFreePixels")]
pub unsafe extern "C" fn avifRGBImageFreePixels(mut rgb: *mut avifRGBImage) {
    if !((*rgb).pixels).is_null() {
        avifFree((*rgb).pixels as *mut core::ffi::c_void);
    }
    (*rgb).pixels = 0 as *mut u8;
    (*rgb).rowBytes = 0 as u32;
}
unsafe extern "C" fn calcCenter(mut dim: i32) -> avifFraction {
    let mut f: avifFraction = avifFraction { n: 0, d: 0 };
    f.n = dim >> 1 as i32;
    f.d = 1 as i32 as i32;
    if dim % 2 as i32 != 0 as i32 {
        f.n = dim;
        f.d = 2 as i32 as i32;
    }
    return f;
}
unsafe extern "C" fn overflowsInt32(mut x: i64) -> avifBool {
    return (x < i32::MIN as i64 || x > i32::MAX as i64) as i32;
}
unsafe extern "C" fn avifCropRectIsValid(
    mut cropRect: *const avifCropRect,
    mut imageW: u32,
    mut imageH: u32,
    mut diag: *mut avifDiagnostics,
) -> avifBool {
    if (*cropRect).width == 0 as u32 || (*cropRect).height == 0 as u32 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] crop rect width and height must be nonzero\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    if (*cropRect).x > u32::MAX.wrapping_sub((*cropRect).width)
        || ((*cropRect).x).wrapping_add((*cropRect).width) > imageW
        || (*cropRect).y > u32::MAX.wrapping_sub((*cropRect).height)
        || ((*cropRect).y).wrapping_add((*cropRect).height) > imageH
    {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] crop rect is out of the image's bounds\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCropRectFromCleanApertureBox")]
pub unsafe extern "C" fn avifCropRectFromCleanApertureBox(
    mut cropRect: *mut avifCropRect,
    mut clap: *const avifCleanApertureBox,
    mut imageW: u32,
    mut imageH: u32,
    mut diag: *mut avifDiagnostics,
) -> avifBool {
    avifDiagnosticsClearError(diag);
    let widthN: i32 = (*clap).widthN as i32;
    let widthD: i32 = (*clap).widthD as i32;
    let heightN: i32 = (*clap).heightN as i32;
    let heightD: i32 = (*clap).heightD as i32;
    let horizOffN: i32 = (*clap).horizOffN as i32;
    let horizOffD: i32 = (*clap).horizOffD as i32;
    let vertOffN: i32 = (*clap).vertOffN as i32;
    let vertOffD: i32 = (*clap).vertOffD as i32;
    if widthD <= 0 as i32 || heightD <= 0 as i32 || horizOffD <= 0 as i32
        || vertOffD <= 0 as i32
    {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] clap contains a denominator that is not strictly positive\0"
                as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    if widthN < 0 as i32 || heightN < 0 as i32 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] clap width or height is negative\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    if widthN % widthD != 0 as i32 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] clap width %d/%d is not an integer\0" as *const u8
                as *const core::ffi::c_char,
            widthN,
            widthD,
        );
        return AVIF_FALSE;
    }
    if heightN % heightD != 0 as i32 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] clap height %d/%d is not an integer\0" as *const u8
                as *const core::ffi::c_char,
            heightN,
            heightD,
        );
        return AVIF_FALSE;
    }
    let clapW: i32 = widthN / widthD;
    let clapH: i32 = heightN / heightD;
    if imageW > i32::MAX as u32 || imageH > i32::MAX as u32 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] image width %u or height %u is greater than INT32_MAX\0"
                as *const u8 as *const core::ffi::c_char,
            imageW,
            imageH,
        );
        return AVIF_FALSE;
    }
    let mut uncroppedCenterX: avifFraction = calcCenter(imageW as i32);
    let mut uncroppedCenterY: avifFraction = calcCenter(imageH as i32);
    let mut horizOff: avifFraction = avifFraction { n: 0, d: 0 };
    horizOff.n = horizOffN;
    horizOff.d = horizOffD;
    let mut croppedCenterX: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionAdd(uncroppedCenterX, horizOff, &mut croppedCenterX) == 0 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] croppedCenterX overflowed\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    let mut vertOff: avifFraction = avifFraction { n: 0, d: 0 };
    vertOff.n = vertOffN;
    vertOff.d = vertOffD;
    let mut croppedCenterY: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionAdd(uncroppedCenterY, vertOff, &mut croppedCenterY) == 0 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] croppedCenterY overflowed\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    let mut halfW: avifFraction = avifFraction { n: 0, d: 0 };
    halfW.n = clapW;
    halfW.d = 2 as i32 as i32;
    let mut cropX: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionSub(croppedCenterX, halfW, &mut cropX) == 0 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] cropX overflowed\0" as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    if cropX.n % cropX.d != 0 as i32 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] calculated crop X offset %d/%d is not an integer\0" as *const u8
                as *const core::ffi::c_char,
            cropX.n,
            cropX.d,
        );
        return AVIF_FALSE;
    }
    let mut halfH: avifFraction = avifFraction { n: 0, d: 0 };
    halfH.n = clapH;
    halfH.d = 2 as i32 as i32;
    let mut cropY: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionSub(croppedCenterY, halfH, &mut cropY) == 0 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] cropY overflowed\0" as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    if cropY.n % cropY.d != 0 as i32 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] calculated crop Y offset %d/%d is not an integer\0" as *const u8
                as *const core::ffi::c_char,
            cropY.n,
            cropY.d,
        );
        return AVIF_FALSE;
    }
    if cropX.n < 0 as i32 || cropY.n < 0 as i32 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] at least one crop offset is not positive\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    (*cropRect).x = (cropX.n / cropX.d) as u32;
    (*cropRect).y = (cropY.n / cropY.d) as u32;
    (*cropRect).width = clapW as u32;
    (*cropRect).height = clapH as u32;
    return avifCropRectIsValid(cropRect, imageW, imageH, diag);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCleanApertureBoxFromCropRect")]
pub unsafe extern "C" fn avifCleanApertureBoxFromCropRect(
    mut clap: *mut avifCleanApertureBox,
    mut cropRect: *const avifCropRect,
    mut imageW: u32,
    mut imageH: u32,
    mut diag: *mut avifDiagnostics,
) -> avifBool {
    avifDiagnosticsClearError(diag);
    if avifCropRectIsValid(cropRect, imageW, imageH, diag) == 0 {
        return AVIF_FALSE;
    }
    if imageW > i32::MAX as u32 || imageH > i32::MAX as u32 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] image width %u or height %u is greater than INT32_MAX\0"
                as *const u8 as *const core::ffi::c_char,
            imageW,
            imageH,
        );
        return AVIF_FALSE;
    }
    let mut uncroppedCenterX: avifFraction = calcCenter(imageW as i32);
    let mut uncroppedCenterY: avifFraction = calcCenter(imageH as i32);
    if (*cropRect).width > i32::MAX as u32
        || (*cropRect).height > i32::MAX as u32
    {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] crop rect width %u or height %u is greater than INT32_MAX\0"
                as *const u8 as *const core::ffi::c_char,
            (*cropRect).width,
            (*cropRect).height,
        );
        return AVIF_FALSE;
    }
    let mut croppedCenterX: avifFraction = calcCenter((*cropRect).width as i32);
    let croppedCenterXN: i64 = croppedCenterX.n as i64
        + (*cropRect).x as i64 * croppedCenterX.d as i64;
    if overflowsInt32(croppedCenterXN) != 0 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] croppedCenterX overflowed\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    croppedCenterX.n = croppedCenterXN as i32;
    let mut croppedCenterY: avifFraction = calcCenter((*cropRect).height as i32);
    let croppedCenterYN: i64 = croppedCenterY.n as i64
        + (*cropRect).y as i64 * croppedCenterY.d as i64;
    if overflowsInt32(croppedCenterYN) != 0 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] croppedCenterY overflowed\0" as *const u8
                as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    croppedCenterY.n = croppedCenterYN as i32;
    let mut horizOff: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionSub(croppedCenterX, uncroppedCenterX, &mut horizOff) == 0 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] horizOff overflowed\0" as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    let mut vertOff: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionSub(croppedCenterY, uncroppedCenterY, &mut vertOff) == 0 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] vertOff overflowed\0" as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    (*clap).widthN = (*cropRect).width;
    (*clap).widthD = 1 as u32;
    (*clap).heightN = (*cropRect).height;
    (*clap).heightD = 1 as u32;
    (*clap).horizOffN = horizOff.n as u32;
    (*clap).horizOffD = horizOff.d as u32;
    (*clap).vertOffN = vertOff.n as u32;
    (*clap).vertOffD = vertOff.d as u32;
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCropRectRequiresUpsampling")]
pub unsafe extern "C" fn avifCropRectRequiresUpsampling(
    mut cropRect: *const avifCropRect,
    mut yuvFormat: avifPixelFormat,
) -> avifBool {
    return ((yuvFormat as u32
        == AVIF_PIXEL_FORMAT_YUV420 as i32 as u32
        || yuvFormat as u32
            == AVIF_PIXEL_FORMAT_YUV422 as i32 as u32)
        && ((*cropRect).x).wrapping_rem(2 as u32) != 0
        || yuvFormat as u32
            == AVIF_PIXEL_FORMAT_YUV420 as i32 as u32
            && ((*cropRect).y).wrapping_rem(2 as u32) != 0) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCropRectConvertCleanApertureBox")]
pub unsafe extern "C" fn avifCropRectConvertCleanApertureBox(
    mut cropRect: *mut avifCropRect,
    mut clap: *const avifCleanApertureBox,
    mut imageW: u32,
    mut imageH: u32,
    mut yuvFormat: avifPixelFormat,
    mut diag: *mut avifDiagnostics,
) -> avifBool {
    if avifCropRectFromCleanApertureBox(cropRect, clap, imageW, imageH, diag) == 0 {
        return AVIF_FALSE;
    }
    if avifCropRectRequiresUpsampling(cropRect, yuvFormat) != 0 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] crop rect X and Y offsets must be even due to this image's YUV subsampling\0"
                as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCleanApertureBoxConvertCropRect")]
pub unsafe extern "C" fn avifCleanApertureBoxConvertCropRect(
    mut clap: *mut avifCleanApertureBox,
    mut cropRect: *const avifCropRect,
    mut imageW: u32,
    mut imageH: u32,
    mut yuvFormat: avifPixelFormat,
    mut diag: *mut avifDiagnostics,
) -> avifBool {
    if avifCropRectRequiresUpsampling(cropRect, yuvFormat) != 0 {
        avifDiagnosticsPrintf(
            diag,
            b"[Strict] crop rect X and Y offsets must be even due to this image's YUV subsampling\0"
                as *const u8 as *const core::ffi::c_char,
        );
        return AVIF_FALSE;
    }
    return avifCleanApertureBoxFromCropRect(clap, cropRect, imageW, imageH, diag);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifIsAlpha")]
pub unsafe extern "C" fn avifIsAlpha(mut itemCategory: avifItemCategory) -> avifBool {
    if itemCategory as u32
        == AVIF_ITEM_ALPHA as i32 as u32
    {
        return AVIF_TRUE;
    }
    if itemCategory as u32
        >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
            as u32
        && (itemCategory as u32)
            < (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32))
                as u32
    {
        return AVIF_TRUE;
    }
    return AVIF_FALSE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifAreGridDimensionsValid")]
pub unsafe extern "C" fn avifAreGridDimensionsValid(
    mut yuvFormat: avifPixelFormat,
    mut imageW: u32,
    mut imageH: u32,
    mut tileW: u32,
    mut tileH: u32,
    mut diag: *mut avifDiagnostics,
) -> avifBool {
    if tileW < 64 as u32 || tileH < 64 as u32 {
        avifDiagnosticsPrintf(
            diag,
            b"Grid image tile width (%u) or height (%u) cannot be smaller than 64. See MIAF (ISO/IEC 23000-22:2019), Section 7.3.11.4.2\0"
                as *const u8 as *const core::ffi::c_char,
            tileW,
            tileH,
        );
        return AVIF_FALSE;
    }
    if (yuvFormat as u32
        == AVIF_PIXEL_FORMAT_YUV420 as i32 as u32
        || yuvFormat as u32
            == AVIF_PIXEL_FORMAT_YUV422 as i32 as u32)
        && (imageW.wrapping_rem(2 as u32) != 0 as u32
            || tileW.wrapping_rem(2 as u32) != 0 as u32)
        || yuvFormat as u32
            == AVIF_PIXEL_FORMAT_YUV420 as i32 as u32
            && (imageH.wrapping_rem(2 as u32) != 0 as u32
                || tileH.wrapping_rem(2 as u32) != 0 as u32)
    {
        avifDiagnosticsPrintf(
            diag,
            b"Grid image width (%u) or height (%u) or tile width (%u) or height (%u) shall be even if chroma is subsampled in that dimension. See MIAF (ISO/IEC 23000-22:2019), Section 7.3.11.4.2\0"
                as *const u8 as *const core::ffi::c_char,
            imageW,
            imageH,
            tileW,
            tileH,
        );
        return AVIF_FALSE;
    }
    return AVIF_TRUE;
}
unsafe extern "C" fn avifStrdup(
    mut str: *const core::ffi::c_char,
) -> *mut core::ffi::c_char {
    let mut len: usize = strlen(str);
    let mut dup: *mut core::ffi::c_char = avifAlloc(len.wrapping_add(1 as usize))
        as *mut core::ffi::c_char;
    if dup.is_null() {
        return 0 as *mut core::ffi::c_char;
    }
    memcpy(
        dup as *mut core::ffi::c_void,
        str as *const core::ffi::c_void,
        len.wrapping_add(1 as usize),
    );
    return dup;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecSpecificOptionsCreate")]
pub unsafe extern "C" fn avifCodecSpecificOptionsCreate() -> *mut avifCodecSpecificOptions {
    let mut ava: *mut avifCodecSpecificOptions = avifAlloc(
        ::core::mem::size_of::<avifCodecSpecificOptions>() as usize,
    ) as *mut avifCodecSpecificOptions;
    if ava.is_null()
        || avifArrayCreate(
            ava as *mut core::ffi::c_void,
            ::core::mem::size_of::<avifCodecSpecificOption>() as u32,
            4 as u32,
        ) == 0
    {
        avifFree(ava as *mut core::ffi::c_void);
        return 0 as *mut avifCodecSpecificOptions;
    } else {
        return ava
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecSpecificOptionsClear")]
pub unsafe extern "C" fn avifCodecSpecificOptionsClear(
    mut csOptions: *mut avifCodecSpecificOptions,
) {
    let mut i: u32 = 0 as u32;
    while i < (*csOptions).count {
        let mut entry: *mut avifCodecSpecificOption = &mut *((*csOptions).entries)
            .offset(i as isize) as *mut avifCodecSpecificOption;
        avifFree((*entry).key as *mut core::ffi::c_void);
        avifFree((*entry).value as *mut core::ffi::c_void);
        i = i.wrapping_add(1);
    }
    (*csOptions).count = 0 as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecSpecificOptionsDestroy")]
pub unsafe extern "C" fn avifCodecSpecificOptionsDestroy(
    mut csOptions: *mut avifCodecSpecificOptions,
) {
    avifCodecSpecificOptionsClear(csOptions);
    avifArrayDestroy(csOptions as *mut core::ffi::c_void);
    avifFree(csOptions as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecSpecificOptionsSet")]
pub unsafe extern "C" fn avifCodecSpecificOptionsSet(
    mut csOptions: *mut avifCodecSpecificOptions,
    mut key: *const core::ffi::c_char,
    mut value: *const core::ffi::c_char,
) -> avifResult {
    let mut i: u32 = 0 as u32;
    while i < (*csOptions).count {
        let mut entry: *mut avifCodecSpecificOption = &mut *((*csOptions).entries)
            .offset(i as isize) as *mut avifCodecSpecificOption;
        if strcmp((*entry).key, key) == 0 {
            if !value.is_null() {
                let mut newValue: *mut core::ffi::c_char = avifStrdup(value);
                if newValue.is_null() {
                    return AVIF_RESULT_OUT_OF_MEMORY;
                }
                avifFree((*entry).value as *mut core::ffi::c_void);
                (*entry).value = newValue;
            } else {
                avifFree((*entry).key as *mut core::ffi::c_void);
                avifFree((*entry).value as *mut core::ffi::c_void);
                (*csOptions).count = ((*csOptions).count).wrapping_sub(1);
                if (*csOptions).count > 0 as u32 {
                    memmove(
                        &mut *((*csOptions).entries).offset(i as isize)
                            as *mut avifCodecSpecificOption as *mut core::ffi::c_void,
                        &mut *((*csOptions).entries)
                            .offset(i.wrapping_add(1 as u32) as isize)
                            as *mut avifCodecSpecificOption as *const core::ffi::c_void,
                        (((*csOptions).count).wrapping_sub(i) as usize)
                            .wrapping_mul((*csOptions).elementSize as usize),
                    );
                }
            }
            return AVIF_RESULT_OK;
        }
        i = i.wrapping_add(1);
    }
    if !value.is_null() {
        let mut newKey: *mut core::ffi::c_char = avifStrdup(key);
        if newKey.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let mut newValue_0: *mut core::ffi::c_char = avifStrdup(value);
        if newValue_0.is_null() {
            avifFree(newKey as *mut core::ffi::c_void);
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let mut entry_0: *mut avifCodecSpecificOption = avifArrayPush(
            csOptions as *mut core::ffi::c_void,
        ) as *mut avifCodecSpecificOption;
        if entry_0.is_null() {
            avifFree(newKey as *mut core::ffi::c_void);
            avifFree(newValue_0 as *mut core::ffi::c_void);
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        (*entry_0).key = newKey;
        (*entry_0).value = newValue_0;
    }
    return AVIF_RESULT_OK;
}
// The table ends with an entry that is not counted, as in the original.
const availableCodecsCount: i32 = 2;
static mut availableCodecs: [AvailableCodec; availableCodecsCount as usize + 1] = unsafe {
    [
        {
            let mut init = AvailableCodec {
                choice: AVIF_CODEC_CHOICE_DAV1D,
                type_0: AVIF_CODEC_TYPE_AV1,
                name: b"dav1d\0" as *const u8 as *const core::ffi::c_char,
                version: Some(
                    avifCodecVersionDav1d
                        as unsafe extern "C" fn() -> *const core::ffi::c_char,
                ),
                create: Some(
                    avifCodecCreateDav1d as unsafe extern "C" fn() -> *mut avifCodec,
                ),
                flags: AVIF_CODEC_FLAG_CAN_DECODE as i32 as u32,
            };
            init
        },
        {
            let mut init = AvailableCodec {
                choice: AVIF_CODEC_CHOICE_AOM,
                type_0: AVIF_CODEC_TYPE_AV1,
                name: b"aom\0" as *const u8 as *const core::ffi::c_char,
                version: Some(
                    avifCodecVersionAOM
                        as unsafe extern "C" fn() -> *const core::ffi::c_char,
                ),
                create: Some(
                    avifCodecCreateAOM as unsafe extern "C" fn() -> *mut avifCodec,
                ),
                flags: ((if cfg!(feature = "codec-aom-decode") {
                    AVIF_CODEC_FLAG_CAN_DECODE as i32
                } else {
                    0
                }) | (if cfg!(feature = "codec-aom-encode") {
                    AVIF_CODEC_FLAG_CAN_ENCODE as i32
                } else {
                    0
                })) as u32,
            };
            init
        },
        {
            let mut init = AvailableCodec {
                choice: AVIF_CODEC_CHOICE_AUTO,
                type_0: AVIF_CODEC_TYPE_UNKNOWN,
                name: 0 as *const core::ffi::c_char,
                version: None,
                create: None,
                flags: 0 as u32,
            };
            init
        },
    ]
};
unsafe extern "C" fn findAvailableCodec(
    mut choice: avifCodecChoice,
    mut requiredFlags: avifCodecFlags,
) -> *mut AvailableCodec {
    let mut i: i32 = 0 as i32;
    while i < availableCodecsCount {
        if !(choice as u32
            != AVIF_CODEC_CHOICE_AUTO as i32 as u32
            && availableCodecs[i as usize].choice as u32
                != choice as u32)
        {
            if !(requiredFlags != 0
                && availableCodecs[i as usize].flags & requiredFlags as u32
                    != requiredFlags)
            {
                return &mut *core::ptr::addr_of_mut!(availableCodecs).cast::<AvailableCodec>().offset(i as isize)
                    as *mut AvailableCodec;
            }
        }
        i += 1;
    }
    return 0 as *mut AvailableCodec;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecName")]
pub unsafe extern "C" fn avifCodecName(
    mut choice: avifCodecChoice,
    mut requiredFlags: avifCodecFlags,
) -> *const core::ffi::c_char {
    let mut availableCodec: *mut AvailableCodec = findAvailableCodec(
        choice,
        requiredFlags,
    );
    if !availableCodec.is_null() {
        return (*availableCodec).name;
    }
    return 0 as *const core::ffi::c_char;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecTypeFromChoice")]
pub unsafe extern "C" fn avifCodecTypeFromChoice(
    mut choice: avifCodecChoice,
    mut requiredFlags: avifCodecFlags,
) -> avifCodecType {
    let mut availableCodec: *mut AvailableCodec = findAvailableCodec(
        choice,
        requiredFlags,
    );
    if !availableCodec.is_null() {
        return (*availableCodec).type_0;
    }
    return AVIF_CODEC_TYPE_UNKNOWN;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecChoiceFromName")]
pub unsafe extern "C" fn avifCodecChoiceFromName(
    mut name: *const core::ffi::c_char,
) -> avifCodecChoice {
    let mut i: i32 = 0 as i32;
    while i < availableCodecsCount {
        if strcmp(availableCodecs[i as usize].name, name) == 0 {
            return availableCodecs[i as usize].choice;
        }
        i += 1;
    }
    return AVIF_CODEC_CHOICE_AUTO;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecCreate")]
pub unsafe extern "C" fn avifCodecCreate(
    mut choice: avifCodecChoice,
    mut requiredFlags: avifCodecFlags,
    mut codec: *mut *mut avifCodec,
) -> avifResult {
    *codec = 0 as *mut avifCodec;
    let mut availableCodec: *mut AvailableCodec = findAvailableCodec(
        choice,
        requiredFlags,
    );
    if availableCodec.is_null() {
        return AVIF_RESULT_NO_CODEC_AVAILABLE;
    }
    *codec = ((*availableCodec).create).expect("non-null function pointer")();
    if (*codec).is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    return AVIF_RESULT_OK;
}
unsafe extern "C" fn append(
    mut writePos: *mut *mut core::ffi::c_char,
    mut remainingLen: *mut usize,
    mut appendStr: *const core::ffi::c_char,
) {
    let mut appendLen: usize = strlen(appendStr);
    if appendLen > *remainingLen {
        appendLen = *remainingLen;
    }
    memcpy(
        *writePos as *mut core::ffi::c_void,
        appendStr as *const core::ffi::c_void,
        appendLen,
    );
    *remainingLen = (*remainingLen).wrapping_sub(appendLen);
    *writePos = (*writePos).offset(appendLen as isize);
    **writePos = 0 as core::ffi::c_char;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecVersions")]
pub unsafe extern "C" fn avifCodecVersions(mut outBuffer: *mut core::ffi::c_char) {
    let mut remainingLen: usize = 255 as usize;
    let mut writePos: *mut core::ffi::c_char = outBuffer as *mut core::ffi::c_char;
    *writePos = 0 as core::ffi::c_char;
    let mut i: i32 = 0 as i32;
    while i < availableCodecsCount {
        if i > 0 as i32 {
            append(
                &mut writePos,
                &mut remainingLen,
                b", \0" as *const u8 as *const core::ffi::c_char,
            );
        }
        append(&mut writePos, &mut remainingLen, availableCodecs[i as usize].name);
        if availableCodecs[i as usize].flags
            & (AVIF_CODEC_FLAG_CAN_ENCODE as i32
                | AVIF_CODEC_FLAG_CAN_DECODE as i32) as u32
            == (AVIF_CODEC_FLAG_CAN_ENCODE as i32
                | AVIF_CODEC_FLAG_CAN_DECODE as i32) as u32
        {
            append(
                &mut writePos,
                &mut remainingLen,
                b" [enc/dec]\0" as *const u8 as *const core::ffi::c_char,
            );
        } else if availableCodecs[i as usize].flags
            & AVIF_CODEC_FLAG_CAN_ENCODE as i32 as u32 != 0
        {
            append(
                &mut writePos,
                &mut remainingLen,
                b" [enc]\0" as *const u8 as *const core::ffi::c_char,
            );
        } else if availableCodecs[i as usize].flags
            & AVIF_CODEC_FLAG_CAN_DECODE as i32 as u32 != 0
        {
            append(
                &mut writePos,
                &mut remainingLen,
                b" [dec]\0" as *const u8 as *const core::ffi::c_char,
            );
        }
        append(
            &mut writePos,
            &mut remainingLen,
            b":\0" as *const u8 as *const core::ffi::c_char,
        );
        append(
            &mut writePos,
            &mut remainingLen,
            (availableCodecs[i as usize].version).expect("non-null function pointer")(),
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGainMapCreate")]
pub unsafe extern "C" fn avifGainMapCreate() -> *mut avifGainMap {
    let mut gainMap: *mut avifGainMap = avifAlloc(
        ::core::mem::size_of::<avifGainMap>() as usize,
    ) as *mut avifGainMap;
    if gainMap.is_null() {
        return 0 as *mut avifGainMap;
    }
    avifGainMapSetDefaults(gainMap);
    return gainMap;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGainMapSetDefaults")]
pub unsafe extern "C" fn avifGainMapSetDefaults(mut gainMap: *mut avifGainMap) {
    memset(
        gainMap as *mut core::ffi::c_void,
        0 as i32,
        ::core::mem::size_of::<avifGainMap>() as usize,
    );
    (*gainMap).altColorPrimaries = AVIF_COLOR_PRIMARIES_UNSPECIFIED as i32
        as avifColorPrimaries;
    (*gainMap).altTransferCharacteristics = AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED
        as i32 as avifTransferCharacteristics;
    (*gainMap).altMatrixCoefficients = AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED
        as i32 as avifMatrixCoefficients;
    (*gainMap).altYUVRange = AVIF_RANGE_FULL;
    (*gainMap).useBaseColorSpace = AVIF_TRUE;
    let mut i: i32 = 0 as i32;
    while i < 3 as i32 {
        (*gainMap).gainMapMin[i as usize].d = 1 as u32;
        (*gainMap).gainMapMax[i as usize].d = 1 as u32;
        (*gainMap).gainMapGamma[i as usize].n = 1 as u32;
        (*gainMap).gainMapGamma[i as usize].d = 1 as u32;
        (*gainMap).baseOffset[i as usize].d = 1 as u32;
        (*gainMap).alternateOffset[i as usize].d = 1 as u32;
        i += 1;
    }
    (*gainMap).baseHdrHeadroom.d = 1 as u32;
    (*gainMap).alternateHdrHeadroom.d = 1 as u32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGainMapDestroy")]
pub unsafe extern "C" fn avifGainMapDestroy(mut gainMap: *mut avifGainMap) {
    if !((*gainMap).image).is_null() {
        avifImageDestroy((*gainMap).image as *mut avifImage);
    }
    avifRWDataFree(&mut (*gainMap).altICC);
    avifFree(gainMap as *mut core::ffi::c_void);
}
