// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/colr.c.

//! The color primaries, matrix coefficients and transfer characteristics of
//! ITU-T H.273, <https://www.itu.int/rec/T-REC-H.273-201612-S>.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]
// The constants have the digits of the standards.
#![allow(clippy::excessive_precision)]

use core::ffi::CStr;

use crate::platform::{expf, log10f, logf, powf};
use crate::types::*;

/// The xy chromaticities of red, green, blue and the white point.
pub(crate) type Primaries = [f32; 8];

struct ColorPrimaries {
    id: avifColorPrimaries,
    name: &'static CStr,
    values: Primaries,
}

static COLOR_PRIMARIES: [ColorPrimaries; 11] = [
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_BT709,
        name: c"BT.709",
        values: [0.64, 0.33, 0.3, 0.6, 0.15, 0.06, 0.3127, 0.329],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_BT470M,
        name: c"BT.470-6 System M",
        values: [0.67, 0.33, 0.21, 0.71, 0.14, 0.08, 0.310, 0.316],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_BT470BG,
        name: c"BT.470-6 System BG",
        values: [0.64, 0.33, 0.29, 0.60, 0.15, 0.06, 0.3127, 0.3290],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_BT601,
        name: c"BT.601",
        values: [0.630, 0.340, 0.310, 0.595, 0.155, 0.070, 0.3127, 0.3290],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_SMPTE240,
        name: c"SMPTE 240M",
        values: [0.630, 0.340, 0.310, 0.595, 0.155, 0.070, 0.3127, 0.3290],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_GENERIC_FILM,
        name: c"Generic film",
        values: [0.681, 0.319, 0.243, 0.692, 0.145, 0.049, 0.310, 0.316],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_BT2020,
        name: c"BT.2020",
        values: [0.708, 0.292, 0.170, 0.797, 0.131, 0.046, 0.3127, 0.3290],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_XYZ,
        name: c"XYZ",
        values: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.3333, 0.3333],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_SMPTE431,
        name: c"SMPTE RP 431-2",
        values: [0.680, 0.320, 0.265, 0.690, 0.150, 0.060, 0.314, 0.351],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_SMPTE432,
        name: c"SMPTE EG 432-1 (DCI P3)",
        values: [0.680, 0.320, 0.265, 0.690, 0.150, 0.060, 0.3127, 0.3290],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_EBU3213,
        name: c"EBU Tech. 3213-E",
        values: [0.630, 0.340, 0.295, 0.605, 0.155, 0.077, 0.3127, 0.3290],
    },
];

/// Returns the values of BT.709 for unknown primaries.
pub(crate) fn primaries_values(id: avifColorPrimaries) -> &'static Primaries {
    let known = COLOR_PRIMARIES.iter().find(|known| known.id == id);
    &known.unwrap_or(&COLOR_PRIMARIES[0]).values
}

fn matches_to_3_places(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.001
}

/// Returns the first known primaries with these values, and their name.
pub(crate) fn find_primaries(values: &Primaries) -> Option<(avifColorPrimaries, &'static CStr)> {
    COLOR_PRIMARIES
        .iter()
        .find(|known| {
            let mut pairs = known.values.iter().zip(values);
            pairs.all(|(&a, &b)| matches_to_3_places(a, b))
        })
        .map(|known| (known.id, known.name))
}

/// Returns `None` if one gamma value cannot stand for the transfer
/// characteristics, for example those of sRGB, BT.709, PQ and HLG.
pub(crate) fn gamma_value(id: avifTransferCharacteristics) -> Option<f32> {
    match id {
        AVIF_TRANSFER_CHARACTERISTICS_BT470M => Some(2.2),
        AVIF_TRANSFER_CHARACTERISTICS_BT470BG => Some(2.8),
        AVIF_TRANSFER_CHARACTERISTICS_LINEAR => Some(1.0),
        _ => None,
    }
}

