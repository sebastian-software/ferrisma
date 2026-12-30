/*
 * Copyright (c) 2022, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/mathutils.h: the functions and tables that more than one module uses.

#![forbid(unsafe_code)]

pub(crate) const TINY_NEAR_ZERO: f64 = 1.0E-16f64;

/// Solves `A * x = b` via Gaussian elimination with partial pivoting, preserving
/// upstream libaom's exact pivot-comparison and floating-point operation order.
/// Returns `1` on success and `0` if a pivot is smaller than [`TINY_NEAR_ZERO`].
#[inline]
pub(crate) fn linsolve(
    n: usize,
    a: &mut [f64],
    stride: usize,
    b: &mut [f64],
    x: &mut [f64],
) -> i32 {
    if n == 0 {
        return 1;
    }
    for k in 0..n - 1 {
        // Bring the largest pivot into row `k` via adjacent swaps, matching
        // upstream's exact tie-breaking and swap order.
        for i in (k + 1..n).rev() {
            if a[(i - 1) * stride + k].abs() < a[i * stride + k].abs() {
                for j in 0..n {
                    a.swap(i * stride + j, (i - 1) * stride + j);
                }
                b.swap(i, i - 1);
            }
        }
        // Forward elimination.
        for i in k..n - 1 {
            let pivot = a[k * stride + k];
            if pivot.abs() < TINY_NEAR_ZERO {
                return 0;
            }
            let c = a[(i + 1) * stride + k] / pivot;
            for j in 0..n {
                let val = a[k * stride + j];
                a[(i + 1) * stride + j] -= c * val;
            }
            b[i + 1] -= c * b[k];
        }
    }
    // Back substitution.
    for i in (0..n).rev() {
        let diag = a[i * stride + i];
        if diag.abs() < TINY_NEAR_ZERO {
            return 0;
        }
        let mut c = 0.0f64;
        for j in i + 1..n {
            c += a[i * stride + j] * x[j];
        }
        x[i] = (b[i] - c) / diag;
    }
    1
}

#[inline]
pub(crate) fn approx_exp(y: f32) -> f32 {
    // (1 << 23) / ln(2)
    const A: f32 = (1 << 23) as f32 / 0.69314718056f32;
    // Offset for the exponent according to the IEEE floating point standard.
    const B: i32 = 127;
    // Magic number that controls the accuracy of the approximation.
    const C: i32 = 60801;
    f32::from_bits(((y * A) as i32 + ((B << 23) - C)) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linsolve_solves_pivoted_and_singular_systems() {
        // 3x3 system requiring row swaps (zero in A[0,0]), solution x = (1, 2, 1):
        //   0*x + 2*y + 1*z =  5
        //   1*x - 2*y - 3*z = -6
        //  -1*x + 1*y + 2*z =  3
        let mut a = [0.0, 2.0, 1.0, 1.0, -2.0, -3.0, -1.0, 1.0, 2.0];
        let mut b = [5.0, -6.0, 3.0];
        let mut x = [0.0; 3];
        assert_eq!(linsolve(3, &mut a, 3, &mut b, &mut x), 1);
        assert!((x[0] - 1.0).abs() < 1e-12);
        assert!((x[1] - 2.0).abs() < 1e-12);
        assert!((x[2] - 1.0).abs() < 1e-12);

        // Singular system must return 0.
        let mut singular = [1.0, 2.0, 2.0, 4.0];
        let mut sb = [3.0, 6.0];
        let mut sx = [0.0; 2];
        assert_eq!(linsolve(2, &mut singular, 2, &mut sb, &mut sx), 0);

        // Empty system succeeds trivially.
        assert_eq!(linsolve(0, &mut [], 0, &mut [], &mut []), 1);
    }
}
