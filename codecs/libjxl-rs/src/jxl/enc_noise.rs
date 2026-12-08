// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Noise parameter estimation and encoding from lib/jxl/enc_noise.{h,cc}:
//! `GetNoiseParameter` and `EncodeNoise`.

use super::base::float::{clamp_f32, mul_add_f32, mul_add_f64};
use super::base::libcpp_sort;
use super::base::status::{Status, StatusCode};
use super::enc_aux_out::{AuxOut, LayerType};
use super::enc_bit_writer::BitWriter;
use super::enc_optimize::{
    ObjectiveFunction, OptArray, optimize_with_scaled_conjugate_gradient_method,
};
use super::image::Image3F;
use super::noise::{
    NOISE_LUT_MAX, NOISE_PRECISION, NUM_NOISE_POINTS, NoiseLevel, NoiseParams, index_and_frac,
};

type OptimizeArray = OptArray<NUM_NOISE_POINTS>;

fn get_score_sums_of_absolute_differences(
    opsin: &Image3F,
    x: usize,
    y: usize,
    block_size: usize,
) -> f32 {
    let small_bl_size_x = 3usize;
    let small_bl_size_y = 4usize;
    let num_sad = (block_size - small_bl_size_x) * (block_size - small_bl_size_y);
    let offset = 2usize;

    let mut sad = vec![0.0f32; num_sad];
    let mut counter = 0usize;
    for y_bl in 0..(block_size - small_bl_size_y) {
        for x_bl in 0..(block_size - small_bl_size_x) {
            let mut sad_sum = 0.0f32;
            for cy in 0..small_bl_size_y {
                for cx in 0..small_bl_size_x {
                    let wnd = 0.5f32
                        * (opsin.plane_row(1, y + y_bl + cy)[x + x_bl + cx]
                            + opsin.plane_row(0, y + y_bl + cy)[x + x_bl + cx]);
                    let center = 0.5f32
                        * (opsin.plane_row(1, y + offset + cy)[x + offset + cx]
                            + opsin.plane_row(0, y + offset + cy)[x + offset + cx]);
                    sad_sum += (center - wnd).abs();
                }
            }
            sad[counter] = sad_sum;
            counter += 1;
        }
    }
    let samples = num_sad / 2;
    libcpp_sort::sort_by(&mut sad, |a, b| a < b);
    let mut total_sad_sum = 0.0f32;
    for &v in &sad[..samples] {
        total_sad_sum += v;
    }
    total_sad_sum / samples as f32
}

struct NoiseHistogram {
    bins: [u32; Self::BINS],
}

impl NoiseHistogram {
    const BINS: usize = 256;

    fn new() -> Self {
        Self {
            bins: [0; Self::BINS],
        }
    }

    fn index(x: f32) -> usize {
        (x as i32).clamp(0, Self::BINS as i32 - 1) as usize
    }

    fn increment(&mut self, x: f32) {
        self.bins[Self::index(x)] += 1;
    }

    fn mode(&self) -> usize {
        let mut max_idx = 0usize;
        for i in 0..Self::BINS {
            if self.bins[i] > self.bins[max_idx] {
                max_idx = i;
            }
        }
        max_idx
    }
}

fn get_sad_scores_for_patches(
    opsin: &Image3F,
    block_s: usize,
    num_bin: usize,
    sad_histogram: &mut NoiseHistogram,
) -> Vec<f32> {
    let mut sad_scores = vec![0.0f32; (opsin.ysize() / block_s) * (opsin.xsize() / block_s)];
    let mut block_index = 0usize;
    let mut y = 0usize;
    while y + block_s <= opsin.ysize() {
        let mut x = 0usize;
        while x + block_s <= opsin.xsize() {
            let sad_sc = get_score_sums_of_absolute_differences(opsin, x, y, block_s);
            sad_scores[block_index] = sad_sc;
            block_index += 1;
            sad_histogram.increment(sad_sc * num_bin as f32);
            x += block_s;
        }
        y += block_s;
    }
    sad_scores
}

fn get_sad_threshold(histogram: &NoiseHistogram) -> f32 {
    histogram.mode() as f32 / NoiseHistogram::BINS as f32
}

struct LossFunction {
    nl: Vec<NoiseLevel>,
}

