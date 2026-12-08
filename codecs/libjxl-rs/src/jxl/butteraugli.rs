// Copyright (c) the JPEG XL Project Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license in LICENSE.

//! Butteraugli perceptual metric from lib/jxl/butteraugli/butteraugli.{h,cc}:
//! scalar (`HWY_SCALAR`) implementation and dispatch to `butteraugli_simd` on
//! the encoder's SIMD path (port ADR 0004).
//!
//! Preserves all upstream constants, kernel sizes (7, 13, 15, 33 and 5x5
//! `Separable5` fast path), Malta line-kernel accumulation order, multi-scale
//! 2x recursion, and target-dependent FMA contraction (`mul_add_f32` /
//! `mul_add_f64`).

use super::base::fast_math::fast_log2f;
use super::base::float::{clamp_f64, max_f32, mul_add_f32, mul_add_f64};
use super::base::hwy_scalar::{max, zero_if_negative};
use super::base::rect::Rect;
use super::base::status::{Status, StatusCode, StatusOr};
use super::convolve::WeightsSeparable5;
use super::enc_convolve_separable5::separable5;
use super::image::{Image3F, ImageF};
use super::image_ops::zero_fill_image;
use std::cell::RefCell;

pub(crate) const W_MF_MALTA: f64 = 37.0819870399;
pub(crate) const NORM1_MF: f64 = 130262059.556;
pub(crate) const W_MF_MALTA_X: f64 = 8246.75321353;
pub(crate) const NORM1_MF_X: f64 = 1009002.70582;
pub(crate) const W_HF_MALTA: f64 = 18.7237414387;
pub(crate) const NORM1_HF: f64 = 4498534.45232;
pub(crate) const W_HF_MALTA_X: f64 = 6923.99476109;
pub(crate) const NORM1_HF_X: f64 = 8051.15833247;
pub(crate) const W_UHF_MALTA: f64 = 1.10039032555;
pub(crate) const NORM1_UHF: f64 = 71.7800275169;
pub(crate) const W_UHF_MALTA_X: f64 = 173.5;
pub(crate) const NORM1_UHF_X: f64 = 5.0;
pub(crate) const WMUL: [f64; 9] = [
    400.0,
    1.50815703118,
    0.0,
    2150.0,
    10.6195433239,
    16.2176043152,
    29.2353797994,
    0.844626970982,
    0.703646627719,
];

// base/common.h: constexpr float kInvLog2e = 0.6931471805599453;
#[expect(clippy::approx_constant, reason = "the source's literal")]
pub(crate) const INV_LOG2E: f32 = 0.6931471805599453f64 as f32;

// std::log(80.0) / std::log(255.0);
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
const INTENSITY_TARGET_NORMALIZATION_HACK: f32 = 0.79079917404f32;
const INTERNAL_GOOD_QUALITY_THRESHOLD: f32 = 17.83f32 * INTENSITY_TARGET_NORMALIZATION_HACK;
pub(crate) const GLOBAL_SCALE: f32 = (1.0f64 / INTERNAL_GOOD_QUALITY_THRESHOLD as f64) as f32;

#[derive(Clone, Copy, Debug)]
pub struct ButteraugliParams {
    /// Multiplier for penalizing new HF artifacts more than blurring away
    /// features. 1.0 = neutral.
    pub hf_asymmetry: f32,
    /// Multiplier for the psychovisual difference in the X channel.
    pub xmul: f32,
    /// Number of nits that correspond to 1.0f input values.
    pub intensity_target: f32,
}

impl Default for ButteraugliParams {
    fn default() -> Self {
        Self {
            hf_asymmetry: 1.0,
            xmul: 1.0,
            intensity_target: 80.0,
        }
    }
}

#[derive(Default)]
pub struct PsychoImage {
    pub uhf: [ImageF; 2],
    pub hf: [ImageF; 2],
    pub mf: Image3F,
    pub lf: Image3F,
}

#[derive(Default)]
pub struct BlurTemp {
    pub transposed_temp: ImageF,
}

impl BlurTemp {
    pub fn get_transposed(&mut self, input: &ImageF) -> StatusOr<&mut ImageF> {
        let memory_manager = input.memory_manager();
        if self.transposed_temp.xsize() == 0 {
            self.transposed_temp =
                ImageF::create_in(input.ysize(), input.xsize(), 0, memory_manager)?;
        }
        Ok(&mut self.transposed_temp)
    }
}

pub(crate) fn compute_kernel(sigma: f32) -> Vec<f32> {
    let m = 2.25f32;
    let scaler = -1.0f64 / (2.0f64 * f64::from(sigma) * f64::from(sigma));
    let diff = ((m * sigma.abs()) as i32).max(1);
    let mut kernel = vec![0.0f32; (2 * diff + 1) as usize];
    for i in -diff..=diff {
        let id = f64::from(i);
        kernel[(i + diff) as usize] = (scaler * id * id).exp() as f32;
    }
    kernel
}

fn convolve_border_column(input: &ImageF, kernel: &[f32], x: usize, row_out: &mut [f32]) {
    let offset = kernel.len() / 2;
    let minx = if x < offset { 0 } else { (x - offset) as i32 };
    let maxx = (input.xsize() as i32 - 1).min((x + offset) as i32);
    let mut weight = 0.0f32;
    for j in minx..=maxx {
        weight += kernel[(j - x as i32 + offset as i32) as usize];
    }
    let scale = 1.0f32 / weight;
    for (y, dst) in row_out.iter_mut().enumerate().take(input.ysize()) {
        let row_in = input.row(y);
        let mut sum = 0.0f32;
        for j in minx..=maxx {
            sum = mul_add_f32(
                row_in[j as usize],
                kernel[(j - x as i32 + offset as i32) as usize],
                sum,
            );
        }
        *dst = sum * scale;
    }
}

/// Computes a horizontal convolution and transposes the result.
pub(crate) fn convolution_with_transpose(
    input: &ImageF,
    kernel: &[f32],
    out: &mut ImageF,
) -> Status {
    if out.xsize() != input.ysize() || out.ysize() != input.xsize() {
        return Err(StatusCode::GenericError);
    }
    let len = kernel.len();
    let offset = len / 2;
    let mut weight_no_border = 0.0f32;
    for &w in kernel {
        weight_no_border += w;
    }
    let scale_no_border = 1.0f32 / weight_no_border;
    let border1 = input.xsize().min(offset);
    let border2 = if input.xsize() > offset {
        input.xsize() - offset
    } else {
        0
    };
    let mut scaled_kernel = vec![0.0f32; len / 2 + 1];
    for (i, dst) in scaled_kernel.iter_mut().enumerate() {
        *dst = kernel[i] * scale_no_border;
    }

    match len {
        7 => {
            let sk0 = scaled_kernel[0];
            let sk1 = scaled_kernel[1];
            let sk2 = scaled_kernel[2];
            let sk3 = scaled_kernel[3];
            for y in 0..input.ysize() {
                let row_in = input.row(y);
                for x in border1..border2 {
                    let base = x - offset;
                    let sum0 = (row_in[base] + row_in[base + 6]) * sk0;
                    let sum1 = (row_in[base + 1] + row_in[base + 5]) * sk1;
                    let sum2 = (row_in[base + 2] + row_in[base + 4]) * sk2;
                    let sum = mul_add_f32(row_in[base + 3], sk3, sum0) + sum1 + sum2;
                    out.row_mut(x)[y] = sum;
                }
            }
        }
        13 => {
            for y in 0..input.ysize() {
                let row_in = input.row(y);
                for x in border1..border2 {
                    let base = x - offset;
                    let mut sum0 = (row_in[base] + row_in[base + 12]) * scaled_kernel[0];
                    let mut sum1 = (row_in[base + 1] + row_in[base + 11]) * scaled_kernel[1];
                    let sum2 = (row_in[base + 2] + row_in[base + 10]) * scaled_kernel[2];
                    let sum3 = (row_in[base + 3] + row_in[base + 9]) * scaled_kernel[3];
                    sum0 = mul_add_f32(row_in[base + 4] + row_in[base + 8], scaled_kernel[4], sum0);
                    sum1 = mul_add_f32(row_in[base + 5] + row_in[base + 7], scaled_kernel[5], sum1);
                    let sum = row_in[base + 6] * scaled_kernel[6];
                    out.row_mut(x)[y] = sum + sum0 + sum1 + sum2 + sum3;
                }
            }
        }
        15 => {
            for y in 0..input.ysize() {
                let row_in = input.row(y);
                for x in border1..border2 {
                    let base = x - offset;
                    let mut sum0 = (row_in[base] + row_in[base + 14]) * scaled_kernel[0];
                    let mut sum1 = (row_in[base + 1] + row_in[base + 13]) * scaled_kernel[1];
                    let mut sum2 = (row_in[base + 2] + row_in[base + 12]) * scaled_kernel[2];
                    let sum3 = (row_in[base + 3] + row_in[base + 11]) * scaled_kernel[3];
                    sum0 =
                        mul_add_f32(row_in[base + 4] + row_in[base + 10], scaled_kernel[4], sum0);
                    sum1 = mul_add_f32(row_in[base + 5] + row_in[base + 9], scaled_kernel[5], sum1);
                    sum2 = mul_add_f32(row_in[base + 6] + row_in[base + 8], scaled_kernel[6], sum2);
                    let sum = row_in[base + 7] * scaled_kernel[7];
                    out.row_mut(x)[y] = sum + sum0 + sum1 + sum2 + sum3;
                }
            }
        }
        33 => {
            for y in 0..input.ysize() {
                let row_in = input.row(y);
                for x in border1..border2 {
                    let base = x - offset;
                    let mut sum0 = (row_in[base] + row_in[base + 32]) * scaled_kernel[0];
                    let mut sum1 = (row_in[base + 1] + row_in[base + 31]) * scaled_kernel[1];
                    let mut sum2 = (row_in[base + 2] + row_in[base + 30]) * scaled_kernel[2];
                    let mut sum3 = (row_in[base + 3] + row_in[base + 29]) * scaled_kernel[3];
                    sum0 =
                        mul_add_f32(row_in[base + 4] + row_in[base + 28], scaled_kernel[4], sum0);
                    sum1 =
                        mul_add_f32(row_in[base + 5] + row_in[base + 27], scaled_kernel[5], sum1);
                    sum2 =
                        mul_add_f32(row_in[base + 6] + row_in[base + 26], scaled_kernel[6], sum2);
                    sum3 =
                        mul_add_f32(row_in[base + 7] + row_in[base + 25], scaled_kernel[7], sum3);
                    sum0 =
                        mul_add_f32(row_in[base + 8] + row_in[base + 24], scaled_kernel[8], sum0);
                    sum1 =
                        mul_add_f32(row_in[base + 9] + row_in[base + 23], scaled_kernel[9], sum1);
                    sum2 = mul_add_f32(
                        row_in[base + 10] + row_in[base + 22],
                        scaled_kernel[10],
                        sum2,
                    );
                    sum3 = mul_add_f32(
                        row_in[base + 11] + row_in[base + 21],
                        scaled_kernel[11],
                        sum3,
                    );
                    sum0 = mul_add_f32(
                        row_in[base + 12] + row_in[base + 20],
                        scaled_kernel[12],
                        sum0,
                    );
                    sum1 = mul_add_f32(
                        row_in[base + 13] + row_in[base + 19],
                        scaled_kernel[13],
                        sum1,
                    );
                    sum2 = mul_add_f32(
                        row_in[base + 14] + row_in[base + 18],
                        scaled_kernel[14],
                        sum2,
                    );
                    sum3 = mul_add_f32(
                        row_in[base + 15] + row_in[base + 17],
                        scaled_kernel[15],
                        sum3,
                    );
                    let sum = row_in[base + 16] * scaled_kernel[16];
                    out.row_mut(x)[y] = sum + sum0 + sum1 + sum2 + sum3;
                }
            }
        }
        _ => return Err(StatusCode::GenericError),
    }

    for x in 0..border1 {
        convolve_border_column(input, kernel, x, out.row_mut(x));
    }
    for x in border2..input.xsize() {
        convolve_border_column(input, kernel, x, out.row_mut(x));
    }
    Ok(())
}