pub(crate) fn find_transfer_by_gamma(gamma: f32) -> avifTransferCharacteristics {
    [
        AVIF_TRANSFER_CHARACTERISTICS_BT470M,
        AVIF_TRANSFER_CHARACTERISTICS_LINEAR,
        AVIF_TRANSFER_CHARACTERISTICS_BT470BG,
    ]
    .into_iter()
    .find(|&id| gamma_value(id).is_some_and(|known| matches_to_3_places(gamma, known)))
    .unwrap_or(AVIF_TRANSFER_CHARACTERISTICS_UNKNOWN)
}

/// Returns Kr, Kg and Kb.
///
/// Unknown matrix coefficients get those of BT.601, the default of MIAF section
/// 7.3.6.4 for images without a color property. See
/// <https://github.com/AOMediaCodec/av1-avif/issues/77#issuecomment-676526097>.
pub(crate) fn yuv_coefficients(
    matrix: avifMatrixCoefficients,
    primaries: avifColorPrimaries,
) -> [f32; 3] {
    let (kr, kb) = match matrix {
        AVIF_MATRIX_COEFFICIENTS_CHROMA_DERIVED_NCL => return y_coefficients(primaries),
        AVIF_MATRIX_COEFFICIENTS_BT709 => (0.2126, 0.0722),
        AVIF_MATRIX_COEFFICIENTS_FCC => (0.30, 0.11),
        AVIF_MATRIX_COEFFICIENTS_SMPTE240 => (0.212, 0.087),
        AVIF_MATRIX_COEFFICIENTS_BT2020_NCL => (0.2627, 0.0593),
        // BT470BG and BT601 too. The caller handles or refuses the matrices that
        // Kr and Kb cannot represent.
        _ => (0.299, 0.114),
    };
    [kr, 1.0 - kr - kb, kb]
}

/// Computes Kr, Kg and Kb from the primaries, with the equations 32 to 37 of
/// ITU-T H.273.
pub(crate) fn y_coefficients(primaries: avifColorPrimaries) -> [f32; 3] {
    let &[rx, ry, gx, gy, bx, by, wx, wy] = primaries_values(primaries);
    let rz = 1.0 - (rx + ry);
    let gz = 1.0 - (gx + gy);
    let bz = 1.0 - (bx + by);
    let wz = 1.0 - (wx + wy);
    let denominator =
        wy * (rx * (gy * bz - by * gz) + gx * (by * rz - ry * bz) + bx * (ry * gz - gy * rz));
    let kr = ry * (wx * (gy * bz - by * gz) + wy * (bx * gz - gx * bz) + wz * (gx * by - bx * gy))
        / denominator;
    let kb = by * (wx * (ry * gz - gy * rz) + wy * (gx * rz - rx * gz) + wz * (rx * gy - gx * ry))
        / denominator;
    [kr, 1.0 - kr - kb, kb]
}

// Transfer characteristics, with the formulas of Table 3 in ITU-T H.273.
//
// PQ and HLG use "extended SDR" linear values in [0.0, 10000/203] and
// [0.0, 1000/203]: 1.0 is the brightness of SDR white (203 nits), and any value
// above is brighter.

/// Converts one channel. It has the C ABI because the C API hands it out.
pub(crate) type TransferFn = extern "C" fn(f32) -> f32;

const PQ_MAX_NITS: f32 = 10000.0;
const HLG_PEAK_LUMINANCE_NITS: f32 = 1000.0;
const SDR_WHITE_NITS: f32 = 203.0;

