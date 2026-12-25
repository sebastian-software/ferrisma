// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/colr.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use crate::types::*;
use libc::memcpy;

use crate::platform::fabsf;

extern "C" {
    fn expf(_: f32) -> f32;
    fn logf(_: f32) -> f32;
    fn log10f(_: f32) -> f32;
    fn powf(_: f32, _: f32) -> f32;
    fn sqrtf(_: f32) -> f32;
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifColorPrimariesTable {
    pub colorPrimariesEnum: avifColorPrimaries,
    pub name: *const core::ffi::c_char,
    pub primaries: [f32; 8],
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifMatrixCoefficientsTable {
    pub matrixCoefficientsEnum: avifMatrixCoefficients,
    pub name: *const core::ffi::c_char,
    pub kr: f32,
    pub kb: f32,
}
#[derive(Copy, Clone)]
#[repr(C)]
pub struct avifTransferCharacteristicsTable {
    pub transferCharacteristicsEnum: avifTransferCharacteristics,
    pub name: *const core::ffi::c_char,
    pub toLinear: avifTransferFunction,
    pub toGamma: avifTransferFunction,
}
static mut avifColorPrimariesTables: [avifColorPrimariesTable; 11] = [
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT709 as i32 as avifColorPrimaries,
        name: c"BT.709".as_ptr(),
        primaries: [
            0.64f32, 0.33f32, 0.3f32, 0.6f32, 0.15f32, 0.06f32, 0.3127f32, 0.329f32,
        ],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT470M as i32 as avifColorPrimaries,
        name: c"BT.470-6 System M".as_ptr(),
        primaries: [
            0.67f32, 0.33f32, 0.21f32, 0.71f32, 0.14f32, 0.08f32, 0.310f32, 0.316f32,
        ],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT470BG as i32 as avifColorPrimaries,
        name: c"BT.470-6 System BG".as_ptr(),
        primaries: [
            0.64f32, 0.33f32, 0.29f32, 0.60f32, 0.15f32, 0.06f32, 0.3127f32, 0.3290f32,
        ],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT601 as i32 as avifColorPrimaries,
        name: c"BT.601".as_ptr(),
        primaries: [
            0.630f32, 0.340f32, 0.310f32, 0.595f32, 0.155f32, 0.070f32, 0.3127f32, 0.3290f32,
        ],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_SMPTE240 as i32 as avifColorPrimaries,
        name: c"SMPTE 240M".as_ptr(),
        primaries: [
            0.630f32, 0.340f32, 0.310f32, 0.595f32, 0.155f32, 0.070f32, 0.3127f32, 0.3290f32,
        ],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_GENERIC_FILM as i32 as avifColorPrimaries,
        name: c"Generic film".as_ptr(),
        primaries: [
            0.681f32, 0.319f32, 0.243f32, 0.692f32, 0.145f32, 0.049f32, 0.310f32, 0.316f32,
        ],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT2020 as i32 as avifColorPrimaries,
        name: c"BT.2020".as_ptr(),
        primaries: [
            0.708f32, 0.292f32, 0.170f32, 0.797f32, 0.131f32, 0.046f32, 0.3127f32, 0.3290f32,
        ],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_XYZ as i32 as avifColorPrimaries,
        name: c"XYZ".as_ptr(),
        primaries: [
            1.0f32, 0.0f32, 0.0f32, 1.0f32, 0.0f32, 0.0f32, 0.3333f32, 0.3333f32,
        ],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_SMPTE431 as i32 as avifColorPrimaries,
        name: c"SMPTE RP 431-2".as_ptr(),
        primaries: [
            0.680f32, 0.320f32, 0.265f32, 0.690f32, 0.150f32, 0.060f32, 0.314f32, 0.351f32,
        ],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_SMPTE432 as i32 as avifColorPrimaries,
        name: c"SMPTE EG 432-1 (DCI P3)".as_ptr(),
        primaries: [
            0.680f32, 0.320f32, 0.265f32, 0.690f32, 0.150f32, 0.060f32, 0.3127f32, 0.3290f32,
        ],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_EBU3213 as i32 as avifColorPrimaries,
        name: c"EBU Tech. 3213-E".as_ptr(),
        primaries: [
            0.630f32, 0.340f32, 0.295f32, 0.605f32, 0.155f32, 0.077f32, 0.3127f32, 0.3290f32,
        ],
    },
];
static mut avifColorPrimariesTableSize: i32 = 0;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifColorPrimariesGetValues"
)]
pub unsafe extern "C" fn avifColorPrimariesGetValues(
    acp: avifColorPrimaries,
    outPrimaries: *mut f32,
) {
    let mut i: i32 = 0;
    while i < avifColorPrimariesTableSize {
        if avifColorPrimariesTables[i as usize].colorPrimariesEnum as i32 == acp as i32 {
            memcpy(
                outPrimaries as *mut core::ffi::c_void,
                avifColorPrimariesTables[i as usize].primaries.as_ptr() as *const core::ffi::c_void,
                size_of::<[f32; 8]>(),
            );
            return;
        }
        i += 1;
    }
    memcpy(
        outPrimaries as *mut core::ffi::c_void,
        avifColorPrimariesTables[0].primaries.as_ptr() as *const core::ffi::c_void,
        size_of::<[f32; 8]>(),
    );
}
unsafe extern "C" fn matchesTo3RoundedPlaces(a: f32, b: f32) -> avifBool {
    (fabsf(a - b) < 0.001f32) as i32
}
unsafe extern "C" fn primariesMatch(p1: *const f32, p2: *const f32) -> avifBool {
    (matchesTo3RoundedPlaces(*p1, *p2) != 0
        && matchesTo3RoundedPlaces(*p1.add(1), *p2.add(1)) != 0
        && matchesTo3RoundedPlaces(*p1.add(2), *p2.add(2)) != 0
        && matchesTo3RoundedPlaces(*p1.add(3), *p2.add(3)) != 0
        && matchesTo3RoundedPlaces(*p1.add(4), *p2.add(4)) != 0
        && matchesTo3RoundedPlaces(*p1.add(5), *p2.add(5)) != 0
        && matchesTo3RoundedPlaces(*p1.add(6), *p2.add(6)) != 0
        && matchesTo3RoundedPlaces(*p1.add(7), *p2.add(7)) != 0) as i32
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifColorPrimariesFind"
)]
pub unsafe extern "C" fn avifColorPrimariesFind(
    inPrimaries: *const f32,
    outName: *mut *const core::ffi::c_char,
) -> avifColorPrimaries {
    if !outName.is_null() {
        *outName = core::ptr::null();
    }
    let mut i: i32 = 0;
    while i < avifColorPrimariesTableSize {
        if primariesMatch(
            inPrimaries,
            avifColorPrimariesTables[i as usize].primaries.as_ptr(),
        ) != 0
        {
            if !outName.is_null() {
                *outName = avifColorPrimariesTables[i as usize].name;
            }
            return avifColorPrimariesTables[i as usize].colorPrimariesEnum;
        }
        i += 1;
    }
    AVIF_COLOR_PRIMARIES_UNKNOWN
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifTransferCharacteristicsGetGamma"
)]
pub unsafe extern "C" fn avifTransferCharacteristicsGetGamma(
    atc: avifTransferCharacteristics,
    gamma: *mut f32,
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
        _ => AVIF_RESULT_NOT_IMPLEMENTED,
    }
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifTransferCharacteristicsFindByGamma"
)]
pub unsafe extern "C" fn avifTransferCharacteristicsFindByGamma(
    gamma: f32,
) -> avifTransferCharacteristics {
    if matchesTo3RoundedPlaces(gamma, 2.2f32) != 0 {
        return AVIF_TRANSFER_CHARACTERISTICS_BT470M;
    } else if matchesTo3RoundedPlaces(gamma, 1.0f32) != 0 {
        return AVIF_TRANSFER_CHARACTERISTICS_LINEAR;
    } else if matchesTo3RoundedPlaces(gamma, 2.8f32) != 0 {
        return AVIF_TRANSFER_CHARACTERISTICS_BT470BG;
    }
    AVIF_TRANSFER_CHARACTERISTICS_UNKNOWN
}
static mut matrixCoefficientsTables: [avifMatrixCoefficientsTable; 6] = [
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT709 as i32 as avifMatrixCoefficients,
        name: c"BT.709".as_ptr(),
        kr: 0.2126f32,
        kb: 0.0722f32,
    },
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_FCC as i32 as avifMatrixCoefficients,
        name: c"FCC USFC 73.682".as_ptr(),
        kr: 0.30f32,
        kb: 0.11f32,
    },
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT470BG as i32 as avifMatrixCoefficients,
        name: c"BT.470-6 System BG".as_ptr(),
        kr: 0.299f32,
        kb: 0.114f32,
    },
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT601 as i32 as avifMatrixCoefficients,
        name: c"BT.601".as_ptr(),
        kr: 0.299f32,
        kb: 0.114f32,
    },
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_SMPTE240 as i32 as avifMatrixCoefficients,
        name: c"SMPTE ST 240".as_ptr(),
        kr: 0.212f32,
        kb: 0.087f32,
    },
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT2020_NCL as i32
            as avifMatrixCoefficients,
        name: c"BT.2020 (non-constant luminance)".as_ptr(),
        kr: 0.2627f32,
        kb: 0.0593f32,
    },
];
static mut avifMatrixCoefficientsTableSize: i32 = 0;
unsafe extern "C" fn calcYUVInfoFromCICP(image: *const avifImage, coeffs: *mut f32) -> avifBool {
    if (*image).matrixCoefficients as i32 == AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_NCL as i32 {
        avifColorPrimariesComputeYCoeffs((*image).colorPrimaries, coeffs);
        return AVIF_TRUE;
    } else {
        let mut i: i32 = 0;
        while i < avifMatrixCoefficientsTableSize {
            let table: *const avifMatrixCoefficientsTable =
                &*core::ptr::addr_of!(matrixCoefficientsTables)
                    .cast::<avifMatrixCoefficientsTable>()
                    .offset(i as isize) as *const avifMatrixCoefficientsTable;
            if (*table).matrixCoefficientsEnum as i32 == (*image).matrixCoefficients as i32 {
                *coeffs = (*table).kr;
                *coeffs.add(2) = (*table).kb;
                *coeffs.add(1) = 1.0f32 - *coeffs - *coeffs.add(2);
                return AVIF_TRUE;
            }
            i += 1;
        }
    }
    AVIF_FALSE
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifCalcYUVCoefficients"
)]
pub unsafe extern "C" fn avifCalcYUVCoefficients(
    image: *const avifImage,
    outR: *mut f32,
    outG: *mut f32,
    outB: *mut f32,
) {
    let mut kr: f32 = 0.299f32;
    let mut kb: f32 = 0.114f32;
    let mut kg: f32 = 1.0f32 - kr - kb;
    let mut coeffs: [f32; 3] = [0.; 3];
    if calcYUVInfoFromCICP(image, coeffs.as_mut_ptr()) != 0 {
        kr = coeffs[0];
        kg = coeffs[1];
        kb = coeffs[2];
    }
    *outR = kr;
    *outG = kg;
    *outB = kb;
}
unsafe extern "C" fn avifToLinear709(gamma: f32) -> f32 {
    if gamma < 0.0f32 {
        return 0.0f32;
    } else if gamma < 4.5f32 * 0.018053968510807f32 {
        return gamma / 4.5f32;
    } else if gamma < 1.0f32 {
        return powf(
            (gamma + 0.09929682680944f32) / 1.09929682680944f32,
            1.0f32 / 0.45f32,
        );
    } else {
        1.0f32
    }
}
unsafe extern "C" fn avifToGamma709(linear: f32) -> f32 {
    if linear < 0.0f32 {
        return 0.0f32;
    } else if linear < 0.018053968510807f32 {
        return linear * 4.5f32;
    } else if linear < 1.0f32 {
        return 1.09929682680944f32 * powf(linear, 0.45f32) - 0.09929682680944f32;
    } else {
        1.0f32
    }
}
unsafe extern "C" fn avifToLinear470M(gamma: f32) -> f32 {
    powf(
        if gamma < 0.0f32 {
            0.0f32
        } else if 1.0f32 < gamma {
            1.0f32
        } else {
            gamma
        },
        2.2f32,
    )
}
unsafe extern "C" fn avifToGamma470M(linear: f32) -> f32 {
    powf(
        if linear < 0.0f32 {
            0.0f32
        } else if 1.0f32 < linear {
            1.0f32
        } else {
            linear
        },
        1.0f32 / 2.2f32,
    )
}
unsafe extern "C" fn avifToLinear470BG(gamma: f32) -> f32 {
    powf(
        if gamma < 0.0f32 {
            0.0f32
        } else if 1.0f32 < gamma {
            1.0f32
        } else {
            gamma
        },
        2.8f32,
    )
}
unsafe extern "C" fn avifToGamma470BG(linear: f32) -> f32 {
    powf(
        if linear < 0.0f32 {
            0.0f32
        } else if 1.0f32 < linear {
            1.0f32
        } else {
            linear
        },
        1.0f32 / 2.8f32,
    )
}
unsafe extern "C" fn avifToLinearSMPTE240(gamma: f32) -> f32 {
    if gamma < 0.0f32 {
        return 0.0f32;
    } else if gamma < 4.0f32 * 0.022821585529445f32 {
        return gamma / 4.0f32;
    } else if gamma < 1.0f32 {
        return powf(
            (gamma + 0.111572195921731f32) / 1.111572195921731f32,
            1.0f32 / 0.45f32,
        );
    } else {
        1.0f32
    }
}
unsafe extern "C" fn avifToGammaSMPTE240(linear: f32) -> f32 {
    if linear < 0.0f32 {
        return 0.0f32;
    } else if linear < 0.022821585529445f32 {
        return linear * 4.0f32;
    } else if linear < 1.0f32 {
        return 1.111572195921731f32 * powf(linear, 0.45f32) - 0.111572195921731f32;
    } else {
        1.0f32
    }
}
unsafe extern "C" fn avifToGammaLinear(gamma: f32) -> f32 {
    if gamma < 0.0f32 {
        0.0f32
    } else if 1.0f32 < gamma {
        1.0f32
    } else {
        gamma
    }
}
unsafe extern "C" fn avifToLinearLog100(gamma: f32) -> f32 {
    let mid_interval: f32 = 0.01f32 / 2.0f32;
    if gamma <= 0.0f32 {
        mid_interval
    } else {
        powf(
            10.0f32,
            2.0f32 * ((if gamma < 1.0f32 { gamma } else { 1.0f32 }) - 1.0f32),
        )
    }
}
unsafe extern "C" fn avifToGammaLog100(linear: f32) -> f32 {
    if linear <= 0.01f32 {
        0.0f32
    } else {
        1.0f32 + log10f(if linear < 1.0f32 { linear } else { 1.0f32 }) / 2.0f32
    }
}
unsafe extern "C" fn avifToLinearLog100Sqrt10(gamma: f32) -> f32 {
    let mid_interval: f32 = 0.00316227766f32 / 2.0f32;
    if gamma <= 0.0f32 {
        mid_interval
    } else {
        powf(
            10.0f32,
            2.5f32 * ((if gamma < 1.0f32 { gamma } else { 1.0f32 }) - 1.0f32),
        )
    }
}
unsafe extern "C" fn avifToGammaLog100Sqrt10(linear: f32) -> f32 {
    if linear <= 0.00316227766f32 {
        0.0f32
    } else {
        1.0f32 + log10f(if linear < 1.0f32 { linear } else { 1.0f32 }) / 2.5f32
    }
}
unsafe extern "C" fn avifToLinearIEC61966(gamma: f32) -> f32 {
    if gamma < -4.5f32 * 0.018053968510807f32 {
        return -powf(
            (gamma - 0.09929682680944f32) / -1.09929682680944f32,
            1.0f32 / 0.45f32,
        );
    } else if gamma < 4.5f32 * 0.018053968510807f32 {
        return gamma / 4.5f32;
    } else {
        powf(
            (gamma + 0.09929682680944f32) / 1.09929682680944f32,
            1.0f32 / 0.45f32,
        )
    }
}
unsafe extern "C" fn avifToGammaIEC61966(linear: f32) -> f32 {
    if linear < -0.018053968510807f32 {
        return -1.09929682680944f32 * powf(-linear, 0.45f32) + 0.09929682680944f32;
    } else if linear < 0.018053968510807f32 {
        return linear * 4.5f32;
    } else {
        1.09929682680944f32 * powf(linear, 0.45f32) - 0.09929682680944f32
    }
}
unsafe extern "C" fn avifToLinearBT1361(gamma: f32) -> f32 {
    if gamma < -0.25f32 {
        return -0.25f32;
    } else if gamma < 0.0f32 {
        return powf(
            (gamma - 0.02482420670236f32) / -0.27482420670236f32,
            1.0f32 / 0.45f32,
        ) / -4.0f32;
    } else if gamma < 4.5f32 * 0.018053968510807f32 {
        return gamma / 4.5f32;
    } else if gamma < 1.0f32 {
        return powf(
            (gamma + 0.09929682680944f32) / 1.09929682680944f32,
            1.0f32 / 0.45f32,
        );
    } else {
        1.0f32
    }
}
unsafe extern "C" fn avifToGammaBT1361(linear: f32) -> f32 {
    if linear < -0.25f32 {
        return -0.25f32;
    } else if linear < 0.0f32 {
        return -0.27482420670236f32 * powf(-4.0f32 * linear, 0.45f32) + 0.02482420670236f32;
    } else if linear < 0.018053968510807f32 {
        return linear * 4.5f32;
    } else if linear < 1.0f32 {
        return 1.09929682680944f32 * powf(linear, 0.45f32) - 0.09929682680944f32;
    } else {
        1.0f32
    }
}
unsafe extern "C" fn avifToLinearSRGB(gamma: f32) -> f32 {
    if gamma < 0.0f32 {
        return 0.0f32;
    } else if gamma < 12.92f32 * 0.0030412825601275209f32 {
        return gamma / 12.92f32;
    } else if gamma < 1.0f32 {
        return powf(
            (gamma + 0.0550107189475866f32) / 1.0550107189475866f32,
            2.4f32,
        );
    } else {
        1.0f32
    }
}
unsafe extern "C" fn avifToGammaSRGB(linear: f32) -> f32 {
    if linear < 0.0f32 {
        return 0.0f32;
    } else if linear < 0.0030412825601275209f32 {
        return linear * 12.92f32;
    } else if linear < 1.0f32 {
        return 1.0550107189475866f32 * powf(linear, 1.0f32 / 2.4f32) - 0.0550107189475866f32;
    } else {
        1.0f32
    }
}
pub const PQ_MAX_NITS: f32 = 10000.0f32;
pub const HLG_PEAK_LUMINANCE_NITS: f32 = 1000.0f32;
pub const SDR_WHITE_NITS: f32 = 203.0f32;
unsafe extern "C" fn avifToLinearPQ(gamma: f32) -> f32 {
    if gamma > 0.0f32 {
        let powGamma: f32 = powf(gamma, 1.0f32 / 78.84375f32);
        let num: f32 = if powGamma - 0.8359375f32 > 0.0f32 {
            powGamma - 0.8359375f32
        } else {
            0.0f32
        };
        let den: f32 = if 18.8515625f32 - 18.6875f32 * powGamma > 1.17549435e-38f32 {
            18.8515625f32 - 18.6875f32 * powGamma
        } else {
            1.17549435e-38f32
        };
        let linear: f32 = powf(num / den, 1.0f32 / 0.1593017578125f32);
        return linear * PQ_MAX_NITS / SDR_WHITE_NITS;
    } else {
        0.0f32
    }
}
unsafe extern "C" fn avifToGammaPQ(mut linear: f32) -> f32 {
    if linear > 0.0f32 {
        linear = if linear * 203.0f32 / 10000.0f32 < 0.0f32 {
            0.0f32
        } else if 1.0f32 < linear * 203.0f32 / 10000.0f32 {
            1.0f32
        } else {
            linear * 203.0f32 / 10000.0f32
        };
        let powLinear: f32 = powf(linear, 0.1593017578125f32);
        let num: f32 = 0.1640625f32 * powLinear - 0.1640625f32;
        let den: f32 = 1.0f32 + 18.6875f32 * powLinear;
        return powf(1.0f32 + num / den, 78.84375f32);
    } else {
        0.0f32
    }
}
unsafe extern "C" fn avifToLinearSMPTE428(gamma: f32) -> f32 {
    powf(if gamma > 0.0f32 { gamma } else { 0.0f32 }, 2.6f32) / 0.91655527974030934f32
}
unsafe extern "C" fn avifToGammaSMPTE428(linear: f32) -> f32 {
    powf(
        0.91655527974030934f32 * (if linear > 0.0f32 { linear } else { 0.0f32 }),
        1.0f32 / 2.6f32,
    )
}
unsafe extern "C" fn avifToLinearHLG(gamma: f32) -> f32 {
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
    linear * HLG_PEAK_LUMINANCE_NITS / SDR_WHITE_NITS
}
unsafe extern "C" fn avifToGammaHLG(mut linear: f32) -> f32 {
    linear = if linear * 203.0f32 / 1000.0f32 < 0.0f32 {
        0.0f32
    } else if 1.0f32 < linear * 203.0f32 / 1000.0f32 {
        1.0f32
    } else {
        linear * 203.0f32 / 1000.0f32
    };
    linear = powf(linear, 1.0f32 / 1.2f32);
    if linear < 0.0f32 {
        return 0.0f32;
    } else if linear <= 1.0f32 / 12.0f32 {
        return sqrtf(3.0f32 * linear);
    } else {
        0.17883277f32 * logf(12.0f32 * linear - 0.28466892f32) + 0.55991073f32
    }
}
static mut transferCharacteristicsTables: [avifTransferCharacteristicsTable; 16] = unsafe {
    [
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT709 as i32
                as avifTransferCharacteristics,
            name: c"BT.709".as_ptr(),
            toLinear: Some(avifToLinear709 as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGamma709 as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT470M as i32
                as avifTransferCharacteristics,
            name: c"BT.470-6 System M".as_ptr(),
            toLinear: Some(avifToLinear470M as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGamma470M as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT470BG as i32
                as avifTransferCharacteristics,
            name: c"BT.470-6 System BG".as_ptr(),
            toLinear: Some(avifToLinear470BG as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGamma470BG as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT601 as i32
                as avifTransferCharacteristics,
            name: c"BT.601".as_ptr(),
            toLinear: Some(avifToLinear709 as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGamma709 as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SMPTE240 as i32
                as avifTransferCharacteristics,
            name: c"SMPTE 240M".as_ptr(),
            toLinear: Some(avifToLinearSMPTE240 as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGammaSMPTE240 as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_LINEAR as i32
                as avifTransferCharacteristics,
            name: c"Linear".as_ptr(),
            toLinear: Some(avifToGammaLinear as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGammaLinear as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_LOG100 as i32
                as avifTransferCharacteristics,
            name: c"100:1 Log".as_ptr(),
            toLinear: Some(avifToLinearLog100 as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGammaLog100 as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_LOG100_SQRT10 as i32
                as avifTransferCharacteristics,
            name: c"100sqrt(10):1 Log".as_ptr(),
            toLinear: Some(avifToLinearLog100Sqrt10 as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGammaLog100Sqrt10 as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_IEC61966 as i32
                as avifTransferCharacteristics,
            name: c"IEC 61966-2-4".as_ptr(),
            toLinear: Some(avifToLinearIEC61966 as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGammaIEC61966 as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT1361 as i32
                as avifTransferCharacteristics,
            name: c"BT.1361".as_ptr(),
            toLinear: Some(avifToLinearBT1361 as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGammaBT1361 as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SRGB as i32
                as avifTransferCharacteristics,
            name: c"sRGB".as_ptr(),
            toLinear: Some(avifToLinearSRGB as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGammaSRGB as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT2020_10BIT as i32
                as avifTransferCharacteristics,
            name: c"10bit BT.2020".as_ptr(),
            toLinear: Some(avifToLinear709 as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGamma709 as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT2020_12BIT as i32
                as avifTransferCharacteristics,
            name: c"12bit BT.2020".as_ptr(),
            toLinear: Some(avifToLinear709 as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGamma709 as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SMPTE2084 as i32
                as avifTransferCharacteristics,
            name: c"SMPTE ST 2084 (PQ)".as_ptr(),
            toLinear: Some(avifToLinearPQ as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGammaPQ as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SMPTE428 as i32
                as avifTransferCharacteristics,
            name: c"SMPTE ST 428-1".as_ptr(),
            toLinear: Some(avifToLinearSMPTE428 as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGammaSMPTE428 as unsafe extern "C" fn(f32) -> f32),
        },
        avifTransferCharacteristicsTable {
            transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_HLG as i32
                as avifTransferCharacteristics,
            name: c"ARIB STD-B67 (HLG)".as_ptr(),
            toLinear: Some(avifToLinearHLG as unsafe extern "C" fn(f32) -> f32),
            toGamma: Some(avifToGammaHLG as unsafe extern "C" fn(f32) -> f32),
        },
    ]
};
static mut avifTransferCharacteristicsTableSize: i32 = 0;
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifTransferCharacteristicsGetGammaToLinearFunction"
)]
pub unsafe extern "C" fn avifTransferCharacteristicsGetGammaToLinearFunction(
    atc: avifTransferCharacteristics,
) -> avifTransferFunction {
    let mut i: i32 = 0;
    while i < avifTransferCharacteristicsTableSize {
        let table: *const avifTransferCharacteristicsTable =
            &*core::ptr::addr_of!(transferCharacteristicsTables)
                .cast::<avifTransferCharacteristicsTable>()
                .offset(i as isize) as *const avifTransferCharacteristicsTable;
        if (*table).transferCharacteristicsEnum as i32 == atc as i32 {
            return (*table).toLinear;
        }
        i += 1;
    }
    Some(avifToLinear709 as unsafe extern "C" fn(f32) -> f32)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifTransferCharacteristicsGetLinearToGammaFunction"
)]
pub unsafe extern "C" fn avifTransferCharacteristicsGetLinearToGammaFunction(
    atc: avifTransferCharacteristics,
) -> avifTransferFunction {
    let mut i: i32 = 0;
    while i < avifTransferCharacteristicsTableSize {
        let table: *const avifTransferCharacteristicsTable =
            &*core::ptr::addr_of!(transferCharacteristicsTables)
                .cast::<avifTransferCharacteristicsTable>()
                .offset(i as isize) as *const avifTransferCharacteristicsTable;
        if (*table).transferCharacteristicsEnum as i32 == atc as i32 {
            return (*table).toGamma;
        }
        i += 1;
    }
    Some(avifToGamma709 as unsafe extern "C" fn(f32) -> f32)
}
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifColorPrimariesComputeYCoeffs"
)]
pub unsafe extern "C" fn avifColorPrimariesComputeYCoeffs(
    colorPrimaries: avifColorPrimaries,
    coeffs: *mut f32,
) {
    let mut primaries: [f32; 8] = [0.; 8];
    avifColorPrimariesGetValues(colorPrimaries, primaries.as_mut_ptr());
    let rX: f32 = primaries[0];
    let rY: f32 = primaries[1];
    let gX: f32 = primaries[2];
    let gY: f32 = primaries[3];
    let bX: f32 = primaries[4];
    let bY: f32 = primaries[5];
    let wX: f32 = primaries[6];
    let wY: f32 = primaries[7];
    let rZ: f32 = 1.0f32 - (rX + rY);
    let gZ: f32 = 1.0f32 - (gX + gY);
    let bZ: f32 = 1.0f32 - (bX + bY);
    let wZ: f32 = 1.0f32 - (wX + wY);
    let kr: f32 = rY
        * (wX * (gY * bZ - bY * gZ) + wY * (bX * gZ - gX * bZ) + wZ * (gX * bY - bX * gY))
        / (wY * (rX * (gY * bZ - bY * gZ) + gX * (bY * rZ - rY * bZ) + bX * (rY * gZ - gY * rZ)));
    let kb: f32 = bY
        * (wX * (rY * gZ - gY * rZ) + wY * (gX * rZ - rX * gZ) + wZ * (rX * gY - gX * rY))
        / (wY * (rX * (gY * bZ - bY * gZ) + gX * (bY * rZ - rY * bZ) + bX * (rY * gZ - gY * rZ)));
    *coeffs = kr;
    *coeffs.add(2) = kb;
    *coeffs.add(1) = 1.0f32 - *coeffs - *coeffs.add(2);
}
unsafe extern "C" fn run_static_initializers() {
    avifColorPrimariesTableSize = (size_of::<[avifColorPrimariesTable; 11]>())
        .wrapping_div(size_of::<avifColorPrimariesTable>())
        as i32;
    avifMatrixCoefficientsTableSize = (size_of::<[avifMatrixCoefficientsTable; 6]>())
        .wrapping_div(size_of::<avifMatrixCoefficientsTable>())
        as i32;
    avifTransferCharacteristicsTableSize = (size_of::<[avifTransferCharacteristicsTable; 16]>())
        .wrapping_div(size_of::<avifTransferCharacteristicsTable>())
        as i32;
}
#[used]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
#[cfg_attr(target_os = "windows", link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(libavif_rs_asan, sanitize(address = "off"))]
static INIT_ARRAY: [unsafe extern "C" fn(); 1] = [run_static_initializers];
