// Copyright 2022 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/exif.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use crate::rawdata::avifRWDataSet;
use crate::stream::{avifROStreamOffset, avifROStreamReadU16Endianness, avifROStreamReadU32Endianness, avifROStreamSetOffset, avifROStreamSkip, avifROStreamStart};
use libc::memcmp;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGetExifTiffHeaderOffset")]
pub unsafe extern "C" fn avifGetExifTiffHeaderOffset(
    mut exif: *const u8,
    mut exifSize: usize,
    mut offset: *mut usize,
) -> avifResult {
    let tiffHeaderBE: [u8; 4] = [
        'M' as i32 as u8,
        'M' as i32 as u8,
        0 as i32 as u8,
        42 as i32 as u8,
    ];
    let tiffHeaderLE: [u8; 4] = [
        'I' as i32 as u8,
        'I' as i32 as u8,
        42 as i32 as u8,
        0 as i32 as u8,
    ];
    exifSize = if exifSize < 4294967295 as usize {
        exifSize
    } else {
        4294967295 as usize
    };
    *offset = 0 as usize;
    while (*offset).wrapping_add(4 as usize) <= exifSize {
        if memcmp(
            &*exif.offset(*offset as isize) as *const u8
                as *const core::ffi::c_void,
            tiffHeaderBE.as_ptr() as *const core::ffi::c_void,
            4 as usize,
        ) == 0
            || memcmp(
                &*exif.offset(*offset as isize) as *const u8
                    as *const core::ffi::c_void,
                tiffHeaderLE.as_ptr() as *const core::ffi::c_void,
                4 as usize,
            ) == 0
        {
            return AVIF_RESULT_OK;
        }
        *offset = (*offset).wrapping_add(1);
    }
    return AVIF_RESULT_INVALID_EXIF_PAYLOAD;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifGetExifOrientationOffset")]
pub unsafe extern "C" fn avifGetExifOrientationOffset(
    mut exif: *const u8,
    mut exifSize: usize,
    mut offset: *mut usize,
) -> avifResult {
    let result: avifResult = avifGetExifTiffHeaderOffset(exif, exifSize, offset)
        as avifResult;
    if result as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result;
    }
    let mut raw: avifROData = {
        let mut init = avifROData {
            data: exif.offset(*offset as isize),
            size: exifSize.wrapping_sub(*offset),
        };
        init
    };
    let littleEndian: avifBool = (*(raw.data).offset(0 as i32 as isize)
        as i32 == 'I' as i32) as i32;
    let mut stream: avifROStream = avifROStream {
        raw: 0 as *mut avifROData,
        offset: 0,
        numUsedBitsInPartialByte: 0,
        diag: 0 as *mut avifDiagnostics,
        diagContext: 0 as *const core::ffi::c_char,
    };
    avifROStreamStart(
        &mut stream,
        &mut raw,
        0 as *mut avifDiagnostics,
        0 as *const core::ffi::c_char,
    );
    let mut offsetTo0thIfd: u32 = 0;
    if avifROStreamSkip(&mut stream, 4 as usize) == 0
        || avifROStreamReadU32Endianness(&mut stream, &mut offsetTo0thIfd, littleEndian)
            == 0
    {
        return AVIF_RESULT_INVALID_EXIF_PAYLOAD;
    }
    avifROStreamSetOffset(&mut stream, offsetTo0thIfd as usize);
    let mut fieldCount: u16 = 0;
    if avifROStreamReadU16Endianness(&mut stream, &mut fieldCount, littleEndian) == 0 {
        return AVIF_RESULT_INVALID_EXIF_PAYLOAD;
    }
    let mut field: u16 = 0 as u16;
    while (field as i32) < fieldCount as i32 {
        let mut tag: u16 = 0;
        let mut type_0: u16 = 0;
        let mut count: u32 = 0;
        let mut firstHalfOfValueOffset: u16 = 0;
        if avifROStreamReadU16Endianness(&mut stream, &mut tag, littleEndian) == 0
            || avifROStreamReadU16Endianness(&mut stream, &mut type_0, littleEndian) == 0
            || avifROStreamReadU32Endianness(&mut stream, &mut count, littleEndian) == 0
            || avifROStreamReadU16Endianness(
                &mut stream,
                &mut firstHalfOfValueOffset,
                littleEndian,
            ) == 0 || avifROStreamSkip(&mut stream, 2 as usize) == 0
        {
            return AVIF_RESULT_INVALID_EXIF_PAYLOAD;
        }
        let shortType: u16 = 0x3 as u16;
        if tag as i32 == 0x112 as i32
            && type_0 as i32 == shortType as i32
            && count == 0x1 as u32
        {
            if firstHalfOfValueOffset as i32 >= 1 as i32
                && firstHalfOfValueOffset as i32 <= 8 as i32
            {
                *offset = (*offset)
                    .wrapping_add(
                        (avifROStreamOffset(&mut stream))
                            .wrapping_sub(
                                (if littleEndian != 0 {
                                    4 as i32
                                } else {
                                    3 as i32
                                }) as usize,
                            ),
                    );
                return AVIF_RESULT_OK;
            }
        }
        field = field.wrapping_add(1);
    }
    *offset = exifSize;
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageExtractExifOrientationToIrotImir")]
pub unsafe extern "C" fn avifImageExtractExifOrientationToIrotImir(
    mut image: *mut avifImage,
) -> avifResult {
    let otherFlags: avifTransformFlags = (*image).transformFlags
        & !(AVIF_TRANSFORM_IROT as i32
            | AVIF_TRANSFORM_IMIR as i32) as avifTransformFlags;
    let mut offset: usize = 0;
    let result: avifResult = avifGetExifOrientationOffset(
        (*image).exif.data,
        (*image).exif.size,
        &mut offset,
    ) as avifResult;
    if result as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result;
    }
    if offset < (*image).exif.size {
        let orientation: u8 = *((*image).exif.data).offset(offset as isize);
        match orientation as i32 {
            1 => {
                (*image).transformFlags = otherFlags;
                (*image).irot.angle = 0 as u8;
                (*image).imir.axis = 0 as u8;
                return AVIF_RESULT_OK;
            }
            2 => {
                (*image).transformFlags = otherFlags
                    | AVIF_TRANSFORM_IMIR as i32 as avifTransformFlags;
                (*image).irot.angle = 0 as u8;
                (*image).imir.axis = 1 as u8;
                return AVIF_RESULT_OK;
            }
            3 => {
                (*image).transformFlags = otherFlags
                    | AVIF_TRANSFORM_IROT as i32 as avifTransformFlags;
                (*image).irot.angle = 2 as u8;
                (*image).imir.axis = 0 as u8;
                return AVIF_RESULT_OK;
            }
            4 => {
                (*image).transformFlags = otherFlags
                    | AVIF_TRANSFORM_IMIR as i32 as avifTransformFlags;
                (*image).irot.angle = 0 as u8;
                (*image).imir.axis = 0 as u8;
                return AVIF_RESULT_OK;
            }
            5 => {
                (*image).transformFlags = otherFlags
                    | AVIF_TRANSFORM_IROT as i32 as avifTransformFlags
                    | AVIF_TRANSFORM_IMIR as i32 as avifTransformFlags;
                (*image).irot.angle = 1 as u8;
                (*image).imir.axis = 0 as u8;
                return AVIF_RESULT_OK;
            }
            6 => {
                (*image).transformFlags = otherFlags
                    | AVIF_TRANSFORM_IROT as i32 as avifTransformFlags;
                (*image).irot.angle = 3 as u8;
                (*image).imir.axis = 0 as u8;
                return AVIF_RESULT_OK;
            }
            7 => {
                (*image).transformFlags = otherFlags
                    | AVIF_TRANSFORM_IROT as i32 as avifTransformFlags
                    | AVIF_TRANSFORM_IMIR as i32 as avifTransformFlags;
                (*image).irot.angle = 3 as u8;
                (*image).imir.axis = 0 as u8;
                return AVIF_RESULT_OK;
            }
            8 => {
                (*image).transformFlags = otherFlags
                    | AVIF_TRANSFORM_IROT as i32 as avifTransformFlags;
                (*image).irot.angle = 1 as u8;
                (*image).imir.axis = 0 as u8;
                return AVIF_RESULT_OK;
            }
            _ => {}
        }
    }
    (*image).transformFlags = otherFlags;
    (*image).irot.angle = 0 as u8;
    (*image).imir.axis = 0 as u8;
    return AVIF_RESULT_OK;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifImageSetMetadataExif")]
pub unsafe extern "C" fn avifImageSetMetadataExif(
    mut image: *mut avifImage,
    mut exif: *const u8,
    mut exifSize: usize,
) -> avifResult {
    let result__: avifResult = avifRWDataSet(&mut (*image).exif, exif, exifSize)
        as avifResult;
    if result__ as u32
        != AVIF_RESULT_OK as i32 as u32
    {
        return result__;
    }
    avifImageExtractExifOrientationToIrotImir(image);
    return AVIF_RESULT_OK;
}
