// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/colr.c.

//! The color primaries and matrix coefficients of
//! ITU-T H.273, <https://www.itu.int/rec/T-REC-H.273-201612-S>.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]
// The constants have the digits of the standards.
#![allow(clippy::excessive_precision)]

use crate::types::*;

/// The xy chromaticities of red, green, blue and the white point.
pub(crate) type Primaries = [f32; 8];

struct ColorPrimaries {
    id: avifColorPrimaries,
    values: Primaries,
}

static COLOR_PRIMARIES: [ColorPrimaries; 11] = [
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_BT709,
        values: [0.64, 0.33, 0.3, 0.6, 0.15, 0.06, 0.3127, 0.329],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_BT470M,
        values: [0.67, 0.33, 0.21, 0.71, 0.14, 0.08, 0.310, 0.316],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_BT470BG,
        values: [0.64, 0.33, 0.29, 0.60, 0.15, 0.06, 0.3127, 0.3290],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_BT601,
        values: [0.630, 0.340, 0.310, 0.595, 0.155, 0.070, 0.3127, 0.3290],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_SMPTE240,
        values: [0.630, 0.340, 0.310, 0.595, 0.155, 0.070, 0.3127, 0.3290],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_GENERIC_FILM,
        values: [0.681, 0.319, 0.243, 0.692, 0.145, 0.049, 0.310, 0.316],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_BT2020,
        values: [0.708, 0.292, 0.170, 0.797, 0.131, 0.046, 0.3127, 0.3290],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_XYZ,
        values: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.3333, 0.3333],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_SMPTE431,
        values: [0.680, 0.320, 0.265, 0.690, 0.150, 0.060, 0.314, 0.351],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_SMPTE432,
        values: [0.680, 0.320, 0.265, 0.690, 0.150, 0.060, 0.3127, 0.3290],
    },
    ColorPrimaries {
        id: AVIF_COLOR_PRIMARIES_EBU3213,
        values: [0.630, 0.340, 0.295, 0.605, 0.155, 0.077, 0.3127, 0.3290],
    },
];

/// Returns the values of BT.709 for unknown primaries.
pub(crate) fn primaries_values(id: avifColorPrimaries) -> &'static Primaries {
    let known = COLOR_PRIMARIES.iter().find(|known| known.id == id);
    &known.unwrap_or(&COLOR_PRIMARIES[0]).values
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