/// Out-of-place `Blur(in, sigma, params, temp, out)` where `in` does not alias `out`.
pub(crate) fn blur(
    input: &ImageF,
    sigma: f32,
    _params: &ButteraugliParams,
    temp: &mut BlurTemp,
    out: &mut ImageF,
) -> Status {
    let kernel = compute_kernel(sigma);
    if kernel.len() == 5 {
        let mut sum_weights = 0.0f32;
        for &w in &kernel {
            sum_weights += w;
        }
        let scale = 1.0f32 / sum_weights;
        let w0 = kernel[2] * scale;
        let w1 = kernel[1] * scale;
        let w2 = kernel[0] * scale;
        let weights = WeightsSeparable5 {
            horz: [w0, w0, w0, w0, w1, w1, w1, w1, w2, w2, w2, w2],
            vert: [w0, w0, w0, w0, w1, w1, w1, w1, w2, w2, w2, w2],
        };
        let rect = Rect::new(0, 0, input.xsize(), input.ysize());
        return separable5(input, rect, &weights, None, out);
    }
    let temp_t = temp.get_transposed(input)?;
    convolution_with_transpose(input, &kernel, temp_t)?;
    convolution_with_transpose(temp_t, &kernel, out)?;
    Ok(())
}

/// In-place `Blur(plane, sigma, params, temp, &plane)` (skips Separable5 fast path
/// because `&in == out`, matching `butteraugli.cc` line 241).
pub(crate) fn blur_in_place(
    plane: &mut ImageF,
    sigma: f32,
    _params: &ButteraugliParams,
    temp: &mut BlurTemp,
) -> Status {
    let kernel = compute_kernel(sigma);
    let temp_t = temp.get_transposed(plane)?;
    convolution_with_transpose(plane, &kernel, temp_t)?;
    convolution_with_transpose(temp_t, &kernel, plane)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// HWY_SCALAR kernels

#[inline(always)]
fn maximum_clamp(v: f32, max_val: f64) -> f32 {
    let mul = 0.724216145665f64 as f32;
    let maxval = max_val as f32;
    let if_pos = (v - maxval) * mul + maxval;
    let if_neg = (v + maxval) * mul - maxval;
    let pos_or_v = if v >= maxval { if_pos } else { v };
    if v < -maxval { if_neg } else { pos_or_v }
}

#[inline(always)]
fn remove_range_around_zero(kw: f64, x: f32) -> f32 {
    let w = kw as f32;
    if x > w {
        x - w
    } else if x < -w {
        x + w
    } else {
        0.0f32
    }
}

#[inline(always)]
fn amplify_range_around_zero(kw: f64, x: f32) -> f32 {
    let w = kw as f32;
    if x > w {
        x + w
    } else if x < -w {
        x - w
    } else {
        x + x
    }
}

#[inline(always)]
fn xyb_low_freq_to_vals_pixel(x: f32, y: f32, b_arg: f32) -> (f32, f32, f32) {
    let xmul = 33.832837186260f64 as f32;
    let ymul = 14.458268100570f64 as f32;
    let bmul = 49.87984651440f64 as f32;
    let y_to_b_mul = -0.362267051518f64 as f32;
    let b = y_to_b_mul * y + b_arg;
    (x * xmul, y * ymul, b * bmul)
}

fn xyb_low_freq_to_vals(xyb_lf: &mut Image3F) {
    let xsize = xyb_lf.xsize();
    let ysize = xyb_lf.ysize();
    let [px, py, pb] = xyb_lf.planes_mut();
    for y in 0..ysize {
        let row_x = px.row_mut(y);
        let row_y = py.row_mut(y);
        let row_b = pb.row_mut(y);
        for x in 0..xsize {
            let (vx, vy, vb) = xyb_low_freq_to_vals_pixel(row_x[x], row_y[x], row_b[x]);
            row_x[x] = vx;
            row_y[x] = vy;
            row_b[x] = vb;
        }
    }
}

fn suppress_x_by_y(in_y: &ImageF, inout_x: &mut ImageF) -> Status {
    if inout_x.xsize() != in_y.xsize() || inout_x.ysize() != in_y.ysize() {
        return Err(StatusCode::GenericError);
    }
    let xsize = in_y.xsize();
    let ysize = in_y.ysize();
    let suppress = 46.0f64 as f32;
    let s = 0.653020556257f64 as f32;
    let one_minus_s = (1.0f64 - 0.653020556257f64) as f32;
    for y in 0..ysize {
        let row_y = in_y.row(y);
        let row_x = inout_x.row_mut(y);
        for x in 0..xsize {
            let vx = row_x[x];
            let vy = row_y[x];
            let scaler = (suppress / (vy * vy + suppress)) * one_minus_s + s;
            row_x[x] = scaler * vx;
        }
    }
    Ok(())
}

fn subtract_plane(a: &ImageF, b: &ImageF, c: &mut ImageF) {
    let xsize = a.xsize();
    let ysize = a.ysize();
    for y in 0..ysize {
        let row_a = a.row(y);
        let row_b = b.row(y);
        let row_c = c.row_mut(y);
        for x in 0..xsize {
            row_c[x] = row_a[x] - row_b[x];
        }
    }
}

fn subtract_plane_in_place(a_and_c: &mut ImageF, b: &ImageF) {
    let xsize = a_and_c.xsize();
    let ysize = a_and_c.ysize();
    for y in 0..ysize {
        let row_b = b.row(y);
        let row_c = a_and_c.row_mut(y);
        for x in 0..xsize {
            row_c[x] -= row_b[x];
        }
    }
}

fn separate_lf_and_mf(
    params: &ButteraugliParams,
    xyb: &Image3F,
    lf: &mut Image3F,
    mf: &mut Image3F,
    blur_temp: &mut BlurTemp,
) -> Status {
    let sigma_lf = 7.15593339443f64 as f32;
    for i in 0..3 {
        blur(xyb.plane(i), sigma_lf, params, blur_temp, lf.plane_mut(i))?;
        subtract_plane(xyb.plane(i), lf.plane(i), mf.plane_mut(i));
    }
    xyb_low_freq_to_vals(lf);
    Ok(())
}

fn separate_lf_and_mf_in_place(
    params: &ButteraugliParams,
    xyb_and_mf: &mut Image3F,
    lf: &mut Image3F,
    blur_temp: &mut BlurTemp,
) -> Status {
    let sigma_lf = 7.15593339443f64 as f32;
    for i in 0..3 {
        blur(
            xyb_and_mf.plane(i),
            sigma_lf,
            params,
            blur_temp,
            lf.plane_mut(i),
        )?;
        subtract_plane_in_place(xyb_and_mf.plane_mut(i), lf.plane(i));
    }
    xyb_low_freq_to_vals(lf);
    Ok(())
}

fn separate_mf_and_hf(
    params: &ButteraugliParams,
    mf: &mut Image3F,
    hf: &mut [ImageF; 2],
    blur_temp: &mut BlurTemp,
) -> Status {
    let sigma_hf = 3.22489901262f64 as f32;
    let xsize = mf.xsize();
    let ysize = mf.ysize();
    let memory_manager = mf.plane(0).memory_manager();
    hf[0] = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    hf[1] = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    for i in 0..3 {
        if i == 2 {
            blur_in_place(mf.plane_mut(i), sigma_hf, params, blur_temp)?;
            break;
        }
        for y in 0..ysize {
            let row_mf = mf.plane_row(i, y);
            let row_hf = hf[i].row_mut(y);
            row_hf[..xsize].copy_from_slice(&row_mf[..xsize]);
        }
        blur_in_place(mf.plane_mut(i), sigma_hf, params, blur_temp)?;
        let remove_mf_range = 0.29f64;
        let add_mf_range = 0.1f64;
        if i == 0 {
            for y in 0..ysize {
                let row_mf = mf.plane_row_mut(0, y);
                let row_hf = hf[0].row_mut(y);
                for x in 0..xsize {
                    let mfv = row_mf[x];
                    let hfv = row_hf[x] - mfv;
                    row_mf[x] = remove_range_around_zero(remove_mf_range, mfv);
                    row_hf[x] = hfv;
                }
            }
        } else {
            for y in 0..ysize {
                let row_mf = mf.plane_row_mut(1, y);
                let row_hf = hf[1].row_mut(y);
                for x in 0..xsize {
                    let mfv = row_mf[x];
                    let hfv = row_hf[x] - mfv;
                    row_mf[x] = amplify_range_around_zero(add_mf_range, mfv);
                    row_hf[x] = hfv;
                }
            }
        }
    }
    let [hf0, hf1] = hf;
    suppress_x_by_y(hf1, hf0)?;
    Ok(())
}

fn separate_hf_and_uhf(
    params: &ButteraugliParams,
    hf: &mut [ImageF; 2],
    uhf: &mut [ImageF; 2],
    blur_temp: &mut BlurTemp,
) -> Status {
    let xsize = hf[0].xsize();
    let ysize = hf[0].ysize();
    let memory_manager = hf[0].memory_manager();
    let sigma_uhf = 1.56416327805f64 as f32;
    uhf[0] = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    uhf[1] = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    for i in 0..2 {
        for y in 0..ysize {
            let row_uhf = uhf[i].row_mut(y);
            let row_hf = hf[i].row(y);
            row_uhf[..xsize].copy_from_slice(&row_hf[..xsize]);
        }
        blur_in_place(&mut hf[i], sigma_uhf, params, blur_temp)?;
        let remove_hf_range = 1.5f64;
        let add_hf_range = 0.132f64;
        let remove_uhf_range = 0.04f64;
        let maxclamp_hf = 28.4691806922f64;
        let maxclamp_uhf = 5.19175294647f64;
        let mul_y_hf = 2.155f64 as f32;
        let mul_y_uhf = 2.69313763794f64 as f32;
        if i == 0 {
            for y in 0..ysize {
                let row_uhf = uhf[0].row_mut(y);
                let row_hf = hf[0].row_mut(y);
                for x in 0..xsize {
                    let hfv = row_hf[x];
                    let uhfv = row_uhf[x] - hfv;
                    row_hf[x] = remove_range_around_zero(remove_hf_range, hfv);
                    row_uhf[x] = remove_range_around_zero(remove_uhf_range, uhfv);
                }
            }
        } else {
            for y in 0..ysize {
                let row_uhf = uhf[1].row_mut(y);
                let row_hf = hf[1].row_mut(y);
                for x in 0..xsize {
                    let mut hfv = row_hf[x];
                    hfv = maximum_clamp(hfv, maxclamp_hf);
                    let mut uhfv = row_uhf[x] - hfv;
                    uhfv = maximum_clamp(uhfv, maxclamp_uhf);
                    uhfv *= mul_y_uhf;
                    row_uhf[x] = uhfv;

                    hfv *= mul_y_hf;
                    hfv = amplify_range_around_zero(add_hf_range, hfv);
                    row_hf[x] = hfv;
                }
            }
        }
    }
    Ok(())
}

fn separate_frequencies_scalar(
    params: &ButteraugliParams,
    blur_temp: &mut BlurTemp,
    xyb: &Image3F,
    ps: &mut PsychoImage,
) -> Status {
    let memory_manager = xyb.memory_manager();
    ps.lf = Image3F::create_in(xyb.xsize(), xyb.ysize(), memory_manager)?;
    ps.mf = Image3F::create_in(xyb.xsize(), xyb.ysize(), memory_manager)?;
    separate_lf_and_mf(params, xyb, &mut ps.lf, &mut ps.mf, blur_temp)?;
    separate_mf_and_hf(params, &mut ps.mf, &mut ps.hf, blur_temp)?;
    separate_hf_and_uhf(params, &mut ps.hf, &mut ps.uhf, blur_temp)?;
    Ok(())
}

#[inline(always)]
fn sum4(a: f32, b: f32, c: f32, d: f32) -> f32 {
    (a + b) + (c + d)
}
#[inline(always)]
fn sum5(a: f32, b: f32, c: f32, d: f32, e: f32) -> f32 {
    sum4(a, b, c, d + e)
}
#[inline(always)]
fn sum7(a: f32, b: f32, c: f32, d: f32, e: f32, f: f32, g: f32) -> f32 {
    sum4(a, b, c, sum4(d, e, f, g))
}
#[inline(always)]
#[expect(clippy::too_many_arguments, reason = "9-tap Malta kernel sum")]
fn sum9(a: f32, b: f32, c: f32, d: f32, e: f32, f: f32, g: f32, h: f32, i: f32) -> f32 {
    (sum4(a, b, c, d) + sum4(e, f, g, h)) + i
}

#[inline(always)]
fn malta_unit_lf_scalar(buf: &[f32], center_idx: usize, xs: isize, fused_mul_add: bool) -> f32 {
    let xs3 = 3 * xs;
    let load = |off: isize| buf[(center_idx as isize + off) as usize];
    let mac = |s: f32, acc: f32| {
        if fused_mul_add {
            s.mul_add(s, acc)
        } else {
            s * s + acc
        }
    };
    let center = load(0);

    let sum_yconst = sum5(load(-4), load(-2), center, load(2), load(4));
    let mut retval = sum_yconst * sum_yconst;

    let sum = sum5(
        load(-xs3 - xs),
        load(-xs - xs),
        center,
        load(xs + xs),
        load(xs3 + xs),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-xs3 - 3),
        load(-xs - xs - 2),
        center,
        load(xs + xs + 2),
        load(xs3 + 3),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-xs3 + 3),
        load(-xs - xs + 2),
        center,
        load(xs + xs - 2),
        load(xs3 - 3),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-xs3 - xs + 1),
        load(-xs - xs + 1),
        center,
        load(xs + xs - 1),
        load(xs3 + xs - 1),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-xs3 - xs - 1),
        load(-xs - xs - 1),
        center,
        load(xs + xs + 1),
        load(xs3 + xs + 1),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-4 - xs),
        load(-2 - xs),
        center,
        load(2 + xs),
        load(4 + xs),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-4 + xs),
        load(-2 + xs),
        center,
        load(2 - xs),
        load(4 - xs),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-xs3 - 2),
        load(-xs - xs - 1),
        center,
        load(xs + xs + 1),
        load(xs3 + 2),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-xs3 + 2),
        load(-xs - xs + 1),
        center,
        load(xs + xs - 1),
        load(xs3 - 2),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-xs - xs - 3),
        load(-xs - 2),
        center,
        load(xs + 2),
        load(xs + xs + 3),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-xs - xs + 3),
        load(-xs + 2),
        center,
        load(xs - 2),
        load(xs + xs - 3),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(xs + xs - 4),
        load(xs - 2),
        center,
        load(-xs + 2),
        load(-xs - xs + 4),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-xs - xs - 4),
        load(-xs - 2),
        center,
        load(xs + 2),
        load(xs + xs + 4),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-xs3 - xs - 2),
        load(-xs - xs - 1),
        center,
        load(xs + xs + 1),
        load(xs3 + xs + 2),
    );
    retval = mac(sum, retval);

    let sum = sum5(
        load(-xs3 - xs + 2),
        load(-xs - xs + 1),
        center,
        load(xs + xs - 1),
        load(xs3 + xs - 2),
    );
    retval = mac(sum, retval);

    retval
}

