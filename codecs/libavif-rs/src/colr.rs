// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/colr.c.

//! The color primaries and matrix coefficients of
//! ITU-T H.273, <https://www.itu.int/rec/T-REC-H.273-201612-S>.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, missing_docs, clippy::all)]
// The constants have the digits of the standards.
#![allow(clippy::excessive_precision)]

/// YUV sample range (`avifRange`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum YuvRange {
    /// Limited/studio range (`AVIF_RANGE_LIMITED`).
    Limited,
    /// Full range (`AVIF_RANGE_FULL`).
    Full,
}

/// CICP color primaries code (`avifColorPrimaries`, ITU-T H.273).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ColorPrimaries(pub u16);

impl ColorPrimaries {
    /// Unknown / sentinel (`0`).
    pub const UNKNOWN: Self = Self(0);
    /// ITU-R BT.709 / sRGB (`1`).
    pub const BT709: Self = Self(1);
    /// sRGB alias for BT.709 (`1`).
    pub const SRGB: Self = Self(1);
    /// Unspecified (`2`).
    pub const UNSPECIFIED: Self = Self(2);
    /// ITU-R BT.470M (`4`).
    pub const BT470M: Self = Self(4);
    /// ITU-R BT.470BG (`5`).
    pub const BT470BG: Self = Self(5);
    /// ITU-R BT.601 (`6`).
    pub const BT601: Self = Self(6);
    /// SMPTE 240M (`7`).
    pub const SMPTE240: Self = Self(7);
    /// Generic film (`8`).
    pub const GENERIC_FILM: Self = Self(8);
    /// ITU-R BT.2020 / BT.2100 (`9`).
    pub const BT2020: Self = Self(9);
    /// CIE 1931 XYZ (`10`).
    pub const XYZ: Self = Self(10);
    /// SMPTE RP 431-2 (`11`).
    pub const SMPTE431: Self = Self(11);
    /// SMPTE EG 432-1 / Display P3 (`12`).
    pub const DCI_P3: Self = Self(12);
    /// EBU Tech. 3213-E (`22`).
    pub const EBU3213: Self = Self(22);
}

/// CICP transfer characteristics code (`avifTransferCharacteristics`, ITU-T H.273).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TransferCharacteristics(pub u16);

impl TransferCharacteristics {
    /// Unknown / sentinel (`0`).
    pub const UNKNOWN: Self = Self(0);
    /// ITU-R BT.709 (`1`).
    pub const BT709: Self = Self(1);
    /// Unspecified (`2`).
    pub const UNSPECIFIED: Self = Self(2);
    /// ITU-R BT.470M / gamma 2.2 (`4`).
    pub const BT470M: Self = Self(4);
    /// ITU-R BT.470BG / gamma 2.8 (`5`).
    pub const BT470BG: Self = Self(5);
    /// ITU-R BT.601 (`6`).
    pub const BT601: Self = Self(6);
    /// SMPTE 240M (`7`).
    pub const SMPTE240: Self = Self(7);
    /// Linear light (`8`).
    pub const LINEAR: Self = Self(8);
    /// Logarithmic 100:1 (`9`).
    pub const LOG100: Self = Self(9);
    /// Logarithmic 100*sqrt(10):1 (`10`).
    pub const LOG100_SQRT10: Self = Self(10);
    /// IEC 61966-2-4 (`11`).
    pub const IEC61966: Self = Self(11);
    /// ITU-R BT.1361 (`12`).
    pub const BT1361: Self = Self(12);
    /// sRGB / IEC 61966-2-1 (`13`).
    pub const SRGB: Self = Self(13);
    /// ITU-R BT.2020 10-bit (`14`).
    pub const BT2020_10BIT: Self = Self(14);
    /// ITU-R BT.2020 12-bit (`15`).
    pub const BT2020_12BIT: Self = Self(15);
    /// Perceptual Quantizer / SMPTE ST 2084 (`16`).
    pub const PQ: Self = Self(16);
    /// SMPTE ST 428 (`17`).
    pub const SMPTE428: Self = Self(17);
    /// Hybrid Log-Gamma / ARIB STD-B67 (`18`).
    pub const HLG: Self = Self(18);
}

