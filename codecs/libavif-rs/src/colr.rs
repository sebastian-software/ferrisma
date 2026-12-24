// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Mechanically translated from upstream/libavif/src/colr.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.
use crate::platform::fabsf;

extern "C" {
    fn expf(_: f32) -> f32;
    fn logf(_: f32) -> f32;
    fn log10f(_: f32) -> f32;
    fn powf(_: f32, _: f32) -> f32;
    fn sqrtf(_: f32) -> f32;
    fn memcpy(
        __dst: *mut core::ffi::c_void,
        __src: *const core::ffi::c_void,
        __n: usize,
    ) -> *mut core::ffi::c_void;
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
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifColorPrimariesTable {
    pub colorPrimariesEnum: avifColorPrimaries,
    pub name: *const core::ffi::c_char,
    pub primaries: [f32; 8],
}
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
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifMatrixCoefficientsTable {
    pub matrixCoefficientsEnum: avifMatrixCoefficients,
    pub name: *const core::ffi::c_char,
    pub kr: f32,
    pub kb: f32,
}
pub type avifTransferFunction = Option<
    unsafe extern "C" fn(f32) -> f32,
>;
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifTransferCharacteristicsTable {
    pub transferCharacteristicsEnum: avifTransferCharacteristics,
    pub name: *const core::ffi::c_char,
    pub toLinear: avifTransferFunction,
    pub toGamma: avifTransferFunction,
}
pub const NULL: *mut core::ffi::c_void = 0 as *mut core::ffi::c_void;
pub const AVIF_TRUE: i32 = 1 as i32;
pub const AVIF_FALSE: i32 = 0 as i32;
static mut avifColorPrimariesTables: [avifColorPrimariesTable; 11] = [
    {
        let mut init = avifColorPrimariesTable {
            colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT709 as i32
                as avifColorPrimaries,
            name: b"BT.709\0" as *const u8 as *const core::ffi::c_char,
            primaries: [
                0.64f32,
                0.33f32,
                0.3f32,
                0.6f32,
                0.15f32,
                0.06f32,
                0.3127f32,
                0.329f32,
            ],
        };
        init
    },
    {
        let mut init = avifColorPrimariesTable {
            colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT470M as i32
                as avifColorPrimaries,
            name: b"BT.470-6 System M\0" as *const u8 as *const core::ffi::c_char,
            primaries: [
                0.67f32,
                0.33f32,
                0.21f32,
                0.71f32,
                0.14f32,
                0.08f32,
                0.310f32,
                0.316f32,
            ],
        };
        init
    },
    {
        let mut init = avifColorPrimariesTable {
            colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT470BG as i32
                as avifColorPrimaries,
            name: b"BT.470-6 System BG\0" as *const u8 as *const core::ffi::c_char,
            primaries: [
                0.64f32,
                0.33f32,
                0.29f32,
                0.60f32,
                0.15f32,
                0.06f32,
                0.3127f32,
                0.3290f32,
            ],
        };
        init
    },
    {
        let mut init = avifColorPrimariesTable {
            colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT601 as i32
                as avifColorPrimaries,
            name: b"BT.601\0" as *const u8 as *const core::ffi::c_char,
            primaries: [
                0.630f32,
                0.340f32,
                0.310f32,
                0.595f32,
                0.155f32,
                0.070f32,
                0.3127f32,
                0.3290f32,
            ],
        };
        init
    },
    {
        let mut init = avifColorPrimariesTable {
            colorPrimariesEnum: AVIF_COLOR_PRIMARIES_SMPTE240 as i32
                as avifColorPrimaries,
            name: b"SMPTE 240M\0" as *const u8 as *const core::ffi::c_char,
            primaries: [
                0.630f32,
                0.340f32,
                0.310f32,
                0.595f32,
                0.155f32,
                0.070f32,
                0.3127f32,
                0.3290f32,
            ],
        };
        init
    },
    {
        let mut init = avifColorPrimariesTable {
            colorPrimariesEnum: AVIF_COLOR_PRIMARIES_GENERIC_FILM as i32
                as avifColorPrimaries,
            name: b"Generic film\0" as *const u8 as *const core::ffi::c_char,
            primaries: [
                0.681f32,
                0.319f32,
                0.243f32,
                0.692f32,
                0.145f32,
                0.049f32,
                0.310f32,
                0.316f32,
            ],
        };
        init
    },
    {
        let mut init = avifColorPrimariesTable {
            colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT2020 as i32
                as avifColorPrimaries,
            name: b"BT.2020\0" as *const u8 as *const core::ffi::c_char,
            primaries: [
                0.708f32,
                0.292f32,
                0.170f32,
                0.797f32,
                0.131f32,
                0.046f32,
                0.3127f32,
                0.3290f32,
            ],
        };
        init
    },
    {
        let mut init = avifColorPrimariesTable {
            colorPrimariesEnum: AVIF_COLOR_PRIMARIES_XYZ as i32
                as avifColorPrimaries,
            name: b"XYZ\0" as *const u8 as *const core::ffi::c_char,
            primaries: [
                1.0f32,
                0.0f32,
                0.0f32,
                1.0f32,
                0.0f32,
                0.0f32,
                0.3333f32,
                0.3333f32,
            ],
        };
        init
    },
    {
        let mut init = avifColorPrimariesTable {
            colorPrimariesEnum: AVIF_COLOR_PRIMARIES_SMPTE431 as i32
                as avifColorPrimaries,
            name: b"SMPTE RP 431-2\0" as *const u8 as *const core::ffi::c_char,
            primaries: [
                0.680f32,
                0.320f32,
                0.265f32,
                0.690f32,
                0.150f32,
                0.060f32,
                0.314f32,
                0.351f32,
            ],
        };
        init
    },
    {
        let mut init = avifColorPrimariesTable {
            colorPrimariesEnum: AVIF_COLOR_PRIMARIES_SMPTE432 as i32
                as avifColorPrimaries,
            name: b"SMPTE EG 432-1 (DCI P3)\0" as *const u8 as *const core::ffi::c_char,
            primaries: [
                0.680f32,
                0.320f32,
                0.265f32,
                0.690f32,
                0.150f32,
                0.060f32,
                0.3127f32,
                0.3290f32,
            ],
        };
        init
    },
    {
        let mut init = avifColorPrimariesTable {
            colorPrimariesEnum: AVIF_COLOR_PRIMARIES_EBU3213 as i32
                as avifColorPrimaries,
            name: b"EBU Tech. 3213-E\0" as *const u8 as *const core::ffi::c_char,
            primaries: [
                0.630f32,
                0.340f32,
                0.295f32,
                0.605f32,
                0.155f32,
                0.077f32,
                0.3127f32,
                0.3290f32,
            ],
        };
        init
    },
];
static mut avifColorPrimariesTableSize: i32 = 0;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifColorPrimariesGetValues")]
pub unsafe extern "C" fn avifColorPrimariesGetValues(
    mut acp: avifColorPrimaries,
    mut outPrimaries: *mut f32,
) {
    let mut i: i32 = 0 as i32;
    while i < avifColorPrimariesTableSize {
        if avifColorPrimariesTables[i as usize].colorPrimariesEnum as i32
            == acp as i32
        {
            memcpy(
                outPrimaries as *mut core::ffi::c_void,
                (avifColorPrimariesTables[i as usize].primaries).as_ptr()
                    as *const core::ffi::c_void,
                ::core::mem::size_of::<[f32; 8]>() as usize,
            );
            return;
        }
        i += 1;
    }
    memcpy(
        outPrimaries as *mut core::ffi::c_void,
        (avifColorPrimariesTables[0 as i32 as usize].primaries).as_ptr()
            as *const core::ffi::c_void,
        ::core::mem::size_of::<[f32; 8]>() as usize,
    );
}
unsafe extern "C" fn matchesTo3RoundedPlaces(
    mut a: f32,
    mut b: f32,
) -> avifBool {
    return (fabsf(a - b) < 0.001f32) as i32;
}
unsafe extern "C" fn primariesMatch(
    mut p1: *const f32,
    mut p2: *const f32,
) -> avifBool {
    return (matchesTo3RoundedPlaces(
        *p1.offset(0 as i32 as isize),
        *p2.offset(0 as i32 as isize),
    ) != 0
        && matchesTo3RoundedPlaces(
            *p1.offset(1 as i32 as isize),
            *p2.offset(1 as i32 as isize),
        ) != 0
        && matchesTo3RoundedPlaces(
            *p1.offset(2 as i32 as isize),
            *p2.offset(2 as i32 as isize),
        ) != 0
        && matchesTo3RoundedPlaces(
            *p1.offset(3 as i32 as isize),
            *p2.offset(3 as i32 as isize),
        ) != 0
        && matchesTo3RoundedPlaces(
            *p1.offset(4 as i32 as isize),
            *p2.offset(4 as i32 as isize),
        ) != 0
        && matchesTo3RoundedPlaces(
            *p1.offset(5 as i32 as isize),
            *p2.offset(5 as i32 as isize),
        ) != 0
        && matchesTo3RoundedPlaces(
            *p1.offset(6 as i32 as isize),
            *p2.offset(6 as i32 as isize),
        ) != 0
        && matchesTo3RoundedPlaces(
            *p1.offset(7 as i32 as isize),
            *p2.offset(7 as i32 as isize),
        ) != 0) as i32;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifColorPrimariesFind")]
pub unsafe extern "C" fn avifColorPrimariesFind(
    mut inPrimaries: *const f32,
    mut outName: *mut *const core::ffi::c_char,
) -> avifColorPrimaries {
    if !outName.is_null() {
        *outName = 0 as *const core::ffi::c_char;
    }
    let mut i: i32 = 0 as i32;
    while i < avifColorPrimariesTableSize {
        if primariesMatch(
            inPrimaries,
            (avifColorPrimariesTables[i as usize].primaries).as_ptr(),
        ) != 0
        {
            if !outName.is_null() {
                *outName = avifColorPrimariesTables[i as usize].name;
            }
            return avifColorPrimariesTables[i as usize].colorPrimariesEnum;
        }
        i += 1;
    }
    return AVIF_COLOR_PRIMARIES_UNKNOWN as i32 as avifColorPrimaries;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifTransferCharacteristicsGetGamma")]
pub unsafe extern "C" fn avifTransferCharacteristicsGetGamma(
    mut atc: avifTransferCharacteristics,
    mut gamma: *mut f32,
) -> avifResult {
    if gamma.is_null() {
        return AVIF_RESULT_INVALID_ARGUMENT;
    }
    match atc as i32 {
        4 => {
            *gamma = 2.2f32;
            return AVIF_RESULT_OK;
        }
        5 => {
            *gamma = 2.8f32;
            return AVIF_RESULT_OK;
        }
        8 => {
            *gamma = 1.0f32;
            return AVIF_RESULT_OK;
        }
        _ => return AVIF_RESULT_NOT_IMPLEMENTED,
    };
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifTransferCharacteristicsFindByGamma")]
pub unsafe extern "C" fn avifTransferCharacteristicsFindByGamma(
    mut gamma: f32,
) -> avifTransferCharacteristics {
    if matchesTo3RoundedPlaces(gamma, 2.2f32) != 0 {
        return AVIF_TRANSFER_CHARACTERISTICS_BT470M as i32
            as avifTransferCharacteristics
    } else if matchesTo3RoundedPlaces(gamma, 1.0f32) != 0 {
        return AVIF_TRANSFER_CHARACTERISTICS_LINEAR as i32
            as avifTransferCharacteristics
    } else if matchesTo3RoundedPlaces(gamma, 2.8f32) != 0 {
        return AVIF_TRANSFER_CHARACTERISTICS_BT470BG as i32
            as avifTransferCharacteristics
    }
    return AVIF_TRANSFER_CHARACTERISTICS_UNKNOWN as i32
        as avifTransferCharacteristics;
}
static mut matrixCoefficientsTables: [avifMatrixCoefficientsTable; 6] = [
    {
        let mut init = avifMatrixCoefficientsTable {
            matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT709 as i32
                as avifMatrixCoefficients,
            name: b"BT.709\0" as *const u8 as *const core::ffi::c_char,
            kr: 0.2126f32,
            kb: 0.0722f32,
        };
        init
    },
    {
        let mut init = avifMatrixCoefficientsTable {
            matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_FCC as i32
                as avifMatrixCoefficients,
            name: b"FCC USFC 73.682\0" as *const u8 as *const core::ffi::c_char,
            kr: 0.30f32,
            kb: 0.11f32,
        };
        init
    },
    {
        let mut init = avifMatrixCoefficientsTable {
            matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT470BG as i32
                as avifMatrixCoefficients,
            name: b"BT.470-6 System BG\0" as *const u8 as *const core::ffi::c_char,
            kr: 0.299f32,
            kb: 0.114f32,
        };
        init
    },
    {
        let mut init = avifMatrixCoefficientsTable {
            matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT601 as i32
                as avifMatrixCoefficients,
            name: b"BT.601\0" as *const u8 as *const core::ffi::c_char,
            kr: 0.299f32,
            kb: 0.114f32,
        };
        init
    },
    {
        let mut init = avifMatrixCoefficientsTable {
            matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_SMPTE240 as i32
                as avifMatrixCoefficients,
            name: b"SMPTE ST 240\0" as *const u8 as *const core::ffi::c_char,
            kr: 0.212f32,
            kb: 0.087f32,
        };
        init
    },
    {
        let mut init = avifMatrixCoefficientsTable {
            matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT2020_NCL
                as i32 as avifMatrixCoefficients,
            name: b"BT.2020 (non-constant luminance)\0" as *const u8
                as *const core::ffi::c_char,
            kr: 0.2627f32,
            kb: 0.0593f32,
        };
        init
    },
];
static mut avifMatrixCoefficientsTableSize: i32 = 0;
unsafe extern "C" fn calcYUVInfoFromCICP(
    mut image: *const avifImage,
    mut coeffs: *mut f32,
) -> avifBool {
    if (*image).matrixCoefficients as i32
        == AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_NCL as i32
    {
        avifColorPrimariesComputeYCoeffs((*image).colorPrimaries, coeffs);
        return AVIF_TRUE;
    } else {
        let mut i: i32 = 0 as i32;
        while i < avifMatrixCoefficientsTableSize {
            let table: *const avifMatrixCoefficientsTable = &*core::ptr::addr_of!(matrixCoefficientsTables).cast::<avifMatrixCoefficientsTable>()
                .offset(i as isize) as *const avifMatrixCoefficientsTable;
            if (*table).matrixCoefficientsEnum as i32
                == (*image).matrixCoefficients as i32
            {
                *coeffs.offset(0 as i32 as isize) = (*table).kr;
                *coeffs.offset(2 as i32 as isize) = (*table).kb;
                *coeffs.offset(1 as i32 as isize) = 1.0f32
                    - *coeffs.offset(0 as i32 as isize)
                    - *coeffs.offset(2 as i32 as isize);
                return AVIF_TRUE;
            }
            i += 1;
        }
    }
    return AVIF_FALSE;
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifCalcYUVCoefficients")]
pub unsafe extern "C" fn avifCalcYUVCoefficients(
    mut image: *const avifImage,
    mut outR: *mut f32,
    mut outG: *mut f32,
    mut outB: *mut f32,
) {
    let mut kr: f32 = 0.299f32;
    let mut kb: f32 = 0.114f32;
    let mut kg: f32 = 1.0f32 - kr - kb;
    let mut coeffs: [f32; 3] = [0.; 3];
    if calcYUVInfoFromCICP(image, coeffs.as_mut_ptr()) != 0 {
        kr = coeffs[0 as i32 as usize];
        kg = coeffs[1 as i32 as usize];
        kb = coeffs[2 as i32 as usize];
    }
    *outR = kr;
    *outG = kg;
    *outB = kb;
}
unsafe extern "C" fn avifToLinear709(
    mut gamma: f32,
) -> f32 {
    if gamma < 0.0f32 {
        return 0.0f32
    } else if gamma < 4.5f32 * 0.018053968510807f32 {
        return gamma / 4.5f32
    } else if gamma < 1.0f32 {
        return powf(
            (gamma + 0.09929682680944f32) / 1.09929682680944f32,
            1.0f32 / 0.45f32,
        )
    } else {
        return 1.0f32
    };
}
unsafe extern "C" fn avifToGamma709(
    mut linear: f32,
) -> f32 {
    if linear < 0.0f32 {
        return 0.0f32
    } else if linear < 0.018053968510807f32 {
        return linear * 4.5f32
    } else if linear < 1.0f32 {
        return 1.09929682680944f32 * powf(linear, 0.45f32) - 0.09929682680944f32
    } else {
        return 1.0f32
    };
}
unsafe extern "C" fn avifToLinear470M(
    mut gamma: f32,
) -> f32 {
    return powf(
        if gamma < 0.0f32 { 0.0f32 } else if 1.0f32 < gamma { 1.0f32 } else { gamma },
        2.2f32,
    );
}
unsafe extern "C" fn avifToGamma470M(
    mut linear: f32,
) -> f32 {
    return powf(
        if linear < 0.0f32 { 0.0f32 } else if 1.0f32 < linear { 1.0f32 } else { linear },
        1.0f32 / 2.2f32,
    );
}
unsafe extern "C" fn avifToLinear470BG(
    mut gamma: f32,
) -> f32 {
    return powf(
        if gamma < 0.0f32 { 0.0f32 } else if 1.0f32 < gamma { 1.0f32 } else { gamma },
        2.8f32,
    );
}
unsafe extern "C" fn avifToGamma470BG(
    mut linear: f32,
) -> f32 {
    return powf(
        if linear < 0.0f32 { 0.0f32 } else if 1.0f32 < linear { 1.0f32 } else { linear },
        1.0f32 / 2.8f32,
    );
}
unsafe extern "C" fn avifToLinearSMPTE240(
    mut gamma: f32,
) -> f32 {
    if gamma < 0.0f32 {
        return 0.0f32
    } else if gamma < 4.0f32 * 0.022821585529445f32 {
        return gamma / 4.0f32
    } else if gamma < 1.0f32 {
        return powf(
            (gamma + 0.111572195921731f32) / 1.111572195921731f32,
            1.0f32 / 0.45f32,
        )
    } else {
        return 1.0f32
    };
}
unsafe extern "C" fn avifToGammaSMPTE240(
    mut linear: f32,
) -> f32 {
    if linear < 0.0f32 {
        return 0.0f32
    } else if linear < 0.022821585529445f32 {
        return linear * 4.0f32
    } else if linear < 1.0f32 {
        return 1.111572195921731f32 * powf(linear, 0.45f32) - 0.111572195921731f32
    } else {
        return 1.0f32
    };
}
unsafe extern "C" fn avifToGammaLinear(
    mut gamma: f32,
) -> f32 {
    return if gamma < 0.0f32 { 0.0f32 } else if 1.0f32 < gamma { 1.0f32 } else { gamma };
}
unsafe extern "C" fn avifToLinearLog100(
    mut gamma: f32,
) -> f32 {
    let mid_interval: f32 = 0.01f32 / 2.0f32;
    return if gamma <= 0.0f32 {
        mid_interval
    } else {
        powf(10.0f32, 2.0f32 * ((if gamma < 1.0f32 { gamma } else { 1.0f32 }) - 1.0f32))
    };
}
unsafe extern "C" fn avifToGammaLog100(
    mut linear: f32,
) -> f32 {
    return if linear <= 0.01f32 {
        0.0f32
    } else {
        1.0f32 + log10f((if linear < 1.0f32 { linear } else { 1.0f32 })) / 2.0f32
    };
}
unsafe extern "C" fn avifToLinearLog100Sqrt10(
    mut gamma: f32,
) -> f32 {
    let mid_interval: f32 = 0.00316227766f32 / 2.0f32;
    return if gamma <= 0.0f32 {
        mid_interval
    } else {
        powf(10.0f32, 2.5f32 * ((if gamma < 1.0f32 { gamma } else { 1.0f32 }) - 1.0f32))
    };
}
unsafe extern "C" fn avifToGammaLog100Sqrt10(
    mut linear: f32,
) -> f32 {
    return if linear <= 0.00316227766f32 {
        0.0f32
    } else {
        1.0f32 + log10f((if linear < 1.0f32 { linear } else { 1.0f32 })) / 2.5f32
    };
}
unsafe extern "C" fn avifToLinearIEC61966(
    mut gamma: f32,
) -> f32 {
    if gamma < -4.5f32 * 0.018053968510807f32 {
        return -powf(
            (gamma - 0.09929682680944f32) / -1.09929682680944f32,
            1.0f32 / 0.45f32,
        )
    } else if gamma < 4.5f32 * 0.018053968510807f32 {
        return gamma / 4.5f32
    } else {
        return powf(
            (gamma + 0.09929682680944f32) / 1.09929682680944f32,
            1.0f32 / 0.45f32,
        )
    };
}
unsafe extern "C" fn avifToGammaIEC61966(
    mut linear: f32,
) -> f32 {
    if linear < -0.018053968510807f32 {
        return -1.09929682680944f32 * powf(-linear, 0.45f32) + 0.09929682680944f32
    } else if linear < 0.018053968510807f32 {
        return linear * 4.5f32
    } else {
        return 1.09929682680944f32 * powf(linear, 0.45f32) - 0.09929682680944f32
    };
}
unsafe extern "C" fn avifToLinearBT1361(
    mut gamma: f32,
) -> f32 {
    if gamma < -0.25f32 {
        return -0.25f32
    } else if gamma < 0.0f32 {
        return powf(
            (gamma - 0.02482420670236f32) / -0.27482420670236f32,
            1.0f32 / 0.45f32,
        ) / -4.0f32
    } else if gamma < 4.5f32 * 0.018053968510807f32 {
        return gamma / 4.5f32
    } else if gamma < 1.0f32 {
        return powf(
            (gamma + 0.09929682680944f32) / 1.09929682680944f32,
            1.0f32 / 0.45f32,
        )
    } else {
        return 1.0f32
    };
}
unsafe extern "C" fn avifToGammaBT1361(
    mut linear: f32,
) -> f32 {
    if linear < -0.25f32 {
        return -0.25f32
    } else if linear < 0.0f32 {
        return -0.27482420670236f32 * powf(-4.0f32 * linear, 0.45f32)
            + 0.02482420670236f32
    } else if linear < 0.018053968510807f32 {
        return linear * 4.5f32
    } else if linear < 1.0f32 {
        return 1.09929682680944f32 * powf(linear, 0.45f32) - 0.09929682680944f32
    } else {
        return 1.0f32
    };
}
unsafe extern "C" fn avifToLinearSRGB(
    mut gamma: f32,
) -> f32 {
    if gamma < 0.0f32 {
        return 0.0f32
    } else if gamma < 12.92f32 * 0.0030412825601275209f32 {
        return gamma / 12.92f32
    } else if gamma < 1.0f32 {
        return powf((gamma + 0.0550107189475866f32) / 1.0550107189475866f32, 2.4f32)
    } else {
        return 1.0f32
    };
}
unsafe extern "C" fn avifToGammaSRGB(
    mut linear: f32,
) -> f32 {
    if linear < 0.0f32 {
        return 0.0f32
    } else if linear < 0.0030412825601275209f32 {
        return linear * 12.92f32
    } else if linear < 1.0f32 {
        return 1.0550107189475866f32 * powf(linear, 1.0f32 / 2.4f32)
            - 0.0550107189475866f32
    } else {
        return 1.0f32
    };
}
pub const PQ_MAX_NITS: f32 = 10000.0f32;
pub const HLG_PEAK_LUMINANCE_NITS: f32 = 1000.0f32;
pub const SDR_WHITE_NITS: f32 = 203.0f32;
unsafe extern "C" fn avifToLinearPQ(
    mut gamma: f32,
) -> f32 {
    if gamma > 0.0f32 {
        let powGamma: f32 = powf(gamma, 1.0f32 / 78.84375f32)
            as f32;
        let num: f32 = if powGamma - 0.8359375f32 > 0.0f32 {
            powGamma - 0.8359375f32
        } else {
            0.0f32
        };
        let den: f32 = if 18.8515625f32 - 18.6875f32 * powGamma
            > 1.17549435e-38f32
        {
            18.8515625f32 - 18.6875f32 * powGamma
        } else {
            1.17549435e-38f32
        };
        let linear: f32 = powf(num / den, 1.0f32 / 0.1593017578125f32)
            as f32;
        return linear * PQ_MAX_NITS / SDR_WHITE_NITS;
    } else {
        return 0.0f32
    };
}
unsafe extern "C" fn avifToGammaPQ(
    mut linear: f32,
) -> f32 {
    if linear > 0.0f32 {
        linear = if linear * 203.0f32 / 10000.0f32 < 0.0f32 {
            0.0f32
        } else if 1.0f32 < linear * 203.0f32 / 10000.0f32 {
            1.0f32
        } else {
            linear * 203.0f32 / 10000.0f32
        };
        let powLinear: f32 = powf(linear, 0.1593017578125f32)
            as f32;
        let num: f32 = 0.1640625f32 * powLinear - 0.1640625f32;
        let den: f32 = 1.0f32 + 18.6875f32 * powLinear;
        return powf(1.0f32 + num / den, 78.84375f32);
    } else {
        return 0.0f32
    };
}
unsafe extern "C" fn avifToLinearSMPTE428(
    mut gamma: f32,
) -> f32 {
    return powf((if gamma > 0.0f32 { gamma } else { 0.0f32 }), 2.6f32)
        / 0.91655527974030934f32;
}
unsafe extern "C" fn avifToGammaSMPTE428(
    mut linear: f32,
) -> f32 {
    return powf(
        0.91655527974030934f32 * (if linear > 0.0f32 { linear } else { 0.0f32 }),
        1.0f32 / 2.6f32,
    );
}
unsafe extern "C" fn avifToLinearHLG(
    mut gamma: f32,
) -> f32 {
    if gamma < 0.0f32 {
        return 0.0f32;
    }
    let mut linear: f32 = 0.0f32;
    if gamma <= 0.5f32 {
        linear = powf(gamma * gamma * (1.0f32 / 3.0f32), 1.2f32);
    } else {
        linear = powf(
            (expf((gamma - 0.55991073f32) / 0.17883277f32) + 0.28466892f32) / 12.0f32,
            1.2f32,
        );
    }
    return linear * HLG_PEAK_LUMINANCE_NITS / SDR_WHITE_NITS;
}
unsafe extern "C" fn avifToGammaHLG(
    mut linear: f32,
) -> f32 {
    linear = if linear * 203.0f32 / 1000.0f32 < 0.0f32 {
        0.0f32
    } else if 1.0f32 < linear * 203.0f32 / 1000.0f32 {
        1.0f32
    } else {
        linear * 203.0f32 / 1000.0f32
    };
    linear = powf(linear, 1.0f32 / 1.2f32);
    if linear < 0.0f32 {
        return 0.0f32
    } else if linear <= 1.0f32 / 12.0f32 {
        return sqrtf(3.0f32 * linear)
    } else {
        return 0.17883277f32 * logf(12.0f32 * linear - 0.28466892f32) + 0.55991073f32
    };
}
static mut transferCharacteristicsTables: [avifTransferCharacteristicsTable; 16] = unsafe {
    [
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT709
                    as i32 as avifTransferCharacteristics,
                name: b"BT.709\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinear709
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGamma709
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT470M
                    as i32 as avifTransferCharacteristics,
                name: b"BT.470-6 System M\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinear470M
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGamma470M
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT470BG
                    as i32 as avifTransferCharacteristics,
                name: b"BT.470-6 System BG\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinear470BG
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGamma470BG
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT601
                    as i32 as avifTransferCharacteristics,
                name: b"BT.601\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinear709
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGamma709
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SMPTE240
                    as i32 as avifTransferCharacteristics,
                name: b"SMPTE 240M\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinearSMPTE240
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGammaSMPTE240
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_LINEAR
                    as i32 as avifTransferCharacteristics,
                name: b"Linear\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToGammaLinear
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGammaLinear
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_LOG100
                    as i32 as avifTransferCharacteristics,
                name: b"100:1 Log\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinearLog100
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGammaLog100
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_LOG100_SQRT10
                    as i32 as avifTransferCharacteristics,
                name: b"100sqrt(10):1 Log\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinearLog100Sqrt10
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGammaLog100Sqrt10
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_IEC61966
                    as i32 as avifTransferCharacteristics,
                name: b"IEC 61966-2-4\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinearIEC61966
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGammaIEC61966
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT1361
                    as i32 as avifTransferCharacteristics,
                name: b"BT.1361\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinearBT1361
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGammaBT1361
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SRGB
                    as i32 as avifTransferCharacteristics,
                name: b"sRGB\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinearSRGB
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGammaSRGB
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT2020_10BIT
                    as i32 as avifTransferCharacteristics,
                name: b"10bit BT.2020\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinear709
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGamma709
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT2020_12BIT
                    as i32 as avifTransferCharacteristics,
                name: b"12bit BT.2020\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinear709
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGamma709
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SMPTE2084
                    as i32 as avifTransferCharacteristics,
                name: b"SMPTE ST 2084 (PQ)\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinearPQ
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGammaPQ
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SMPTE428
                    as i32 as avifTransferCharacteristics,
                name: b"SMPTE ST 428-1\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinearSMPTE428
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGammaSMPTE428
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
        {
            let mut init = avifTransferCharacteristicsTable {
                transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_HLG
                    as i32 as avifTransferCharacteristics,
                name: b"ARIB STD-B67 (HLG)\0" as *const u8 as *const core::ffi::c_char,
                toLinear: Some(
                    avifToLinearHLG
                        as unsafe extern "C" fn(f32) -> f32,
                ),
                toGamma: Some(
                    avifToGammaHLG
                        as unsafe extern "C" fn(f32) -> f32,
                ),
            };
            init
        },
    ]
};
static mut avifTransferCharacteristicsTableSize: i32 = 0;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifTransferCharacteristicsGetGammaToLinearFunction")]
pub unsafe extern "C" fn avifTransferCharacteristicsGetGammaToLinearFunction(
    mut atc: avifTransferCharacteristics,
) -> avifTransferFunction {
    let mut i: i32 = 0 as i32;
    while i < avifTransferCharacteristicsTableSize {
        let table: *const avifTransferCharacteristicsTable = &*core::ptr::addr_of!(transferCharacteristicsTables).cast::<avifTransferCharacteristicsTable>()
            .offset(i as isize) as *const avifTransferCharacteristicsTable;
        if (*table).transferCharacteristicsEnum as i32
            == atc as i32
        {
            return (*table).toLinear;
        }
        i += 1;
    }
    return Some(
        avifToLinear709 as unsafe extern "C" fn(f32) -> f32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifTransferCharacteristicsGetLinearToGammaFunction")]
pub unsafe extern "C" fn avifTransferCharacteristicsGetLinearToGammaFunction(
    mut atc: avifTransferCharacteristics,
) -> avifTransferFunction {
    let mut i: i32 = 0 as i32;
    while i < avifTransferCharacteristicsTableSize {
        let table: *const avifTransferCharacteristicsTable = &*core::ptr::addr_of!(transferCharacteristicsTables).cast::<avifTransferCharacteristicsTable>()
            .offset(i as isize) as *const avifTransferCharacteristicsTable;
        if (*table).transferCharacteristicsEnum as i32
            == atc as i32
        {
            return (*table).toGamma;
        }
        i += 1;
    }
    return Some(
        avifToGamma709 as unsafe extern "C" fn(f32) -> f32,
    );
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_avifColorPrimariesComputeYCoeffs")]
pub unsafe extern "C" fn avifColorPrimariesComputeYCoeffs(
    mut colorPrimaries: avifColorPrimaries,
    mut coeffs: *mut f32,
) {
    let mut primaries: [f32; 8] = [0.; 8];
    avifColorPrimariesGetValues(colorPrimaries, primaries.as_mut_ptr());
    let rX: f32 = primaries[0 as i32 as usize];
    let rY: f32 = primaries[1 as i32 as usize];
    let gX: f32 = primaries[2 as i32 as usize];
    let gY: f32 = primaries[3 as i32 as usize];
    let bX: f32 = primaries[4 as i32 as usize];
    let bY: f32 = primaries[5 as i32 as usize];
    let wX: f32 = primaries[6 as i32 as usize];
    let wY: f32 = primaries[7 as i32 as usize];
    let rZ: f32 = 1.0f32 - (rX + rY);
    let gZ: f32 = 1.0f32 - (gX + gY);
    let bZ: f32 = 1.0f32 - (bX + bY);
    let wZ: f32 = 1.0f32 - (wX + wY);
    let kr: f32 = rY
        * (wX * (gY * bZ - bY * gZ) + wY * (bX * gZ - gX * bZ)
            + wZ * (gX * bY - bX * gY))
        / (wY
            * (rX * (gY * bZ - bY * gZ) + gX * (bY * rZ - rY * bZ)
                + bX * (rY * gZ - gY * rZ)));
    let kb: f32 = bY
        * (wX * (rY * gZ - gY * rZ) + wY * (gX * rZ - rX * gZ)
            + wZ * (rX * gY - gX * rY))
        / (wY
            * (rX * (gY * bZ - bY * gZ) + gX * (bY * rZ - rY * bZ)
                + bX * (rY * gZ - gY * rZ)));
    *coeffs.offset(0 as i32 as isize) = kr;
    *coeffs.offset(2 as i32 as isize) = kb;
    *coeffs.offset(1 as i32 as isize) = 1.0f32
        - *coeffs.offset(0 as i32 as isize)
        - *coeffs.offset(2 as i32 as isize);
}
unsafe extern "C" fn run_static_initializers() {
    avifColorPrimariesTableSize = (::core::mem::size_of::<
        [avifColorPrimariesTable; 11],
    >() as usize)
        .wrapping_div(::core::mem::size_of::<avifColorPrimariesTable>() as usize)
        as i32;
    avifMatrixCoefficientsTableSize = (::core::mem::size_of::<
        [avifMatrixCoefficientsTable; 6],
    >() as usize)
        .wrapping_div(::core::mem::size_of::<avifMatrixCoefficientsTable>() as usize)
        as i32;
    avifTransferCharacteristicsTableSize = (::core::mem::size_of::<
        [avifTransferCharacteristicsTable; 16],
    >() as usize)
        .wrapping_div(
            ::core::mem::size_of::<avifTransferCharacteristicsTable>() as usize,
        ) as i32;
}
#[used]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
#[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(libavif_rs_asan, sanitize(address = "off"))]
static INIT_ARRAY: [unsafe extern "C" fn(); 1] = [run_static_initializers];