#[inline(always)]
fn malta_unit_hf_scalar(buf: &[f32], center_idx: usize, xs: isize, fused_mul_add: bool) -> f32 {
    let xs3 = 3 * xs;
    let load = |off: isize| buf[(center_idx as isize + off) as usize];
    let mac = |s: f32, acc: f32| {
        if fused_mul_add {
            s.mul_add(s, acc)
        } else {
            s * s + acc
        }
    };
    let center = load(0);

    let sum_yconst = sum9(
        load(-4),
        load(-3),
        load(-2),
        load(-1),
        center,
        load(1),
        load(2),
        load(3),
        load(4),
    );
    let mut retval = sum_yconst * sum_yconst;

    let sum = sum9(
        load(-xs3 - xs),
        load(-xs3),
        load(-xs - xs),
        load(-xs),
        center,
        load(xs),
        load(xs + xs),
        load(xs3),
        load(xs3 + xs),
    );
    retval = mac(sum, retval);

    let sum = sum7(
        load(-xs3 - 3),
        load(-xs - xs - 2),
        load(-xs - 1),
        center,
        load(xs + 1),
        load(xs + xs + 2),
        load(xs3 + 3),
    );
    retval = mac(sum, retval);

    let sum = sum7(
        load(-xs3 + 3),
        load(-xs - xs + 2),
        load(-xs + 1),
        center,
        load(xs - 1),
        load(xs + xs - 2),
        load(xs3 - 3),
    );
    retval = mac(sum, retval);

    let sum = sum9(
        load(-xs3 - xs + 1),
        load(-xs3 + 1),
        load(-xs - xs + 1),
        load(-xs),
        center,
        load(xs),
        load(xs + xs - 1),
        load(xs3 - 1),
        load(xs3 + xs - 1),
    );
    retval = mac(sum, retval);

    let sum = sum9(
        load(-xs3 - xs - 1),
        load(-xs3 - 1),
        load(-xs - xs - 1),
        load(-xs),
        center,
        load(xs),
        load(xs + xs + 1),
        load(xs3 + 1),
        load(xs3 + xs + 1),
    );
    retval = mac(sum, retval);

    let sum = sum9(
        load(-4 - xs),
        load(-3 - xs),
        load(-2 - xs),
        load(-1),
        center,
        load(1),
        load(2 + xs),
        load(3 + xs),
        load(4 + xs),
    );
    retval = mac(sum, retval);

    let sum = sum9(
        load(-4 + xs),
        load(-3 + xs),
        load(-2 + xs),
        load(-1),
        center,
        load(1),
        load(2 - xs),
        load(3 - xs),
        load(4 - xs),
    );
    retval = mac(sum, retval);

    let sum = sum7(
        load(-xs3 - 2),
        load(-xs - xs - 1),
        load(-xs - 1),
        center,
        load(xs + 1),
        load(xs + xs + 1),
        load(xs3 + 2),
    );
    retval = mac(sum, retval);

    let sum = sum7(
        load(-xs3 + 2),
        load(-xs - xs + 1),
        load(-xs + 1),
        center,
        load(xs - 1),
        load(xs + xs - 1),
        load(xs3 - 2),
    );
    retval = mac(sum, retval);

    let sum = sum7(
        load(-xs - xs - 3),
        load(-xs - 2),
        load(-xs - 1),
        center,
        load(xs + 1),
        load(xs + 2),
        load(xs + xs + 3),
    );
    retval = mac(sum, retval);

    let sum = sum7(
        load(-xs - xs + 3),
        load(-xs + 2),
        load(-xs + 1),
        center,
        load(xs - 1),
        load(xs - 2),
        load(xs + xs - 3),
    );
    retval = mac(sum, retval);

    let sum = sum9(
        load(xs - 4),
        load(xs - 3),
        load(xs - 2),
        load(-1),
        center,
        load(1),
        load(-xs + 2),
        load(-xs + 3),
        load(-xs + 4),
    );
    retval = mac(sum, retval);

    let sum = sum9(
        load(-xs - 4),
        load(-xs - 3),
        load(-xs - 2),
        load(-1),
        center,
        load(1),
        load(xs + 2),
        load(xs + 3),
        load(xs + 4),
    );
    retval = mac(sum, retval);

    let sum = sum9(
        load(-xs3 - xs - 1),
        load(-xs3 - 1),
        load(-xs - xs - 1),
        load(-xs),
        center,
        load(xs),
        load(xs + xs + 1),
        load(xs3 + 1),
        load(xs3 + xs + 1),
    );
    retval = mac(sum, retval);

    let sum = sum9(
        load(-xs3 - xs + 1),
        load(-xs3 + 1),
        load(-xs - xs + 1),
        load(-xs),
        center,
        load(xs),
        load(xs + xs - 1),
        load(xs3 - 1),
        load(xs3 + xs - 1),
    );
    retval = mac(sum, retval);

    retval
}

#[inline(always)]
pub(crate) fn padded_malta_unit(
    diffs: &ImageF,
    x0: usize,
    y0: usize,
    lf: bool,
    fused_mul_add: bool,
) -> f32 {
    if x0 >= 4 && y0 >= 4 && x0 < diffs.xsize() - 4 && y0 < diffs.ysize() - 4 {
        let stride = diffs.pixels_per_row() as usize;
        let pixels = diffs.pixels().expect("nonempty diffs plane");
        let center_idx = y0 * stride + x0;
        return if lf {
            malta_unit_lf_scalar(pixels, center_idx, stride as isize, fused_mul_add)
        } else {
            malta_unit_hf_scalar(pixels, center_idx, stride as isize, fused_mul_add)
        };
    }
    let mut borderimage = [0.0f32; 12 * 9];
    for dy in 0..9i32 {
        let y = y0 as i32 + dy - 4;
        if y < 0 || (y as usize) >= diffs.ysize() {
            continue;
        }
        let row_diffs = diffs.row(y as usize);
        for dx in 0..9i32 {
            let x = x0 as i32 + dx - 4;
            if x >= 0 && (x as usize) < diffs.xsize() {
                borderimage[dy as usize * 12 + dx as usize] = row_diffs[x as usize];
            }
        }
    }
    if lf {
        malta_unit_lf_scalar(&borderimage, 4 * 12 + 4, 12, fused_mul_add)
    } else {
        malta_unit_hf_scalar(&borderimage, 4 * 12 + 4, 12, fused_mul_add)
    }
}