/// CICP matrix coefficients code (`avifMatrixCoefficients`, ITU-T H.273).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MatrixCoefficients(pub u16);

impl MatrixCoefficients {
    /// Identity / RGB (`0`).
    pub const IDENTITY: Self = Self(0);
    /// ITU-R BT.709 (`1`).
    pub const BT709: Self = Self(1);
    /// Unspecified (`2`).
    pub const UNSPECIFIED: Self = Self(2);
    /// FCC (`4`).
    pub const FCC: Self = Self(4);
    /// ITU-R BT.470BG (`5`).
    pub const BT470BG: Self = Self(5);
    /// ITU-R BT.601 (`6`).
    pub const BT601: Self = Self(6);
    /// SMPTE 240M (`7`).
    pub const SMPTE240: Self = Self(7);
    /// YCgCo (`8`).
    pub const YCGCO: Self = Self(8);
    /// ITU-R BT.2020 non-constant luminance (`9`).
    pub const BT2020_NCL: Self = Self(9);
    /// ITU-R BT.2020 constant luminance (`10`).
    pub const BT2020_CL: Self = Self(10);
    /// SMPTE ST 2085 (`11`).
    pub const SMPTE2085: Self = Self(11);
    /// Chroma-derived non-constant luminance (`12`).
    pub const CHROMA_DERIVED_NCL: Self = Self(12);
    /// Chroma-derived constant luminance (`13`).
    pub const CHROMA_DERIVED_CL: Self = Self(13);
    /// ICtCp (`14`).
    pub const ICTCP: Self = Self(14);
    /// YCgCo-Re (`16`).
    pub const YCGCO_RE: Self = Self(16);
    /// YCgCo-Ro (`17`).
    pub const YCGCO_RO: Self = Self(17);
}

/// Combined CICP color properties (`colorPrimaries`, `transferCharacteristics`,
/// `matrixCoefficients`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cicp {
    /// Color primaries.
    pub color_primaries: ColorPrimaries,
    /// Transfer characteristics.
    pub transfer_characteristics: TransferCharacteristics,
    /// Matrix coefficients.
    pub matrix_coefficients: MatrixCoefficients,
}

impl Cicp {
    /// Unspecified CICP (`2 / 2 / 2`).
    pub const UNSPECIFIED: Self = Self {
        color_primaries: ColorPrimaries::UNSPECIFIED,
        transfer_characteristics: TransferCharacteristics::UNSPECIFIED,
        matrix_coefficients: MatrixCoefficients::UNSPECIFIED,
    };

    /// sRGB with BT.601 matrix (`1 / 13 / 6`), matching libavif and Ferrisma conventions.
    pub const SRGB: Self = Self {
        color_primaries: ColorPrimaries::BT709,
        transfer_characteristics: TransferCharacteristics::SRGB,
        matrix_coefficients: MatrixCoefficients::BT601,
    };

    /// Display P3 with sRGB transfer and BT.709 matrix (`12 / 13 / 1`).
    pub const DISPLAY_P3: Self = Self {
        color_primaries: ColorPrimaries::DCI_P3,
        transfer_characteristics: TransferCharacteristics::SRGB,
        matrix_coefficients: MatrixCoefficients::BT709,
    };

    /// BT.2020 PQ (`9 / 16 / 9`).
    pub const BT2020_PQ: Self = Self {
        color_primaries: ColorPrimaries::BT2020,
        transfer_characteristics: TransferCharacteristics::PQ,
        matrix_coefficients: MatrixCoefficients::BT2020_NCL,
    };
}

/// The xy chromaticities of red, green, blue and the white point.
pub(crate) type Primaries = [f32; 8];

