// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Photon noise simulation from lib/jxl/enc_photon_noise.{h,cc}.

use super::base::float::{clamp_f32, max_f32, mul_add_f32};
use super::cms::opsin_params::OPSIN_ABSORBANCE_BIAS;
use super::noise::{NOISE_LUT_MAX, NUM_NOISE_POINTS, NoiseParams};

const PHOTONS_PER_LX_S_PER_UM2: f32 = 11260.0;
const EFFECTIVE_QUANTUM_EFFICIENCY: f32 = 0.20;
const PHOTO_RESPONSE_NON_UNIFORMITY: f32 = 0.005;
const INPUT_REFERRED_READ_NOISE: f32 = 3.0;
const SENSOR_AREA_UM2: f32 = 36000.0 * 24000.0;

#[inline]
fn square(x: f32) -> f32 {
    x * x
}

#[inline]
fn cube(x: f32) -> f32 {
    x * x * x
}

/// `SimulatePhotonNoise` from `lib/jxl/enc_photon_noise.cc`.
pub fn simulate_photon_noise(xsize: usize, ysize: usize, iso: f32) -> NoiseParams {
    let opsin_absorbance_bias_cbrt = OPSIN_ABSORBANCE_BIAS[1].cbrt();
    let h_18 = 10.0f32 / iso;
    let pixel_area_um2 = SENSOR_AREA_UM2 / (xsize * ysize) as f32;
    let electrons_per_pixel_18 =
        EFFECTIVE_QUANTUM_EFFICIENCY * PHOTONS_PER_LX_S_PER_UM2 * h_18 * pixel_area_um2;

    let mut params = NoiseParams::default();
    let norm_denom = 0.22f32
        * (square(1.0f32 / 128.0) + square(1.0f32 / 128.0) + square(2.0f32 * 127.0 / 128.0)).sqrt()
        * 1.13f32;

    for (i, slot) in params.lut.iter_mut().enumerate() {
        let scaled_index = i as f32 / (NUM_NOISE_POINTS as f32 - 2.0f32);
        let y = 2.0f32 * scaled_index;
        let linear = max_f32(
            0.0f32,
            cube(y + opsin_absorbance_bias_cbrt) - OPSIN_ABSORBANCE_BIAS[1],
        );
        let electrons_per_pixel = electrons_per_pixel_18 * (linear / 0.18f32);
        let prnu = PHOTO_RESPONSE_NON_UNIFORMITY * electrons_per_pixel;
        let noise = mul_add_f32(
            prnu,
            prnu,
            square(INPUT_REFERRED_READ_NOISE) + electrons_per_pixel,
        )
        .sqrt();
        let linear_noise = noise * (0.18f32 / electrons_per_pixel_18);
        let opsin_derivative = (1.0f32 / 3.0) / square((linear + OPSIN_ABSORBANCE_BIAS[1]).cbrt());
        let opsin_noise = linear_noise * opsin_derivative;

        *slot = clamp_f32(opsin_noise / norm_denom, 0.0f32, NOISE_LUT_MAX);
    }

    params
}