#[expect(clippy::too_many_arguments, reason = "mirrors the source helper")]
fn malta_diff_map_t_scalar(
    lf: bool,
    lum0: &ImageF,
    lum1: &ImageF,
    w_0gt1: f64,
    w_0lt1: f64,
    norm1: f64,
    len: f64,
    mulli: f64,
    diffs: &mut ImageF,
    block_diff_ac: &mut ImageF,
) -> Status {
    if lum0.xsize() != lum1.xsize()
        || lum0.ysize() != lum1.ysize()
        || lum0.xsize() != diffs.xsize()
        || lum0.ysize() != diffs.ysize()
    {
        return Err(StatusCode::GenericError);
    }
    let xsize = lum0.xsize();
    let ysize = lum0.ysize();

    let weight0 = 0.5f32;
    let weight1 = 0.33f32;

    let w_pre0gt1 = mulli * (f64::from(weight0) * w_0gt1).sqrt() / (len * 2.0 + 1.0);
    let w_pre0lt1 = mulli * (f64::from(weight1) * w_0lt1).sqrt() / (len * 2.0 + 1.0);
    let norm2_0gt1 = (w_pre0gt1 * norm1) as f32;
    let norm2_0lt1 = (w_pre0lt1 * norm1) as f32;

    for y in 0..ysize {
        let row0 = lum0.row(y);
        let row1 = lum1.row(y);
        let row_diffs = diffs.row_mut(y);
        for x in 0..xsize {
            let absval = 0.5f32 * (row0[x].abs() + row1[x].abs());
            let diff = row0[x] - row1[x];
            let scaler = norm2_0gt1 / (norm1 as f32 + absval);

            let mut d = scaler * diff;

            let scaler2 = norm2_0lt1 / (norm1 as f32 + absval);
            let fabs0 = f64::from(row0[x].abs());

            let too_small = 0.55 * fabs0;
            let too_big = 1.05 * fabs0;

            if row0[x] < 0.0 {
                if f64::from(row1[x]) > -too_small {
                    let impact = f64::from(scaler2) * (f64::from(row1[x]) + too_small);
                    d = (f64::from(d) - impact) as f32;
                } else if f64::from(row1[x]) < -too_big {
                    let impact = f64::from(scaler2) * (f64::from(-row1[x]) - too_big);
                    d = (f64::from(d) + impact) as f32;
                }
            } else if f64::from(row1[x]) < too_small {
                let impact = f64::from(scaler2) * (too_small - f64::from(row1[x]));
                d = (f64::from(d) + impact) as f32;
            } else if f64::from(row1[x]) > too_big {
                let impact = f64::from(scaler2) * (f64::from(row1[x]) - too_big);
                d = (f64::from(d) - impact) as f32;
            }
            row_diffs[x] = d;
        }
    }

    let mut y0 = 0usize;
    while y0 < 4 {
        let row_diff = block_diff_ac.row_mut(y0);
        for (x0, dst) in row_diff.iter_mut().enumerate().take(xsize) {
            *dst += padded_malta_unit(diffs, x0, y0, lf, false);
        }
        y0 += 1;
    }

    let aligned_x = 4usize;
    let stride = diffs.pixels_per_row() as usize;
    let pixels = diffs.pixels().expect("nonempty diffs plane");
    while y0 < ysize - 4 {
        let row_diff = block_diff_ac.row_mut(y0);
        let mut x0 = 0usize;
        while x0 < aligned_x {
            row_diff[x0] += padded_malta_unit(diffs, x0, y0, lf, false);
            x0 += 1;
        }
        while x0 + 1 + 4 <= xsize {
            let center_idx = y0 * stride + x0;
            let u = if lf {
                malta_unit_lf_scalar(pixels, center_idx, stride as isize, false)
            } else {
                malta_unit_hf_scalar(pixels, center_idx, stride as isize, false)
            };
            row_diff[x0] += u;
            x0 += 1;
        }
        while x0 < xsize {
            row_diff[x0] += padded_malta_unit(diffs, x0, y0, lf, false);
            x0 += 1;
        }
        y0 += 1;
    }

    while y0 < ysize {
        let row_diff = block_diff_ac.row_mut(y0);
        for (x0, dst) in row_diff.iter_mut().enumerate().take(xsize) {
            *dst += padded_malta_unit(diffs, x0, y0, lf, false);
        }
        y0 += 1;
    }
    Ok(())
}

fn malta_diff_map_scalar(
    lum0: &ImageF,
    lum1: &ImageF,
    w_0gt1: f64,
    w_0lt1: f64,
    norm1: f64,
    diffs: &mut ImageF,
    block_diff_ac: &mut ImageF,
) -> Status {
    malta_diff_map_t_scalar(
        false,
        lum0,
        lum1,
        w_0gt1,
        w_0lt1,
        norm1,
        3.75,
        0.39905817637,
        diffs,
        block_diff_ac,
    )
}

fn malta_diff_map_lf_scalar(
    lum0: &ImageF,
    lum1: &ImageF,
    w_0gt1: f64,
    w_0lt1: f64,
    norm1: f64,
    diffs: &mut ImageF,
    block_diff_ac: &mut ImageF,
) -> Status {
    malta_diff_map_t_scalar(
        true,
        lum0,
        lum1,
        w_0gt1,
        w_0lt1,
        norm1,
        3.75,
        0.611612573796,
        diffs,
        block_diff_ac,
    )
}

#[inline(always)]
pub(crate) fn combine_channels_for_masking_impl<const FORCE_FMA: bool>(
    hf: &[ImageF; 2],
    uhf: &[ImageF; 2],
    out: &mut ImageF,
) {
    let muls = [2.5f32, 0.4f32, 0.4f32];
    let xsize = hf[0].xsize();
    let ysize = hf[0].ysize();
    for y in 0..ysize {
        let row_y_hf = hf[1].row(y);
        let row_y_uhf = uhf[1].row(y);
        let row_x_hf = hf[0].row(y);
        let row_x_uhf = uhf[0].row(y);
        let row = out.row_mut(y);
        for x in 0..xsize {
            let xdiff = (row_x_uhf[x] + row_x_hf[x]) * muls[0];
            let sq = if FORCE_FMA {
                let yd = row_y_uhf[x].mul_add(muls[1], row_y_hf[x] * muls[2]);
                xdiff.mul_add(xdiff, yd * yd)
            } else {
                let yd = mul_add_f32(row_y_uhf[x], muls[1], row_y_hf[x] * muls[2]);
                mul_add_f32(xdiff, xdiff, yd * yd)
            };
            row[x] = sq.sqrt();
        }
    }
}

#[inline(always)]
pub(crate) fn diff_precompute_impl<const FORCE_FMA: bool>(
    xyb: &ImageF,
    mul: f32,
    bias_arg: f32,
    out: &mut ImageF,
) {
    let xsize = xyb.xsize();
    let ysize = xyb.ysize();
    let bias = mul * bias_arg;
    let sqrt_bias = bias.sqrt();
    for y in 0..ysize {
        let row_in = xyb.row(y);
        let row_out = out.row_mut(y);
        for x in 0..xsize {
            let arg = if FORCE_FMA {
                mul.mul_add(row_in[x].abs(), bias)
            } else {
                mul_add_f32(mul, row_in[x].abs(), bias)
            };
            row_out[x] = arg.sqrt() - sqrt_bias;
        }
    }
}

#[inline(always)]
fn store_min3(v: f32, min0: &mut f32, min1: &mut f32, min2: &mut f32) {
    if v < *min2 {
        if v < *min0 {
            *min2 = *min1;
            *min1 = *min0;
            *min0 = v;
        } else if v < *min1 {
            *min2 = *min1;
            *min1 = v;
        } else {
            *min2 = v;
        }
    }
}

#[inline(always)]
pub(crate) fn fuzzy_erosion_impl<const FORCE_FMA: bool>(from: &ImageF, to: &mut ImageF) {
    let xsize = from.xsize();
    let ysize = from.ysize();
    const STEP: usize = 3;
    for y in 0..ysize {
        for x in 0..xsize {
            let mut min0 = from.row(y)[x];
            let mut min1 = 2.0f32 * min0;
            let mut min2 = min1;
            if x >= STEP {
                store_min3(from.row(y)[x - STEP], &mut min0, &mut min1, &mut min2);
                if y >= STEP {
                    store_min3(
                        from.row(y - STEP)[x - STEP],
                        &mut min0,
                        &mut min1,
                        &mut min2,
                    );
                }
                if y < ysize - STEP {
                    store_min3(
                        from.row(y + STEP)[x - STEP],
                        &mut min0,
                        &mut min1,
                        &mut min2,
                    );
                }
            }
            if x < xsize - STEP {
                store_min3(from.row(y)[x + STEP], &mut min0, &mut min1, &mut min2);
                if y >= STEP {
                    store_min3(
                        from.row(y - STEP)[x + STEP],
                        &mut min0,
                        &mut min1,
                        &mut min2,
                    );
                }
                if y < ysize - STEP {
                    store_min3(
                        from.row(y + STEP)[x + STEP],
                        &mut min0,
                        &mut min1,
                        &mut min2,
                    );
                }
            }
            if y >= STEP {
                store_min3(from.row(y - STEP)[x], &mut min0, &mut min1, &mut min2);
            }
            if y < ysize - STEP {
                store_min3(from.row(y + STEP)[x], &mut min0, &mut min1, &mut min2);
            }
            to.row_mut(y)[x] = if FORCE_FMA {
                0.25f32.mul_add(min2, 0.45f32.mul_add(min0, 0.3f32 * min1))
            } else {
                mul_add_f32(0.25f32, min2, mul_add_f32(0.45f32, min0, 0.3f32 * min1))
            };
        }
    }
}

