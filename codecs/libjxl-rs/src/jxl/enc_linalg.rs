// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Linear algebra utilities from lib/jxl/enc_linalg.{h,cc}: `ConvertToDiagonal`
//! for 2x2 symmetric matrices.

use super::base::float::mul_add_f64;

pub type Vector2 = [f64; 2];
pub type Matrix2x2 = [[f64; 2]; 2];

/// Computes `U` and `diag` such that `U` is orthogonal and
/// `U^T * A * U = diag(diag[0], diag[1])`, for symmetric 2x2 matrix `A`.
pub fn convert_to_diagonal(a: &Matrix2x2, diag: &mut Vector2, u: &mut Matrix2x2) {
    debug_assert!((a[0][1] - a[1][0]).abs() < 1e-15);

    let b = -(a[0][0] + a[1][1]);
    let c = mul_add_f64(a[0][0], a[1][1], -(a[0][1] * a[0][1]));
    let d = mul_add_f64(b, b, -(4.0 * c));

    if a[0][1].abs() < 1e-10 || d < 0.0 {
        diag[0] = a[0][0];
        diag[1] = a[1][1];
        u[0][0] = 1.0;
        u[1][1] = 1.0;
        u[0][1] = 0.0;
        u[1][0] = 0.0;
        return;
    }

    let sqd = d.sqrt();
    let l1 = (-b - sqd) * 0.5;
    let l2 = (-b + sqd) * 0.5;

    let mut v1 = [a[0][0] - l1, a[1][0]];
    let v1n = 1.0 / v1[0].hypot(v1[1]);
    v1[0] *= v1n;
    v1[1] *= v1n;

    diag[0] = l1;
    diag[1] = l2;

    u[0][0] = v1[1];
    u[0][1] = -v1[0];
    u[1][0] = v1[0];
    u[1][1] = v1[1];
}
