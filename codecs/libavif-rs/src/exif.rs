// Copyright 2022 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/exif.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
extern "C" {
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifRWDataSet")]
    fn avifRWDataSet(
        raw: *mut avifRWData,
        data: *const u8,
        len: usize,
    ) -> avifResult;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifROStreamStart")]
    fn avifROStreamStart(
        stream: *mut avifROStream,
        raw: *mut avifROData,
        diag: *mut avifDiagnostics,
        diagContext: *const core::ffi::c_char,
    );
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifROStreamOffset")]
    fn avifROStreamOffset(stream: *const avifROStream) -> usize;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifROStreamSetOffset")]
    fn avifROStreamSetOffset(stream: *mut avifROStream, offset: usize);
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifROStreamSkip")]
    fn avifROStreamSkip(stream: *mut avifROStream, byteCount: usize) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifROStreamReadU16Endianness")]
    fn avifROStreamReadU16Endianness(
        stream: *mut avifROStream,
        v: *mut u16,
        littleEndian: avifBool,
    ) -> avifBool;
    #[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_avifROStreamReadU32Endianness")]
    fn avifROStreamReadU32Endianness(
        stream: *mut avifROStream,
        v: *mut u32,
        littleEndian: avifBool,
    ) -> avifBool;
    fn memcmp(
        __s1: *const core::ffi::c_void,
        __s2: *const core::ffi::c_void,
        __n: usize,
    ) -> i32;
}
pub type avifBool = i32;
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
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifROStream {
    pub raw: *mut avifROData,
    pub offset: usize,
    pub numUsedBitsInPartialByte: usize,
    pub diag: *mut avifDiagnostics,
    pub diagContext: *const core::ffi::c_char,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifDiagnostics {
    pub error: [core::ffi::c_char; 256],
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
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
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
