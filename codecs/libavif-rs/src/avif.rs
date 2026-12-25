// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/avif.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::codec_aom::{avifCodecCreateAOM, avifCodecVersionAOM};
use crate::codec_dav1d::{avifCodecCreateDav1d, avifCodecVersionDav1d};
use crate::diag::{avifDiagnosticsClearError, avifDiagnosticsPrintf};
use crate::mem::{avifAlloc, avifCalloc, avifFree};
use crate::properties::{avifIsKnownPropertyType, avifIsValidUUID};
use crate::rawdata::{avifRWDataFree, avifRWDataSet};
use crate::types::*;
use crate::utils::{
    avifArrayCreate, avifArrayDestroy, avifArrayPush, avifFractionAdd, avifFractionSub,
};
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
pub const AVIF_VERSION_STRING: [core::ffi::c_char; 6] =
    unsafe { ::core::mem::transmute::<[u8; 6], [core::ffi::c_char; 6]>(*b"1.4.2\0") };
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifVersion")]
pub unsafe extern "C" fn avifVersion() -> *const core::ffi::c_char {
    AVIF_VERSION_STRING.as_ptr()
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifPixelFormatToString"
)]
pub unsafe extern "C" fn avifPixelFormatToString(
    format: avifPixelFormat,
) -> *const core::ffi::c_char {
    match format {
        1 => return c"YUV444".as_ptr(),
        3 => return c"YUV420".as_ptr(),
        2 => return c"YUV422".as_ptr(),
        4 => return c"YUV400".as_ptr(),
        0 | 5 | _ => {}
    }
    c"Unknown".as_ptr()
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifGetPixelFormatInfo"
)]
pub unsafe extern "C" fn avifGetPixelFormatInfo(
    format: avifPixelFormat,
    info: *mut avifPixelFormatInfo,
) {
    memset(
        info as *mut core::ffi::c_void,
        0,
        size_of::<avifPixelFormatInfo>(),
    );
    match format {
        1 => {
            (*info).chromaShiftX = 0;
            (*info).chromaShiftY = 0;
        }
        2 => {
            (*info).chromaShiftX = 1;
            (*info).chromaShiftY = 0;
        }
        3 => {
            (*info).chromaShiftX = 1;
            (*info).chromaShiftY = 1;
        }
        4 => {
            (*info).monochrome = AVIF_TRUE;
            (*info).chromaShiftX = 1;
            (*info).chromaShiftY = 1;
        }
        0 | 5 | _ => {}
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifResultToString")]
pub unsafe extern "C" fn avifResultToString(result: avifResult) -> *const core::ffi::c_char {
    match result {
        0 => return c"OK".as_ptr(),
        2 => return c"Invalid ftyp".as_ptr(),
        3 => return c"No content".as_ptr(),
        4 => return c"No YUV format selected".as_ptr(),
        5 => return c"Reformat failed".as_ptr(),
        6 => return c"Unsupported depth".as_ptr(),
        7 => {
            return c"Encoding of color planes failed".as_ptr();
        }
        8 => {
            return c"Encoding of alpha plane failed".as_ptr();
        }
        9 => return c"BMFF parsing failed".as_ptr(),
        10 => {
            return c"Missing or empty image item".as_ptr();
        }
        11 => {
            return c"Decoding of color planes failed".as_ptr();
        }
        12 => {
            return c"Decoding of alpha plane failed".as_ptr();
        }
        13 => {
            return c"Color and alpha planes size mismatch".as_ptr();
        }
        14 => {
            return c"Plane sizes don't match ispe values".as_ptr();
        }
        15 => return c"No codec available".as_ptr(),
        16 => return c"No images remaining".as_ptr(),
        17 => return c"Invalid Exif payload".as_ptr(),
        18 => return c"Invalid image grid".as_ptr(),
        19 => {
            return c"Invalid codec-specific option".as_ptr();
        }
        20 => return c"Truncated data".as_ptr(),
        21 => return c"IO not set".as_ptr(),
        22 => return c"IO Error".as_ptr(),
        23 => return c"Waiting on IO".as_ptr(),
        24 => return c"Invalid argument".as_ptr(),
        25 => return c"Not implemented".as_ptr(),
        26 => return c"Out of memory".as_ptr(),
        27 => {
            return c"Cannot change some setting during encoding".as_ptr();
        }
        28 => {
            return c"The image is incompatible with already encoded images".as_ptr();
        }
        29 => return c"Internal error".as_ptr(),
        30 => {
            return c"Encoding of gain map planes failed".as_ptr();
        }
        31 => {
            return c"Decoding of gain map planes failed".as_ptr();
        }
        32 => {
            return c"Invalid tone mapped image item".as_ptr();
        }
        33 => {
            return c"Encoding of sample transformed image failed".as_ptr();
        }
        34 => {
            return c"Decoding of sample transformed image failed".as_ptr();
        }
        1 | _ => {}
    }
    c"Unknown Error".as_ptr()
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifProgressiveStateToString"
)]
pub unsafe extern "C" fn avifProgressiveStateToString(
    progressiveState: avifProgressiveState,
) -> *const core::ffi::c_char {
    match progressiveState {
        0 => return c"Unavailable".as_ptr(),
        1 => return c"Available".as_ptr(),
        2 => return c"Active".as_ptr(),
        _ => {}
    }
    c"Unknown".as_ptr()
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageSetDefaults")]
pub unsafe extern "C" fn avifImageSetDefaults(image: *mut avifImage) {
    memset(image as *mut core::ffi::c_void, 0, size_of::<avifImage>());
    (*image).yuvRange = AVIF_RANGE_FULL;
    (*image).colorPrimaries = AVIF_COLOR_PRIMARIES_UNSPECIFIED;
    (*image).transferCharacteristics = AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED;
    (*image).matrixCoefficients = AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageCreate")]
pub unsafe extern "C" fn avifImageCreate(
    width: u32,
    height: u32,
    depth: u32,
    yuvFormat: avifPixelFormat,
) -> *mut avifImage {
    if (depth > 16) {
        return core::ptr::null_mut();
    }
    if !(yuvFormat as i32 >= AVIF_PIXEL_FORMAT_NONE as i32 && yuvFormat < AVIF_PIXEL_FORMAT_COUNT) {
        return core::ptr::null_mut();
    }
    let image: *mut avifImage = avifAlloc(size_of::<avifImage>()) as *mut avifImage;
    if image.is_null() {
        return core::ptr::null_mut();
    }
    avifImageSetDefaults(image);
    (*image).width = width;
    (*image).height = height;
    (*image).depth = depth;
    (*image).yuvFormat = yuvFormat;
    image
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageCreateEmpty")]
pub unsafe extern "C" fn avifImageCreateEmpty() -> *mut avifImage {
    avifImageCreate(0, 0, 0, AVIF_PIXEL_FORMAT_NONE)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageCopyNoAlloc")]
pub unsafe extern "C" fn avifImageCopyNoAlloc(
    dstImage: *mut avifImage,
    srcImage: *const avifImage,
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
    dstImage: *mut avifImage,
    srcImage: *const avifImage,
    planes: avifPlanesFlags,
) {
    planes & AVIF_PLANES_YUV != 0;
    let bytesPerPixel: usize = (if avifImageUsesU16(srcImage) != 0 {
        2
    } else {
        1
    }) as usize;
    let skipColor: avifBool = (planes & AVIF_PLANES_YUV == 0) as i32;
    let skipAlpha: avifBool = (planes & AVIF_PLANES_A == 0) as i32;
    let mut c: i32 = AVIF_CHAN_Y as i32;
    while c <= AVIF_CHAN_A as i32 {
        let alpha: avifBool = (c == AVIF_CHAN_A as i32) as i32;
        if !(skipColor != 0 && alpha == 0 || skipAlpha != 0 && alpha != 0) {
            let planeWidth: u32 = avifImagePlaneWidth(srcImage, c);
            let planeHeight: u32 = avifImagePlaneHeight(srcImage, c);
            let mut srcRow: *const u8 = avifImagePlane(srcImage, c);
            let mut dstRow: *mut u8 = avifImagePlane(dstImage, c);
            let srcRowBytes: u32 = avifImagePlaneRowBytes(srcImage, c);
            let dstRowBytes: u32 = avifImagePlaneRowBytes(dstImage, c);
            if !srcRow.is_null() {
                let planeWidthBytes: usize = (planeWidth as usize).wrapping_mul(bytesPerPixel);
                let mut y: u32 = 0;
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
    dstImage: *mut avifImage,
    srcImage: *const avifImage,
) -> avifResult {
    let mut i: usize = 0;
    while i < (*dstImage).numProperties {
        avifRWDataFree(&mut (*(*dstImage).properties.add(i)).boxPayload);
        i = i.wrapping_add(1);
    }
    avifFree((*dstImage).properties as *mut core::ffi::c_void);
    (*dstImage).properties = core::ptr::null_mut();
    (*dstImage).numProperties = 0;
    if (*srcImage).numProperties != 0 {
        (*dstImage).properties = avifCalloc(
            (*srcImage).numProperties,
            size_of::<avifImageItemProperty>(),
        ) as *mut avifImageItemProperty;
        if (*dstImage).properties.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        (*dstImage).numProperties = (*srcImage).numProperties;
        let mut i_0: usize = 0;
        while i_0 < (*srcImage).numProperties {
            memcpy(
                (*(*dstImage).properties.add(i_0)).boxtype.as_mut_ptr() as *mut core::ffi::c_void,
                (*(*srcImage).properties.add(i_0)).boxtype.as_mut_ptr() as *const core::ffi::c_void,
                size_of::<[u8; 4]>(),
            );
            memcpy(
                (*(*dstImage).properties.add(i_0)).usertype.as_mut_ptr() as *mut core::ffi::c_void,
                (*(*srcImage).properties.add(i_0)).usertype.as_mut_ptr()
                    as *const core::ffi::c_void,
                size_of::<[u8; 16]>(),
            );
            let result__: avifResult = avifRWDataSet(
                &mut (*(*dstImage).properties.add(i_0)).boxPayload,
                (*(*srcImage).properties.add(i_0)).boxPayload.data,
                (*(*srcImage).properties.add(i_0)).boxPayload.size,
            ) as avifResult;
            if result__ != AVIF_RESULT_OK {
                return result__;
            }
            i_0 = i_0.wrapping_add(1);
        }
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageCopy")]
pub unsafe extern "C" fn avifImageCopy(
    dstImage: *mut avifImage,
    srcImage: *const avifImage,
    planes: avifPlanesFlags,
) -> avifResult {
    if core::ptr::eq(dstImage, srcImage) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    avifImageFreePlanes(dstImage, AVIF_PLANES_ALL);
    avifImageCopyNoAlloc(dstImage, srcImage);
    let result__: avifResult =
        avifImageSetProfileICC(dstImage, (*srcImage).icc.data, (*srcImage).icc.size);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    let result___0: avifResult = avifRWDataSet(
        &mut (*dstImage).exif,
        (*srcImage).exif.data,
        (*srcImage).exif.size,
    );
    if result___0 != AVIF_RESULT_OK {
        return result___0;
    }
    let result___1: avifResult =
        avifImageSetMetadataXMP(dstImage, (*srcImage).xmp.data, (*srcImage).xmp.size);
    if result___1 != AVIF_RESULT_OK {
        return result___1;
    }
    let result___2: avifResult = avifImageCopyProperties(dstImage, srcImage);
    if result___2 != AVIF_RESULT_OK {
        return result___2;
    }
    if planes & AVIF_PLANES_YUV != 0
        && !((*srcImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize]).is_null()
    {
        if (*srcImage).yuvFormat != AVIF_PIXEL_FORMAT_YUV400
            && ((*srcImage).yuvPlanes[AVIF_CHAN_U as i32 as usize].is_null()
                || (*srcImage).yuvPlanes[AVIF_CHAN_V as i32 as usize].is_null())
        {
            return AVIF_RESULT_INVALID_ARGUMENT;
        }
        let allocationResult: avifResult = avifImageAllocatePlanes(dstImage, AVIF_PLANES_YUV);
        if allocationResult != AVIF_RESULT_OK {
            return allocationResult;
        }
    }
    if planes & AVIF_PLANES_A != 0 && !(*srcImage).alphaPlane.is_null() {
        let allocationResult_0: avifResult = avifImageAllocatePlanes(dstImage, AVIF_PLANES_A);
        if allocationResult_0 != AVIF_RESULT_OK {
            return allocationResult_0;
        }
    }
    avifImageCopySamples(dstImage, srcImage, planes);
    if !(*srcImage).gainMap.is_null() {
        if (*dstImage).gainMap.is_null() {
            (*dstImage).gainMap = avifGainMapCreate();
            if (*dstImage).gainMap.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
        }
        let mut c: i32 = 0;
        while c < 3 {
            (*(*dstImage).gainMap).gainMapMin[c as usize] =
                (*(*srcImage).gainMap).gainMapMin[c as usize];
            (*(*dstImage).gainMap).gainMapMax[c as usize] =
                (*(*srcImage).gainMap).gainMapMax[c as usize];
            (*(*dstImage).gainMap).gainMapGamma[c as usize] =
                (*(*srcImage).gainMap).gainMapGamma[c as usize];
            (*(*dstImage).gainMap).baseOffset[c as usize] =
                (*(*srcImage).gainMap).baseOffset[c as usize];
            (*(*dstImage).gainMap).alternateOffset[c as usize] =
                (*(*srcImage).gainMap).alternateOffset[c as usize];
            c += 1;
        }
        (*(*dstImage).gainMap).baseHdrHeadroom = (*(*srcImage).gainMap).baseHdrHeadroom;
        (*(*dstImage).gainMap).alternateHdrHeadroom = (*(*srcImage).gainMap).alternateHdrHeadroom;
        (*(*dstImage).gainMap).useBaseColorSpace = (*(*srcImage).gainMap).useBaseColorSpace;
        let result___3: avifResult = avifRWDataSet(
            &mut (*(*dstImage).gainMap).altICC,
            (*(*srcImage).gainMap).altICC.data,
            (*(*srcImage).gainMap).altICC.size,
        );
        if result___3 != AVIF_RESULT_OK {
            return result___3;
        }
        (*(*dstImage).gainMap).altColorPrimaries = (*(*srcImage).gainMap).altColorPrimaries;
        (*(*dstImage).gainMap).altTransferCharacteristics =
            (*(*srcImage).gainMap).altTransferCharacteristics;
        (*(*dstImage).gainMap).altMatrixCoefficients = (*(*srcImage).gainMap).altMatrixCoefficients;
        (*(*dstImage).gainMap).altDepth = (*(*srcImage).gainMap).altDepth;
        (*(*dstImage).gainMap).altPlaneCount = (*(*srcImage).gainMap).altPlaneCount;
        (*(*dstImage).gainMap).altCLLI = (*(*srcImage).gainMap).altCLLI;
        if !((*(*srcImage).gainMap).image).is_null() {
            if (*(*dstImage).gainMap).image.is_null() {
                (*(*dstImage).gainMap).image = avifImageCreateEmpty() as *mut avifImage;
                if (*(*dstImage).gainMap).image.is_null() {
                    return AVIF_RESULT_OUT_OF_MEMORY;
                }
            }
            let result___4: avifResult = avifImageCopy(
                (*(*dstImage).gainMap).image as *mut avifImage,
                (*(*srcImage).gainMap).image,
                planes,
            );
            if result___4 != AVIF_RESULT_OK {
                return result___4;
            }
        } else if !((*(*dstImage).gainMap).image).is_null() {
            avifImageDestroy((*(*dstImage).gainMap).image as *mut avifImage);
            (*(*dstImage).gainMap).image = core::ptr::null_mut();
        }
    } else if !(*dstImage).gainMap.is_null() {
        avifGainMapDestroy((*dstImage).gainMap);
        (*dstImage).gainMap = core::ptr::null_mut();
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageSetViewRect")]
pub unsafe extern "C" fn avifImageSetViewRect(
    dstImage: *mut avifImage,
    srcImage: *const avifImage,
    rect: *const avifCropRect,
) -> avifResult {
    if core::ptr::eq(dstImage, srcImage) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let mut formatInfo: avifPixelFormatInfo = avifPixelFormatInfo {
        monochrome: 0,
        chromaShiftX: 0,
        chromaShiftY: 0,
    };
    avifGetPixelFormatInfo((*srcImage).yuvFormat, &mut formatInfo);
    if (*rect).width > (*srcImage).width
        || (*rect).height > (*srcImage).height
        || (*rect).x > (*srcImage).width.wrapping_sub((*rect).width)
        || (*rect).y > (*srcImage).height.wrapping_sub((*rect).height)
    {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    if formatInfo.monochrome == 0
        && ((*rect).x & formatInfo.chromaShiftX as u32 != 0
            || (*rect).y & formatInfo.chromaShiftY as u32 != 0)
    {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    avifImageFreePlanes(dstImage, AVIF_PLANES_ALL);
    avifImageCopyNoAlloc(dstImage, srcImage);
    (*dstImage).width = (*rect).width;
    (*dstImage).height = (*rect).height;
    let pixelBytes: u32 = (if (*srcImage).depth > 8 { 2 } else { 1 }) as u32;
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
                (*dstImage).yuvPlanes[yuvPlane as usize] = ((*srcImage).yuvPlanes
                    [yuvPlane as usize])
                    .add(planeY.wrapping_mul((*srcImage).yuvRowBytes[yuvPlane as usize] as usize))
                    .add(planeX.wrapping_mul(pixelBytes as usize));
                (*dstImage).yuvRowBytes[yuvPlane as usize] =
                    (*srcImage).yuvRowBytes[yuvPlane as usize];
            }
            yuvPlane += 1;
        }
    }
    if !(*srcImage).alphaPlane.is_null() {
        (*dstImage).alphaPlane = (*srcImage)
            .alphaPlane
            .add(((*rect).y as usize).wrapping_mul((*srcImage).alphaRowBytes as usize))
            .add(((*rect).x as usize).wrapping_mul(pixelBytes as usize));
        (*dstImage).alphaRowBytes = (*srcImage).alphaRowBytes;
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageDestroy")]
pub unsafe extern "C" fn avifImageDestroy(image: *mut avifImage) {
    if !(*image).gainMap.is_null() {
        avifGainMapDestroy((*image).gainMap);
    }
    avifImageFreePlanes(image, AVIF_PLANES_ALL);
    avifRWDataFree(&mut (*image).icc);
    avifRWDataFree(&mut (*image).exif);
    avifRWDataFree(&mut (*image).xmp);
    let mut i: usize = 0;
    while i < (*image).numProperties {
        avifRWDataFree(&mut (*(*image).properties.add(i)).boxPayload);
        i = i.wrapping_add(1);
    }
    avifFree((*image).properties as *mut core::ffi::c_void);
    (*image).properties = core::ptr::null_mut();
    (*image).numProperties = 0;
    avifFree(image as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageSetProfileICC"
)]
pub unsafe extern "C" fn avifImageSetProfileICC(
    image: *mut avifImage,
    icc: *const u8,
    iccSize: usize,
) -> avifResult {
    avifRWDataSet(&mut (*image).icc, icc, iccSize)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageSetMetadataXMP"
)]
pub unsafe extern "C" fn avifImageSetMetadataXMP(
    image: *mut avifImage,
    xmp: *const u8,
    xmpSize: usize,
) -> avifResult {
    avifRWDataSet(&mut (*image).xmp, xmp, xmpSize)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImagePushProperty")]
pub unsafe extern "C" fn avifImagePushProperty(
    image: *mut avifImage,
    boxtype: *const u8,
    usertype: *const u8,
    boxPayload: *const u8,
    boxPayloadSize: usize,
) -> avifResult {
    if ((*image).numProperties
        >= (18446744073709551615_usize).wrapping_div(size_of::<avifImageItemProperty>()))
    {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let numProperties: usize = (*image).numProperties.wrapping_add(1_usize);
    let properties: *mut avifImageItemProperty =
        avifAlloc(numProperties.wrapping_mul(size_of::<avifImageItemProperty>()))
            as *mut avifImageItemProperty;
    if properties.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    if (*image).numProperties != 0_usize {
        memcpy(
            properties as *mut core::ffi::c_void,
            (*image).properties as *const core::ffi::c_void,
            (*image)
                .numProperties
                .wrapping_mul(size_of::<avifImageItemProperty>()),
        );
    }
    avifFree((*image).properties as *mut core::ffi::c_void);
    (*image).properties = properties;
    (*image).numProperties = numProperties;
    let property: *mut avifImageItemProperty = (*image)
        .properties
        .add((*image).numProperties.wrapping_sub(1));
    memset(
        property as *mut core::ffi::c_void,
        0,
        size_of::<avifImageItemProperty>(),
    );
    memcpy(
        (*property).boxtype.as_mut_ptr() as *mut core::ffi::c_void,
        boxtype as *const core::ffi::c_void,
        size_of::<[u8; 4]>(),
    );
    memcpy(
        (*property).usertype.as_mut_ptr() as *mut core::ffi::c_void,
        usertype as *const core::ffi::c_void,
        size_of::<[u8; 16]>(),
    );
    let result__: avifResult =
        avifRWDataSet(&mut (*property).boxPayload, boxPayload, boxPayloadSize);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageAddOpaqueProperty"
)]
pub unsafe extern "C" fn avifImageAddOpaqueProperty(
    image: *mut avifImage,
    boxtype: *const u8,
    data: *const u8,
    dataSize: usize,
) -> avifResult {
    let uuid: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    if avifIsKnownPropertyType(boxtype) != 0 {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    avifImagePushProperty(image, boxtype, uuid.as_ptr(), data, dataSize)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageAddUUIDProperty"
)]
pub unsafe extern "C" fn avifImageAddUUIDProperty(
    image: *mut avifImage,
    uuid: *const u8,
    data: *const u8,
    dataSize: usize,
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
    avifImagePushProperty(image, boxtype.as_ptr(), uuid, data, dataSize)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageAllocatePlanes"
)]
pub unsafe extern "C" fn avifImageAllocatePlanes(
    image: *mut avifImage,
    planes: avifPlanesFlags,
) -> avifResult {
    if (*image).width == 0 || (*image).height == 0 || (*image).depth == 0 || (*image).depth > 16 {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let channelSize: u32 = (if avifImageUsesU16(image) != 0 { 2 } else { 1 }) as u32;
    if (*image).width > u32::MAX.wrapping_div(channelSize) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let fullRowBytes: u32 = channelSize.wrapping_mul((*image).width);
    if (*image).height as isize > isize::MAX / fullRowBytes as isize {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let fullSize: usize = (fullRowBytes as usize).wrapping_mul((*image).height as usize);
    if planes & AVIF_PLANES_YUV != 0 && (*image).yuvFormat != AVIF_PIXEL_FORMAT_NONE {
        let mut info: avifPixelFormatInfo = avifPixelFormatInfo {
            monochrome: 0,
            chromaShiftX: 0,
            chromaShiftY: 0,
        };
        avifGetPixelFormatInfo((*image).yuvFormat, &mut info);
        (*image).imageOwnsYUVPlanes = AVIF_TRUE;
        if (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize].is_null() {
            (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize] = avifAlloc(fullSize) as *mut u8;
            if (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize].is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] = fullRowBytes;
        }
        if info.monochrome == 0 {
            let shiftedW: u32 = (((*image).width as u64).wrapping_add(info.chromaShiftX as u64)
                >> info.chromaShiftX) as u32;
            let shiftedH: u32 = (((*image).height as u64).wrapping_add(info.chromaShiftY as u64)
                >> info.chromaShiftY) as u32;
            let uvRowBytes: u32 = channelSize.wrapping_mul(shiftedW);
            let uvSize: usize = (uvRowBytes as usize).wrapping_mul(shiftedH as usize);
            let mut uvPlane: i32 = AVIF_CHAN_U as i32;
            while uvPlane <= AVIF_CHAN_V as i32 {
                if (*image).yuvPlanes[uvPlane as usize].is_null() {
                    (*image).yuvPlanes[uvPlane as usize] = avifAlloc(uvSize) as *mut u8;
                    if (*image).yuvPlanes[uvPlane as usize].is_null() {
                        return AVIF_RESULT_OUT_OF_MEMORY;
                    }
                    (*image).yuvRowBytes[uvPlane as usize] = uvRowBytes;
                }
                uvPlane += 1;
            }
        }
    }
    if planes & AVIF_PLANES_A != 0 {
        (*image).imageOwnsAlphaPlane = AVIF_TRUE;
        if (*image).alphaPlane.is_null() {
            (*image).alphaPlane = avifAlloc(fullSize) as *mut u8;
            if (*image).alphaPlane.is_null() {
                return AVIF_RESULT_OUT_OF_MEMORY;
            }
            (*image).alphaRowBytes = fullRowBytes;
        }
    }
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageFreePlanes")]
pub unsafe extern "C" fn avifImageFreePlanes(image: *mut avifImage, planes: avifPlanesFlags) {
    if planes & AVIF_PLANES_YUV != 0 && (*image).yuvFormat != AVIF_PIXEL_FORMAT_NONE {
        if (*image).imageOwnsYUVPlanes != 0 {
            avifFree((*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize] as *mut core::ffi::c_void);
            avifFree((*image).yuvPlanes[AVIF_CHAN_U as i32 as usize] as *mut core::ffi::c_void);
            avifFree((*image).yuvPlanes[AVIF_CHAN_V as i32 as usize] as *mut core::ffi::c_void);
        }
        (*image).yuvPlanes[AVIF_CHAN_Y as i32 as usize] = core::ptr::null_mut();
        (*image).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] = 0;
        (*image).yuvPlanes[AVIF_CHAN_U as i32 as usize] = core::ptr::null_mut();
        (*image).yuvRowBytes[AVIF_CHAN_U as i32 as usize] = 0;
        (*image).yuvPlanes[AVIF_CHAN_V as i32 as usize] = core::ptr::null_mut();
        (*image).yuvRowBytes[AVIF_CHAN_V as i32 as usize] = 0;
        (*image).imageOwnsYUVPlanes = AVIF_FALSE;
    }
    if planes & AVIF_PLANES_A != 0 {
        if (*image).imageOwnsAlphaPlane != 0 {
            avifFree((*image).alphaPlane as *mut core::ffi::c_void);
        }
        (*image).alphaPlane = core::ptr::null_mut();
        (*image).alphaRowBytes = 0;
        (*image).imageOwnsAlphaPlane = AVIF_FALSE;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageStealPlanes")]
pub unsafe extern "C" fn avifImageStealPlanes(
    dstImage: *mut avifImage,
    srcImage: *mut avifImage,
    planes: avifPlanesFlags,
) {
    avifImageFreePlanes(dstImage, planes);
    if planes & AVIF_PLANES_YUV != 0 {
        (*dstImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize] =
            (*srcImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize];
        (*dstImage).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] =
            (*srcImage).yuvRowBytes[AVIF_CHAN_Y as i32 as usize];
        (*dstImage).yuvPlanes[AVIF_CHAN_U as i32 as usize] =
            (*srcImage).yuvPlanes[AVIF_CHAN_U as i32 as usize];
        (*dstImage).yuvRowBytes[AVIF_CHAN_U as i32 as usize] =
            (*srcImage).yuvRowBytes[AVIF_CHAN_U as i32 as usize];
        (*dstImage).yuvPlanes[AVIF_CHAN_V as i32 as usize] =
            (*srcImage).yuvPlanes[AVIF_CHAN_V as i32 as usize];
        (*dstImage).yuvRowBytes[AVIF_CHAN_V as i32 as usize] =
            (*srcImage).yuvRowBytes[AVIF_CHAN_V as i32 as usize];
        (*srcImage).yuvPlanes[AVIF_CHAN_Y as i32 as usize] = core::ptr::null_mut();
        (*srcImage).yuvRowBytes[AVIF_CHAN_Y as i32 as usize] = 0;
        (*srcImage).yuvPlanes[AVIF_CHAN_U as i32 as usize] = core::ptr::null_mut();
        (*srcImage).yuvRowBytes[AVIF_CHAN_U as i32 as usize] = 0;
        (*srcImage).yuvPlanes[AVIF_CHAN_V as i32 as usize] = core::ptr::null_mut();
        (*srcImage).yuvRowBytes[AVIF_CHAN_V as i32 as usize] = 0;
        (*dstImage).yuvFormat = (*srcImage).yuvFormat;
        (*dstImage).imageOwnsYUVPlanes = (*srcImage).imageOwnsYUVPlanes;
        (*srcImage).imageOwnsYUVPlanes = AVIF_FALSE;
    }
    if planes & AVIF_PLANES_A != 0 {
        (*dstImage).alphaPlane = (*srcImage).alphaPlane;
        (*dstImage).alphaRowBytes = (*srcImage).alphaRowBytes;
        (*srcImage).alphaPlane = core::ptr::null_mut();
        (*srcImage).alphaRowBytes = 0;
        (*dstImage).imageOwnsAlphaPlane = (*srcImage).imageOwnsAlphaPlane;
        (*srcImage).imageOwnsAlphaPlane = AVIF_FALSE;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageUsesU16")]
pub unsafe extern "C" fn avifImageUsesU16(image: *const avifImage) -> avifBool {
    ((*image).depth > 8) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageIsOpaque")]
pub unsafe extern "C" fn avifImageIsOpaque(image: *const avifImage) -> avifBool {
    if (*image).alphaPlane.is_null() {
        return AVIF_TRUE;
    }
    let opaqueValue: u32 = ((1_u32) << (*image).depth).wrapping_sub(1_u32);
    let mut row: *const u8 = (*image).alphaPlane;
    let mut y: u32 = 0_u32;
    while y < (*image).height {
        if avifImageUsesU16(image) != 0 {
            let row16: *const u16 = row as *const u16;
            let mut x: u32 = 0;
            while x < (*image).width {
                if *row16.offset(x as isize) as u32 != opaqueValue {
                    return AVIF_FALSE;
                }
                x = x.wrapping_add(1);
            }
        } else {
            let mut x_0: u32 = 0;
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
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImagePlane")]
pub unsafe extern "C" fn avifImagePlane(image: *const avifImage, channel: i32) -> *mut u8 {
    if channel == AVIF_CHAN_Y as i32
        || channel == AVIF_CHAN_U as i32
        || channel == AVIF_CHAN_V as i32
    {
        return (*image).yuvPlanes[channel as usize];
    }
    if channel == AVIF_CHAN_A as i32 {
        return (*image).alphaPlane;
    }
    core::ptr::null_mut()
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImagePlaneRowBytes"
)]
pub unsafe extern "C" fn avifImagePlaneRowBytes(image: *const avifImage, channel: i32) -> u32 {
    if channel == AVIF_CHAN_Y as i32
        || channel == AVIF_CHAN_U as i32
        || channel == AVIF_CHAN_V as i32
    {
        return (*image).yuvRowBytes[channel as usize];
    }
    if channel == AVIF_CHAN_A as i32 {
        return (*image).alphaRowBytes;
    }
    0
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImagePlaneWidth")]
pub unsafe extern "C" fn avifImagePlaneWidth(image: *const avifImage, channel: i32) -> u32 {
    if channel == AVIF_CHAN_Y as i32 {
        return (*image).width;
    }
    if channel == AVIF_CHAN_U as i32 || channel == AVIF_CHAN_V as i32 {
        let mut formatInfo: avifPixelFormatInfo = avifPixelFormatInfo {
            monochrome: 0,
            chromaShiftX: 0,
            chromaShiftY: 0,
        };
        avifGetPixelFormatInfo((*image).yuvFormat, &mut formatInfo);
        if formatInfo.monochrome != 0 {
            return 0;
        }
        return (*image).width.wrapping_add(formatInfo.chromaShiftX as u32)
            >> formatInfo.chromaShiftX;
    }
    if channel == AVIF_CHAN_A as i32 && !(*image).alphaPlane.is_null() {
        return (*image).width;
    }
    0
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImagePlaneHeight")]
pub unsafe extern "C" fn avifImagePlaneHeight(image: *const avifImage, channel: i32) -> u32 {
    if channel == AVIF_CHAN_Y as i32 {
        return (*image).height;
    }
    if channel == AVIF_CHAN_U as i32 || channel == AVIF_CHAN_V as i32 {
        let mut formatInfo: avifPixelFormatInfo = avifPixelFormatInfo {
            monochrome: 0,
            chromaShiftX: 0,
            chromaShiftY: 0,
        };
        avifGetPixelFormatInfo((*image).yuvFormat, &mut formatInfo);
        if formatInfo.monochrome != 0 {
            return 0;
        }
        return (*image).height.wrapping_add(formatInfo.chromaShiftY as u32)
            >> formatInfo.chromaShiftY;
    }
    if channel == AVIF_CHAN_A as i32 && !(*image).alphaPlane.is_null() {
        return (*image).height;
    }
    0
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifDimensionsTooLarge"
)]
pub unsafe extern "C" fn avifDimensionsTooLarge(
    width: u32,
    height: u32,
    imageSizeLimit: u32,
    imageDimensionLimit: u32,
) -> avifBool {
    if imageSizeLimit != 0 && width > imageSizeLimit.wrapping_div(height) {
        return AVIF_TRUE;
    }
    if imageDimensionLimit != 0 && (width > imageDimensionLimit || height > imageDimensionLimit) {
        return AVIF_TRUE;
    }
    AVIF_FALSE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecDestroy")]
pub unsafe extern "C" fn avifCodecDestroy(codec: *mut avifCodec) {
    if !codec.is_null() && (*codec).destroyInternal.is_some() {
        (*codec).destroyInternal.expect("non-null function pointer")(codec as *mut avifCodec);
    }
    avifFree(codec as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBFormatIsGray")]
pub unsafe extern "C" fn avifRGBFormatIsGray(format: avifRGBFormat) -> avifBool {
    (format == AVIF_RGB_FORMAT_GRAY
        || format == AVIF_RGB_FORMAT_GRAYA
        || format == AVIF_RGB_FORMAT_AGRAY) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBFormatHasAlpha")]
pub unsafe extern "C" fn avifRGBFormatHasAlpha(format: avifRGBFormat) -> avifBool {
    (format != AVIF_RGB_FORMAT_RGB
        && format != AVIF_RGB_FORMAT_BGR
        && format != AVIF_RGB_FORMAT_RGB_565
        && format != AVIF_RGB_FORMAT_GRAY) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBFormatChannelCount"
)]
pub unsafe extern "C" fn avifRGBFormatChannelCount(format: avifRGBFormat) -> u32 {
    if format == AVIF_RGB_FORMAT_GRAY {
        return 1;
    }
    if format == AVIF_RGB_FORMAT_GRAYA || format == AVIF_RGB_FORMAT_AGRAY {
        return 2;
    }
    ((if avifRGBFormatHasAlpha(format) != 0 {
        4
    } else {
        3
    }) as u32)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifRGBImagePixelSize")]
pub unsafe extern "C" fn avifRGBImagePixelSize(rgb: *const avifRGBImage) -> u32 {
    if (*rgb).format == AVIF_RGB_FORMAT_RGB_565 {
        return 2;
    }
    avifRGBFormatChannelCount((*rgb).format)
        .wrapping_mul((if (*rgb).depth > 8 { 2 } else { 1 }) as u32)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImageSetDefaults"
)]
pub unsafe extern "C" fn avifRGBImageSetDefaults(rgb: *mut avifRGBImage, image: *const avifImage) {
    (*rgb).width = (*image).width;
    (*rgb).height = (*image).height;
    (*rgb).depth = (*image).depth;
    (*rgb).format = AVIF_RGB_FORMAT_RGBA;
    (*rgb).chromaUpsampling = AVIF_CHROMA_UPSAMPLING_AUTOMATIC;
    (*rgb).chromaDownsampling = AVIF_CHROMA_DOWNSAMPLING_AUTOMATIC;
    (*rgb).avoidLibYUV = AVIF_FALSE;
    (*rgb).ignoreAlpha = AVIF_FALSE;
    (*rgb).pixels = core::ptr::null_mut();
    (*rgb).rowBytes = 0;
    (*rgb).alphaPremultiplied = AVIF_FALSE;
    (*rgb).isFloat = AVIF_FALSE;
    (*rgb).maxThreads = 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImageAllocatePixels"
)]
pub unsafe extern "C" fn avifRGBImageAllocatePixels(rgb: *mut avifRGBImage) -> avifResult {
    avifRGBImageFreePixels(rgb);
    if (*rgb).width == 0 || (*rgb).height == 0 {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let pixelSize: u32 = avifRGBImagePixelSize(rgb);
    if (*rgb).width > u32::MAX.wrapping_div(pixelSize) {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    let rowBytes: u32 = (*rgb).width.wrapping_mul(pixelSize);
    if (*rgb).height as isize > isize::MAX / rowBytes as isize {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    (*rgb).pixels = avifAlloc((rowBytes as usize).wrapping_mul((*rgb).height as usize)) as *mut u8;
    if (*rgb).pixels.is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    (*rgb).rowBytes = rowBytes;
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifRGBImageFreePixels"
)]
pub unsafe extern "C" fn avifRGBImageFreePixels(rgb: *mut avifRGBImage) {
    if !(*rgb).pixels.is_null() {
        avifFree((*rgb).pixels as *mut core::ffi::c_void);
    }
    (*rgb).pixels = core::ptr::null_mut();
    (*rgb).rowBytes = 0;
}
unsafe extern "C" fn calcCenter(dim: i32) -> avifFraction {
    let mut f: avifFraction = avifFraction { n: 0, d: 0 };
    f.n = dim >> 1;
    f.d = 1;
    if dim % 2 != 0 {
        f.n = dim;
        f.d = 2;
    }
    f
}
unsafe extern "C" fn overflowsInt32(x: i64) -> avifBool {
    (x < i32::MIN as i64 || x > i32::MAX as i64) as i32
}
unsafe extern "C" fn avifCropRectIsValid(
    cropRect: *const avifCropRect,
    imageW: u32,
    imageH: u32,
    diag: *mut avifDiagnostics,
) -> avifBool {
    if (*cropRect).width == 0 || (*cropRect).height == 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] crop rect width and height must be nonzero".as_ptr(),
        );
        return AVIF_FALSE;
    }
    if (*cropRect).x > u32::MAX.wrapping_sub((*cropRect).width)
        || (*cropRect).x.wrapping_add((*cropRect).width) > imageW
        || (*cropRect).y > u32::MAX.wrapping_sub((*cropRect).height)
        || (*cropRect).y.wrapping_add((*cropRect).height) > imageH
    {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] crop rect is out of the image's bounds".as_ptr(),
        );
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCropRectFromCleanApertureBox"
)]
pub unsafe extern "C" fn avifCropRectFromCleanApertureBox(
    cropRect: *mut avifCropRect,
    clap: *const avifCleanApertureBox,
    imageW: u32,
    imageH: u32,
    diag: *mut avifDiagnostics,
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
    if widthD <= 0 || heightD <= 0 || horizOffD <= 0 || vertOffD <= 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] clap contains a denominator that is not strictly positive".as_ptr(),
        );
        return AVIF_FALSE;
    }
    if widthN < 0 || heightN < 0 {
        avifDiagnosticsPrintf(diag, c"[Strict] clap width or height is negative".as_ptr());
        return AVIF_FALSE;
    }
    if widthN % widthD != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] clap width %d/%d is not an integer".as_ptr(),
            widthN,
            widthD,
        );
        return AVIF_FALSE;
    }
    if heightN % heightD != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] clap height %d/%d is not an integer".as_ptr(),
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
            c"[Strict] image width %u or height %u is greater than INT32_MAX".as_ptr(),
            imageW,
            imageH,
        );
        return AVIF_FALSE;
    }
    let uncroppedCenterX: avifFraction = calcCenter(imageW as i32);
    let uncroppedCenterY: avifFraction = calcCenter(imageH as i32);
    let mut horizOff: avifFraction = avifFraction { n: 0, d: 0 };
    horizOff.n = horizOffN;
    horizOff.d = horizOffD;
    let mut croppedCenterX: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionAdd(uncroppedCenterX, horizOff, &mut croppedCenterX) == 0 {
        avifDiagnosticsPrintf(diag, c"[Strict] croppedCenterX overflowed".as_ptr());
        return AVIF_FALSE;
    }
    let mut vertOff: avifFraction = avifFraction { n: 0, d: 0 };
    vertOff.n = vertOffN;
    vertOff.d = vertOffD;
    let mut croppedCenterY: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionAdd(uncroppedCenterY, vertOff, &mut croppedCenterY) == 0 {
        avifDiagnosticsPrintf(diag, c"[Strict] croppedCenterY overflowed".as_ptr());
        return AVIF_FALSE;
    }
    let mut halfW: avifFraction = avifFraction { n: 0, d: 0 };
    halfW.n = clapW;
    halfW.d = 2;
    let mut cropX: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionSub(croppedCenterX, halfW, &mut cropX) == 0 {
        avifDiagnosticsPrintf(diag, c"[Strict] cropX overflowed".as_ptr());
        return AVIF_FALSE;
    }
    if cropX.n % cropX.d != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] calculated crop X offset %d/%d is not an integer".as_ptr(),
            cropX.n,
            cropX.d,
        );
        return AVIF_FALSE;
    }
    let mut halfH: avifFraction = avifFraction { n: 0, d: 0 };
    halfH.n = clapH;
    halfH.d = 2;
    let mut cropY: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionSub(croppedCenterY, halfH, &mut cropY) == 0 {
        avifDiagnosticsPrintf(diag, c"[Strict] cropY overflowed".as_ptr());
        return AVIF_FALSE;
    }
    if cropY.n % cropY.d != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] calculated crop Y offset %d/%d is not an integer".as_ptr(),
            cropY.n,
            cropY.d,
        );
        return AVIF_FALSE;
    }
    if cropX.n < 0 || cropY.n < 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] at least one crop offset is not positive".as_ptr(),
        );
        return AVIF_FALSE;
    }
    (*cropRect).x = (cropX.n / cropX.d) as u32;
    (*cropRect).y = (cropY.n / cropY.d) as u32;
    (*cropRect).width = clapW as u32;
    (*cropRect).height = clapH as u32;
    avifCropRectIsValid(cropRect, imageW, imageH, diag)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCleanApertureBoxFromCropRect"
)]
pub unsafe extern "C" fn avifCleanApertureBoxFromCropRect(
    clap: *mut avifCleanApertureBox,
    cropRect: *const avifCropRect,
    imageW: u32,
    imageH: u32,
    diag: *mut avifDiagnostics,
) -> avifBool {
    avifDiagnosticsClearError(diag);
    if avifCropRectIsValid(cropRect, imageW, imageH, diag) == 0 {
        return AVIF_FALSE;
    }
    if imageW > i32::MAX as u32 || imageH > i32::MAX as u32 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] image width %u or height %u is greater than INT32_MAX".as_ptr(),
            imageW,
            imageH,
        );
        return AVIF_FALSE;
    }
    let uncroppedCenterX: avifFraction = calcCenter(imageW as i32);
    let uncroppedCenterY: avifFraction = calcCenter(imageH as i32);
    if (*cropRect).width > i32::MAX as u32 || (*cropRect).height > i32::MAX as u32 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] crop rect width %u or height %u is greater than INT32_MAX".as_ptr(),
            (*cropRect).width,
            (*cropRect).height,
        );
        return AVIF_FALSE;
    }
    let mut croppedCenterX: avifFraction = calcCenter((*cropRect).width as i32);
    let croppedCenterXN: i64 =
        croppedCenterX.n as i64 + (*cropRect).x as i64 * croppedCenterX.d as i64;
    if overflowsInt32(croppedCenterXN) != 0 {
        avifDiagnosticsPrintf(diag, c"[Strict] croppedCenterX overflowed".as_ptr());
        return AVIF_FALSE;
    }
    croppedCenterX.n = croppedCenterXN as i32;
    let mut croppedCenterY: avifFraction = calcCenter((*cropRect).height as i32);
    let croppedCenterYN: i64 =
        croppedCenterY.n as i64 + (*cropRect).y as i64 * croppedCenterY.d as i64;
    if overflowsInt32(croppedCenterYN) != 0 {
        avifDiagnosticsPrintf(diag, c"[Strict] croppedCenterY overflowed".as_ptr());
        return AVIF_FALSE;
    }
    croppedCenterY.n = croppedCenterYN as i32;
    let mut horizOff: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionSub(croppedCenterX, uncroppedCenterX, &mut horizOff) == 0 {
        avifDiagnosticsPrintf(diag, c"[Strict] horizOff overflowed".as_ptr());
        return AVIF_FALSE;
    }
    let mut vertOff: avifFraction = avifFraction { n: 0, d: 0 };
    if avifFractionSub(croppedCenterY, uncroppedCenterY, &mut vertOff) == 0 {
        avifDiagnosticsPrintf(diag, c"[Strict] vertOff overflowed".as_ptr());
        return AVIF_FALSE;
    }
    (*clap).widthN = (*cropRect).width;
    (*clap).widthD = 1;
    (*clap).heightN = (*cropRect).height;
    (*clap).heightD = 1;
    (*clap).horizOffN = horizOff.n as u32;
    (*clap).horizOffD = horizOff.d as u32;
    (*clap).vertOffN = vertOff.n as u32;
    (*clap).vertOffD = vertOff.d as u32;
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCropRectRequiresUpsampling"
)]
pub unsafe extern "C" fn avifCropRectRequiresUpsampling(
    cropRect: *const avifCropRect,
    yuvFormat: avifPixelFormat,
) -> avifBool {
    ((yuvFormat == AVIF_PIXEL_FORMAT_YUV420 || yuvFormat == AVIF_PIXEL_FORMAT_YUV422)
        && (*cropRect).x.wrapping_rem(2) != 0
        || yuvFormat == AVIF_PIXEL_FORMAT_YUV420 && (*cropRect).y.wrapping_rem(2) != 0) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCropRectConvertCleanApertureBox"
)]
pub unsafe extern "C" fn avifCropRectConvertCleanApertureBox(
    cropRect: *mut avifCropRect,
    clap: *const avifCleanApertureBox,
    imageW: u32,
    imageH: u32,
    yuvFormat: avifPixelFormat,
    diag: *mut avifDiagnostics,
) -> avifBool {
    if avifCropRectFromCleanApertureBox(cropRect, clap, imageW, imageH, diag) == 0 {
        return AVIF_FALSE;
    }
    if avifCropRectRequiresUpsampling(cropRect, yuvFormat) != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] crop rect X and Y offsets must be even due to this image's YUV subsampling"
                .as_ptr(),
        );
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCleanApertureBoxConvertCropRect"
)]
pub unsafe extern "C" fn avifCleanApertureBoxConvertCropRect(
    clap: *mut avifCleanApertureBox,
    cropRect: *const avifCropRect,
    imageW: u32,
    imageH: u32,
    yuvFormat: avifPixelFormat,
    diag: *mut avifDiagnostics,
) -> avifBool {
    if avifCropRectRequiresUpsampling(cropRect, yuvFormat) != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] crop rect X and Y offsets must be even due to this image's YUV subsampling"
                .as_ptr(),
        );
        return AVIF_FALSE;
    }
    avifCleanApertureBoxFromCropRect(clap, cropRect, imageW, imageH, diag)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifIsAlpha")]