impl LossFunction {
    fn compute_with_reg(
        &self,
        w: &OptimizeArray,
        df: &mut OptimizeArray,
        skip_regularization: bool,
    ) -> f64 {
        const REG: f64 = 0.005;
        const ASYM: f64 = 1.1;
        let mut loss_function = 0.0f64;
        df.v = [0.0; NUM_NOISE_POINTS];
        for &ind in &self.nl {
            let pos = index_and_frac(ind.intensity);
            let p0 = pos.0 as usize;
            let frac = pos.1;
            let one_minus_frac = f64::from(1.0f32 - frac);
            let frac_d = f64::from(frac);
            let low = w.v[p0];
            let hi = w.v[p0 + 1];
            let val = mul_add_f64(low, one_minus_frac, hi * frac_d);
            let dist = val - f64::from(ind.noise_level);
            if dist > 0.0 {
                loss_function = mul_add_f64(ASYM * dist, dist, loss_function);
                df.v[p0] = mul_add_f64(-(ASYM * one_minus_frac), dist, df.v[p0]);
                df.v[p0 + 1] = mul_add_f64(-(ASYM * frac_d), dist, df.v[p0 + 1]);
            } else {
                loss_function = mul_add_f64(dist, dist, loss_function);
                df.v[p0] = mul_add_f64(-one_minus_frac, dist, df.v[p0]);
                df.v[p0 + 1] = mul_add_f64(-frac_d, dist, df.v[p0 + 1]);
            }
        }
        if skip_regularization {
            return loss_function;
        }
        let n_d = self.nl.len() as f64;
        for i in 0..(NUM_NOISE_POINTS - 1) {
            let diff = w.v[i] - w.v[i + 1];
            loss_function = mul_add_f64(REG * n_d * diff, diff, loss_function);
            df.v[i] = mul_add_f64(-(REG * diff), n_d, df.v[i]);
            df.v[i + 1] = mul_add_f64(REG * diff, n_d, df.v[i + 1]);
        }
        loss_function
    }
}

impl ObjectiveFunction<NUM_NOISE_POINTS> for LossFunction {
    fn compute(&self, w: &OptimizeArray, df: &mut OptimizeArray) -> f64 {
        self.compute_with_reg(w, df, false)
    }
}

fn optimize_noise_parameters(
    noise_level: Vec<NoiseLevel>,
    noise_params: &mut NoiseParams,
    mul: f32,
) {
    const MAX_ERROR: f64 = 1e-3;
    const PRECISION: f64 = 1e-8;
    const MAX_ITER: usize = 40;

    let mut avg = 0.0f32;
    for nl in &noise_level {
        avg += nl.noise_level;
    }
    avg /= noise_level.len() as f32;

    let n = noise_level.len();
    let loss_function = LossFunction { nl: noise_level };
    let mut parameter_vector = OptimizeArray::splat(f64::from(avg));

    parameter_vector = optimize_with_scaled_conjugate_gradient_method(
        &loss_function,
        parameter_vector,
        PRECISION,
        MAX_ITER,
    );

    for slot in &mut parameter_vector.v {
        *slot = f64::from(clamp_f32(
            (*slot * f64::from(mul)) as f32,
            0.0f32,
            NOISE_LUT_MAX,
        ));
    }

    let mut unused = OptimizeArray::default();
    let loss =
        (loss_function.compute_with_reg(&parameter_vector, &mut unused, true) / n as f64) as f32;

    if f64::from(loss) > MAX_ERROR {
        noise_params.clear();
        return;
    }

    for (dst, &src) in noise_params.lut.iter_mut().zip(parameter_vector.v.iter()) {
        *dst = src as f32;
    }
}

