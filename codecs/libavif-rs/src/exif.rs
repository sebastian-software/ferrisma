// Copyright 2022 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/exif.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::rawdata::avifRWDataSet;
use crate::stream::{
    avifROStreamOffset, avifROStreamReadU16Endianness, avifROStreamReadU32Endianness,
    avifROStreamSetOffset, avifROStreamSkip, avifROStreamStart,
};
use crate::types::*;
use libc::memcmp;

#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifGetExifTiffHeaderOffset"
)]
pub unsafe extern "C" fn avifGetExifTiffHeaderOffset(
    exif: *const u8,
    mut exifSize: usize,
    offset: *mut usize,
) -> avifResult {
    let tiffHeaderBE: [u8; 4] = ['M' as i32 as u8, 'M' as i32 as u8, 0, 42];
    let tiffHeaderLE: [u8; 4] = ['I' as i32 as u8, 'I' as i32 as u8, 42, 0];
    exifSize = if exifSize < 4294967295 {
        exifSize
    } else {
        4294967295
    };
    *offset = 0;
    while (*offset).wrapping_add(4) <= exifSize {
        if memcmp(
            exif.add(*offset) as *const core::ffi::c_void,
            tiffHeaderBE.as_ptr() as *const core::ffi::c_void,
            4,
        ) == 0
            || memcmp(
                exif.add(*offset) as *const core::ffi::c_void,
                tiffHeaderLE.as_ptr() as *const core::ffi::c_void,
                4,
            ) == 0
        {
            return AVIF_RESULT_OK;
        }
        *offset = (*offset).wrapping_add(1);
    }
    AVIF_RESULT_INVALID_EXIF_PAYLOAD
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifGetExifOrientationOffset"
)]
pub unsafe extern "C" fn avifGetExifOrientationOffset(
    exif: *const u8,
    exifSize: usize,
    offset: *mut usize,
) -> avifResult {
    let result: avifResult = avifGetExifTiffHeaderOffset(exif, exifSize, offset);
    if result != AVIF_RESULT_OK {
        return result;
    }
    let mut raw: avifROData = avifROData {
        data: exif.add(*offset),
        size: exifSize.wrapping_sub(*offset),
    };
    let littleEndian: avifBool = (*(raw.data) as i32 == 'I' as i32) as i32;
    let mut stream: avifROStream = avifROStream {
        raw: core::ptr::null_mut(),
        offset: 0,
        numUsedBitsInPartialByte: 0,
        diag: core::ptr::null_mut(),
        diagContext: core::ptr::null(),
    };
    avifROStreamStart(
        &mut stream,
        &mut raw,
        core::ptr::null_mut(),
        core::ptr::null(),
    );
    let mut offsetTo0thIfd: u32 = 0;
    if avifROStreamSkip(&mut stream, 4) == 0
        || avifROStreamReadU32Endianness(&mut stream, &mut offsetTo0thIfd, littleEndian) == 0
    {
        return AVIF_RESULT_INVALID_EXIF_PAYLOAD;
    }
    avifROStreamSetOffset(&mut stream, offsetTo0thIfd as usize);
    let mut fieldCount: u16 = 0;
    if avifROStreamReadU16Endianness(&mut stream, &mut fieldCount, littleEndian) == 0 {
        return AVIF_RESULT_INVALID_EXIF_PAYLOAD;
    }
    let mut field: u16 = 0;
    while (field as i32) < fieldCount as i32 {
        let mut tag: u16 = 0;
        let mut type_0: u16 = 0;
        let mut count: u32 = 0;
        let mut firstHalfOfValueOffset: u16 = 0;
        if avifROStreamReadU16Endianness(&mut stream, &mut tag, littleEndian) == 0
            || avifROStreamReadU16Endianness(&mut stream, &mut type_0, littleEndian) == 0
            || avifROStreamReadU32Endianness(&mut stream, &mut count, littleEndian) == 0
            || avifROStreamReadU16Endianness(&mut stream, &mut firstHalfOfValueOffset, littleEndian)
                == 0
            || avifROStreamSkip(&mut stream, 2) == 0
        {
            return AVIF_RESULT_INVALID_EXIF_PAYLOAD;
        }
        let shortType: u16 = 0x3;
        if tag as i32 == 0x112 && type_0 as i32 == shortType as i32 && count == 0x1 {
            if firstHalfOfValueOffset as i32 >= 1 && firstHalfOfValueOffset as i32 <= 8 {
                *offset = (*offset).wrapping_add(
                    avifROStreamOffset(&stream)
                        .wrapping_sub((if littleEndian != 0 { 4 } else { 3 }) as usize),
                );
                return AVIF_RESULT_OK;
            }
        }
        field = field.wrapping_add(1);
    }
    *offset = exifSize;
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageExtractExifOrientationToIrotImir"
)]
pub unsafe extern "C" fn avifImageExtractExifOrientationToIrotImir(
    image: *mut avifImage,
) -> avifResult {
    let otherFlags: avifTransformFlags = (*image).transformFlags
        & !(AVIF_TRANSFORM_IROT as i32 | AVIF_TRANSFORM_IMIR as i32) as avifTransformFlags;
    let mut offset: usize = 0;
    let result: avifResult =
        avifGetExifOrientationOffset((*image).exif.data, (*image).exif.size, &mut offset);
    if result != AVIF_RESULT_OK {
        return result;
    }
    if offset < (*image).exif.size {
        let orientation: u8 = *(*image).exif.data.add(offset);
        match orientation as i32 {
            1 => {
                (*image).transformFlags = otherFlags;
                (*image).irot.angle = 0;
                (*image).imir.axis = 0;
                return AVIF_RESULT_OK;
            }
            2 => {
                (*image).transformFlags = otherFlags | AVIF_TRANSFORM_IMIR;
                (*image).irot.angle = 0;
                (*image).imir.axis = 1;
                return AVIF_RESULT_OK;
            }
            3 => {
                (*image).transformFlags = otherFlags | AVIF_TRANSFORM_IROT;
                (*image).irot.angle = 2;
                (*image).imir.axis = 0;
                return AVIF_RESULT_OK;
            }
            4 => {
                (*image).transformFlags = otherFlags | AVIF_TRANSFORM_IMIR;
                (*image).irot.angle = 0;
                (*image).imir.axis = 0;
                return AVIF_RESULT_OK;
            }
            5 => {
                (*image).transformFlags = otherFlags | AVIF_TRANSFORM_IROT | AVIF_TRANSFORM_IMIR;
                (*image).irot.angle = 1;
                (*image).imir.axis = 0;
                return AVIF_RESULT_OK;
            }
            6 => {
                (*image).transformFlags = otherFlags | AVIF_TRANSFORM_IROT;
                (*image).irot.angle = 3;
                (*image).imir.axis = 0;
                return AVIF_RESULT_OK;
            }
            7 => {
                (*image).transformFlags = otherFlags | AVIF_TRANSFORM_IROT | AVIF_TRANSFORM_IMIR;
                (*image).irot.angle = 3;
                (*image).imir.axis = 0;
                return AVIF_RESULT_OK;
            }
            8 => {
                (*image).transformFlags = otherFlags | AVIF_TRANSFORM_IROT;
                (*image).irot.angle = 1;
                (*image).imir.axis = 0;
                return AVIF_RESULT_OK;
            }
            _ => {}
        }
    }
    (*image).transformFlags = otherFlags;
    (*image).irot.angle = 0;
    (*image).imir.axis = 0;
    AVIF_RESULT_OK
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifImageSetMetadataExif"
)]
pub unsafe extern "C" fn avifImageSetMetadataExif(
    image: *mut avifImage,
    exif: *const u8,
    exifSize: usize,
) -> avifResult {
    let result__: avifResult = avifRWDataSet(&mut (*image).exif, exif, exifSize);
    if result__ != AVIF_RESULT_OK {
        return result__;
    }
    avifImageExtractExifOrientationToIrotImir(image);
    AVIF_RESULT_OK
}
