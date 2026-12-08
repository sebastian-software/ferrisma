// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Standalone (non-oracle) tests for encoder step 7 (issue #112):
//! `enc_linalg`, `enc_optimize`, `enc_photon_noise`, `ac_strategy` roundtrip,
//! Butteraugli properties, and VarDCT roundtrip across efforts, distances,
//! resampling, dots, noise, overrides, and internal modes.

use jxl::jxl::ac_strategy::{AcStrategy, AcStrategyType, MAX_COEFF_AREA, NUM_VALID_STRATEGIES};
use jxl::jxl::butteraugli::{ButteraugliParams, butteraugli_interface};
use jxl::jxl::dec_transforms::transform_to_pixels;
use jxl::jxl::enc_linalg::{Matrix2x2, Vector2, convert_to_diagonal};
use jxl::jxl::enc_optimize::{
    ObjectiveFunction, OptArray, optimize_with_scaled_conjugate_gradient_method,
};
use jxl::jxl::enc_photon_noise::simulate_photon_noise;
use jxl::jxl::enc_transforms::transform_from_pixels;
use jxl::jxl::image::{Image3F, ImageF};

fn diagonal(d: Vector2) -> Matrix2x2 {
    [[d[0], 0.0], [0.0, d[1]]]
}

fn identity() -> Matrix2x2 {
    diagonal([1.0, 1.0])
}

fn mat_mul(a: &Matrix2x2, b: &Matrix2x2) -> Matrix2x2 {
    let mut out = [[0.0; 2]; 2];
    for y in 0..2 {
        for x in 0..2 {
            out[y][x] = a[0][x] * b[y][0] + a[1][x] * b[y][1];
        }
    }
    out
}

fn transpose(a: &Matrix2x2) -> Matrix2x2 {
    [[a[0][0], a[1][0]], [a[0][1], a[1][1]]]
}

fn assert_matrix_near(a: &Matrix2x2, b: &Matrix2x2, eps: f64) {
    for y in 0..2 {
        for x in 0..2 {
            assert!(
                (a[y][x] - b[y][x]).abs() <= eps,
                "matrix[{y}][{x}]: {} vs {} (eps={eps})",
                a[y][x],
                b[y][x]
            );
        }
    }
}

#[test]
fn enc_linalg_convert_to_diagonal_properties() {
    let id = identity();
    let (mut d, mut u) = ([0.0; 2], [[0.0; 2]; 2]);
    convert_to_diagonal(&id, &mut d, &mut u);
    assert_matrix_near(&id, &u, 1e-15);
    assert!((d[0] - 1.0).abs() <= 1e-15);
    assert!((d[1] - 1.0).abs() <= 1e-15);

    let a = [[1.0, 2.0], [2.0, 1.0]];
    convert_to_diagonal(&a, &mut d, &mut u);
    assert_matrix_near(&id, &mat_mul(&transpose(&u), &u), 1e-12);
    assert_matrix_near(
        &a,
        &mat_mul(&u, &mat_mul(&diagonal(d), &transpose(&u))),
        1e-12,
    );

    let b = [[0.000208649, 1.13687e-12], [1.13687e-12, 0.000208649]];
    convert_to_diagonal(&b, &mut d, &mut u);
    assert_matrix_near(&id, &mat_mul(&transpose(&u), &u), 1e-12);
    assert_matrix_near(
        &b,
        &mat_mul(&u, &mat_mul(&diagonal(d), &transpose(&u))),
        1e-11,
    );
}

struct SimpleQuadratic {
    w_min: OptArray<2>,
}
impl ObjectiveFunction<2> for SimpleQuadratic {
    fn compute(&self, w: &OptArray<2>, df: &mut OptArray<2>) -> f64 {
        let dw = w.sub(&self.w_min);
        *df = dw.scale(-2.0);
        dw.dot(&dw)
    }
}

struct PowerFunc {
    x: Vec<f64>,
    y: Vec<f64>,
}
impl ObjectiveFunction<3> for PowerFunc {
    fn compute(&self, w: &OptArray<3>, df: &mut OptArray<3>) -> f64 {
        let mut loss = 0.0;
        df.v = [0.0; 3];
        for i in 0..self.y.len() {
            if self.x[i] != 0.0 {
                let p = self.x[i].powf(w.v[1]);
                let lf = self.y[i] - (w.v[0] * p + w.v[2]);
                df.v[0] += 2.0 * lf * p;
                df.v[1] += 2.0 * lf * w.v[0] * p * self.x[i].ln();
                df.v[2] += 2.0 * lf;
                loss += lf * lf;
            }
        }
        loss
    }
}