fn get_noise_level(
    opsin: &Image3F,
    texture_strength: &[f32],
    threshold: f32,
    block_s: usize,
) -> Vec<NoiseLevel> {
    let mut noise_level_per_intensity = Vec::new();
    const FILT_SIZE: isize = 1;
    const LAPL_FILTER: [[f32; 3]; 3] = [
        [-0.25f32, -1.0f32, -0.25f32],
        [-1.0f32, 5.0f32, -1.0f32],
        [-0.25f32, -1.0f32, -0.25f32],
    ];

    let mut patch_index = 0usize;
    let mut y = 0usize;
    while y + block_s <= opsin.ysize() {
        let mut x = 0usize;
        while x + block_s <= opsin.xsize() {
            if texture_strength[patch_index] <= threshold {
                let mut mean_int = 0.0f32;
                for y_bl in 0..block_s {
                    for x_bl in 0..block_s {
                        mean_int = mul_add_f32(
                            0.5f32,
                            opsin.plane_row(1, y + y_bl)[x + x_bl]
                                + opsin.plane_row(0, y + y_bl)[x + x_bl],
                            mean_int,
                        );
                    }
                }
                mean_int /= (block_s * block_s) as f32;

                let mut noise_level = 0.0f32;
                let mut count = 0usize;
                for y_bl in 0..block_s {
                    for x_bl in 0..block_s {
                        let mut filtered_value = 0.0f32;
                        for y_f in -FILT_SIZE..=FILT_SIZE {
                            let sy = if (y_bl as isize + y_f) >= 0
                                && (y_bl as isize + y_f) < block_s as isize
                            {
                                (y as isize + y_bl as isize + y_f) as usize
                            } else {
                                (y as isize + y_bl as isize - y_f) as usize
                            };
                            for x_f in -FILT_SIZE..=FILT_SIZE {
                                let sx = if (x_bl as isize + x_f) >= 0
                                    && (x_bl as isize + x_f) < block_s as isize
                                {
                                    (x as isize + x_bl as isize + x_f) as usize
                                } else {
                                    (x as isize + x_bl as isize - x_f) as usize
                                };
                                let v = 0.5f32
                                    * (opsin.plane_row(1, sy)[sx] + opsin.plane_row(0, sy)[sx]);
                                let k = LAPL_FILTER[(y_f + FILT_SIZE) as usize]
                                    [(x_f + FILT_SIZE) as usize];
                                filtered_value = mul_add_f32(v, k, filtered_value);
                            }
                        }
                        noise_level += filtered_value.abs();
                        count += 1;
                    }
                }
                noise_level /= count as f32;
                noise_level_per_intensity.push(NoiseLevel {
                    intensity: mean_int,
                    noise_level,
                });
            }
            patch_index += 1;
            x += block_s;
        }
        y += block_s;
    }
    noise_level_per_intensity
}

fn encode_float_param(val: f32, precision: f32, writer: &mut BitWriter) -> Status {
    if !matches!(
        val.partial_cmp(&0.0),
        Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
    ) {
        return Err(StatusCode::GenericError);
    }
    let absval_quant = (val * precision).round() as i32;
    if !(0..(1 << 10)).contains(&absval_quant) {
        return Err(StatusCode::GenericError);
    }
    writer.write(10, absval_quant as u64);
    Ok(())
}

/// `GetNoiseParameter` from `lib/jxl/enc_noise.cc`.
/// Returns `true` if a valid noise model (`noise_params.has_any()`) was set.
pub fn get_noise_parameter(
    opsin: &Image3F,
    noise_params: &mut NoiseParams,
    quality_coef: f32,
) -> bool {
    const BLOCK_S: usize = 8;
    const NUM_BIN: usize = 256;
    let mut sad_histogram = NoiseHistogram::new();
    let sad_scores = get_sad_scores_for_patches(opsin, BLOCK_S, NUM_BIN, &mut sad_histogram);
    let sad_threshold = get_sad_threshold(&sad_histogram);
    if sad_threshold > 0.15f32 || sad_threshold <= 0.0f32 {
        noise_params.clear();
        return false;
    }
    let nl = get_noise_level(opsin, &sad_scores, sad_threshold, BLOCK_S);
    optimize_noise_parameters(nl, noise_params, quality_coef * 1.4f32);
    noise_params.has_any()
}

/// `EncodeNoise` from `lib/jxl/enc_noise.cc`.
pub fn encode_noise(
    noise_params: &NoiseParams,
    writer: &mut BitWriter,
    layer: LayerType,
    aux_out: Option<&mut AuxOut>,
) -> Status {
    if !noise_params.has_any() {
        return Err(StatusCode::GenericError);
    }
    writer.with_max_bits(
        NUM_NOISE_POINTS * 16,
        layer,
        aux_out,
        |writer, _| {
            for &val in &noise_params.lut {
                encode_float_param(val, NOISE_PRECISION, writer)?;
            }
            Ok(())
        },
        false,
    )
}