/// Returns the functions to and from linear light. Unknown transfer
/// characteristics get those of BT.709.
fn transfer_functions(id: avifTransferCharacteristics) -> (TransferFn, TransferFn) {
    match id {
        AVIF_TRANSFER_CHARACTERISTICS_BT470M => (to_linear_470m, to_gamma_470m),
        AVIF_TRANSFER_CHARACTERISTICS_BT470BG => (to_linear_470bg, to_gamma_470bg),
        AVIF_TRANSFER_CHARACTERISTICS_SMPTE240 => (to_linear_smpte240, to_gamma_smpte240),
        AVIF_TRANSFER_CHARACTERISTICS_LINEAR => (clamp_linear, clamp_linear),
        AVIF_TRANSFER_CHARACTERISTICS_LOG100 => (to_linear_log100, to_gamma_log100),
        AVIF_TRANSFER_CHARACTERISTICS_LOG100_SQRT10 => {
            (to_linear_log100_sqrt10, to_gamma_log100_sqrt10)
        }
        AVIF_TRANSFER_CHARACTERISTICS_IEC61966 => (to_linear_iec61966, to_gamma_iec61966),
        AVIF_TRANSFER_CHARACTERISTICS_BT1361 => (to_linear_bt1361, to_gamma_bt1361),
        AVIF_TRANSFER_CHARACTERISTICS_SRGB => (to_linear_srgb, to_gamma_srgb),
        AVIF_TRANSFER_CHARACTERISTICS_SMPTE2084 => (to_linear_pq, to_gamma_pq),
        AVIF_TRANSFER_CHARACTERISTICS_SMPTE428 => (to_linear_smpte428, to_gamma_smpte428),
        AVIF_TRANSFER_CHARACTERISTICS_HLG => (to_linear_hlg, to_gamma_hlg),
        // BT709, BT601, BT2020_10BIT and BT2020_12BIT too.
        _ => (to_linear_709, to_gamma_709),
    }
}

pub(crate) fn gamma_to_linear(id: avifTransferCharacteristics) -> TransferFn {
    transfer_functions(id).0
}

pub(crate) fn linear_to_gamma(id: avifTransferCharacteristics) -> TransferFn {
    transfer_functions(id).1
}

