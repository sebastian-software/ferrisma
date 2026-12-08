//! Reference SDR color arithmetic for the future color-transform graph node.
//!
//! This module is deliberately **not** an eager frame or a public transform
//! API. It operates on one RGB triple at a time, preserving out-of-gamut
//! linear values and leaving rendering intent, clipping, ICC and HDR to future
//! explicit stages.
//!
//! The exact D65 matrices are the rational reference coefficients from
//! W3C CSS Color 4 §19 (sRGB / Display P3 -> XYZ D65 and back):
//! <https://www.w3.org/TR/css-color-4/#color-conversion-code>
//! Both color spaces use the sRGB transfer function, but *not* the same
//! primaries. No chromatic adaptation is needed because both use D65.

use crate::color::ColorEncoding;
use crate::error::Error;

/// The finite reference output is linear-light sRGB, not sRGB-coded samples.
/// Components can legitimately be negative or greater than one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LinearSrgb {
    pub rgb: [f64; 3],
}

/// RGB has already been decoded to linear sRGB and premultiplied by opacity.
/// This representation can later be bilinearly filtered without transparent
/// neighbor colors bleeding into the visible result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PremultipliedLinearSrgb {
    pub rgb: [f64; 3],
    pub alpha: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SdrSource {
    Srgb,
    DisplayP3,
    /// Already linear light with sRGB primaries (CICP transfer 8).
    LinearSrgb,
}

/// Fail closed unless the *rendered sample profile*, with no conflicting ICC,
/// is specifically full-range RGB sRGB or Display P3 with sRGB transfer.
fn source_from_color(color: &ColorEncoding) -> Result<SdrSource, Error> {
    match color {
        ColorEncoding::Cicp([1, 13, 0, 1]) => Ok(SdrSource::Srgb),
        ColorEncoding::Cicp([12, 13, 0, 1]) => Ok(SdrSource::DisplayP3),
        ColorEncoding::Cicp([1, 8, 0, 1]) => Ok(SdrSource::LinearSrgb),
        _ => Err(Error::UnsupportedColorEncoding),
    }
}

/// Extended sRGB electro-optical transfer function. Preserve the sign of
/// extended-range encoded samples rather than clipping them to [0, 1].
pub(crate) fn decode_srgb(encoded: f64) -> f64 {
    let magnitude = encoded.abs();
    if magnitude <= 0.040_45 {
        encoded / 12.92
    } else {
        encoded.signum() * ((magnitude + 0.055) / 1.055).powf(2.4)
    }
}

/// Matrix-vector multiplication with no quantization, clipping or allocation.
fn transform(matrix: [[f64; 3]; 3], rgb: [f64; 3]) -> [f64; 3] {
    matrix.map(|row| row[0].mul_add(rgb[0], row[1].mul_add(rgb[1], row[2] * rgb[2])))
}

/// The W3C CSS Color 4 Display P3 (D65) to CIE XYZ D65 reference matrix.
const P3_TO_XYZ_D65: [[f64; 3]; 3] = [
    [
        608_311.0 / 1_250_200.0,
        189_793.0 / 714_400.0,
        198_249.0 / 1_000_160.0,
    ],
    [
        35_783.0 / 156_275.0,
        247_089.0 / 357_200.0,
        198_249.0 / 2_500_400.0,
    ],
    [0.0, 32_229.0 / 714_400.0, 5_220_557.0 / 5_000_800.0],
];

/// The W3C CSS Color 4 CIE XYZ D65 to linear sRGB reference matrix.
const XYZ_D65_TO_SRGB: [[f64; 3]; 3] = [
    [12_831.0 / 3959.0, -329.0 / 214.0, -1974.0 / 3959.0],
    [
        -851_781.0 / 878_810.0,
        1_648_619.0 / 878_810.0,
        36_519.0 / 878_810.0,
    ],
    [705.0 / 12_673.0, -2585.0 / 12_673.0, 705.0 / 667.0],
];