struct PrimariesEntry {
    id: ColorPrimaries,
    values: Primaries,
}

static COLOR_PRIMARIES: [PrimariesEntry; 11] = [
    PrimariesEntry {
        id: ColorPrimaries::BT709,
        values: [0.64, 0.33, 0.3, 0.6, 0.15, 0.06, 0.3127, 0.329],
    },
    PrimariesEntry {
        id: ColorPrimaries::BT470M,
        values: [0.67, 0.33, 0.21, 0.71, 0.14, 0.08, 0.310, 0.316],
    },
    PrimariesEntry {
        id: ColorPrimaries::BT470BG,
        values: [0.64, 0.33, 0.29, 0.60, 0.15, 0.06, 0.3127, 0.3290],
    },
    PrimariesEntry {
        id: ColorPrimaries::BT601,
        values: [0.630, 0.340, 0.310, 0.595, 0.155, 0.070, 0.3127, 0.3290],
    },
    PrimariesEntry {
        id: ColorPrimaries::SMPTE240,
        values: [0.630, 0.340, 0.310, 0.595, 0.155, 0.070, 0.3127, 0.3290],
    },
    PrimariesEntry {
        id: ColorPrimaries::GENERIC_FILM,
        values: [0.681, 0.319, 0.243, 0.692, 0.145, 0.049, 0.310, 0.316],
    },
    PrimariesEntry {
        id: ColorPrimaries::BT2020,
        values: [0.708, 0.292, 0.170, 0.797, 0.131, 0.046, 0.3127, 0.3290],
    },
    PrimariesEntry {
        id: ColorPrimaries::XYZ,
        values: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.3333, 0.3333],
    },
    PrimariesEntry {
        id: ColorPrimaries::SMPTE431,
        values: [0.680, 0.320, 0.265, 0.690, 0.150, 0.060, 0.314, 0.351],
    },
    PrimariesEntry {
        id: ColorPrimaries::DCI_P3,
        values: [0.680, 0.320, 0.265, 0.690, 0.150, 0.060, 0.3127, 0.3290],
    },
    PrimariesEntry {
        id: ColorPrimaries::EBU3213,
        values: [0.630, 0.340, 0.295, 0.605, 0.155, 0.077, 0.3127, 0.3290],
    },
];

/// Returns the values of BT.709 for unknown primaries.
pub(crate) fn primaries_values(id: ColorPrimaries) -> &'static Primaries {
    let known = COLOR_PRIMARIES.iter().find(|known| known.id == id);
    &known.unwrap_or(&COLOR_PRIMARIES[0]).values
}

/// Returns Kr, Kg and Kb.
///
/// Unknown matrix coefficients get those of BT.601, the default of MIAF section
/// 7.3.6.4 for images without a color property. See
/// <https://github.com/AOMediaCodec/av1-avif/issues/77#issuecomment-676526097>.
pub(crate) fn yuv_coefficients(matrix: MatrixCoefficients, primaries: ColorPrimaries) -> [f32; 3] {
    let (kr, kb) = match matrix {
        MatrixCoefficients::CHROMA_DERIVED_NCL => return y_coefficients(primaries),
        MatrixCoefficients::BT709 => (0.2126, 0.0722),
        MatrixCoefficients::FCC => (0.30, 0.11),
        MatrixCoefficients::SMPTE240 => (0.212, 0.087),
        MatrixCoefficients::BT2020_NCL => (0.2627, 0.0593),
        // BT470BG and BT601 too. The caller handles or refuses the matrices that
        // Kr and Kb cannot represent.
        _ => (0.299, 0.114),
    };
    [kr, 1.0 - kr - kb, kb]
}

/// Computes Kr, Kg and Kb from the primaries, with the equations 32 to 37 of
/// ITU-T H.273.
pub(crate) fn y_coefficients(primaries: ColorPrimaries) -> [f32; 3] {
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