extern "C" fn to_linear_709(gamma: f32) -> f32 {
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

extern "C" fn to_gamma_709(linear: f32) -> f32 {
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

extern "C" fn to_linear_470m(gamma: f32) -> f32 {
    powf(gamma.clamp(0.0, 1.0), 2.2)
}

extern "C" fn to_gamma_470m(linear: f32) -> f32 {
    powf(linear.clamp(0.0, 1.0), 1.0 / 2.2)
}

extern "C" fn to_linear_470bg(gamma: f32) -> f32 {
    powf(gamma.clamp(0.0, 1.0), 2.8)
}

extern "C" fn to_gamma_470bg(linear: f32) -> f32 {
    powf(linear.clamp(0.0, 1.0), 1.0 / 2.8)
}

extern "C" fn to_linear_smpte240(gamma: f32) -> f32 {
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

extern "C" fn to_gamma_smpte240(linear: f32) -> f32 {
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

extern "C" fn clamp_linear(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

extern "C" fn to_linear_log100(gamma: f32) -> f32 {
    if gamma <= 0.0 {
        // The function is not bijective, so this is the middle of [0, 0.01].
        0.01 / 2.0
    } else {
        powf(10.0, 2.0 * (gamma.min(1.0) - 1.0))
    }
}

extern "C" fn to_gamma_log100(linear: f32) -> f32 {
    if linear <= 0.01 {
        0.0
    } else {
        1.0 + log10f(linear.min(1.0)) / 2.0
    }
}

extern "C" fn to_linear_log100_sqrt10(gamma: f32) -> f32 {
    if gamma <= 0.0 {
        // The function is not bijective, so this is the middle of [0, 0.00316227766].
        0.00316227766 / 2.0
    } else {
        powf(10.0, 2.5 * (gamma.min(1.0) - 1.0))
    }
}

extern "C" fn to_gamma_log100_sqrt10(linear: f32) -> f32 {
    if linear <= 0.00316227766 {
        0.0
    } else {
        1.0 + log10f(linear.min(1.0)) / 2.5
    }
}

extern "C" fn to_linear_iec61966(gamma: f32) -> f32 {
    if gamma < -4.5 * 0.018053968510807 {
        -powf((gamma - 0.09929682680944) / -1.09929682680944, 1.0 / 0.45)
    } else if gamma < 4.5 * 0.018053968510807 {
        gamma / 4.5
    } else {
        powf((gamma + 0.09929682680944) / 1.09929682680944, 1.0 / 0.45)
    }
}

extern "C" fn to_gamma_iec61966(linear: f32) -> f32 {
    if linear < -0.018053968510807 {
        -1.09929682680944 * powf(-linear, 0.45) + 0.09929682680944
    } else if linear < 0.018053968510807 {
        linear * 4.5
    } else {
        1.09929682680944 * powf(linear, 0.45) - 0.09929682680944
    }
}

extern "C" fn to_linear_bt1361(gamma: f32) -> f32 {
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

extern "C" fn to_gamma_bt1361(linear: f32) -> f32 {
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

extern "C" fn to_linear_srgb(gamma: f32) -> f32 {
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

extern "C" fn to_gamma_srgb(linear: f32) -> f32 {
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

extern "C" fn to_linear_pq(gamma: f32) -> f32 {
    if gamma > 0.0 {
        let pow_gamma = powf(gamma, 1.0 / 78.84375);
        let num = (pow_gamma - 0.8359375).max(0.0);
        let den = (18.8515625 - 18.6875 * pow_gamma).max(f32::MIN_POSITIVE);
        let linear = powf(num / den, 1.0 / 0.1593017578125);
        linear * PQ_MAX_NITS / SDR_WHITE_NITS
    } else {
        0.0
    }
}

extern "C" fn to_gamma_pq(linear: f32) -> f32 {
    if linear > 0.0 {
        let linear = (linear * SDR_WHITE_NITS / PQ_MAX_NITS).clamp(0.0, 1.0);
        let pow_linear = powf(linear, 0.1593017578125);
        let num = 0.1640625 * pow_linear - 0.1640625;
        let den = 1.0 + 18.6875 * pow_linear;
        powf(1.0 + num / den, 78.84375)
    } else {
        0.0
    }
}

extern "C" fn to_linear_smpte428(gamma: f32) -> f32 {
    powf(gamma.max(0.0), 2.6) / 0.91655527974030934
}

extern "C" fn to_gamma_smpte428(linear: f32) -> f32 {
    powf(0.91655527974030934 * linear.max(0.0), 1.0 / 2.6)
}

/// The inverse OETF followed by the OOTF, see Table 5 in ITU-R BT.2100-2 page 7.
/// ITU-T H.273 does not use the OOTF.
///
/// Assumes a display with a peak luminance of 1000 nits. For simplicity, takes
/// the input channel for Ys, which is 0.2627 R + 0.6780 G + 0.0593 B.
extern "C" fn to_linear_hlg(gamma: f32) -> f32 {
    if gamma < 0.0 {
        return 0.0;
    }
    let linear = if gamma <= 0.5 {
        gamma * gamma * (1.0 / 3.0)
    } else {
        (expf((gamma - 0.55991073) / 0.17883277) + 0.28466892) / 12.0
    };
    powf(linear, 1.2) * HLG_PEAK_LUMINANCE_NITS / SDR_WHITE_NITS
}

/// The inverse OOTF followed by the OETF, see Table 5 and Note 5i in ITU-R
/// BT.2100-2 pages 7 and 8.
extern "C" fn to_gamma_hlg(linear: f32) -> f32 {
    let linear = (linear * SDR_WHITE_NITS / HLG_PEAK_LUMINANCE_NITS).clamp(0.0, 1.0);
    let linear = powf(linear, 1.0 / 1.2);
    if linear < 0.0 {
        0.0
    } else if linear <= 1.0 / 12.0 {
        (3.0 * linear).sqrt()
    } else {
        0.17883277 * logf(12.0 * linear - 0.28466892) + 0.55991073
    }
}