#[inline(always)]
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
pub(crate) fn mask_impl<const FORCE_FMA: bool>(
    mask0: &ImageF,
    mask1: &ImageF,
    params: &ButteraugliParams,
    blur_temp: &mut BlurTemp,
    mask: &mut ImageF,
    mut diff_ac: Option<&mut ImageF>,
) -> Status {
    let xsize = mask0.xsize();
    let ysize = mask0.ysize();
    let memory_manager = mask0.memory_manager();
    *mask = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    let mul = 6.19424080439f32;
    let bias = 12.61050594197f32;
    let radius = 2.7f32;
    let mut diff0 = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    let mut diff1 = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    let mut blurred0 = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    let mut blurred1 = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    diff_precompute_impl::<FORCE_FMA>(mask0, mul, bias, &mut diff0);
    diff_precompute_impl::<FORCE_FMA>(mask1, mul, bias, &mut diff1);
    blur(&diff0, radius, params, blur_temp, &mut blurred0)?;
    fuzzy_erosion_impl::<FORCE_FMA>(&blurred0, &mut diff0);
    blur(&diff1, radius, params, blur_temp, &mut blurred1)?;
    for y in 0..ysize {
        for x in 0..xsize {
            mask.row_mut(y)[x] = diff0.row(y)[x];
            if let Some(ref mut diff_ac) = diff_ac {
                let mask_to_error_mul = 10.0f32;
                let diff = blurred0.row(y)[x] - blurred1.row(y)[x];
                let prev = diff_ac.row(y)[x];
                diff_ac.row_mut(y)[x] = if FORCE_FMA {
                    (mask_to_error_mul * diff).mul_add(diff, prev)
                } else {
                    mul_add_f32(mask_to_error_mul * diff, diff, prev)
                };
            }
        }
    }
    Ok(())
}

#[inline(always)]
#[expect(clippy::too_many_arguments, reason = "mirrors the source helper")]
pub(crate) fn mask_psycho_image_impl<const FORCE_FMA: bool>(
    pi0: &PsychoImage,
    pi1: &PsychoImage,
    xsize: usize,
    ysize: usize,
    params: &ButteraugliParams,
    blur_temp: &mut BlurTemp,
    mask: &mut ImageF,
    diff_ac: Option<&mut ImageF>,
) -> Status {
    let memory_manager = pi0.hf[0].memory_manager();
    let mut mask0 = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    let mut mask1 = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    combine_channels_for_masking_impl::<FORCE_FMA>(&pi0.hf, &pi0.uhf, &mut mask0);
    combine_channels_for_masking_impl::<FORCE_FMA>(&pi1.hf, &pi1.uhf, &mut mask1);
    mask_impl::<FORCE_FMA>(&mask0, &mask1, params, blur_temp, mask, diff_ac)
}

#[inline(always)]
pub(crate) fn mask_y<const FORCE_FMA: bool>(delta: f64) -> f64 {
    let offset = 0.829591754942f64;
    let scaler = 0.451936922203f64;
    let mul = 2.5485944793f64;
    let denom = if FORCE_FMA {
        scaler.mul_add(delta, offset)
    } else {
        mul_add_f64(scaler, delta, offset)
    };
    let c = mul / denom;
    let retval = f64::from(GLOBAL_SCALE) * (1.0 + c);
    retval * retval
}

#[inline(always)]
pub(crate) fn mask_dc_y<const FORCE_FMA: bool>(delta: f64) -> f64 {
    let offset = 0.20025578522f64;
    let scaler = 3.87449418804f64;
    let mul = 0.505054525019f64;
    let denom = if FORCE_FMA {
        scaler.mul_add(delta, offset)
    } else {
        mul_add_f64(scaler, delta, offset)
    };
    let c = mul / denom;
    let retval = f64::from(GLOBAL_SCALE) * (1.0 + c);
    retval * retval
}

#[inline(always)]
fn mask_color<const FORCE_FMA: bool>(color: [f32; 3], mask: f32) -> f32 {
    if FORCE_FMA {
        color[2].mul_add(mask, color[0].mul_add(mask, color[1] * mask))
    } else {
        mul_add_f32(color[2], mask, mul_add_f32(color[0], mask, color[1] * mask))
    }
}

#[inline(always)]
pub(crate) fn combine_channels_to_diffmap_impl<const FORCE_FMA: bool>(
    mask: &ImageF,
    block_diff_dc: &Image3F,
    block_diff_ac: &Image3F,
    xmul: f32,
    result: &mut ImageF,
) -> Status {
    if mask.xsize() != result.xsize() || mask.ysize() != result.ysize() {
        return Err(StatusCode::GenericError);
    }
    let xsize = mask.xsize();
    let ysize = mask.ysize();
    for y in 0..ysize {
        let row_out = result.row_mut(y);
        for (x, dst) in row_out.iter_mut().enumerate().take(xsize) {
            let val = mask.row(y)[x];
            let maskval = mask_y::<FORCE_FMA>(f64::from(val)) as f32;
            let dc_maskval = mask_dc_y::<FORCE_FMA>(f64::from(val)) as f32;
            let mut diff_dc = [0.0f32; 3];
            let mut diff_ac = [0.0f32; 3];
            for i in 0..3 {
                diff_dc[i] = block_diff_dc.plane_row(i, y)[x];
                diff_ac[i] = block_diff_ac.plane_row(i, y)[x];
            }
            diff_ac[0] *= xmul;
            diff_dc[0] *= xmul;
            *dst = (mask_color::<FORCE_FMA>(diff_dc, dc_maskval)
                + mask_color::<FORCE_FMA>(diff_ac, maskval))
            .sqrt();
        }
    }
    Ok(())
}

fn l2_diff_scalar(i0: &ImageF, i1: &ImageF, w: f32, diffmap: &mut ImageF) {
    if w == 0.0 {
        return;
    }
    let xsize = i0.xsize();
    let ysize = i0.ysize();
    for y in 0..ysize {
        let row0 = i0.row(y);
        let row1 = i1.row(y);
        let row_diff = diffmap.row_mut(y);
        for x in 0..xsize {
            let diff = row0[x] - row1[x];
            let diff2 = diff * diff;
            row_diff[x] += diff2 * w;
        }
    }
}

fn set_l2_diff_scalar(i0: &ImageF, i1: &ImageF, w: f32, diffmap: &mut ImageF) {
    if w == 0.0 {
        return;
    }
    let xsize = i0.xsize();
    let ysize = i0.ysize();
    for y in 0..ysize {
        let row0 = i0.row(y);
        let row1 = i1.row(y);
        let row_diff = diffmap.row_mut(y);
        for x in 0..xsize {
            let diff = row0[x] - row1[x];
            let diff2 = diff * diff;
            row_diff[x] = diff2 * w;
        }
    }
}

fn l2_diff_asymmetric_scalar(
    i0: &ImageF,
    i1: &ImageF,
    w_0gt1: f32,
    w_0lt1: f32,
    diffmap: &mut ImageF,
) {
    if w_0gt1 == 0.0 && w_0lt1 == 0.0 {
        return;
    }
    let vw_0gt1 = (f64::from(w_0gt1) * 0.8f64) as f32;
    let vw_0lt1 = (f64::from(w_0lt1) * 0.8f64) as f32;
    let c04 = 0.4f64 as f32;
    let xsize = i0.xsize();
    let ysize = i0.ysize();
    for y in 0..ysize {
        let row0 = i0.row(y);
        let row1 = i1.row(y);
        let row_diff = diffmap.row_mut(y);
        for x in 0..xsize {
            let val0 = row0[x];
            let val1 = row1[x];
            let diff = val0 - val1;
            let mut total = (diff * diff) * vw_0gt1 + row_diff[x];

            let fabs0 = val0.abs();
            let too_small = c04 * fabs0;
            let too_big = fabs0;

            let if_neg = if val1 > -too_small {
                val1 + too_small
            } else if val1 < -too_big {
                -val1 - too_big
            } else {
                0.0f32
            };
            let if_pos = if val1 < too_small {
                too_small - val1
            } else if val1 > too_big {
                val1 - too_big
            } else {
                0.0f32
            };
            let v = if val0 < 0.0 { if_neg } else { if_pos };
            total += vw_0lt1 * (v * v);
            row_diff[x] = total;
        }
    }
}

#[inline(always)]
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn gamma_scalar(v: f32) -> f32 {
    let ret_mul = 19.245013259874995f32 * INV_LOG2E;
    let ret_add = -23.16046239805755f64 as f32;
    let v = zero_if_negative(v);
    let biased = v + (9.9710635769299145f64 as f32);
    let log = fast_log2f(biased);
    ret_mul * log + ret_add
}

#[inline(always)]
#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn opsin_absorbance_scalar<const CLAMP: bool>(in0: f32, in1: f32, in2: f32) -> (f32, f32, f32) {
    let mix0 = 0.29956550340058319f64 as f32;
    let mix1 = 0.63373087833825936f64 as f32;
    let mix2 = 0.077705617820981968f64 as f32;
    let mix3 = 1.7557483643287353f64 as f32;
    let mix4 = 0.22158691104574774f64 as f32;
    let mix5 = 0.69391388044116142f64 as f32;
    let mix6 = 0.0987313588422f64 as f32;
    let mix7 = 1.7557483643287353f64 as f32;
    let mix8 = 0.02f64 as f32;
    let mix9 = 0.02f64 as f32;
    let mix10 = 0.20480129041026129f64 as f32;
    let mix11 = 12.226454707163354f64 as f32;

    let mut out0 = mix0 * in0 + (mix1 * in1 + (mix2 * in2 + mix3));
    let mut out1 = mix4 * in0 + (mix5 * in1 + (mix6 * in2 + mix7));
    let mut out2 = mix8 * in0 + (mix9 * in1 + (mix10 * in2 + mix11));

    if CLAMP {
        out0 = max(out0, mix3);
        out1 = max(out1, mix7);
        out2 = max(out2, mix11);
    }
    (out0, out1, out2)
}

#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn opsin_dynamics_image_scalar(
    rgb: &Image3F,
    params: &ButteraugliParams,
    blurred: &mut Image3F,
    blur_temp: &mut BlurTemp,
    xyb: &mut Image3F,
) -> Status {
    let sigma = 1.2f32;
    blur(rgb.plane(0), sigma, params, blur_temp, blurred.plane_mut(0))?;
    blur(rgb.plane(1), sigma, params, blur_temp, blurred.plane_mut(1))?;
    blur(rgb.plane(2), sigma, params, blur_temp, blurred.plane_mut(2))?;
    let intensity_target_multiplier = params.intensity_target;
    let min = 1e-4f32;
    let min01 = 1.7557483643287353f32;
    let min2 = 12.226454707163354f32;
    let xsize = rgb.xsize();
    let ysize = rgb.ysize();
    let [out_x, out_y, out_b] = xyb.planes_mut();
    for y in 0..ysize {
        let row_r = rgb.plane_row(0, y);
        let row_g = rgb.plane_row(1, y);
        let row_b = rgb.plane_row(2, y);
        let row_blurred_r = blurred.plane_row(0, y);
        let row_blurred_g = blurred.plane_row(1, y);
        let row_blurred_b = blurred.plane_row(2, y);
        let row_out_x = out_x.row_mut(y);
        let row_out_y = out_y.row_mut(y);
        let row_out_b = out_b.row_mut(y);
        for x in 0..xsize {
            let (mut pre0, mut pre1, mut pre2) = opsin_absorbance_scalar::<true>(
                row_blurred_r[x] * intensity_target_multiplier,
                row_blurred_g[x] * intensity_target_multiplier,
                row_blurred_b[x] * intensity_target_multiplier,
            );
            pre0 = max(pre0, min);
            pre1 = max(pre1, min);
            pre2 = max(pre2, min);
            let sens0 = max(gamma_scalar(pre0) / pre0, min);
            let sens1 = max(gamma_scalar(pre1) / pre1, min);
            let sens2 = max(gamma_scalar(pre2) / pre2, min);

            let (mut cur0, mut cur1, mut cur2) = opsin_absorbance_scalar::<false>(
                row_r[x] * intensity_target_multiplier,
                row_g[x] * intensity_target_multiplier,
                row_b[x] * intensity_target_multiplier,
            );
            cur0 = max(cur0 * sens0, min01);
            cur1 = max(cur1 * sens1, min01);
            cur2 = max(cur2 * sens2, min2);

            row_out_x[x] = cur0 - cur1;
            row_out_y[x] = cur0 + cur1;
            row_out_b[x] = cur2;
        }
    }
    Ok(())
}

