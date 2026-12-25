// Copyright 2023 Google LLC
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/colrconvert.c.

//! Matrices that convert linear RGB between color primaries.
//!
//! The order of the operations is that of the C source: it decides the last bits
//! of the result.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use core::array::from_fn;

use crate::colr::primaries_values;
use crate::types::avifColorPrimaries;

pub(crate) type Vec3 = [f64; 3];
/// A matrix in row-major order.
pub(crate) type Mat3 = [Vec3; 3];

const EPSILON: f64 = 1e-12;

/// The Bradford chromatic adaptation matrix, from
/// <https://www.researchgate.net/publication/253799640_A_uniform_colour_space_based_upon_CIECAM97s>.
const BRADFORD: Mat3 = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
];
/// The LMS values of the D50 white point.
const LMS_D50: Vec3 = [0.996284, 1.02043, 0.818644];

fn xy_to_xyz(x: f32, y: f32) -> Option<Vec3> {
    if f64::from(y.abs()) < EPSILON {
        return None;
    }
    let factor = 1.0 / f64::from(y);
    Some([f64::from(x) * factor, 1.0, f64::from(1.0 - x - y) * factor])
}

/// Returns `None` if the matrix seems to be singular.
fn inverse(m: &Mat3) -> Option<Mat3> {
    let det = m[0][0] * (m[1][1] * m[2][2] - m[2][1] * m[1][2])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    if det.abs() < EPSILON {
        return None;
    }
    let det = 1.0 / det;
    Some([
        [
            (m[1][1] * m[2][2] - m[2][1] * m[1][2]) * det,
            (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * det,
            (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * det,
        ],
        [
            (m[1][2] * m[2][0] - m[1][0] * m[2][2]) * det,
            (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * det,
            (m[1][0] * m[0][2] - m[0][0] * m[1][2]) * det,
        ],
        [
            (m[1][0] * m[2][1] - m[2][0] * m[1][1]) * det,
            (m[2][0] * m[0][1] - m[0][0] * m[2][1]) * det,
            (m[0][0] * m[1][1] - m[1][0] * m[0][1]) * det,
        ],
    ])
}

/// Returns `a * b`.
fn multiply(a: &Mat3, b: &Mat3) -> Mat3 {
    a.map(|row| from_fn(|j| row[0] * b[0][j] + row[1] * b[1][j] + row[2] * b[2][j]))
}

fn diagonal(d: Vec3) -> Mat3 {
    [[d[0], 0.0, 0.0], [0.0, d[1], 0.0], [0.0, 0.0, d[2]]]
}

/// Returns `m * v`.
fn transform(m: &Mat3, v: Vec3) -> Vec3 {
    m.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
}

pub(crate) fn rgb_to_xyz_d50_matrix(primaries: avifColorPrimaries) -> Option<Mat3> {
    let &[rx, ry, gx, gy, bx, by, wx, wy] = primaries_values(primaries);
    let white_point = xy_to_xyz(wx, wy)?;
    let [rx, ry, gx, gy, bx, by] = [rx, ry, gx, gy, bx, by].map(f64::from);
    let rgb_primaries = [
        [rx, gx, bx],
        [ry, gy, by],
        [1.0 - rx - ry, 1.0 - gx - gy, 1.0 - bx - by],
    ];
    let rgb_coefficients = transform(&inverse(&rgb_primaries)?, white_point);
    let rgb_to_xyz = multiply(&rgb_primaries, &diagonal(rgb_coefficients));

    // ICC stores the XYZ values of the primaries under the D50 white point of the
    // profile connection space. Adapt with the linear Bradford transform from
    // https://onlinelibrary.wiley.com/doi/pdf/10.1002/9781119021780.app3
    let mut lms = transform(&BRADFORD, white_point);
    for (value, d50) in lms.iter_mut().zip(LMS_D50) {
        if value.abs() < EPSILON {
            return None;
        }
        *value = d50 / *value;
    }
    let adaptation = multiply(&inverse(&BRADFORD)?, &multiply(&diagonal(lms), &BRADFORD));
    Some(multiply(&adaptation, &rgb_to_xyz))
}

pub(crate) fn xyz_d50_to_rgb_matrix(primaries: avifColorPrimaries) -> Option<Mat3> {
    inverse(&rgb_to_xyz_d50_matrix(primaries)?)
}

/// Equal primaries are no special case, so that a test can check that the result
/// is the identity matrix.
pub(crate) fn rgb_to_rgb_matrix(src: avifColorPrimaries, dst: avifColorPrimaries) -> Option<Mat3> {
    let src_to_xyz = rgb_to_xyz_d50_matrix(src)?;
    let xyz_to_dst = xyz_d50_to_rgb_matrix(dst)?;
    Some(multiply(&xyz_to_dst, &src_to_xyz))
}

/// Converts the first three channels of a linear pixel to another color space.
///
/// This works for gamma-encoded RGB as well, but linear gives better results. The
/// result is not clamped: linear values above 1.0 are valid for HDR transfer
/// curves, and the gamma compression clamps them.
pub(crate) fn convert_linear_rgb<const N: usize>(pixel: &mut [f32; N], matrix: &Mat3) {
    const { assert!(N >= 3) };
    let rgb = transform(matrix, from_fn(|c| f64::from(pixel[c])));
    for (value, converted) in pixel.iter_mut().zip(rgb) {
        *value = converted as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{AVIF_COLOR_PRIMARIES_BT2020, AVIF_COLOR_PRIMARIES_SRGB};

    #[test]
    fn equal_primaries_give_the_identity() {
        for primaries in [AVIF_COLOR_PRIMARIES_SRGB, AVIF_COLOR_PRIMARIES_BT2020] {
            let matrix = rgb_to_rgb_matrix(primaries, primaries).unwrap();
            for (value, expected) in matrix
                .iter()
                .flatten()
                .zip(diagonal([1.0; 3]).iter().flatten())
            {
                assert!((value - expected).abs() < 1e-9, "{matrix:?}");
            }
        }
    }

    #[test]
    fn a_singular_matrix_has_no_inverse() {
        assert!(inverse(&[[1.0, 2.0, 3.0]; 3]).is_none());
    }
}