/// Linear Display P3 to linear sRGB as one matrix (`XYZ_D65_TO_SRGB` times
/// `P3_TO_XYZ_D65`), for table-driven fast paths. The reference path keeps
/// the two-step product.
pub(crate) fn p3_to_srgb_matrix() -> [[f64; 3]; 3] {
    let mut folded = [[0.0; 3]; 3];
    for (out, row) in folded.iter_mut().enumerate() {
        for (input, cell) in row.iter_mut().enumerate() {
            for (k, xyz_row) in P3_TO_XYZ_D65.iter().enumerate() {
                *cell += XYZ_D65_TO_SRGB[out][k] * xyz_row[input];
            }
        }
    }
    folded
}

/// Convert CIE XYZ (D65) to linear-light sRGB using the W3C CSS Color 4
/// rational reference matrix.
pub(crate) fn xyz_d65_to_srgb_linear(xyz: [f64; 3]) -> [f64; 3] {
    transform(XYZ_D65_TO_SRGB, xyz)
}

/// Convert linear-light Display P3 to linear-light sRGB using the exact
/// two-step reference path (`P3_TO_XYZ_D65`, then `XYZ_D65_TO_SRGB`).
pub(crate) fn display_p3_linear_to_srgb_linear(linear_p3: [f64; 3]) -> [f64; 3] {
    let xyz = transform(P3_TO_XYZ_D65, linear_p3);
    xyz_d65_to_srgb_linear(xyz)
}

/// Decode a *trusted* SDR color signal into unclipped, linear-light sRGB.
/// Input is a floating-point encoded color triple, not inherently u8/RGBA.
/// The result is a tiny reference value, not a materialized image surface.
pub(crate) fn decode_to_linear_srgb(
    color: &ColorEncoding,
    encoded_rgb: [f64; 3],
) -> Result<LinearSrgb, Error> {
    let source = source_from_color(color)?;
    if encoded_rgb.iter().any(|sample| !sample.is_finite()) {
        return Err(Error::NonFinitePixelSample);
    }
    let rgb = match source {
        SdrSource::Srgb => encoded_rgb.map(decode_srgb),
        SdrSource::DisplayP3 => display_p3_linear_to_srgb_linear(encoded_rgb.map(decode_srgb)),
        SdrSource::LinearSrgb => encoded_rgb,
    };
    if rgb.iter().any(|sample| !sample.is_finite()) {
        return Err(Error::NonFinitePixelSample);
    }
    Ok(LinearSrgb { rgb })
}

/// Convert explicitly straight alpha to **linear-light premultiplied sRGB**
/// after the color transformation, never in gamma-coded RGB. This is a small
/// scalar reference for a future region kernel, not an output encoder.
pub(crate) fn decode_straight_to_premultiplied_linear_srgb(
    color: &ColorEncoding,
    encoded_rgb: [f64; 3],
    alpha: f64,
) -> Result<PremultipliedLinearSrgb, Error> {
    if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
        return Err(Error::InvalidAlphaValue);
    }
    let linear = decode_to_linear_srgb(color, encoded_rgb)?;
    Ok(PremultipliedLinearSrgb {
        rgb: linear.rgb.map(|sample| sample * alpha),
        alpha,
    })
}

/// The final *explicit* SDR output gamut-mapping and transfer boundary.
/// Intermediate working values may lie outside [0, 1], but AVIF sRGB8 cannot.
pub(crate) fn encode_linear_srgb8(linear: f64) -> Result<u8, Error> {
    // The same arithmetic as every other depth: `encode * 255`, rounded.
    let code = encode_linear_srgb(linear, 255)?;
    Ok(u8::try_from(code).unwrap_or(u8::MAX))
}

/// The final sRGB transfer boundary at any output depth (ADR-0021,
/// amendment of 2026-11-15): clamp linear light to `[0, 1]`, apply the sRGB
/// OETF, scale by the depth's largest code `max` (`2^depth - 1`) and round
/// half away from zero. At `max = 255` this is the sRGB8 encoder above, bit
/// for bit; there is no dithering at any depth.
pub(crate) fn encode_linear_srgb(linear: f64, max: u16) -> Result<u16, Error> {
    if !linear.is_finite() {
        return Err(Error::NonFinitePixelSample);
    }
    let linear = linear.clamp(0.0, 1.0);
    let encoded = if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Ok((encoded * f64::from(max)).round() as u16)
}