#[expect(clippy::excessive_precision, reason = "the source's decimal literals")]
fn opsin_dynamics_image_in_place_scalar(
    image: &mut Image3F,
    params: &ButteraugliParams,
    blurred: &mut Image3F,
    blur_temp: &mut BlurTemp,
) -> Status {
    let sigma = 1.2f32;
    blur(
        image.plane(0),
        sigma,
        params,
        blur_temp,
        blurred.plane_mut(0),
    )?;
    blur(
        image.plane(1),
        sigma,
        params,
        blur_temp,
        blurred.plane_mut(1),
    )?;
    blur(
        image.plane(2),
        sigma,
        params,
        blur_temp,
        blurred.plane_mut(2),
    )?;
    let intensity_target_multiplier = params.intensity_target;
    let min = 1e-4f32;
    let min01 = 1.7557483643287353f32;
    let min2 = 12.226454707163354f32;
    let xsize = image.xsize();
    let ysize = image.ysize();
    let [p0, p1, p2] = image.planes_mut();
    for y in 0..ysize {
        let row_r = p0.row_mut(y);
        let row_g = p1.row_mut(y);
        let row_b = p2.row_mut(y);
        let row_blurred_r = blurred.plane_row(0, y);
        let row_blurred_g = blurred.plane_row(1, y);
        let row_blurred_b = blurred.plane_row(2, y);
        for x in 0..xsize {
            let (mut pre0, mut pre1, mut pre2) = opsin_absorbance_scalar::<true>(
                row_blurred_r[x] * intensity_target_multiplier,
                row_blurred_g[x] * intensity_target_multiplier,
                row_blurred_b[x] * intensity_target_multiplier,
            );
            pre0 = max(pre0, min);
            pre1 = max(pre1, min);
            pre2 = max(pre2, min);
            let sens0 = max(gamma_scalar(pre0) / pre0, min);
            let sens1 = max(gamma_scalar(pre1) / pre1, min);
            let sens2 = max(gamma_scalar(pre2) / pre2, min);

            let (mut cur0, mut cur1, mut cur2) = opsin_absorbance_scalar::<false>(
                row_r[x] * intensity_target_multiplier,
                row_g[x] * intensity_target_multiplier,
                row_b[x] * intensity_target_multiplier,
            );
            cur0 = max(cur0 * sens0, min01);
            cur1 = max(cur1 * sens1, min01);
            cur2 = max(cur2 * sens2, min2);

            row_r[x] = cur0 - cur1;
            row_g[x] = cur0 + cur1;
            row_b[x] = cur2;
        }
    }
    Ok(())
}

