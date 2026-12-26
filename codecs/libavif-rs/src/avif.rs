// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/avif.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::codec_aom::{avifCodecCreateAOM, avifCodecVersionAOM};
use crate::codec_dav1d::{avifCodecCreateDav1d, avifCodecVersionDav1d};
use crate::exif::{self, InvalidExif};
use crate::mem::{avifAlloc, avifCalloc, avifFree};
use crate::plane::{InputPlane, OutputPlane, PlaneLayout, Planes};
use crate::raw_diag::{avifDiagnosticsClearError, avifDiagnosticsPrintf};
use crate::rawdata::{avifRWDataFree, avifRWDataSet, slice_from_raw};
use crate::types::*;
use crate::utils::{avifArrayCreate, avifArrayDestroy, avifArrayPush};
use libc::{memcpy, memmove, memset, strcmp, strlen};

pub const AVIF_VERSION_STRING: &core::ffi::CStr = c"1.4.2";
pub unsafe fn avifVersion() -> *const core::ffi::c_char {
    AVIF_VERSION_STRING.as_ptr()
}
pub unsafe fn avifGetPixelFormatInfo(format: avifPixelFormat, info: *mut avifPixelFormatInfo) {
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
pub unsafe fn avifResultToString(result: avifResult) -> *const core::ffi::c_char {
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
pub unsafe fn avifImageSetDefaults(image: *mut avifImage) {
    memset(image as *mut core::ffi::c_void, 0, size_of::<avifImage>());
    (*image).yuvRange = AVIF_RANGE_FULL;
    (*image).colorPrimaries = AVIF_COLOR_PRIMARIES_UNSPECIFIED;
    (*image).transferCharacteristics = AVIF_TRANSFER_CHARACTERISTICS_UNSPECIFIED;
    (*image).matrixCoefficients = AVIF_MATRIX_COEFFICIENTS_UNSPECIFIED;
}
pub unsafe fn avifImageCreate(
    width: u32,
    height: u32,
    depth: u32,
    yuvFormat: avifPixelFormat,
) -> *mut avifImage {
    if depth > 16 {
        return core::ptr::null_mut();
    }
    if !(yuvFormat >= AVIF_PIXEL_FORMAT_NONE && yuvFormat < AVIF_PIXEL_FORMAT_COUNT) {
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
pub unsafe fn avifImageCreateEmpty() -> *mut avifImage {
    avifImageCreate(0, 0, 0, AVIF_PIXEL_FORMAT_NONE)
}
pub unsafe fn avifImageCopyNoAlloc(dstImage: *mut avifImage, srcImage: *const avifImage) {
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
pub unsafe fn avifImageCopySamples(
    dstImage: *mut avifImage,
    srcImage: *const avifImage,
    planes: avifPlanesFlags,
) {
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
                    // In a view, the row after the last one can be out of bounds.
                    srcRow = srcRow.wrapping_add(srcRowBytes as usize);
                    dstRow = dstRow.wrapping_add(dstRowBytes as usize);
                    y = y.wrapping_add(1);
                }
            }
        }
        c += 1;
    }
}
unsafe fn avifImageCopyProperties(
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
pub unsafe fn avifImageCopy(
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
pub unsafe fn avifImageSetViewRect(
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
pub unsafe fn avifImageDestroy(image: *mut avifImage) {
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
pub unsafe fn avifImageSetProfileICC(
    image: *mut avifImage,
    icc: *const u8,
    iccSize: usize,
) -> avifResult {
    avifRWDataSet(&mut (*image).icc, icc, iccSize)
}
pub unsafe fn avifImageExtractExifOrientationToIrotImir(image: *mut avifImage) -> avifResult {
    // SAFETY: the pointer is valid. The payload is not part of the image
    // structure, and nothing writes to it.
    let (exif, image) = unsafe {
        (
            slice_from_raw((*image).exif.data, (*image).exif.size),
            &mut *image,
        )
    };
    match exif::orientation_offset(exif) {
        Ok(offset) => {
            exif::set_orientation(image, offset.map(|offset| exif[offset]));
            AVIF_RESULT_OK
        }
        Err(InvalidExif) => AVIF_RESULT_INVALID_EXIF_PAYLOAD,
    }
}

pub unsafe fn avifImageSetMetadataExif(
    image: *mut avifImage,
    exif: *const u8,
    exifSize: usize,
) -> avifResult {
    // SAFETY: the pointers are valid.
    unsafe {
        let result = avifRWDataSet(&mut (*image).exif, exif, exifSize);
        if result == AVIF_RESULT_OK {
            // Exif without a valid orientation is no error.
            avifImageExtractExifOrientationToIrotImir(image);
        }
        result
    }
}
pub unsafe fn avifImageSetMetadataXMP(
    image: *mut avifImage,
    xmp: *const u8,
    xmpSize: usize,
) -> avifResult {
    avifRWDataSet(&mut (*image).xmp, xmp, xmpSize)
}
pub unsafe fn avifImagePushProperty(
    image: *mut avifImage,
    boxtype: *const u8,
    usertype: *const u8,
    boxPayload: *const u8,
    boxPayloadSize: usize,
) -> avifResult {
    if (*image).numProperties
        >= (18446744073709551615_usize).wrapping_div(size_of::<avifImageItemProperty>())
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
    if (*image).numProperties != 0 {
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
pub unsafe fn avifImageAllocatePlanes(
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
pub unsafe fn avifImageFreePlanes(image: *mut avifImage, planes: avifPlanesFlags) {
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
pub unsafe fn avifImageStealPlanes(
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
pub unsafe fn avifImageUsesU16(image: *const avifImage) -> avifBool {
    ((*image).depth > 8) as i32
}
pub unsafe fn avifImageIsOpaque(image: *const avifImage) -> avifBool {
    if (*image).alphaPlane.is_null() {
        return AVIF_TRUE;
    }
    let opaqueValue: u32 = ((1_u32) << (*image).depth).wrapping_sub(1_u32);
    let mut row: *const u8 = (*image).alphaPlane;
    let mut y: u32 = 0;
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
pub unsafe fn avifImagePlane(image: *const avifImage, channel: i32) -> *mut u8 {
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
pub unsafe fn avifImagePlaneRowBytes(image: *const avifImage, channel: i32) -> u32 {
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
pub unsafe fn avifImagePlaneWidth(image: *const avifImage, channel: i32) -> u32 {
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
pub unsafe fn avifImagePlaneHeight(image: *const avifImage, channel: i32) -> u32 {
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
impl avifImage {
    /// The layout and the address of each plane that `selection` names.
    fn plane_addresses(&self, selection: avifPlanesFlags) -> Planes<(PlaneLayout, *mut u8)> {
        [AVIF_CHAN_Y, AVIF_CHAN_U, AVIF_CHAN_V, AVIF_CHAN_A].map(|channel| {
            let flag = if channel == AVIF_CHAN_A {
                AVIF_PLANES_A
            } else {
                AVIF_PLANES_YUV
            };
            if selection & flag == 0 {
                return None;
            }
            let channel = channel as i32;
            // SAFETY: the functions only read the fields of `self`.
            unsafe {
                let layout = PlaneLayout {
                    width: avifImagePlaneWidth(self, channel) as usize,
                    height: avifImagePlaneHeight(self, channel) as usize,
                    row_bytes: avifImagePlaneRowBytes(self, channel) as usize,
                    depth: self.depth,
                };
                Some((layout, avifImagePlane(self, channel)))
            }
        })
    }

    /// The planes that `selection` names, for a safe module that writes them.
    ///
    /// # Safety
    ///
    /// As for [`OutputPlane::new`], for each selected plane.
    pub(crate) unsafe fn output_planes<'a>(
        &self,
        selection: avifPlanesFlags,
    ) -> Planes<OutputPlane<'a>> {
        self.plane_addresses(selection).map(|plane| {
            // SAFETY: the caller guarantees it.
            plane.map(|(layout, data)| unsafe { OutputPlane::new(layout, data) })
        })
    }

    /// The planes that `selection` names, for a safe module that reads them.
    ///
    /// # Safety
    ///
    /// As for [`InputPlane::new`], for each selected plane.
    pub(crate) unsafe fn input_planes<'a>(
        &self,
        selection: avifPlanesFlags,
    ) -> Planes<InputPlane<'a>> {
        self.plane_addresses(selection).map(|plane| {
            // SAFETY: the caller guarantees it.
            plane.map(|(layout, data)| unsafe { InputPlane::new(layout, data) })
        })
    }
}
pub unsafe fn avifDimensionsTooLarge(
    width: u32,
    height: u32,
    imageSizeLimit: u32,
    imageDimensionLimit: u32,
) -> avifBool {
    dimensions_too_large(width, height, imageSizeLimit, imageDimensionLimit).into()
}
/// Whether an image exceeds one of the limits. A limit of zero is no limit. The height
/// must not be zero.
pub(crate) fn dimensions_too_large(
    width: u32,
    height: u32,
    size_limit: u32,
    dimension_limit: u32,
) -> bool {
    size_limit != 0 && width > size_limit / height
        || dimension_limit != 0 && width.max(height) > dimension_limit
}
pub unsafe fn avifCodecDestroy(codec: *mut avifCodec) {
    if !codec.is_null() && (*codec).destroyInternal.is_some() {
        (*codec).destroyInternal.expect("non-null function pointer")(codec as *mut avifCodec);
    }
    avifFree(codec as *mut core::ffi::c_void);
}
pub unsafe fn avifRGBFormatIsGray(format: avifRGBFormat) -> avifBool {
    (format == AVIF_RGB_FORMAT_GRAY
        || format == AVIF_RGB_FORMAT_GRAYA
        || format == AVIF_RGB_FORMAT_AGRAY) as i32
}
pub unsafe fn avifRGBFormatHasAlpha(format: avifRGBFormat) -> avifBool {
    (format != AVIF_RGB_FORMAT_RGB
        && format != AVIF_RGB_FORMAT_BGR
        && format != AVIF_RGB_FORMAT_RGB_565
        && format != AVIF_RGB_FORMAT_GRAY) as i32
}
pub unsafe fn avifRGBFormatChannelCount(format: avifRGBFormat) -> u32 {
    if format == AVIF_RGB_FORMAT_GRAY {
        return 1;
    }
    if format == AVIF_RGB_FORMAT_GRAYA || format == AVIF_RGB_FORMAT_AGRAY {
        return 2;
    }
    (if avifRGBFormatHasAlpha(format) != 0 {
        4
    } else {
        3
    }) as u32
}
pub unsafe fn avifRGBImagePixelSize(rgb: *const avifRGBImage) -> u32 {
    if (*rgb).format == AVIF_RGB_FORMAT_RGB_565 {
        return 2;
    }
    avifRGBFormatChannelCount((*rgb).format)
        .wrapping_mul((if (*rgb).depth > 8 { 2 } else { 1 }) as u32)
}
pub unsafe fn avifRGBImageSetDefaults(rgb: *mut avifRGBImage, image: *const avifImage) {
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
pub unsafe fn avifRGBImageAllocatePixels(rgb: *mut avifRGBImage) -> avifResult {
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
pub unsafe fn avifRGBImageFreePixels(rgb: *mut avifRGBImage) {
    if !(*rgb).pixels.is_null() {
        avifFree((*rgb).pixels as *mut core::ffi::c_void);
    }
    (*rgb).pixels = core::ptr::null_mut();
    (*rgb).rowBytes = 0;
}
unsafe fn calcCenter(dim: i32) -> avifFraction {
    let mut f: avifFraction = avifFraction { n: 0, d: 0 };
    f.n = dim >> 1;
    f.d = 1;
    if dim % 2 != 0 {
        f.n = dim;
        f.d = 2;
    }
    f
}
unsafe fn avifCropRectIsValid(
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
pub unsafe fn avifCropRectFromCleanApertureBox(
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
    let horizOff = avifFraction {
        n: horizOffN,
        d: horizOffD,
    };
    let Some(croppedCenterX) = uncroppedCenterX.checked_add(horizOff) else {
        avifDiagnosticsPrintf(diag, c"[Strict] croppedCenterX overflowed".as_ptr());
        return AVIF_FALSE;
    };
    let vertOff = avifFraction {
        n: vertOffN,
        d: vertOffD,
    };
    let Some(croppedCenterY) = uncroppedCenterY.checked_add(vertOff) else {
        avifDiagnosticsPrintf(diag, c"[Strict] croppedCenterY overflowed".as_ptr());
        return AVIF_FALSE;
    };
    let halfW = avifFraction { n: clapW, d: 2 };
    let Some(cropX) = croppedCenterX.checked_sub(halfW) else {
        avifDiagnosticsPrintf(diag, c"[Strict] cropX overflowed".as_ptr());
        return AVIF_FALSE;
    };
    if cropX.n % cropX.d != 0 {
        avifDiagnosticsPrintf(
            diag,
            c"[Strict] calculated crop X offset %d/%d is not an integer".as_ptr(),
            cropX.n,
            cropX.d,
        );
        return AVIF_FALSE;
    }
    let halfH = avifFraction { n: clapH, d: 2 };
    let Some(cropY) = croppedCenterY.checked_sub(halfH) else {
        avifDiagnosticsPrintf(diag, c"[Strict] cropY overflowed".as_ptr());
        return AVIF_FALSE;
    };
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
pub unsafe fn avifAreGridDimensionsValid(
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
unsafe fn avifStrdup(str: *const core::ffi::c_char) -> *mut core::ffi::c_char {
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
pub unsafe fn avifCodecSpecificOptionsCreate() -> *mut avifCodecSpecificOptions {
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
        core::ptr::null_mut()
    } else {
        ava
    }
}
pub unsafe fn avifCodecSpecificOptionsClear(csOptions: *mut avifCodecSpecificOptions) {
    let mut i: u32 = 0;
    while i < (*csOptions).count {
        let entry: *mut avifCodecSpecificOption = (*csOptions).entries.offset(i as isize);
        avifFree((*entry).key as *mut core::ffi::c_void);
        avifFree((*entry).value as *mut core::ffi::c_void);
        i = i.wrapping_add(1);
    }
    (*csOptions).count = 0;
}
pub unsafe fn avifCodecSpecificOptionsDestroy(csOptions: *mut avifCodecSpecificOptions) {
    avifCodecSpecificOptionsClear(csOptions);
    avifArrayDestroy(csOptions as *mut core::ffi::c_void);
    avifFree(csOptions as *mut core::ffi::c_void);
}
pub unsafe fn avifCodecSpecificOptionsSet(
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
/// A codec that this build has, in the order in which `AVIF_CODEC_CHOICE_AUTO` picks it.
struct AvailableCodec {
    choice: avifCodecChoice,
    type_0: avifCodecType,
    name: &'static core::ffi::CStr,
    version: unsafe fn() -> *const core::ffi::c_char,
    create: unsafe fn() -> *mut avifCodec,
    flags: avifCodecFlags,
}
static availableCodecs: [AvailableCodec; 2] = [
    AvailableCodec {
        choice: AVIF_CODEC_CHOICE_DAV1D,
        type_0: AVIF_CODEC_TYPE_AV1,
        name: c"dav1d",
        version: avifCodecVersionDav1d,
        create: avifCodecCreateDav1d,
        flags: AVIF_CODEC_FLAG_CAN_DECODE,
    },
    AvailableCodec {
        choice: AVIF_CODEC_CHOICE_AOM,
        type_0: AVIF_CODEC_TYPE_AV1,
        name: c"aom",
        version: avifCodecVersionAOM,
        create: avifCodecCreateAOM,
        flags: (if cfg!(feature = "codec-aom-decode") {
            AVIF_CODEC_FLAG_CAN_DECODE
        } else {
            0
        }) | (if cfg!(feature = "codec-aom-encode") {
            AVIF_CODEC_FLAG_CAN_ENCODE
        } else {
            0
        }),
    },
];
/// Find the first codec that matches `choice` and has all of `requiredFlags`.
fn findAvailableCodec(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
) -> Option<&'static AvailableCodec> {
    availableCodecs.iter().find(|codec| {
        (choice == AVIF_CODEC_CHOICE_AUTO || codec.choice == choice)
            && codec.flags & requiredFlags == requiredFlags
    })
}
pub unsafe fn avifCodecName(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
) -> *const core::ffi::c_char {
    match findAvailableCodec(choice, requiredFlags) {
        Some(codec) => codec.name.as_ptr(),
        None => core::ptr::null(),
    }
}
pub unsafe fn avifCodecTypeFromChoice(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
) -> avifCodecType {
    findAvailableCodec(choice, requiredFlags).map_or(AVIF_CODEC_TYPE_UNKNOWN, |codec| codec.type_0)
}
pub unsafe fn avifCodecCreate(
    choice: avifCodecChoice,
    requiredFlags: avifCodecFlags,
    codec: *mut *mut avifCodec,
) -> avifResult {
    *codec = core::ptr::null_mut();
    let Some(availableCodec) = findAvailableCodec(choice, requiredFlags) else {
        return AVIF_RESULT_NO_CODEC_AVAILABLE;
    };
    *codec = (availableCodec.create)();
    if (*codec).is_null() {
        return AVIF_RESULT_OUT_OF_MEMORY;
    }
    AVIF_RESULT_OK
}
unsafe fn append(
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
pub unsafe fn avifCodecVersions(outBuffer: *mut core::ffi::c_char) {
    let mut remainingLen: usize = 255;
    let mut writePos: *mut core::ffi::c_char = outBuffer as *mut core::ffi::c_char;
    *writePos = 0 as core::ffi::c_char;
    for (i, codec) in availableCodecs.iter().enumerate() {
        if i > 0 {
            append(&mut writePos, &mut remainingLen, c", ".as_ptr());
        }
        append(&mut writePos, &mut remainingLen, codec.name.as_ptr());
        let suffix = match (
            codec.flags & AVIF_CODEC_FLAG_CAN_ENCODE != 0,
            codec.flags & AVIF_CODEC_FLAG_CAN_DECODE != 0,
        ) {
            (true, true) => c" [enc/dec]",
            (true, false) => c" [enc]",
            (false, true) => c" [dec]",
            (false, false) => c"",
        };
        append(&mut writePos, &mut remainingLen, suffix.as_ptr());
        append(&mut writePos, &mut remainingLen, c":".as_ptr());
        append(&mut writePos, &mut remainingLen, (codec.version)());
    }
}
pub unsafe fn avifGainMapCreate() -> *mut avifGainMap {
    let gainMap: *mut avifGainMap = avifAlloc(size_of::<avifGainMap>()) as *mut avifGainMap;
    if gainMap.is_null() {
        return core::ptr::null_mut();
    }
    avifGainMapSetDefaults(gainMap);
    gainMap
}
pub unsafe fn avifGainMapSetDefaults(gainMap: *mut avifGainMap) {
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
pub unsafe fn avifGainMapDestroy(gainMap: *mut avifGainMap) {
    if !(*gainMap).image.is_null() {
        avifImageDestroy((*gainMap).image as *mut avifImage);
    }
    avifRWDataFree(&mut (*gainMap).altICC);
    avifFree(gainMap as *mut core::ffi::c_void);
}