pub unsafe extern "C" fn avifIsAlpha(itemCategory: avifItemCategory) -> avifBool {
    if itemCategory == AVIF_ITEM_ALPHA {
        return AVIF_TRUE;
    }
    if itemCategory >= AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA
        && itemCategory
            < (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                + (AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_ALPHA as i32
                    - AVIF_ITEM_SAMPLE_TRANSFORM_INPUT_0_COLOR as i32)) as u32
    {
        return AVIF_TRUE;
    }
    AVIF_FALSE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifAreGridDimensionsValid"
)]
pub unsafe extern "C" fn avifAreGridDimensionsValid(
    yuvFormat: avifPixelFormat,
    imageW: u32,
    imageH: u32,
    tileW: u32,
    tileH: u32,
    diag: *mut avifDiagnostics,
) -> avifBool {
    if tileW < 64 || tileH < 64 {
        avifDiagnosticsPrintf(
            diag,
            c"Grid image tile width (%u) or height (%u) cannot be smaller than 64. See MIAF (ISO/IEC 23000-22:2019), Section 7.3.11.4.2".as_ptr(),
            tileW,
            tileH,
        );
        return AVIF_FALSE;
    }
    if (yuvFormat == AVIF_PIXEL_FORMAT_YUV420 || yuvFormat == AVIF_PIXEL_FORMAT_YUV422)
        && (imageW.wrapping_rem(2) != 0 || tileW.wrapping_rem(2) != 0)
        || yuvFormat == AVIF_PIXEL_FORMAT_YUV420
            && (imageH.wrapping_rem(2) != 0 || tileH.wrapping_rem(2) != 0)
    {
        avifDiagnosticsPrintf(
            diag,
            c"Grid image width (%u) or height (%u) or tile width (%u) or height (%u) shall be even if chroma is subsampled in that dimension. See MIAF (ISO/IEC 23000-22:2019), Section 7.3.11.4.2".as_ptr(),
            imageW,
            imageH,
            tileW,
            tileH,
        );
        return AVIF_FALSE;
    }
    AVIF_TRUE
}
unsafe extern "C" fn avifStrdup(str: *const core::ffi::c_char) -> *mut core::ffi::c_char {
    let len: usize = strlen(str);
    let dup: *mut core::ffi::c_char = avifAlloc(len.wrapping_add(1)) as *mut core::ffi::c_char;
    if dup.is_null() {
        return core::ptr::null_mut();
    }
    memcpy(
        dup as *mut core::ffi::c_void,
        str as *const core::ffi::c_void,
        len.wrapping_add(1),
    );
    dup
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecSpecificOptionsCreate"
)]
pub unsafe extern "C" fn avifCodecSpecificOptionsCreate() -> *mut avifCodecSpecificOptions {
    let ava: *mut avifCodecSpecificOptions =
        avifAlloc(size_of::<avifCodecSpecificOptions>()) as *mut avifCodecSpecificOptions;
    if ava.is_null()
        || avifArrayCreate(
            ava as *mut core::ffi::c_void,
            size_of::<avifCodecSpecificOption>() as u32,
            4,
        ) == 0
    {
        avifFree(ava as *mut core::ffi::c_void);
        return core::ptr::null_mut();
    } else {
        ava
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecSpecificOptionsClear"
)]
pub unsafe extern "C" fn avifCodecSpecificOptionsClear(csOptions: *mut avifCodecSpecificOptions) {
    let mut i: u32 = 0;
    while i < (*csOptions).count {
        let entry: *mut avifCodecSpecificOption = (*csOptions).entries.offset(i as isize);
        avifFree((*entry).key as *mut core::ffi::c_void);
        avifFree((*entry).value as *mut core::ffi::c_void);
        i = i.wrapping_add(1);
    }
    (*csOptions).count = 0;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecSpecificOptionsDestroy"
)]
pub unsafe extern "C" fn avifCodecSpecificOptionsDestroy(csOptions: *mut avifCodecSpecificOptions) {
    avifCodecSpecificOptionsClear(csOptions);
    avifArrayDestroy(csOptions as *mut core::ffi::c_void);
    avifFree(csOptions as *mut core::ffi::c_void);
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecSpecificOptionsSet"
)]
pub unsafe extern "C" fn avifCodecSpecificOptionsSet(
    csOptions: *mut avifCodecSpecificOptions,
    key: *const core::ffi::c_char,
    value: *const core::ffi::c_char,
) -> avifResult {
    let mut i: u32 = 0;
    while i < (*csOptions).count {
        let entry: *mut avifCodecSpecificOption = (*csOptions).entries.offset(i as isize);
        if strcmp((*entry).key, key) == 0 {
            if !value.is_null() {
                let newValue: *mut core::ffi::c_char = avifStrdup(value);
                if newValue.is_null() {
                    return AVIF_RESULT_OUT_OF_MEMORY;
                }
                avifFree((*entry).value as *mut core::ffi::c_void);
                (*entry).value = newValue;
            } else {
                avifFree((*entry).key as *mut core::ffi::c_void);
                avifFree((*entry).value as *mut core::ffi::c_void);
                (*csOptions).count = (*csOptions).count.wrapping_sub(1);
                if (*csOptions).count > 0 {
                    memmove(
                        (*csOptions).entries.offset(i as isize) as *mut core::ffi::c_void,
                        (*csOptions).entries.offset(i.wrapping_add(1) as isize)
                            as *const core::ffi::c_void,
                        ((*csOptions).count.wrapping_sub(i) as usize)
                            .wrapping_mul((*csOptions).elementSize as usize),
                    );
                }
            }
            return AVIF_RESULT_OK;
        }
        i = i.wrapping_add(1);
    }
    if !value.is_null() {
        let newKey: *mut core::ffi::c_char = avifStrdup(key);
        if newKey.is_null() {
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let newValue_0: *mut core::ffi::c_char = avifStrdup(value);
        if newValue_0.is_null() {
            avifFree(newKey as *mut core::ffi::c_void);
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        let entry_0: *mut avifCodecSpecificOption =
            avifArrayPush(csOptions as *mut core::ffi::c_void) as *mut avifCodecSpecificOption;
        if entry_0.is_null() {
            avifFree(newKey as *mut core::ffi::c_void);
            avifFree(newValue_0 as *mut core::ffi::c_void);
            return AVIF_RESULT_OUT_OF_MEMORY;
        }
        (*entry_0).key = newKey;
        (*entry_0).value = newValue_0;
    }
    AVIF_RESULT_OK
}
// The table ends with an entry that is not counted, as in the original.
const availableCodecsCount: i32 = 2;
static mut availableCodecs: [AvailableCodec; availableCodecsCount as usize + 1] = unsafe {
    [
        AvailableCodec {
            choice: AVIF_CODEC_CHOICE_DAV1D,
            type_0: AVIF_CODEC_TYPE_AV1,
            name: c"dav1d".as_ptr(),
            version: Some(
                avifCodecVersionDav1d as unsafe extern "C" fn() -> *const core::ffi::c_char,
            ),
            create: Some(avifCodecCreateDav1d as unsafe extern "C" fn() -> *mut avifCodec),
            flags: AVIF_CODEC_FLAG_CAN_DECODE as i32 as u32,
        },
        AvailableCodec {
            choice: AVIF_CODEC_CHOICE_AOM,
            type_0: AVIF_CODEC_TYPE_AV1,
            name: c"aom".as_ptr(),
            version: Some(
                avifCodecVersionAOM as unsafe extern "C" fn() -> *const core::ffi::c_char,
            ),
            create: Some(avifCodecCreateAOM as unsafe extern "C" fn() -> *mut avifCodec),
            flags: ((if cfg!(feature = "codec-aom-decode") {
                AVIF_CODEC_FLAG_CAN_DECODE as i32
            } else {
                0
            }) | (if cfg!(feature = "codec-aom-encode") {
                AVIF_CODEC_FLAG_CAN_ENCODE as i32
            } else {
                0
            })) as u32,
        },
        AvailableCodec {
            choice: AVIF_CODEC_CHOICE_AUTO,
            type_0: AVIF_CODEC_TYPE_UNKNOWN,
            name: core::ptr::null(),
            version: None,
            create: None,
            flags: 0,
        },
    ]
};
unsafe extern "C" fn findAvailableCodec(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
) -> *mut AvailableCodec {
    let mut i: i32 = 0;
    while i < availableCodecsCount {
        if !(choice != AVIF_CODEC_CHOICE_AUTO && availableCodecs[i as usize].choice != choice) {
            if !(requiredFlags != 0
                && availableCodecs[i as usize].flags & requiredFlags != requiredFlags)
            {
                return &mut *core::ptr::addr_of_mut!(availableCodecs)
                    .cast::<AvailableCodec>()
                    .offset(i as isize) as *mut AvailableCodec;
            }
        }
        i += 1;
    }
    core::ptr::null_mut()
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecName")]
pub unsafe extern "C" fn avifCodecName(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
) -> *const core::ffi::c_char {
    let availableCodec: *mut AvailableCodec = findAvailableCodec(choice, requiredFlags);
    if !availableCodec.is_null() {
        return (*availableCodec).name;
    }
    core::ptr::null()
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecTypeFromChoice"
)]
pub unsafe extern "C" fn avifCodecTypeFromChoice(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
) -> avifCodecType {
    let availableCodec: *mut AvailableCodec = findAvailableCodec(choice, requiredFlags);
    if !availableCodec.is_null() {
        return (*availableCodec).type_0;
    }
    AVIF_CODEC_TYPE_UNKNOWN
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCodecChoiceFromName"
)]
pub unsafe extern "C" fn avifCodecChoiceFromName(
    name: *const core::ffi::c_char,
) -> avifCodecChoice {
    let mut i: i32 = 0;
    while i < availableCodecsCount {
        if strcmp(availableCodecs[i as usize].name, name) == 0 {
            return availableCodecs[i as usize].choice;
        }
        i += 1;
    }
    AVIF_CODEC_CHOICE_AUTO
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecCreate")]
pub unsafe extern "C" fn avifCodecCreate(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
    codec: *mut *mut avifCodec,
) -> avifResult {
    *codec = core::ptr::null_mut();
    let availableCodec: *mut AvailableCodec = findAvailableCodec(choice, requiredFlags);
    if availableCodec.is_null() {
        return AVIF_RESULT_NO_CODEC_AVAILABLE;
    }
    *codec = (*availableCodec).create.expect("non-null function pointer")();
    if (*codec).is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    AVIF_RESULT_OK
}
unsafe extern "C" fn append(
    writePos: *mut *mut core::ffi::c_char,
    remainingLen: *mut usize,
    appendStr: *const core::ffi::c_char,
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
    *writePos = (*writePos).add(appendLen);
    **writePos = 0 as core::ffi::c_char;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCodecVersions")]
pub unsafe extern "C" fn avifCodecVersions(outBuffer: *mut core::ffi::c_char) {
    let mut remainingLen: usize = 255;
    let mut writePos: *mut core::ffi::c_char = outBuffer as *mut core::ffi::c_char;
    *writePos = 0 as core::ffi::c_char;
    let mut i: i32 = 0;
    while i < availableCodecsCount {
        if i > 0 {
            append(&mut writePos, &mut remainingLen, c", ".as_ptr());
        }
        append(
            &mut writePos,
            &mut remainingLen,
            availableCodecs[i as usize].name,
        );
        if availableCodecs[i as usize].flags
            & (AVIF_CODEC_FLAG_CAN_ENCODE as i32 | AVIF_CODEC_FLAG_CAN_DECODE as i32) as u32
            == (AVIF_CODEC_FLAG_CAN_ENCODE as i32 | AVIF_CODEC_FLAG_CAN_DECODE as i32) as u32
        {
            append(&mut writePos, &mut remainingLen, c" [enc/dec]".as_ptr());
        } else if availableCodecs[i as usize].flags & AVIF_CODEC_FLAG_CAN_ENCODE != 0 {
            append(&mut writePos, &mut remainingLen, c" [enc]".as_ptr());
        } else if availableCodecs[i as usize].flags & AVIF_CODEC_FLAG_CAN_DECODE != 0 {
            append(&mut writePos, &mut remainingLen, c" [dec]".as_ptr());
        }
        append(&mut writePos, &mut remainingLen, c":".as_ptr());
        append(
            &mut writePos,
            &mut remainingLen,
            availableCodecs[i as usize]
                .version
                .expect("non-null function pointer")(),
        );
        i += 1;
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGainMapCreate")]
pub unsafe extern "C" fn avifGainMapCreate() -> *mut avifGainMap {
    let gainMap: *mut avifGainMap = avifAlloc(size_of::<avifGainMap>()) as *mut avifGainMap;
    if gainMap.is_null() {
        return core::ptr::null_mut();
    }
    avifGainMapSetDefaults(gainMap);
    gainMap
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifGainMapSetDefaults"
)]
pub unsafe extern "C" fn avifGainMapSetDefaults(gainMap: *mut avifGainMap) {
    memset(
        gainMap as *mut core::ffi::c_void,
        0,
        size_of::<avifGainMap>(),
    );
    (*gainMap).altColorPrimaries = AVIF_COLOR_PRIMARIES_UNSPECIFIED;
    (*gainMap).altTransferCharacteristics = AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED;
    (*gainMap).altMatrixCoefficients = AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED;
    (*gainMap).altYUVRange = AVIF_RANGE_FULL;
    (*gainMap).useBaseColorSpace = AVIF_TRUE;
    let mut i: i32 = 0;
    while i < 3 {
        (*gainMap).gainMapMin[i as usize].d = 1;
        (*gainMap).gainMapMax[i as usize].d = 1;
        (*gainMap).gainMapGamma[i as usize].n = 1;
        (*gainMap).gainMapGamma[i as usize].d = 1;
        (*gainMap).baseOffset[i as usize].d = 1;
        (*gainMap).alternateOffset[i as usize].d = 1;
        i += 1;
    }
    (*gainMap).baseHdrHeadroom.d = 1;
    (*gainMap).alternateHdrHeadroom.d = 1;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGainMapDestroy")]
pub unsafe extern "C" fn avifGainMapDestroy(gainMap: *mut avifGainMap) {
    if !(*gainMap).image.is_null() {
        avifImageDestroy((*gainMap).image as *mut avifImage);
    }
    avifRWDataFree(&mut (*gainMap).altICC);
    avifFree(gainMap as *mut core::ffi::c_void);
}