fn butteraugli_diffmap_in_place_scalar(
    image0: &mut Image3F,
    image1: &mut Image3F,
    params: &ButteraugliParams,
    diffmap: &mut ImageF,
) -> Status {
    let xsize = image0.xsize();
    let ysize = image0.ysize();
    let memory_manager = image0.memory_manager();
    let mut blur_temp = BlurTemp::default();
    {
        let mut temp = Image3F::create_in(xsize, ysize, memory_manager)?;
        opsin_dynamics_image_in_place_scalar(image0, params, &mut temp, &mut blur_temp)?;
        opsin_dynamics_image_in_place_scalar(image1, params, &mut temp, &mut blur_temp)?;
    }
    let mut block_diff_dc = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    zero_fill_image(&mut block_diff_dc);
    {
        let mut lf0 = Image3F::create_in(xsize, ysize, memory_manager)?;
        let mut lf1 = Image3F::create_in(xsize, ysize, memory_manager)?;
        separate_lf_and_mf_in_place(params, image0, &mut lf0, &mut blur_temp)?;
        separate_lf_and_mf_in_place(params, image1, &mut lf1, &mut blur_temp)?;
        for c in 0..3 {
            l2_diff_scalar(
                lf0.plane(c),
                lf1.plane(c),
                WMUL[6 + c] as f32,
                &mut block_diff_dc,
            );
        }
    }
    let mut hf0: [ImageF; 2] = Default::default();
    let mut hf1: [ImageF; 2] = Default::default();
    separate_mf_and_hf(params, image0, &mut hf0, &mut blur_temp)?;
    separate_mf_and_hf(params, image1, &mut hf1, &mut blur_temp)?;

    let mut block_diff_ac = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    zero_fill_image(&mut block_diff_ac);
    {
        let mut diffs = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
        malta_diff_map_lf_scalar(
            image0.plane(1),
            image1.plane(1),
            W_MF_MALTA,
            W_MF_MALTA,
            NORM1_MF,
            &mut diffs,
            &mut block_diff_ac,
        )?;
        malta_diff_map_lf_scalar(
            image0.plane(0),
            image1.plane(0),
            W_MF_MALTA_X,
            W_MF_MALTA_X,
            NORM1_MF_X,
            &mut diffs,
            &mut block_diff_ac,
        )?;
    }
    for c in 0..3 {
        l2_diff_scalar(
            image0.plane(c),
            image1.plane(c),
            WMUL[3 + c] as f32,
            &mut block_diff_ac,
        );
    }
    *image0 = Image3F::default();
    *image1 = Image3F::default();

    let mut uhf0: [ImageF; 2] = Default::default();
    let mut uhf1: [ImageF; 2] = Default::default();
    separate_hf_and_uhf(params, &mut hf0, &mut uhf0, &mut blur_temp)?;
    separate_hf_and_uhf(params, &mut hf1, &mut uhf1, &mut blur_temp)?;

    let hf_asymmetry = f64::from(params.hf_asymmetry);
    {
        let mut diffs = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
        malta_diff_map_scalar(
            &uhf0[1],
            &uhf1[1],
            W_UHF_MALTA * hf_asymmetry,
            W_UHF_MALTA / hf_asymmetry,
            NORM1_UHF,
            &mut diffs,
            &mut block_diff_ac,
        )?;
        malta_diff_map_scalar(
            &uhf0[0],
            &uhf1[0],
            W_UHF_MALTA_X * hf_asymmetry,
            W_UHF_MALTA_X / hf_asymmetry,
            NORM1_UHF_X,
            &mut diffs,
            &mut block_diff_ac,
        )?;
        let sqrt_asym = f64::from(params.hf_asymmetry.sqrt());
        malta_diff_map_lf_scalar(
            &hf0[1],
            &hf1[1],
            W_HF_MALTA * sqrt_asym,
            W_HF_MALTA / sqrt_asym,
            NORM1_HF,
            &mut diffs,
            &mut block_diff_ac,
        )?;
        malta_diff_map_lf_scalar(
            &hf0[0],
            &hf1[0],
            W_HF_MALTA_X * sqrt_asym,
            W_HF_MALTA_X / sqrt_asym,
            NORM1_HF_X,
            &mut diffs,
            &mut block_diff_ac,
        )?;
    }
    for c in 0..2 {
        l2_diff_asymmetric_scalar(
            &hf0[c],
            &hf1[c],
            (WMUL[c] * hf_asymmetry) as f32,
            (WMUL[c] / hf_asymmetry) as f32,
            &mut block_diff_ac,
        );
    }

    let mut mask = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    {
        let mut mask0 = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
        let mut mask1 = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
        combine_channels_for_masking_impl::<false>(&hf0, &uhf0, &mut mask0);
        combine_channels_for_masking_impl::<false>(&hf1, &uhf1, &mut mask1);
        hf1 = Default::default();
        uhf1 = Default::default();
        hf0 = Default::default();
        uhf0 = Default::default();
        let _ = (&hf0, &hf1, &uhf0, &uhf1);
        mask_impl::<false>(
            &mask0,
            &mask1,
            params,
            &mut blur_temp,
            &mut mask,
            Some(&mut block_diff_ac),
        )?;
    }

    *diffmap = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    for y in 0..ysize {
        let row_dc = block_diff_dc.row(y);
        let row_ac = block_diff_ac.row(y);
        let row_out = diffmap.row_mut(y);
        for x in 0..xsize {
            let val = mask.row(y)[x];
            let sum = mul_add_f64(
                f64::from(row_dc[x]),
                mask_dc_y::<false>(f64::from(val)),
                f64::from(row_ac[x]) * mask_y::<false>(f64::from(val)),
            );
            row_out[x] = sum.sqrt() as f32;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Dispatch wrappers (HWY_DYNAMIC_DISPATCH equivalents)

fn dispatch_opsin_dynamics_image(
    rgb: &Image3F,
    params: &ButteraugliParams,
    blurred: &mut Image3F,
    blur_temp: &mut BlurTemp,
    xyb: &mut Image3F,
) -> Status {
    if let Some(target) = super::hwy::encoder_target() {
        return super::butteraugli_simd::opsin_dynamics_image_simd(
            target, rgb, params, blurred, blur_temp, xyb,
        );
    }
    opsin_dynamics_image_scalar(rgb, params, blurred, blur_temp, xyb)
}

fn dispatch_separate_frequencies(
    params: &ButteraugliParams,
    blur_temp: &mut BlurTemp,
    xyb: &Image3F,
    ps: &mut PsychoImage,
) -> Status {
    if let Some(target) = super::hwy::encoder_target() {
        return super::butteraugli_simd::separate_frequencies_simd(
            target, params, blur_temp, xyb, ps,
        );
    }
    separate_frequencies_scalar(params, blur_temp, xyb, ps)
}

fn dispatch_malta_diff_map(
    lum0: &ImageF,
    lum1: &ImageF,
    w_0gt1: f64,
    w_0lt1: f64,
    norm1: f64,
    diffs: &mut ImageF,
    block_diff_ac: &mut ImageF,
) -> Status {
    if let Some(target) = super::hwy::encoder_target() {
        return super::butteraugli_simd::malta_diff_map_simd(
            target,
            lum0,
            lum1,
            w_0gt1,
            w_0lt1,
            norm1,
            diffs,
            block_diff_ac,
        );
    }
    malta_diff_map_scalar(lum0, lum1, w_0gt1, w_0lt1, norm1, diffs, block_diff_ac)
}

fn dispatch_malta_diff_map_lf(
    lum0: &ImageF,
    lum1: &ImageF,
    w_0gt1: f64,
    w_0lt1: f64,
    norm1: f64,
    diffs: &mut ImageF,
    block_diff_ac: &mut ImageF,
) -> Status {
    if let Some(target) = super::hwy::encoder_target() {
        return super::butteraugli_simd::malta_diff_map_lf_simd(
            target,
            lum0,
            lum1,
            w_0gt1,
            w_0lt1,
            norm1,
            diffs,
            block_diff_ac,
        );
    }
    malta_diff_map_lf_scalar(lum0, lum1, w_0gt1, w_0lt1, norm1, diffs, block_diff_ac)
}

fn dispatch_l2_diff_asymmetric(
    i0: &ImageF,
    i1: &ImageF,
    w_0gt1: f32,
    w_0lt1: f32,
    diffmap: &mut ImageF,
) {
    if let Some(target) = super::hwy::encoder_target() {
        super::butteraugli_simd::l2_diff_asymmetric_simd(target, i0, i1, w_0gt1, w_0lt1, diffmap);
        return;
    }
    l2_diff_asymmetric_scalar(i0, i1, w_0gt1, w_0lt1, diffmap);
}

fn dispatch_l2_diff(i0: &ImageF, i1: &ImageF, w: f32, diffmap: &mut ImageF) {
    if let Some(target) = super::hwy::encoder_target() {
        super::butteraugli_simd::l2_diff_simd(target, i0, i1, w, diffmap);
        return;
    }
    l2_diff_scalar(i0, i1, w, diffmap);
}

fn dispatch_set_l2_diff(i0: &ImageF, i1: &ImageF, w: f32, diffmap: &mut ImageF) {
    if let Some(target) = super::hwy::encoder_target() {
        super::butteraugli_simd::set_l2_diff_simd(target, i0, i1, w, diffmap);
        return;
    }
    set_l2_diff_scalar(i0, i1, w, diffmap);
}

#[expect(clippy::too_many_arguments, reason = "mirrors the source helper")]
fn dispatch_mask_psycho_image(
    pi0: &PsychoImage,
    pi1: &PsychoImage,
    xsize: usize,
    ysize: usize,
    params: &ButteraugliParams,
    blur_temp: &mut BlurTemp,
    mask: &mut ImageF,
    diff_ac: Option<&mut ImageF>,
) -> Status {
    if let Some(target) = super::hwy::encoder_target() {
        return super::butteraugli_simd::mask_psycho_image_simd(
            target, pi0, pi1, xsize, ysize, params, blur_temp, mask, diff_ac,
        );
    }
    mask_psycho_image_impl::<false>(pi0, pi1, xsize, ysize, params, blur_temp, mask, diff_ac)
}

fn dispatch_combine_channels_to_diffmap(
    mask: &ImageF,
    block_diff_dc: &Image3F,
    block_diff_ac: &Image3F,
    xmul: f32,
    result: &mut ImageF,
) -> Status {
    if let Some(target) = super::hwy::encoder_target() {
        return super::butteraugli_simd::combine_channels_to_diffmap_simd(
            target,
            mask,
            block_diff_dc,
            block_diff_ac,
            xmul,
            result,
        );
    }
    combine_channels_to_diffmap_impl::<false>(mask, block_diff_dc, block_diff_ac, xmul, result)
}

// ---------------------------------------------------------------------------
// High-level ButteraugliComparator and public functions

fn sub_sample_2x(input: &Image3F) -> StatusOr<Image3F> {
    let xs = input.xsize().div_ceil(2);
    let ys = input.ysize().div_ceil(2);
    let memory_manager = input.memory_manager();
    let mut retval = Image3F::create_in(xs, ys, memory_manager)?;
    for c in 0..3 {
        for y in 0..ys {
            let row = retval.plane_row_mut(c, y);
            for slot in row.iter_mut().take(xs) {
                *slot = 0.0;
            }
        }
    }
    for c in 0..3 {
        for y in 0..input.ysize() {
            let src = input.plane_row(c, y);
            let dst = retval.plane_row_mut(c, y / 2);
            for (x, &val) in src.iter().enumerate().take(input.xsize()) {
                dst[x / 2] = mul_add_f32(0.25f32, val, dst[x / 2]);
            }
        }
        if (input.xsize() & 1) != 0 {
            let last_column = retval.xsize() - 1;
            for y in 0..retval.ysize() {
                retval.plane_row_mut(c, y)[last_column] *= 2.0f32;
            }
        }
        if (input.ysize() & 1) != 0 {
            let last_row = retval.ysize() - 1;
            let xsize = retval.xsize();
            let row = retval.plane_row_mut(c, last_row);
            for slot in row.iter_mut().take(xsize) {
                *slot *= 2.0f32;
            }
        }
    }
    Ok(retval)
}

fn add_supersampled_2x(src: &ImageF, w: f32, dest: &mut ImageF) {
    let heuristic_mixing_value = 0.3f64;
    let mix = mul_add_f64(-heuristic_mixing_value, f64::from(w), 1.0f64);
    let xsize = dest.xsize();
    let ysize = dest.ysize();
    for y in 0..ysize {
        let src_row = src.row(y / 2);
        let dst_row = dest.row_mut(y);
        for x in 0..xsize {
            let scaled = (f64::from(dst_row[x]) * mix) as f32;
            dst_row[x] = mul_add_f32(w, src_row[x / 2], scaled);
        }
    }
}

pub struct ButteraugliComparator {
    xsize: usize,
    ysize: usize,
    params: ButteraugliParams,
    pi0: PsychoImage,
    temp: RefCell<Image3F>,
    blur_temp: RefCell<BlurTemp>,
    sub: Option<Box<ButteraugliComparator>>,
}

impl ButteraugliComparator {
    pub fn make(rgb0: &Image3F, params: ButteraugliParams) -> StatusOr<Self> {
        let xsize = rgb0.xsize();
        let ysize = rgb0.ysize();
        let memory_manager = rgb0.memory_manager();
        let temp = Image3F::create_in(xsize, ysize, memory_manager)?;
        let mut result = Self {
            xsize,
            ysize,
            params,
            pi0: PsychoImage::default(),
            temp: RefCell::new(temp),
            blur_temp: RefCell::new(BlurTemp::default()),
            sub: None,
        };
        if xsize < 8 || ysize < 8 {
            return Ok(result);
        }

        let mut xyb0 = Image3F::create_in(xsize, ysize, memory_manager)?;
        {
            let mut temp_ref = result.temp.borrow_mut();
            let mut blur_temp_ref = result.blur_temp.borrow_mut();
            dispatch_opsin_dynamics_image(
                rgb0,
                &params,
                &mut temp_ref,
                &mut blur_temp_ref,
                &mut xyb0,
            )?;
        }
        {
            let mut blur_temp_ref = result.blur_temp.borrow_mut();
            dispatch_separate_frequencies(&params, &mut blur_temp_ref, &xyb0, &mut result.pi0)?;
        }

        let subsampled_rgb0 = sub_sample_2x(rgb0)?;
        result.sub = Some(Box::new(Self::make(&subsampled_rgb0, params)?));
        Ok(result)
    }

    pub fn mask(&self, mask: &mut ImageF) -> Status {
        let mut blur_temp = self.blur_temp.borrow_mut();
        dispatch_mask_psycho_image(
            &self.pi0,
            &self.pi0,
            self.xsize,
            self.ysize,
            &self.params,
            &mut blur_temp,
            mask,
            None,
        )
    }

    pub fn diffmap(&self, rgb1: &Image3F, result: &mut ImageF) -> Status {
        let memory_manager = rgb1.memory_manager();
        if self.xsize < 8 || self.ysize < 8 {
            zero_fill_image(result);
            return Ok(());
        }
        let mut xyb1 = Image3F::create_in(self.xsize, self.ysize, memory_manager)?;
        {
            let mut temp = self.temp.borrow_mut();
            let mut blur_temp = self.blur_temp.borrow_mut();
            dispatch_opsin_dynamics_image(
                rgb1,
                &self.params,
                &mut temp,
                &mut blur_temp,
                &mut xyb1,
            )?;
        }
        self.diffmap_opsin_dynamics_image(&xyb1, result)?;
        if let Some(ref sub) = self.sub {
            if sub.xsize < 8 || sub.ysize < 8 {
                return Ok(());
            }
            let mut sub_xyb = Image3F::create_in(sub.xsize, sub.ysize, memory_manager)?;
            let subsampled_rgb1 = sub_sample_2x(rgb1)?;
            {
                let mut temp = sub.temp.borrow_mut();
                let mut blur_temp = sub.blur_temp.borrow_mut();
                dispatch_opsin_dynamics_image(
                    &subsampled_rgb1,
                    &self.params,
                    &mut temp,
                    &mut blur_temp,
                    &mut sub_xyb,
                )?;
            }
            let mut subresult = ImageF::default();
            sub.diffmap_opsin_dynamics_image(&sub_xyb, &mut subresult)?;
            add_supersampled_2x(&subresult, 0.5f32, result);
        }
        Ok(())
    }

    pub fn diffmap_opsin_dynamics_image(&self, xyb1: &Image3F, result: &mut ImageF) -> Status {
        let memory_manager = xyb1.memory_manager();
        if self.xsize < 8 || self.ysize < 8 {
            zero_fill_image(result);
            return Ok(());
        }
        let mut pi1 = PsychoImage::default();
        {
            let mut blur_temp = self.blur_temp.borrow_mut();
            dispatch_separate_frequencies(&self.params, &mut blur_temp, xyb1, &mut pi1)?;
        }
        *result = ImageF::create_in(self.xsize, self.ysize, 0, memory_manager)?;
        self.diffmap_psycho_image(&pi1, result)
    }

    pub fn diffmap_psycho_image(&self, pi1: &PsychoImage, diffmap: &mut ImageF) -> Status {
        let memory_manager = diffmap.memory_manager();
        if self.xsize < 8 || self.ysize < 8 {
            zero_fill_image(diffmap);
            return Ok(());
        }

        let hf_asymmetry = self.params.hf_asymmetry;
        let xmul = self.params.xmul;

        let mut diffs = ImageF::create_in(self.xsize, self.ysize, 0, memory_manager)?;
        let mut block_diff_ac = Image3F::create_in(self.xsize, self.ysize, memory_manager)?;
        for c in 0..3 {
            zero_fill_image(block_diff_ac.plane_mut(c));
        }

        let asym_d = f64::from(hf_asymmetry);
        let sqrt_asym_d = f64::from(hf_asymmetry.sqrt());
        dispatch_malta_diff_map(
            &self.pi0.uhf[1],
            &pi1.uhf[1],
            W_UHF_MALTA * asym_d,
            W_UHF_MALTA / asym_d,
            NORM1_UHF,
            &mut diffs,
            block_diff_ac.plane_mut(1),
        )?;
        dispatch_malta_diff_map(
            &self.pi0.uhf[0],
            &pi1.uhf[0],
            W_UHF_MALTA_X * asym_d,
            W_UHF_MALTA_X / asym_d,
            NORM1_UHF_X,
            &mut diffs,
            block_diff_ac.plane_mut(0),
        )?;
        dispatch_malta_diff_map_lf(
            &self.pi0.hf[1],
            &pi1.hf[1],
            W_HF_MALTA * sqrt_asym_d,
            W_HF_MALTA / sqrt_asym_d,
            NORM1_HF,
            &mut diffs,
            block_diff_ac.plane_mut(1),
        )?;
        dispatch_malta_diff_map_lf(
            &self.pi0.hf[0],
            &pi1.hf[0],
            W_HF_MALTA_X * sqrt_asym_d,
            W_HF_MALTA_X / sqrt_asym_d,
            NORM1_HF_X,
            &mut diffs,
            block_diff_ac.plane_mut(0),
        )?;
        dispatch_malta_diff_map_lf(
            self.pi0.mf.plane(1),
            pi1.mf.plane(1),
            W_MF_MALTA,
            W_MF_MALTA,
            NORM1_MF,
            &mut diffs,
            block_diff_ac.plane_mut(1),
        )?;
        dispatch_malta_diff_map_lf(
            self.pi0.mf.plane(0),
            pi1.mf.plane(0),
            W_MF_MALTA_X,
            W_MF_MALTA_X,
            NORM1_MF_X,
            &mut diffs,
            block_diff_ac.plane_mut(0),
        )?;

        let mut block_diff_dc = Image3F::create_in(self.xsize, self.ysize, memory_manager)?;
        for c in 0..3 {
            if c < 2 {
                dispatch_l2_diff_asymmetric(
                    &self.pi0.hf[c],
                    &pi1.hf[c],
                    (WMUL[c] * asym_d) as f32,
                    (WMUL[c] / asym_d) as f32,
                    block_diff_ac.plane_mut(c),
                );
            }
            dispatch_l2_diff(
                self.pi0.mf.plane(c),
                pi1.mf.plane(c),
                WMUL[3 + c] as f32,
                block_diff_ac.plane_mut(c),
            );
            dispatch_set_l2_diff(
                self.pi0.lf.plane(c),
                pi1.lf.plane(c),
                WMUL[6 + c] as f32,
                block_diff_dc.plane_mut(c),
            );
        }

        let mut mask = ImageF::default();
        {
            let mut blur_temp = self.blur_temp.borrow_mut();
            dispatch_mask_psycho_image(
                &self.pi0,
                pi1,
                self.xsize,
                self.ysize,
                &self.params,
                &mut blur_temp,
                &mut mask,
                Some(block_diff_ac.plane_mut(1)),
            )?;
        }

        dispatch_combine_channels_to_diffmap(&mask, &block_diff_dc, &block_diff_ac, xmul, diffmap)?;
        Ok(())
    }
}

pub fn butteraugli_score_from_diffmap(
    diffmap: &ImageF,
    _params: Option<&ButteraugliParams>,
) -> f64 {
    let mut retval = 0.0f32;
    for y in 0..diffmap.ysize() {
        let row = diffmap.row(y);
        for &v in row.iter().take(diffmap.xsize()) {
            retval = max_f32(retval, v);
        }
    }
    f64::from(retval)
}

fn butteraugli_diffmap_small(
    rgb0: &Image3F,
    rgb1: &Image3F,
    params: &ButteraugliParams,
    diffmap: &mut ImageF,
) -> Status {
    const MAX_DIM: usize = 8;
    let xsize = rgb0.xsize();
    let ysize = rgb0.ysize();
    let memory_manager = rgb0.memory_manager();
    let xborder = if xsize < MAX_DIM {
        (MAX_DIM - xsize) / 2
    } else {
        0
    };
    let yborder = if ysize < MAX_DIM {
        (MAX_DIM - ysize) / 2
    } else {
        0
    };
    let xscaled = MAX_DIM.max(xsize);
    let yscaled = MAX_DIM.max(ysize);
    let mut scaled0 = Image3F::create_in(xscaled, yscaled, memory_manager)?;
    let mut scaled1 = Image3F::create_in(xscaled, yscaled, memory_manager)?;
    for i in 0..3 {
        for y in 0..yscaled {
            for x in 0..xscaled {
                let x2 = (xsize - 1).min(x.saturating_sub(xborder));
                let y2 = (ysize - 1).min(y.saturating_sub(yborder));
                scaled0.plane_row_mut(i, y)[x] = rgb0.plane_row(i, y2)[x2];
                scaled1.plane_row_mut(i, y)[x] = rgb1.plane_row(i, y2)[x2];
            }
        }
    }
    let mut diffmap_scaled = ImageF::default();
    let ok = butteraugli_diffmap(&scaled0, &scaled1, params, &mut diffmap_scaled);
    *diffmap = ImageF::create_in(xsize, ysize, 0, memory_manager)?;
    for y in 0..ysize {
        for x in 0..xsize {
            diffmap.row_mut(y)[x] = diffmap_scaled.row(y + yborder)[x + xborder];
        }
    }
    ok
}

pub fn butteraugli_diffmap(
    rgb0: &Image3F,
    rgb1: &Image3F,
    params: &ButteraugliParams,
    diffmap: &mut ImageF,
) -> Status {
    let xsize = rgb0.xsize();
    let ysize = rgb0.ysize();
    if xsize < 1 || ysize < 1 {
        return Err(StatusCode::GenericError);
    }
    if xsize != rgb1.xsize() || ysize != rgb1.ysize() {
        return Err(StatusCode::GenericError);
    }
    if xsize < 8 || ysize < 8 {
        return butteraugli_diffmap_small(rgb0, rgb1, params, diffmap);
    }
    let butteraugli = ButteraugliComparator::make(rgb0, *params)?;
    butteraugli.diffmap(rgb1, diffmap)
}

pub fn butteraugli_interface(
    rgb0: &Image3F,
    rgb1: &Image3F,
    params: &ButteraugliParams,
    diffmap: &mut ImageF,
    diffvalue: &mut f64,
) -> Status {
    butteraugli_diffmap(rgb0, rgb1, params, diffmap)?;
    *diffvalue = butteraugli_score_from_diffmap(diffmap, Some(params));
    Ok(())
}

pub fn butteraugli_interface_in_place(
    mut rgb0: Image3F,
    mut rgb1: Image3F,
    params: &ButteraugliParams,
    diffmap: &mut ImageF,
    diffvalue: &mut f64,
) -> Status {
    let xsize = rgb0.xsize();
    let ysize = rgb0.ysize();
    if xsize < 1 || ysize < 1 || xsize != rgb1.xsize() || ysize != rgb1.ysize() {
        return Err(StatusCode::GenericError);
    }
    if xsize < 8 || ysize < 8 {
        let ok = butteraugli_diffmap_small(&rgb0, &rgb1, params, diffmap);
        *diffvalue = butteraugli_score_from_diffmap(diffmap, Some(params));
        return ok;
    }
    let mut subdiffmap = ImageF::default();
    if xsize >= 15 && ysize >= 15 {
        let mut rgb0_sub = sub_sample_2x(&rgb0)?;
        let mut rgb1_sub = sub_sample_2x(&rgb1)?;
        if let Some(target) = super::hwy::encoder_target() {
            super::butteraugli_simd::butteraugli_diffmap_in_place_simd(
                target,
                &mut rgb0_sub,
                &mut rgb1_sub,
                params,
                &mut subdiffmap,
            )?;
        } else {
            butteraugli_diffmap_in_place_scalar(
                &mut rgb0_sub,
                &mut rgb1_sub,
                params,
                &mut subdiffmap,
            )?;
        }
    }
    if let Some(target) = super::hwy::encoder_target() {
        super::butteraugli_simd::butteraugli_diffmap_in_place_simd(
            target, &mut rgb0, &mut rgb1, params, diffmap,
        )?;
    } else {
        butteraugli_diffmap_in_place_scalar(&mut rgb0, &mut rgb1, params, diffmap)?;
    }
    if xsize >= 15 && ysize >= 15 {
        add_supersampled_2x(&subdiffmap, 0.5f32, diffmap);
    }
    *diffvalue = butteraugli_score_from_diffmap(diffmap, Some(params));
    Ok(())
}

pub fn butteraugli_fuzzy_class(score: f64) -> f64 {
    let fuzzy_width_up = 4.8f64;
    let fuzzy_width_down = 4.8f64;
    let m0 = 2.0f64;
    let scaler = 0.7777f64;
    if score < 1.0 {
        let mut val = m0 / (1.0 + ((score - 1.0) * fuzzy_width_down).exp());
        val -= 1.0;
        val *= 2.0 - scaler;
        val += scaler;
        val
    } else {
        let mut val = m0 / (1.0 + ((score - 1.0) * fuzzy_width_up).exp());
        val *= scaler;
        val
    }
}

pub fn butteraugli_fuzzy_inverse(seek: f64) -> f64 {
    let mut pos = 0.0f64;
    let mut range = 1.0f64;
    while range >= 1e-10 {
        let cur = butteraugli_fuzzy_class(pos);
        if cur < seek {
            pos -= range;
        } else {
            pos += range;
        }
        range *= 0.5;
    }
    pos
}

fn score_to_rgb(mut score: f64, good_threshold: f64, bad_threshold: f64) -> [f32; 3] {
    const HEATMAP: [[f64; 3]; 12] = [
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 1.0],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 0.0, 1.0],
        [0.5, 0.5, 1.0],
        [1.0, 0.5, 0.5],
        [1.0, 1.0, 0.5],
        [1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
    ];
    if score < good_threshold {
        score = (score / good_threshold) * 0.3;
    } else if score < bad_threshold {
        score = 0.3 + (score - good_threshold) / (bad_threshold - good_threshold) * 0.15;
    } else {
        score = 0.45 + (score - bad_threshold) / (bad_threshold * 12.0) * 0.5;
    }
    let table_size = HEATMAP.len();
    score = clamp_f64(
        score * (table_size - 1) as f64,
        0.0,
        (table_size - 2) as f64,
    );
    let ix = (score as i32).clamp(0, (table_size - 2) as i32) as usize;
    let mix = score - ix as f64;
    let mut rgb = [0.0f32; 3];
    for i in 0..3 {
        let v = mul_add_f64(mix, HEATMAP[ix + 1][i], (1.0 - mix) * HEATMAP[ix][i]);
        rgb[i] = v.powf(0.5) as f32;
    }
    rgb
}

pub fn create_heat_map_image(
    distmap: &ImageF,
    good_threshold: f64,
    bad_threshold: f64,
) -> StatusOr<Image3F> {
    let memory_manager = distmap.memory_manager();
    let mut heatmap = Image3F::create_in(distmap.xsize(), distmap.ysize(), memory_manager)?;
    for y in 0..distmap.ysize() {
        let row_distmap = distmap.row(y);
        for (x, &d) in row_distmap.iter().enumerate().take(distmap.xsize()) {
            let rgb = score_to_rgb(f64::from(d), good_threshold, bad_threshold);
            heatmap.plane_row_mut(0, y)[x] = rgb[0];
            heatmap.plane_row_mut(1, y)[x] = rgb[1];
            heatmap.plane_row_mut(2, y)[x] = rgb[2];
        }
    }
    Ok(heatmap)
}