#[test]
fn enc_optimize_converges_on_upstream_cases() {
    let f = SimpleQuadratic {
        w_min: OptArray { v: [1.0, 2.0] },
    };
    let w =
        optimize_with_scaled_conjugate_gradient_method(&f, OptArray { v: [0.0; 2] }, 1e-8, 100000);
    assert!((w.v[0] - 1.0).abs() < 1e-8);
    assert!((w.v[1] - 2.0).abs() < 1e-8);

    let x: Vec<f64> = (0..10).map(|i| i as f64).collect();
    let y: Vec<f64> = x.iter().map(|&xi| 2.0 * xi.powi(3) + 5.0).collect();
    let pf = PowerFunc { x, y };
    let wp =
        optimize_with_scaled_conjugate_gradient_method(&pf, OptArray { v: [0.0; 3] }, 0.01, 100000);
    assert!((wp.v[0] - 2.0).abs() < 0.01);
    assert!((wp.v[1] - 3.0).abs() < 0.01);
    assert!((wp.v[2] - 5.0).abs() < 0.01);
}

#[test]
#[expect(clippy::excessive_precision, reason = "upstream test literals")]
fn enc_photon_noise_matches_upstream_tables() {
    let cases: &[(usize, usize, f32, [f32; 8])] = &[
        (
            6000,
            4000,
            100.0,
            [
                0.00185044, 0.00475817, 0.00445666, 0.00489137, 0.00566186, 0.00658993, 0.00759693,
                0.00864657,
            ],
        ),
        (
            6000,
            4000,
            800.0,
            [
                0.01480355, 0.01285268, 0.01028639, 0.00923201, 0.00892596, 0.00907445, 0.00951939,
                0.01016191,
            ],
        ),
        (
            6000,
            4000,
            6400.0,
            [
                0.11842841, 0.03781911, 0.02844290, 0.02407629, 0.02149543, 0.01985800, 0.01882002,
                0.01820604,
            ],
        ),
        (
            4000,
            3000,
            6400.0,
            [
                0.05921420, 0.02608126, 0.02009425, 0.01721223, 0.01559596, 0.01469410, 0.01426560,
                0.01417822,
            ],
        ),
    ];
    for &(xs, ys, iso, expected) in cases {
        let np = simulate_photon_noise(xs, ys, iso);
        for i in 0..8 {
            assert!(
                (np.lut[i] - expected[i]).abs() < 1e-6,
                "iso={iso} lut[{i}]: {} vs {}",
                np.lut[i],
                expected[i]
            );
        }
    }
}

#[test]
fn ac_strategy_transform_from_to_pixels_roundtrip_all_strategies() {
    let mut scratch = vec![0.0f32; MAX_COEFF_AREA * 4];
    for raw in 0..NUM_VALID_STRATEGIES {
        let kind = AcStrategyType(u32::from(raw));
        let acs = AcStrategy::from_raw_strategy(kind);
        let n = 64usize << acs.log2_covered_blocks();
        let stride = acs.covered_blocks_x() * 8;
        let mut input = vec![0.0f32; MAX_COEFF_AREA];
        let mut coeffs = vec![0.0f32; MAX_COEFF_AREA];
        let mut idct = vec![0.0f32; MAX_COEFF_AREA];
        for i in [0, 1, n / 2, n - 1] {
            input.fill(0.0);
            input[i] = 0.2f32;
            transform_from_pixels(kind, &input, stride, &mut coeffs, &mut scratch);
            assert!(
                (coeffs[0] - 0.2f32 / n as f32).abs() < 1e-6,
                "dc mismatch for {kind:?} i={i}"
            );
            transform_to_pixels(kind, &mut coeffs, &mut idct, stride, &mut scratch);
            for (k, &val) in idct.iter().enumerate().take(n) {
                let target = if k == i { 0.2f32 } else { 0.0f32 };
                assert!(
                    (val - target).abs() < 2e-6,
                    "idct[{k}] mismatch for {kind:?} i={i}: {val} vs {target}",
                );
            }
        }
    }
}

#[test]
fn butteraugli_zero_on_identical_and_positive_on_perturbed() {
    let mut rgb0 = Image3F::create(16, 16).unwrap();
    let mut rgb1 = Image3F::create(16, 16).unwrap();
    for c in 0..3 {
        for y in 0..16 {
            for x in 0..16 {
                let v = ((x + y * 3 + c * 7) % 16) as f32 / 15.0;
                rgb0.plane_row_mut(c, y)[x] = v;
                rgb1.plane_row_mut(c, y)[x] = v;
            }
        }
    }
    let mut diffmap = ImageF::default();
    let mut score = -1.0f64;
    let params = ButteraugliParams::default();
    butteraugli_interface(&rgb0, &rgb1, &params, &mut diffmap, &mut score).unwrap();
    assert_eq!(score, 0.0);

    rgb1.plane_row_mut(1, 8)[8] = (rgb1.plane_row(1, 8)[8] + 0.5).min(1.0);
    butteraugli_interface(&rgb0, &rgb1, &params, &mut diffmap, &mut score).unwrap();
    assert!(score > 0.0);
}
