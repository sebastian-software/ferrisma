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
struct avifColorPrimariesTable {
    colorPrimariesEnum: avifColorPrimaries,
    name: &'static core::ffi::CStr,
    primaries: [f32; 8],
}
struct avifMatrixCoefficientsTable {
    matrixCoefficientsEnum: avifMatrixCoefficients,
    name: &'static core::ffi::CStr,
    kr: f32,
    kb: f32,
}
struct avifTransferCharacteristicsTable {
    transferCharacteristicsEnum: avifTransferCharacteristics,
    name: &'static core::ffi::CStr,
    toLinear: avifTransferFunction,
    toGamma: avifTransferFunction,
}
static avifColorPrimariesTables: [avifColorPrimariesTable; 11] = [
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT709 as i32 as avifColorPrimaries,
        name: c"BT.709",
        primaries: [0.64, 0.33, 0.3, 0.6, 0.15, 0.06, 0.3127, 0.329],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT470M as i32 as avifColorPrimaries,
        name: c"BT.470-6 System M",
        primaries: [0.67, 0.33, 0.21, 0.71, 0.14, 0.08, 0.310, 0.316],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT470BG as i32 as avifColorPrimaries,
        name: c"BT.470-6 System BG",
        primaries: [0.64, 0.33, 0.29, 0.60, 0.15, 0.06, 0.3127, 0.3290],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT601 as i32 as avifColorPrimaries,
        name: c"BT.601",
        primaries: [0.630, 0.340, 0.310, 0.595, 0.155, 0.070, 0.3127, 0.3290],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_SMPTE240 as i32 as avifColorPrimaries,
        name: c"SMPTE 240M",
        primaries: [0.630, 0.340, 0.310, 0.595, 0.155, 0.070, 0.3127, 0.3290],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_GENERIC_FILM as i32 as avifColorPrimaries,
        name: c"Generic film",
        primaries: [0.681, 0.319, 0.243, 0.692, 0.145, 0.049, 0.310, 0.316],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_BT2020 as i32 as avifColorPrimaries,
        name: c"BT.2020",
        primaries: [0.708, 0.292, 0.170, 0.797, 0.131, 0.046, 0.3127, 0.3290],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_XYZ as i32 as avifColorPrimaries,
        name: c"XYZ",
        primaries: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.3333, 0.3333],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_SMPTE431 as i32 as avifColorPrimaries,
        name: c"SMPTE RP 431-2",
        primaries: [0.680, 0.320, 0.265, 0.690, 0.150, 0.060, 0.314, 0.351],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_SMPTE432 as i32 as avifColorPrimaries,
        name: c"SMPTE EG 432-1 (DCI P3)",
        primaries: [0.680, 0.320, 0.265, 0.690, 0.150, 0.060, 0.3127, 0.3290],
    },
    avifColorPrimariesTable {
        colorPrimariesEnum: AVIF_COLOR_PRIMARIES_EBU3213 as i32 as avifColorPrimaries,
        name: c"EBU Tech. 3213-E",
        primaries: [0.630, 0.340, 0.295, 0.605, 0.155, 0.077, 0.3127, 0.3290],
    },
];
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
    while i < avifColorPrimariesTables.len() as i32 {
        if avifColorPrimariesTables[i as usize].colorPrimariesEnum == acp {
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
    (fabsf(a - b) < 0.001) as i32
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
    while i < avifColorPrimariesTables.len() as i32 {
        if primariesMatch(
            inPrimaries,
            avifColorPrimariesTables[i as usize].primaries.as_ptr(),
        ) != 0
        {
            if !outName.is_null() {
                *outName = avifColorPrimariesTables[i as usize].name.as_ptr();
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
            *gamma = 2.2;
            AVIF_RESULT_OK
        }
        5 => {
            *gamma = 2.8;
            AVIF_RESULT_OK
        }
        8 => {
            *gamma = 1.0;
            AVIF_RESULT_OK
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
    if matchesTo3RoundedPlaces(gamma, 2.2) != 0 {
        return AVIF_TRANSFER_CHARACTERISTICS_BT470M;
    } else if matchesTo3RoundedPlaces(gamma, 1.0) != 0 {
        return AVIF_TRANSFER_CHARACTERISTICS_LINEAR;
    } else if matchesTo3RoundedPlaces(gamma, 2.8) != 0 {
        return AVIF_TRANSFER_CHARACTERISTICS_BT470BG;
    }
    AVIF_TRANSFER_CHARACTERISTICS_UNKNOWN
}
static matrixCoefficientsTables: [avifMatrixCoefficientsTable; 6] = [
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT709 as i32 as avifMatrixCoefficients,
        name: c"BT.709",
        kr: 0.2126,
        kb: 0.0722,
    },
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_FCC as i32 as avifMatrixCoefficients,
        name: c"FCC USFC 73.682",
        kr: 0.30,
        kb: 0.11,
    },
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT470BG as i32 as avifMatrixCoefficients,
        name: c"BT.470-6 System BG",
        kr: 0.299,
        kb: 0.114,
    },
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT601 as i32 as avifMatrixCoefficients,
        name: c"BT.601",
        kr: 0.299,
        kb: 0.114,
    },
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_SMPTE240 as i32 as avifMatrixCoefficients,
        name: c"SMPTE ST 240",
        kr: 0.212,
        kb: 0.087,
    },
    avifMatrixCoefficientsTable {
        matrixCoefficientsEnum: AVIF_MATRIX_COEFFICIENTS_BT2020_NCL as i32
            as avifMatrixCoefficients,
        name: c"BT.2020 (non-constant luminance)",
        kr: 0.2627,
        kb: 0.0593,
    },
];
unsafe extern "C" fn calcYUVInfoFromCICP(image: *const avifImage, coeffs: *mut f32) -> avifBool {
    if (*image).matrixCoefficients == AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_NCL {
        avifColorPrimariesComputeYCoeffs((*image).colorPrimaries, coeffs);
        return AVIF_TRUE;
    } else {
        let mut i: i32 = 0;
        while i < matrixCoefficientsTables.len() as i32 {
            let table: *const avifMatrixCoefficientsTable =
                &*core::ptr::addr_of!(matrixCoefficientsTables)
                    .cast::<avifMatrixCoefficientsTable>()
                    .offset(i as isize) as *const avifMatrixCoefficientsTable;
            if (*table).matrixCoefficientsEnum == (*image).matrixCoefficients {
                *coeffs = (*table).kr;
                *coeffs.add(2) = (*table).kb;
                *coeffs.add(1) = 1.0 - *coeffs - *coeffs.add(2);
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
    let mut kr: f32 = 0.299;
    let mut kb: f32 = 0.114;
    let mut kg: f32 = 1.0 - kr - kb;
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
    if gamma < 0.0 {
        0.0
    } else if gamma < 4.5 * 0.018053968510807 {
        gamma / 4.5
    } else if gamma < 1.0 {
        powf((gamma + 0.09929682680944) / 1.09929682680944, 1.0 / 0.45)
    } else {
        1.0
    }
}
unsafe extern "C" fn avifToGamma709(linear: f32) -> f32 {
    if linear < 0.0 {
        0.0
    } else if linear < 0.018053968510807 {
        linear * 4.5
    } else if linear < 1.0 {
        1.09929682680944 * powf(linear, 0.45) - 0.09929682680944
    } else {
        1.0
    }
}
unsafe extern "C" fn avifToLinear470M(gamma: f32) -> f32 {
    powf(
        if gamma < 0.0 {
            0.0
        } else if 1.0 < gamma {
            1.0
        } else {
            gamma
        },
        2.2,
    )
}
unsafe extern "C" fn avifToGamma470M(linear: f32) -> f32 {
    powf(
        if linear < 0.0 {
            0.0
        } else if 1.0 < linear {
            1.0
        } else {
            linear
        },
        1.0 / 2.2,
    )
}
unsafe extern "C" fn avifToLinear470BG(gamma: f32) -> f32 {
    powf(
        if gamma < 0.0 {
            0.0
        } else if 1.0 < gamma {
            1.0
        } else {
            gamma
        },
        2.8,
    )
}
unsafe extern "C" fn avifToGamma470BG(linear: f32) -> f32 {
    powf(
        if linear < 0.0 {
            0.0
        } else if 1.0 < linear {
            1.0
        } else {
            linear
        },
        1.0 / 2.8,
    )
}
unsafe extern "C" fn avifToLinearSMPTE240(gamma: f32) -> f32 {
    if gamma < 0.0 {
        0.0
    } else if gamma < 4.0 * 0.022821585529445 {
        gamma / 4.0
    } else if gamma < 1.0 {
        powf((gamma + 0.111572195921731) / 1.111572195921731, 1.0 / 0.45)
    } else {
        1.0
    }
}
unsafe extern "C" fn avifToGammaSMPTE240(linear: f32) -> f32 {
    if linear < 0.0 {
        0.0
    } else if linear < 0.022821585529445 {
        linear * 4.0
    } else if linear < 1.0 {
        1.111572195921731 * powf(linear, 0.45) - 0.111572195921731
    } else {
        1.0
    }
}
unsafe extern "C" fn avifToGammaLinear(gamma: f32) -> f32 {
    if gamma < 0.0 {
        0.0
    } else if 1.0 < gamma {
        1.0
    } else {
        gamma
    }
}
unsafe extern "C" fn avifToLinearLog100(gamma: f32) -> f32 {
    let mid_interval: f32 = 0.01 / 2.0;
    if gamma <= 0.0 {
        mid_interval
    } else {
        powf(10.0, 2.0 * ((if gamma < 1.0 { gamma } else { 1.0 }) - 1.0))
    }
}
unsafe extern "C" fn avifToGammaLog100(linear: f32) -> f32 {
    if linear <= 0.01 {
        0.0
    } else {
        1.0 + log10f(if linear < 1.0 { linear } else { 1.0 }) / 2.0
    }
}
unsafe extern "C" fn avifToLinearLog100Sqrt10(gamma: f32) -> f32 {
    let mid_interval: f32 = 0.00316227766 / 2.0;
    if gamma <= 0.0 {
        mid_interval
    } else {
        powf(10.0, 2.5 * ((if gamma < 1.0 { gamma } else { 1.0 }) - 1.0))
    }
}
unsafe extern "C" fn avifToGammaLog100Sqrt10(linear: f32) -> f32 {
    if linear <= 0.00316227766 {
        0.0
    } else {
        1.0 + log10f(if linear < 1.0 { linear } else { 1.0 }) / 2.5
    }
}
unsafe extern "C" fn avifToLinearIEC61966(gamma: f32) -> f32 {
    if gamma < -4.5 * 0.018053968510807 {
        -powf((gamma - 0.09929682680944) / -1.09929682680944, 1.0 / 0.45)
    } else if gamma < 4.5 * 0.018053968510807 {
        gamma / 4.5
    } else {
        powf((gamma + 0.09929682680944) / 1.09929682680944, 1.0 / 0.45)
    }
}
unsafe extern "C" fn avifToGammaIEC61966(linear: f32) -> f32 {
    if linear < -0.018053968510807 {
        -1.09929682680944 * powf(-linear, 0.45) + 0.09929682680944
    } else if linear < 0.018053968510807 {
        linear * 4.5
    } else {
        1.09929682680944 * powf(linear, 0.45) - 0.09929682680944
    }
}
unsafe extern "C" fn avifToLinearBT1361(gamma: f32) -> f32 {
    if gamma < -0.25 {
        -0.25
    } else if gamma < 0.0 {
        powf((gamma - 0.02482420670236) / -0.27482420670236, 1.0 / 0.45) / -4.0
    } else if gamma < 4.5 * 0.018053968510807 {
        gamma / 4.5
    } else if gamma < 1.0 {
        powf((gamma + 0.09929682680944) / 1.09929682680944, 1.0 / 0.45)
    } else {
        1.0
    }
}
unsafe extern "C" fn avifToGammaBT1361(linear: f32) -> f32 {
    if linear < -0.25 {
        -0.25
    } else if linear < 0.0 {
        -0.27482420670236 * powf(-4.0 * linear, 0.45) + 0.02482420670236
    } else if linear < 0.018053968510807 {
        linear * 4.5
    } else if linear < 1.0 {
        1.09929682680944 * powf(linear, 0.45) - 0.09929682680944
    } else {
        1.0
    }
}
unsafe extern "C" fn avifToLinearSRGB(gamma: f32) -> f32 {
    if gamma < 0.0 {
        0.0
    } else if gamma < 12.92 * 0.0030412825601275209 {
        gamma / 12.92
    } else if gamma < 1.0 {
        powf((gamma + 0.0550107189475866) / 1.0550107189475866, 2.4)
    } else {
        1.0
    }
}
unsafe extern "C" fn avifToGammaSRGB(linear: f32) -> f32 {
    if linear < 0.0 {
        0.0
    } else if linear < 0.0030412825601275209 {
        linear * 12.92
    } else if linear < 1.0 {
        1.0550107189475866 * powf(linear, 1.0 / 2.4) - 0.0550107189475866
    } else {
        1.0
    }
}
pub const PQ_MAX_NITS: f32 = 10000.0;
pub const HLG_PEAK_LUMINANCE_NITS: f32 = 1000.0;
pub const SDR_WHITE_NITS: f32 = 203.0;
unsafe extern "C" fn avifToLinearPQ(gamma: f32) -> f32 {
    if gamma > 0.0 {
        let powGamma: f32 = powf(gamma, 1.0 / 78.84375);
        let num: f32 = if powGamma - 0.8359375 > 0.0 {
            powGamma - 0.8359375
        } else {
            0.0
        };
        let den: f32 = if 18.8515625 - 18.6875 * powGamma > 1.17549435e-38 {
            18.8515625 - 18.6875 * powGamma
        } else {
            1.17549435e-38
        };
        let linear: f32 = powf(num / den, 1.0 / 0.1593017578125);
        linear * PQ_MAX_NITS / SDR_WHITE_NITS
    } else {
        0.0
    }
}
unsafe extern "C" fn avifToGammaPQ(mut linear: f32) -> f32 {
    if linear > 0.0 {
        linear = if linear * 203.0 / 10000.0 < 0.0 {
            0.0
        } else if 1.0 < linear * 203.0 / 10000.0 {
            1.0
        } else {
            linear * 203.0 / 10000.0
        };
        let powLinear: f32 = powf(linear, 0.1593017578125);
        let num: f32 = 0.1640625 * powLinear - 0.1640625;
        let den: f32 = 1.0 + 18.6875 * powLinear;
        powf(1.0 + num / den, 78.84375)
    } else {
        0.0
    }
}
unsafe extern "C" fn avifToLinearSMPTE428(gamma: f32) -> f32 {
    powf(if gamma > 0.0 { gamma } else { 0.0 }, 2.6) / 0.91655527974030934
}
unsafe extern "C" fn avifToGammaSMPTE428(linear: f32) -> f32 {
    powf(
        0.91655527974030934 * (if linear > 0.0 { linear } else { 0.0 }),
        1.0 / 2.6,
    )
}
unsafe extern "C" fn avifToLinearHLG(gamma: f32) -> f32 {
    if gamma < 0.0 {
        return 0.0;
    }
    let mut linear: f32 = 0.0;
    if gamma <= 0.5 {
        linear = powf(gamma * gamma * (1.0 / 3.0), 1.2);
    } else {
        linear = powf(
            (expf((gamma - 0.55991073) / 0.17883277) + 0.28466892) / 12.0,
            1.2,
        );
    }
    linear * HLG_PEAK_LUMINANCE_NITS / SDR_WHITE_NITS
}
unsafe extern "C" fn avifToGammaHLG(mut linear: f32) -> f32 {
    linear = if linear * 203.0 / 1000.0 < 0.0 {
        0.0
    } else if 1.0 < linear * 203.0 / 1000.0 {
        1.0
    } else {
        linear * 203.0 / 1000.0
    };
    linear = powf(linear, 1.0 / 1.2);
    if linear < 0.0 {
        0.0
    } else if linear <= 1.0 / 12.0 {
        sqrtf(3.0 * linear)
    } else {
        0.17883277 * logf(12.0 * linear - 0.28466892) + 0.55991073
    }
}
static transferCharacteristicsTables: [avifTransferCharacteristicsTable; 16] = [
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT709 as i32
            as avifTransferCharacteristics,
        name: c"BT.709",
        toLinear: Some(avifToLinear709),
        toGamma: Some(avifToGamma709),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT470M as i32
            as avifTransferCharacteristics,
        name: c"BT.470-6 System M",
        toLinear: Some(avifToLinear470M),
        toGamma: Some(avifToGamma470M),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT470BG as i32
            as avifTransferCharacteristics,
        name: c"BT.470-6 System BG",
        toLinear: Some(avifToLinear470BG),
        toGamma: Some(avifToGamma470BG),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT601 as i32
            as avifTransferCharacteristics,
        name: c"BT.601",
        toLinear: Some(avifToLinear709),
        toGamma: Some(avifToGamma709),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SMPTE240 as i32
            as avifTransferCharacteristics,
        name: c"SMPTE 240M",
        toLinear: Some(avifToLinearSMPTE240),
        toGamma: Some(avifToGammaSMPTE240),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_LINEAR as i32
            as avifTransferCharacteristics,
        name: c"Linear",
        toLinear: Some(avifToGammaLinear),
        toGamma: Some(avifToGammaLinear),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_LOG100 as i32
            as avifTransferCharacteristics,
        name: c"100:1 Log",
        toLinear: Some(avifToLinearLog100),
        toGamma: Some(avifToGammaLog100),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_LOG100_SQRT10 as i32
            as avifTransferCharacteristics,
        name: c"100sqrt(10):1 Log",
        toLinear: Some(avifToLinearLog100Sqrt10),
        toGamma: Some(avifToGammaLog100Sqrt10),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_IEC61966 as i32
            as avifTransferCharacteristics,
        name: c"IEC 61966-2-4",
        toLinear: Some(avifToLinearIEC61966),
        toGamma: Some(avifToGammaIEC61966),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT1361 as i32
            as avifTransferCharacteristics,
        name: c"BT.1361",
        toLinear: Some(avifToLinearBT1361),
        toGamma: Some(avifToGammaBT1361),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SRGB as i32
            as avifTransferCharacteristics,
        name: c"sRGB",
        toLinear: Some(avifToLinearSRGB),
        toGamma: Some(avifToGammaSRGB),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT2020_10BIT as i32
            as avifTransferCharacteristics,
        name: c"10bit BT.2020",
        toLinear: Some(avifToLinear709),
        toGamma: Some(avifToGamma709),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_BT2020_12BIT as i32
            as avifTransferCharacteristics,
        name: c"12bit BT.2020",
        toLinear: Some(avifToLinear709),
        toGamma: Some(avifToGamma709),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SMPTE2084 as i32
            as avifTransferCharacteristics,
        name: c"SMPTE ST 2084 (PQ)",
        toLinear: Some(avifToLinearPQ),
        toGamma: Some(avifToGammaPQ),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_SMPTE428 as i32
            as avifTransferCharacteristics,
        name: c"SMPTE ST 428-1",
        toLinear: Some(avifToLinearSMPTE428),
        toGamma: Some(avifToGammaSMPTE428),
    },
    avifTransferCharacteristicsTable {
        transferCharacteristicsEnum: AVIF_TRANSFER_CHARACTERISTICS_HLG as i32
            as avifTransferCharacteristics,
        name: c"ARIB STD-B67 (HLG)",
        toLinear: Some(avifToLinearHLG),
        toGamma: Some(avifToGammaHLG),
    },
];
#[cfg_attr(feature = "c-abi", no_mangle)]
#[cfg_attr(
    not(feature = "c-abi"),
    export_name = "ferrisma_avifTransferCharacteristicsGetGammaToLinearFunction"
)]
pub unsafe extern "C" fn avifTransferCharacteristicsGetGammaToLinearFunction(
    atc: avifTransferCharacteristics,
) -> avifTransferFunction {
    let mut i: i32 = 0;
    while i < transferCharacteristicsTables.len() as i32 {
        let table: *const avifTransferCharacteristicsTable =
            &*core::ptr::addr_of!(transferCharacteristicsTables)
                .cast::<avifTransferCharacteristicsTable>()
                .offset(i as isize) as *const avifTransferCharacteristicsTable;
        if (*table).transferCharacteristicsEnum == atc {
            return (*table).toLinear;
        }
        i += 1;
    }
    Some(avifToLinear709)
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
    while i < transferCharacteristicsTables.len() as i32 {
        let table: *const avifTransferCharacteristicsTable =
            &*core::ptr::addr_of!(transferCharacteristicsTables)
                .cast::<avifTransferCharacteristicsTable>()
                .offset(i as isize) as *const avifTransferCharacteristicsTable;
        if (*table).transferCharacteristicsEnum == atc {
            return (*table).toGamma;
        }
        i += 1;
    }
    Some(avifToGamma709)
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
    let rZ: f32 = 1.0 - (rX + rY);
    let gZ: f32 = 1.0 - (gX + gY);
    let bZ: f32 = 1.0 - (bX + bY);
    let wZ: f32 = 1.0 - (wX + wY);
    let kr: f32 = rY
        * (wX * (gY * bZ - bY * gZ) + wY * (bX * gZ - gX * bZ) + wZ * (gX * bY - bX * gY))
        / (wY * (rX * (gY * bZ - bY * gZ) + gX * (bY * rZ - rY * bZ) + bX * (rY * gZ - gY * rZ)));
    let kb: f32 = bY
        * (wX * (rY * gZ - gY * rZ) + wY * (gX * rZ - rX * gZ) + wZ * (rX * gY - gX * rY))
        / (wY * (rX * (gY * bZ - bY * gZ) + gX * (bY * rZ - rY * bZ) + bX * (rY * gZ - gY * rZ)));
    *coeffs = kr;
    *coeffs.add(2) = kb;
    *coeffs.add(1) = 1.0 - *coeffs - *coeffs.add(2);
}
