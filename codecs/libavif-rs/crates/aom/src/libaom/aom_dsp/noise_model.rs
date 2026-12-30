/*
 * Copyright (c) 2017, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/aom_dsp/noise_model.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use ::core::mem::MaybeUninit;

use crate::aom_dsp::noise_util::{
    aom_noise_psd_get_default_value, aom_noise_tx_filter, aom_noise_tx_forward, aom_noise_tx_free,
    aom_noise_tx_inverse, aom_noise_tx_malloc,
};
use crate::aom_mem::aom_mem::{aom_free, aom_malloc, aom_memalign};
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct index_and_score_t {
    pub index: i32,
    pub score: f32,
}

pub const kLowPolyNumParams: i32 = 3;

#[forbid(unsafe_code)]
mod core {
    use ::core::cmp::Ordering;
    use ::core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::{clamp, fclamp};
    use crate::aom_dsp::mathutils::linsolve;
    use crate::platform::c_assert;
    use crate::types::{
        aom_film_grain_t, aom_noise_model_params_t, AOM_NOISE_SHAPE_DIAMOND,
        AOM_NOISE_SHAPE_SQUARE, PI,
    };

    use super::{index_and_score_t, kLowPolyNumParams};

    pub(super) const K_MAX_LAG: i32 = 4;
    pub(super) const K_LOW_POLY_PARAMS: usize = kLowPolyNumParams as usize;

    #[derive(Clone, Copy)]
    pub(super) enum PlaneSamples<'a> {
        U8(&'a [u8]),
        U16(&'a [u16]),
    }

    impl<'a> PlaneSamples<'a> {
        #[inline]
        fn get(self, idx: usize) -> f64 {
            match self {
                Self::U8(s) => s[idx] as f64,
                Self::U16(s) => s[idx] as f64,
            }
        }
    }

    #[inline]
    pub(super) fn multiply_mat(
        m1: &[f64],
        m2: &[f64],
        res: &mut [f64],
        m1_rows: usize,
        inner_dim: usize,
        m2_cols: usize,
    ) {
        let mut out_idx = 0usize;
        for row in 0..m1_rows {
            for col in 0..m2_cols {
                let mut sum = 0.0f64;
                for inner in 0..inner_dim {
                    sum += m1[row * inner_dim + inner] * m2[inner * m2_cols + col];
                }
                res[out_idx] = sum;
                out_idx += 1;
            }
        }
    }

    pub(super) fn get_block_mean(
        data: PlaneSamples<'_>,
        w: i32,
        h: i32,
        stride: usize,
        x_o: i32,
        y_o: i32,
        block_size: i32,
    ) -> f64 {
        let max_h = (h - y_o).min(block_size) as usize;
        let max_w = (w - x_o).min(block_size) as usize;
        let xo = x_o as usize;
        let yo = y_o as usize;
        let mut block_mean = 0.0f64;
        for y in 0..max_h {
            let row = (yo + y) * stride + xo;
            for x in 0..max_w {
                block_mean += data.get(row + x);
            }
        }
        block_mean / (max_w * max_h) as f64
    }

    pub(super) fn get_noise_var(
        data: PlaneSamples<'_>,
        denoised: PlaneSamples<'_>,
        stride: usize,
        w: i32,
        h: i32,
        x_o: i32,
        y_o: i32,
        block_size_x: i32,
        block_size_y: i32,
    ) -> f64 {
        let max_h = (h - y_o).min(block_size_y) as usize;
        let max_w = (w - x_o).min(block_size_x) as usize;
        let xo = x_o as usize;
        let yo = y_o as usize;
        let mut noise_var = 0.0f64;
        let mut noise_mean = 0.0f64;
        for y in 0..max_h {
            let row = (yo + y) * stride + xo;
            for x in 0..max_w {
                let noise = data.get(row + x) - denoised.get(row + x);
                noise_mean += noise;
                noise_var += noise * noise;
            }
        }
        let count = (max_w * max_h) as f64;
        noise_mean /= count;
        noise_var / count - noise_mean * noise_mean
    }

    pub(super) fn equation_system_solve(
        a_src: &[f64],
        b_src: &[f64],
        x_dst: &mut [f64],
        n: usize,
    ) -> i32 {
        if crate::platform::faults::fails() {
            eprintln!("Unable to allocate temp values of size {n}x{n}");
            return 0;
        }
        let mut b = Vec::new();
        let mut a = Vec::new();
        if b.try_reserve_exact(n).is_err() || a.try_reserve_exact(n * n).is_err() {
            eprintln!("Unable to allocate temp values of size {n}x{n}");
            return 0;
        }
        b.extend_from_slice(&b_src[..n]);
        a.extend_from_slice(&a_src[..n * n]);

        let ret = if n == 0 {
            1
        } else {
            linsolve(n, &mut a, n, &mut b, &mut x_dst[..n])
        };
        if ret == 0 {
            return 0;
        }
        for &v in &x_dst[..n] {
            if (v as f32).is_nan() {
                return 0;
            }
        }
        1
    }

    pub(super) fn equation_system_add(
        dst_a: &mut [f64],
        dst_b: &mut [f64],
        src_a: &[f64],
        src_b: &[f64],
        n: usize,
    ) {
        for i in 0..n {
            for j in 0..n {
                dst_a[i * n + j] += src_a[i * n + j];
            }
            dst_b[i] += src_b[i];
        }
    }

    pub(super) fn num_coeffs(params: aom_noise_model_params_t) -> i32 {
        let n = 2 * params.lag + 1;
        match params.shape as u32 {
            AOM_NOISE_SHAPE_DIAMOND => params.lag * (params.lag + 1),
            AOM_NOISE_SHAPE_SQUARE => (n * n) / 2,
            _ => 0,
        }
    }

    pub(super) fn set_chroma_coefficient_fallback_soln(
        a: &[f64],
        b: &[f64],
        x: &mut [f64],
        n: usize,
    ) {
        const K_TOLERANCE: f64 = 1e-6f64;
        let last = n - 1;
        x[..n].fill(0.0f64);
        if a[last * n + last].abs() > K_TOLERANCE {
            x[last] = b[last] / a[last * n + last];
        }
    }

    pub(super) fn noise_strength_lut_eval(points: &[[f64; 2]], x: f64) -> f64 {
        if x < points[0][0] {
            return points[0][1];
        }
        for i in 0..points.len() - 1 {
            if x >= points[i][0] && x <= points[i + 1][0] {
                let a = (x - points[i][0]) / (points[i + 1][0] - points[i][0]);
                return points[i + 1][1] * a + points[i][1] * (1.0f64 - a);
            }
        }
        points[points.len() - 1][1]
    }

    #[inline]
    pub(super) fn noise_strength_solver_get_bin_index(
        min_intensity: f64,
        max_intensity: f64,
        num_bins: i32,
        value: f64,
    ) -> f64 {
        let val = fclamp(value, min_intensity, max_intensity);
        let range = max_intensity - min_intensity;
        (num_bins - 1) as f64 * (val - min_intensity) / range
    }

    #[inline]
    pub(super) fn noise_strength_solver_get_value(
        eqns_x: &[f64],
        min_intensity: f64,
        max_intensity: f64,
        num_bins: i32,
        x: f64,
    ) -> f64 {
        let bin = noise_strength_solver_get_bin_index(min_intensity, max_intensity, num_bins, x);
        let bin_i0 = bin.floor() as i32;
        let bin_i1 = (num_bins - 1).min(bin_i0 + 1);
        let a = bin - bin_i0 as f64;
        (1.0f64 - a) * eqns_x[bin_i0 as usize] + a * eqns_x[bin_i1 as usize]
    }

    #[inline]
    pub(super) fn noise_strength_solver_get_center(
        min_intensity: f64,
        max_intensity: f64,
        num_bins: i32,
        i: i32,
    ) -> f64 {
        let range = max_intensity - min_intensity;
        i as f64 / (num_bins - 1) as f64 * range + min_intensity
    }

    pub(super) fn noise_strength_solver_add_measurement(
        a_mat: &mut [f64],
        b_vec: &mut [f64],
        min_intensity: f64,
        max_intensity: f64,
        num_bins: i32,
        total: &mut f64,
        num_equations: &mut i32,
        block_mean: f64,
        noise_std: f64,
    ) {
        let bin =
            noise_strength_solver_get_bin_index(min_intensity, max_intensity, num_bins, block_mean);
        let bin_i0 = bin.floor() as usize;
        let bin_i1 = ((num_bins - 1) as usize).min(bin_i0 + 1);
        let a = bin - bin_i0 as f64;
        let n = num_bins as usize;
        a_mat[bin_i0 * n + bin_i0] += (1.0f64 - a) * (1.0f64 - a);
        a_mat[bin_i1 * n + bin_i0] += a * (1.0f64 - a);
        a_mat[bin_i1 * n + bin_i1] += a * a;
        a_mat[bin_i0 * n + bin_i1] += a * (1.0f64 - a);
        b_vec[bin_i0] += (1.0f64 - a) * noise_std;
        b_vec[bin_i1] += a * noise_std;
        *total += noise_std;
        *num_equations += 1;
    }

    pub(super) fn noise_strength_solver_solve(
        orig_a: &[f64],
        b_vec: &mut [f64],
        x_vec: &mut [f64],
        num_bins: usize,
        num_equations: i32,
        total: f64,
    ) -> i32 {
        let n = num_bins;
        let k_alpha = 2.0f64 * num_equations as f64 / n as f64;
        if crate::platform::faults::fails() {
            eprintln!("Unable to allocate copy of A");
            return 0;
        }
        let mut a = Vec::new();
        if a.try_reserve_exact(n * n).is_err() {
            eprintln!("Unable to allocate copy of A");
            return 0;
        }
        a.extend_from_slice(&orig_a[..n * n]);

        for i in 0..n {
            let i_lo = i.saturating_sub(1);
            let i_hi = (n - 1).min(i + 1);
            a[i * n + i_lo] -= k_alpha;
            a[i * n + i] += 2.0f64 * k_alpha;
            a[i * n + i_hi] -= k_alpha;
        }
        let mean = total / num_equations as f64;
        for i in 0..n {
            a[i * n + i] += 1.0f64 / 8192.0f64;
            b_vec[i] += mean / 8192.0f64;
        }
        equation_system_solve(&a, b_vec, x_vec, n)
    }

    fn update_piecewise_linear_residual(
        eqns_x: &[f64],
        min_intensity: f64,
        max_intensity: f64,
        num_bins: i32,
        points: &[[f64; 2]],
        residual: &mut [f64],
        start: i32,
        end: i32,
    ) {
        let dx = 255.0f64 / num_bins as f64;
        let num_points = points.len() as i32;
        let i_start = start.max(1);
        let i_end = end.min(num_points - 1);
        let mut i = i_start;
        while i < i_end {
            let iu = i as usize;
            let lower = (noise_strength_solver_get_bin_index(
                min_intensity,
                max_intensity,
                num_bins,
                points[iu - 1][0],
            )
            .floor() as i32)
                .max(0);
            let upper = (noise_strength_solver_get_bin_index(
                min_intensity,
                max_intensity,
                num_bins,
                points[iu + 1][0],
            )
            .ceil() as i32)
                .min(num_bins - 1);
            let mut r = 0.0f64;
            for j in lower..upper + 1 {
                let x = noise_strength_solver_get_center(min_intensity, max_intensity, num_bins, j);
                if x < points[iu - 1][0] || x >= points[iu + 1][0] {
                    continue;
                }
                let y = eqns_x[j as usize];
                let a = (x - points[iu - 1][0]) / (points[iu + 1][0] - points[iu - 1][0]);
                let estimate_y = points[iu - 1][1] * (1.0f64 - a) + points[iu + 1][1] * a;
                r += (y - estimate_y).abs();
            }
            residual[iu] = r * dx;
            i += 1;
        }
    }

    pub(super) fn fit_piecewise(
        eqns_x: &[f64],
        min_intensity: f64,
        max_intensity: f64,
        num_bins: i32,
        mut max_output_points: i32,
        points: &mut [[f64; 2]],
    ) -> Option<usize> {
        let nb = num_bins as usize;
        let k_tolerance = max_intensity * 0.00625f64 / 255.0f64;
        for i in 0..nb {
            points[i][0] =
                noise_strength_solver_get_center(min_intensity, max_intensity, num_bins, i as i32);
            points[i][1] = eqns_x[i];
        }
        if max_output_points < 0 {
            max_output_points = num_bins;
        }
        if crate::platform::faults::fails() {
            return None;
        }
        let mut residual = Vec::new();
        residual.try_reserve_exact(nb).ok()?;
        residual.resize(nb, 0.0f64);

        let mut num_points = nb;
        update_piecewise_linear_residual(
            eqns_x,
            min_intensity,
            max_intensity,
            num_bins,
            &points[..num_points],
            &mut residual,
            0,
            num_bins,
        );
        while num_points > 2 {
            let mut min_index = 1usize;
            for j in 1..num_points - 1 {
                if residual[j] < residual[min_index] {
                    min_index = j;
                }
            }
            let dx = points[min_index + 1][0] - points[min_index - 1][0];
            let avg_residual = residual[min_index] / dx;
            if num_points as i32 <= max_output_points && avg_residual > k_tolerance {
                break;
            }
            points.copy_within(min_index + 1..num_points, min_index);
            num_points -= 1;
            update_piecewise_linear_residual(
                eqns_x,
                min_intensity,
                max_intensity,
                num_bins,
                &points[..num_points],
                &mut residual,
                min_index as i32 - 1,
                min_index as i32 + 1,
            );
        }
        Some(num_points)
    }

    pub(super) fn flat_block_finder_init_matrices(
        block_size: usize,
        a_out: &mut [f64],
        ata_inv_out: &mut [f64],
    ) -> i32 {
        let mut eqns_a = [0.0f64; K_LOW_POLY_PARAMS * K_LOW_POLY_PARAMS];
        let mut eqns_b = [0.0f64; K_LOW_POLY_PARAMS];
        let mut eqns_x = [0.0f64; K_LOW_POLY_PARAMS];
        let half = block_size as f64 / 2.0f64;

        for y in 0..block_size {
            let yd = (y as f64 - half) / half;
            for x in 0..block_size {
                let xd = (x as f64 - half) / half;
                let coords = [yd, xd, 1.0f64];
                let row = y * block_size + x;
                a_out[K_LOW_POLY_PARAMS * row] = yd;
                a_out[K_LOW_POLY_PARAMS * row + 1] = xd;
                a_out[K_LOW_POLY_PARAMS * row + 2] = 1.0f64;
                for i in 0..K_LOW_POLY_PARAMS {
                    for j in 0..K_LOW_POLY_PARAMS {
                        eqns_a[K_LOW_POLY_PARAMS * i + j] += coords[i] * coords[j];
                    }
                }
            }
        }
        for i in 0..K_LOW_POLY_PARAMS {
            eqns_b.fill(0.0f64);
            eqns_b[i] = 1.0f64;
            let ret = equation_system_solve(&eqns_a, &eqns_b, &mut eqns_x, K_LOW_POLY_PARAMS);
            if ret == 0 {
                return 0;
            }
            for j in 0..K_LOW_POLY_PARAMS {
                ata_inv_out[j * K_LOW_POLY_PARAMS + i] = eqns_x[j];
            }
        }
        1
    }

    pub(super) fn flat_block_finder_extract_block(
        a: &[f64],
        ata_inv: &[f64],
        block_size: i32,
        normalization: f64,
        data: PlaneSamples<'_>,
        w: i32,
        h: i32,
        stride: usize,
        offsx: i32,
        offsy: i32,
        plane: &mut [f64],
        block: &mut [f64],
    ) {
        let bs = block_size as usize;
        let n = bs * bs;
        for yi in 0..block_size {
            let y = clamp(offsy + yi, 0, h - 1) as usize;
            let row_base = yi as usize * bs;
            for xi in 0..block_size {
                let x = clamp(offsx + xi, 0, w - 1) as usize;
                block[row_base + xi as usize] = data.get(y * stride + x) / normalization;
            }
        }
        let mut ata_inv_b = [0.0f64; K_LOW_POLY_PARAMS];
        let mut plane_coords = [0.0f64; K_LOW_POLY_PARAMS];
        multiply_mat(block, a, &mut ata_inv_b, 1, n, K_LOW_POLY_PARAMS);
        multiply_mat(
            ata_inv,
            &ata_inv_b,
            &mut plane_coords,
            K_LOW_POLY_PARAMS,
            K_LOW_POLY_PARAMS,
            1,
        );
        multiply_mat(a, &plane_coords, plane, n, K_LOW_POLY_PARAMS, 1);
        for i in 0..n {
            block[i] -= plane[i];
        }
    }

    pub(super) fn flat_block_finder_run(
        a: &[f64],
        ata_inv: &[f64],
        block_size: i32,
        normalization: f64,
        data: PlaneSamples<'_>,
        w: i32,
        h: i32,
        stride: usize,
        flat_blocks: &mut [u8],
    ) -> i32 {
        let bs = block_size as usize;
        let n = bs * bs;
        const K_TRACE_THRESHOLD: f64 = 0.15f64 / (32 * 32) as f64;
        const K_RATIO_THRESHOLD: f64 = 1.25f64;
        const K_NORM_THRESHOLD: f64 = 0.08f64 / (32 * 32) as f64;
        let k_var_threshold = 0.005f64 / n as f64;
        let num_blocks_w = ((w + block_size - 1) / block_size) as usize;
        let num_blocks_h = ((h + block_size - 1) / block_size) as usize;
        let total_blocks = num_blocks_w * num_blocks_h;

        if crate::platform::faults::fails() {
            eprintln!("Failed to allocate memory for block of size {n}");
            return -1;
        }
        let mut plane = Vec::new();
        let mut block = Vec::new();
        let mut scores = Vec::new();
        if plane.try_reserve_exact(n).is_err()
            || block.try_reserve_exact(n).is_err()
            || scores.try_reserve_exact(total_blocks).is_err()
        {
            eprintln!("Failed to allocate memory for block of size {n}");
            return -1;
        }
        plane.resize(n, 0.0f64);
        block.resize(n, 0.0f64);

        let mut num_flat = 0i32;
        let inner_area = ((block_size - 2) * (block_size - 2)) as f64;
        const WEIGHTS: [f64; 5] = [-6682.0f64, -0.2056f64, 13087.0f64, -12434.0f64, 2.5694f64];

        for by in 0..num_blocks_h {
            for bx in 0..num_blocks_w {
                flat_block_finder_extract_block(
                    a,
                    ata_inv,
                    block_size,
                    normalization,
                    data,
                    w,
                    h,
                    stride,
                    (bx as i32) * block_size,
                    (by as i32) * block_size,
                    &mut plane,
                    &mut block,
                );
                let mut gxx = 0.0f64;
                let mut gxy = 0.0f64;
                let mut gyy = 0.0f64;
                let mut mean = 0.0f64;
                let mut var = 0.0f64;
                for yi in 1..bs - 1 {
                    for xi in 1..bs - 1 {
                        let gx = (block[yi * bs + xi + 1] - block[yi * bs + xi - 1]) / 2.0f64;
                        let gy = (block[(yi + 1) * bs + xi] - block[(yi - 1) * bs + xi]) / 2.0f64;
                        gxx += gx * gx;
                        gxy += gx * gy;
                        gyy += gy * gy;
                        let value = block[yi * bs + xi];
                        mean += value;
                        var += value * value;
                    }
                }
                mean /= inner_area;
                gxx /= inner_area;
                gxy /= inner_area;
                gyy /= inner_area;
                var = var / inner_area - mean * mean;
                let trace = gxx + gyy;
                let det = gxx * gyy - gxy * gxy;
                let disc = (trace * trace - 4.0f64 * det).sqrt();
                let e1 = (trace + disc) / 2.0f64;
                let e2 = (trace - disc) / 2.0f64;
                let norm = e1;
                let ratio = e1 / if e2 > 1e-6f64 { e2 } else { 1e-6f64 };
                let is_flat = trace < K_TRACE_THRESHOLD
                    && ratio < K_RATIO_THRESHOLD
                    && norm < K_NORM_THRESHOLD
                    && var > k_var_threshold;
                let mut sum_weights = WEIGHTS[0] * var
                    + WEIGHTS[1] * ratio
                    + WEIGHTS[2] * trace
                    + WEIGHTS[3] * norm
                    + WEIGHTS[4];
                sum_weights = fclamp(sum_weights, -25.0f64, 100.0f64);
                let score = (1.0f64 / (1.0f64 + (-sum_weights).exp())) as f32;
                let idx = by * num_blocks_w + bx;
                flat_blocks[idx] = if is_flat { 255 } else { 0 };
                scores.push(index_and_score_t {
                    index: idx as i32,
                    score: if var > k_var_threshold { score } else { 0.0f32 },
                });
                if is_flat {
                    num_flat += 1;
                }
            }
        }

        scores.sort_by(|lhs, rhs| {
            let diff = lhs.score - rhs.score;
            if diff < 0.0f32 {
                Ordering::Less
            } else if diff > 0.0f32 {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        });
        let top_nth_percentile = (total_blocks as i32 * 90 / 100) as usize;
        let score_threshold = scores[top_nth_percentile].score;
        for entry in &scores {
            if entry.score >= score_threshold {
                let idx = entry.index as usize;
                if flat_blocks[idx] == 0 {
                    num_flat += 1;
                }
                flat_blocks[idx] |= 1;
            }
        }
        num_flat
    }

    pub(super) fn init_model_coords(
        params: aom_noise_model_params_t,
        coords: &mut [[i32; 2]],
    ) -> bool {
        let lag = params.lag;
        let mut i = 0usize;
        let mut y = -lag;
        while y <= 0 {
            let max_x = if y == 0 { -1 } else { lag };
            let mut x = -lag;
            while x <= max_x {
                match params.shape as u32 {
                    AOM_NOISE_SHAPE_DIAMOND => {
                        if x.abs() <= y + lag {
                            coords[i] = [x, y];
                            i += 1;
                        }
                    }
                    AOM_NOISE_SHAPE_SQUARE => {
                        coords[i] = [x, y];
                        i += 1;
                    }
                    _ => {
                        eprintln!("Invalid shape");
                        return false;
                    }
                }
                x += 1;
            }
            y += 1;
        }
        c_assert!(
            i == coords.len(),
            c"i == n",
            c"upstream/aom/aom_dsp/noise_model.c",
            756,
            c"aom_noise_model_init"
        );
        true
    }

    fn extract_ar_row(
        coords: &[[i32; 2]],
        data: PlaneSamples<'_>,
        denoised: PlaneSamples<'_>,
        stride: usize,
        sub_log2: [i32; 2],
        alt: Option<(PlaneSamples<'_>, PlaneSamples<'_>, usize)>,
        x: i32,
        y: i32,
        buffer: &mut [f64],
    ) -> f64 {
        for (i, &[cx, cy]) in coords.iter().enumerate() {
            let x_i = (x + cx) as usize;
            let y_i = (y + cy) as usize;
            let idx = y_i * stride + x_i;
            buffer[i] = data.get(idx) - denoised.get(idx);
        }
        let cur_idx = (y as usize) * stride + (x as usize);
        let val = data.get(cur_idx) - denoised.get(cur_idx);
        if let Some((alt_data, alt_denoised, alt_stride)) = alt {
            let mut avg_data = 0.0f64;
            let mut avg_denoised = 0.0f64;
            let mut num_samples = 0i32;
            let h_step = 1i32 << sub_log2[1];
            let w_step = 1i32 << sub_log2[0];
            for dy_i in 0..h_step {
                let y_up = ((y << sub_log2[1]) + dy_i) as usize;
                for dx_i in 0..w_step {
                    let x_up = ((x << sub_log2[0]) + dx_i) as usize;
                    let idx = y_up * alt_stride + x_up;
                    avg_data += alt_data.get(idx);
                    avg_denoised += alt_denoised.get(idx);
                    num_samples += 1;
                }
            }
            buffer[coords.len()] = (avg_data - avg_denoised) / num_samples as f64;
        }
        val
    }

    pub(super) fn add_block_observations(
        lag: i32,
        bit_depth: i32,
        coords: &[[i32; 2]],
        a_mat: &mut [f64],
        b_vec: &mut [f64],
        eqns_n: usize,
        num_observations: &mut i32,
        data: PlaneSamples<'_>,
        denoised: PlaneSamples<'_>,
        w: i32,
        h: i32,
        stride: usize,
        sub_log2: [i32; 2],
        alt: Option<(PlaneSamples<'_>, PlaneSamples<'_>, usize)>,
        flat_blocks: &[u8],
        block_size: i32,
        num_blocks_w: i32,
        num_blocks_h: i32,
    ) -> i32 {
        let num_coords = coords.len();
        let normalization = ((1 << bit_depth) - 1) as f64;
        let norm_sq = normalization * normalization;
        if crate::platform::faults::fails() {
            eprintln!("Unable to allocate buffer of size {}", num_coords + 1);
            return 0;
        }
        let mut buffer = Vec::new();
        if buffer.try_reserve_exact(num_coords + 1).is_err() {
            eprintln!("Unable to allocate buffer of size {}", num_coords + 1);
            return 0;
        }
        buffer.resize(num_coords + 1, 0.0f64);

        let bs_x = block_size >> sub_log2[0];
        let bs_y = block_size >> sub_log2[1];
        let wc = w >> sub_log2[0];
        let hc = h >> sub_log2[1];

        for by in 0..num_blocks_h {
            let y_o = by * bs_y;
            for bx in 0..num_blocks_w {
                let x_o = bx * bs_x;
                let fb_idx = (by * num_blocks_w + bx) as usize;
                if flat_blocks[fb_idx] == 0 {
                    continue;
                }
                let y_start = if by > 0 && flat_blocks[((by - 1) * num_blocks_w + bx) as usize] != 0
                {
                    0
                } else {
                    lag
                };
                let x_start = if bx > 0 && flat_blocks[(by * num_blocks_w + bx - 1) as usize] != 0 {
                    0
                } else {
                    lag
                };
                let y_end = (hc - by * bs_y).min(bs_y);
                let right_limit = if bx + 1 < num_blocks_w
                    && flat_blocks[(by * num_blocks_w + bx + 1) as usize] != 0
                {
                    bs_x
                } else {
                    bs_x - lag
                };
                let x_end = (wc - bx * bs_x - lag).min(right_limit);

                let mut y = y_start;
                while y < y_end {
                    let mut x = x_start;
                    while x < x_end {
                        let val = extract_ar_row(
                            coords,
                            data,
                            denoised,
                            stride,
                            sub_log2,
                            alt,
                            x + x_o,
                            y + y_o,
                            &mut buffer,
                        );
                        let buf = &buffer[..eqns_n];
                        for i in 0..eqns_n {
                            let bi = buf[i];
                            let a_row = &mut a_mat[i * eqns_n..i * eqns_n + eqns_n];
                            for (a_slot, &bj) in a_row.iter_mut().zip(buf) {
                                *a_slot += bi * bj / norm_sq;
                            }
                            b_vec[i] += bi * val / norm_sq;
                        }
                        *num_observations += 1;
                        x += 1;
                    }
                    y += 1;
                }
            }
        }
        1
    }

    pub(super) fn add_noise_std_observations(
        c: usize,
        num_coords: usize,
        coeffs: &[f64],
        luma_x: &[f64],
        luma_min: f64,
        luma_max: f64,
        luma_num_bins: i32,
        luma_gain: f64,
        noise_gain: f64,
        solver_a: &mut [f64],
        solver_b: &mut [f64],
        solver_min: f64,
        solver_max: f64,
        solver_num_bins: i32,
        solver_total: &mut f64,
        solver_num_equations: &mut i32,
        data: PlaneSamples<'_>,
        denoised: PlaneSamples<'_>,
        w: i32,
        h: i32,
        stride: usize,
        sub_log2: [i32; 2],
        alt_data: Option<(PlaneSamples<'_>, usize)>,
        flat_blocks: &[u8],
        block_size: i32,
        num_blocks_w: i32,
        num_blocks_h: i32,
    ) {
        let bs_x = block_size >> sub_log2[0];
        let bs_y = block_size >> sub_log2[1];
        let wc = w >> sub_log2[0];
        let hc = h >> sub_log2[1];

        for by in 0..num_blocks_h {
            let y_o = by * bs_y;
            for bx in 0..num_blocks_w {
                let x_o = bx * bs_x;
                if flat_blocks[(by * num_blocks_w + bx) as usize] == 0 {
                    continue;
                }
                let num_samples_h = (hc - by * bs_y).min(bs_y);
                let num_samples_w = (wc - bx * bs_x).min(bs_x);
                if num_samples_w * num_samples_h > block_size {
                    let (mean_plane, mean_stride) = match alt_data {
                        Some((p, s)) => (p, s),
                        None => (data, stride),
                    };
                    let block_mean = get_block_mean(
                        mean_plane,
                        w,
                        h,
                        mean_stride,
                        x_o << sub_log2[0],
                        y_o << sub_log2[1],
                        block_size,
                    );
                    let noise_var =
                        get_noise_var(data, denoised, stride, wc, hc, x_o, y_o, bs_x, bs_y);
                    let luma_strength = if c > 0 {
                        luma_gain
                            * noise_strength_solver_get_value(
                                luma_x,
                                luma_min,
                                luma_max,
                                luma_num_bins,
                                block_mean,
                            )
                    } else {
                        0.0f64
                    };
                    let corr = if c > 0 { coeffs[num_coords] } else { 0.0f64 };
                    let diff_var = noise_var - (corr * luma_strength).powf(2.0f64);
                    let floor_var = noise_var / 16.0f64;
                    let uncorr_std = (if floor_var > diff_var {
                        floor_var
                    } else {
                        diff_var
                    })
                    .sqrt();
                    let adjusted_strength = uncorr_std / noise_gain;
                    noise_strength_solver_add_measurement(
                        solver_a,
                        solver_b,
                        solver_min,
                        solver_max,
                        solver_num_bins,
                        solver_total,
                        solver_num_equations,
                        block_mean,
                        adjusted_strength,
                    );
                }
            }
        }
    }

    pub(super) fn is_noise_model_different(
        bit_depth: i32,
        latest_x: &[f64],
        combined_x: &[f64],
        latest_s_a: &[f64],
        latest_s_x: &[f64],
        combined_s_x: &[f64],
        num_bins: usize,
    ) -> bool {
        const K_COEFF_THRESHOLD: f64 = 0.9f64;
        let k_strength_threshold = 0.005f64 * (1 << (bit_depth - 8)) as f64;

        let mut c_sum = 0.0f64;
        let mut a_len = 0.0f64;
        let mut b_len = 0.0f64;
        for (&av, &bv) in latest_x.iter().zip(combined_x.iter()) {
            a_len += av * av;
            b_len += bv * bv;
            c_sum += av * bv;
        }
        let corr = c_sum / (a_len.sqrt() * b_len.sqrt());
        if corr < K_COEFF_THRESHOLD {
            return true;
        }

        let dx = 1.0f64 / num_bins as f64;
        let mut diff = 0.0f64;
        let mut total_weight = 0.0f64;
        for j in 0..num_bins {
            let mut weight = 0.0f64;
            for i in 0..num_bins {
                weight += latest_s_a[i * num_bins + j];
            }
            weight = weight.sqrt();
            diff += weight * (latest_s_x[j] - combined_s_x[j]).abs();
            total_weight += weight;
        }
        diff * dx / total_weight > k_strength_threshold
    }

    pub(super) fn ar_equation_system_solve(
        a: &[f64],
        b: &[f64],
        x: &mut [f64],
        n: usize,
        num_observations: i32,
        ar_gain: &mut f64,
        is_chroma: usize,
    ) -> i32 {
        let ret = equation_system_solve(a, b, x, n);
        *ar_gain = 1.0f64;
        if ret == 0 {
            return 0;
        }
        let mut var = 0.0f64;
        let count = n - is_chroma;
        for i in 0..count {
            var += a[i * n + i] / num_observations as f64;
        }
        var /= count as f64;

        let mut sum_covar = 0.0f64;
        for i in 0..count {
            let mut bi = b[i];
            if is_chroma != 0 {
                bi -= a[i * n + (n - 1)] * x[n - 1];
            }
            sum_covar += bi * x[i] / num_observations as f64;
        }
        let noise_var = if var - sum_covar > 1e-6f64 {
            var - sum_covar
        } else {
            1e-6f64
        };
        let ratio = var / noise_var;
        let gain = (if ratio > 1e-6f64 { ratio } else { 1e-6f64 }).sqrt();
        *ar_gain = if 1.0f64 > gain { 1.0f64 } else { gain };
        ret
    }

    pub(super) struct CombinedChannelRef<'a> {
        pub eqns_x: &'a [f64],
        pub solver_a: &'a [f64],
        pub solver_x: &'a [f64],
        pub min_intensity: f64,
        pub max_intensity: f64,
        pub num_bins: i32,
    }

    pub(super) fn compute_grain_parameters(
        params: aom_noise_model_params_t,
        channels: &[CombinedChannelRef<'_>; 3],
        film_grain: &mut aom_film_grain_t,
    ) -> i32 {
        if params.lag > 3 {
            eprintln!("params.lag = {} > 3", params.lag);
            return 0;
        }
        let random_seed = film_grain.random_seed;
        *film_grain = aom_film_grain_t {
            apply_grain: 1,
            update_parameters: 1,
            scaling_points_y: [[0; 2]; 14],
            num_y_points: 0,
            scaling_points_cb: [[0; 2]; 10],
            num_cb_points: 0,
            scaling_points_cr: [[0; 2]; 10],
            num_cr_points: 0,
            scaling_shift: 0,
            ar_coeff_lag: params.lag,
            ar_coeffs_y: [0; 24],
            ar_coeffs_cb: [0; 25],
            ar_coeffs_cr: [0; 25],
            ar_coeff_shift: 0,
            cb_mult: 0,
            cb_luma_mult: 0,
            cb_offset: 0,
            cr_mult: 0,
            cr_luma_mult: 0,
            cr_offset: 0,
            overlap_flag: 0,
            clip_to_restricted_range: 0,
            bit_depth: 0,
            chroma_scaling_from_luma: 0,
            grain_scale_shift: 0,
            random_seed,
        };

        const MAX_PTS: [i32; 3] = [14, 10, 10];
        let mut luts: [Vec<[f64; 2]>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for c in 0..3 {
            let ch = &channels[c];
            let nb = ch.num_bins as usize;
            if crate::platform::faults::fails() {
                eprintln!("Failed to init lut");
                return 0;
            }
            if luts[c].try_reserve_exact(nb).is_err() {
                eprintln!("Failed to init lut");
                return 0;
            }
            luts[c].resize(nb, [0.0f64; 2]);
            let Some(new_len) = fit_piecewise(
                ch.solver_x,
                ch.min_intensity,
                ch.max_intensity,
                ch.num_bins,
                MAX_PTS[c],
                &mut luts[c],
            ) else {
                return 0;
            };
            luts[c].truncate(new_len);
        }

        let strength_divisor = (1 << (params.bit_depth - 8)) as f64;
        let mut max_scaling_value = 1e-4f64;
        for lut in &mut luts {
            for pt in lut.iter_mut() {
                pt[0] = (pt[0] / strength_divisor).min(255.0f64);
                pt[1] = (pt[1] / strength_divisor).min(255.0f64);
                if pt[1] > max_scaling_value {
                    max_scaling_value = pt[1];
                }
            }
        }

        let max_scaling_value_log2 =
            clamp((max_scaling_value.log2() + 1.0f64).floor() as i32, 2, 5);
        film_grain.scaling_shift = 5 + (8 - max_scaling_value_log2);
        let scale_factor = (1 << (8 - max_scaling_value_log2)) as f64;
        film_grain.num_y_points = luts[0].len() as i32;
        film_grain.num_cb_points = luts[1].len() as i32;
        film_grain.num_cr_points = luts[2].len() as i32;

        for (i, pt) in luts[0].iter().enumerate() {
            film_grain.scaling_points_y[i][0] = (pt[0] + 0.5f64) as i32;
            film_grain.scaling_points_y[i][1] =
                clamp((scale_factor * pt[1] + 0.5f64) as i32, 0, 255);
        }
        for (i, pt) in luts[1].iter().enumerate() {
            film_grain.scaling_points_cb[i][0] = (pt[0] + 0.5f64) as i32;
            film_grain.scaling_points_cb[i][1] =
                clamp((scale_factor * pt[1] + 0.5f64) as i32, 0, 255);
        }
        for (i, pt) in luts[2].iter().enumerate() {
            film_grain.scaling_points_cr[i][0] = (pt[0] + 0.5f64) as i32;
            film_grain.scaling_points_cr[i][1] =
                clamp((scale_factor * pt[1] + 0.5f64) as i32, 0, 255);
        }

        let n_coeff = channels[0].eqns_x.len();
        let mut max_coeff = 1e-4f64;
        let mut min_coeff = -1e-4f64;
        let mut y_corr = [0.0f64; 2];
        let mut avg_luma_strength = 0.0f64;

        for (c, ch) in channels.iter().enumerate() {
            for &val in &ch.eqns_x[..n_coeff] {
                if val > max_coeff {
                    max_coeff = val;
                }
                if val < min_coeff {
                    min_coeff = val;
                }
            }
            let nb = ch.num_bins as usize;
            let mut average_strength = 0.0f64;
            let mut total_weight = 0.0f64;
            for i in 0..nb {
                let mut w = 0.0f64;
                for j in 0..nb {
                    w += ch.solver_a[i * nb + j];
                }
                w = w.sqrt();
                average_strength += ch.solver_x[i] * w;
                total_weight += w;
            }
            if total_weight == 0.0f64 {
                average_strength = 1.0f64;
            } else {
                average_strength /= total_weight;
            }
            if c == 0 {
                avg_luma_strength = average_strength;
            } else {
                let yc = if average_strength > 1e-6f64 {
                    avg_luma_strength * ch.eqns_x[n_coeff] / average_strength
                } else {
                    0.0f64
                };
                y_corr[c - 1] = yc;
                if yc > max_coeff {
                    max_coeff = yc;
                }
                if yc < min_coeff {
                    min_coeff = yc;
                }
            }
        }

        let hi_log = 1.0f64 + max_coeff.log2().floor();
        let lo_log = (-min_coeff).log2().ceil();
        let shift_exp = if hi_log > lo_log { hi_log } else { lo_log } as i32;
        film_grain.ar_coeff_shift = clamp(7 - shift_exp, 6, 9);
        let scale_ar_coeff = (1 << film_grain.ar_coeff_shift) as f64;

        for i in 0..n_coeff {
            film_grain.ar_coeffs_y[i] = clamp(
                (scale_ar_coeff * channels[0].eqns_x[i]).round() as i32,
                -128,
                127,
            );
            film_grain.ar_coeffs_cb[i] = clamp(
                (scale_ar_coeff * channels[1].eqns_x[i]).round() as i32,
                -128,
                127,
            );
            film_grain.ar_coeffs_cr[i] = clamp(
                (scale_ar_coeff * channels[2].eqns_x[i]).round() as i32,
                -128,
                127,
            );
        }
        film_grain.ar_coeffs_cb[n_coeff] =
            clamp((scale_ar_coeff * y_corr[0]).round() as i32, -128, 127);
        film_grain.ar_coeffs_cr[n_coeff] =
            clamp((scale_ar_coeff * y_corr[1]).round() as i32, -128, 127);

        film_grain.cb_mult = 128;
        film_grain.cb_luma_mult = 192;
        film_grain.cb_offset = 256;
        film_grain.cr_mult = 128;
        film_grain.cr_luma_mult = 192;
        film_grain.cr_offset = 256;
        film_grain.chroma_scaling_from_luma = 0;
        film_grain.grain_scale_shift = 0;
        film_grain.overlap_flag = 1;
        1
    }

    #[inline]
    pub(super) fn pointwise_multiply(a: &[f32], b: &mut [f32]) {
        for (&av, bv) in a.iter().zip(b.iter_mut()) {
            *bv *= av;
        }
    }

    pub(super) fn build_half_cos_window(block_size: usize) -> Option<Vec<f32>> {
        if crate::platform::faults::fails() {
            return None;
        }
        let mut window = Vec::new();
        window.try_reserve_exact(block_size * block_size).ok()?;
        let bs_f = block_size as f64;
        for y in 0..block_size {
            let cos_yd = ((0.5f64 + y as f64) * PI / bs_f - PI / 2.0f64).cos();
            for x in 0..block_size {
                let cos_xd = ((0.5f64 + x as f64) * PI / bs_f - PI / 2.0f64).cos();
                window.push((cos_yd * cos_xd) as f32);
            }
        }
        Some(window)
    }

    #[inline]
    fn quantize_sample_f32(val: f32, block_normalization: f32) -> f32 {
        let scaled = val * block_normalization + 0.5f32;
        let lo = if scaled > 0.0f32 { scaled } else { 0.0f32 };
        if lo < block_normalization {
            lo
        } else {
            block_normalization
        }
    }

    pub(super) fn dither_and_quantize_lowbd(
        result: &mut [f32],
        result_stride: usize,
        denoised: &mut [MaybeUninit<u8>],
        w: i32,
        h: i32,
        stride: usize,
        chroma_sub_w: i32,
        chroma_sub_h: i32,
        block_size: i32,
        block_normalization: f32,
    ) {
        let wc = (w >> chroma_sub_w) as usize;
        let hc = (h >> chroma_sub_h) as usize;
        let bs_w = (block_size >> chroma_sub_w) as usize;
        let bs_h = (block_size >> chroma_sub_h) as usize;
        for y in 0..hc {
            for x in 0..wc {
                let result_idx = (y + bs_h) * result_stride + x + bs_w;
                let cur = result[result_idx];
                let new_val = quantize_sample_f32(cur, block_normalization) as u8;
                let mut err = -(new_val as f32 / block_normalization - cur);
                if err.abs() < 1e-6f32 {
                    err = 0.0f32;
                }
                denoised[y * stride + x].write(new_val);
                if x + 1 < wc {
                    result[result_idx + 1] += err * 7.0f32 / 16.0f32;
                }
                if y + 1 < hc {
                    if x > 0 {
                        result[result_idx + result_stride - 1] += err * 3.0f32 / 16.0f32;
                    }
                    result[result_idx + result_stride] += err * 5.0f32 / 16.0f32;
                    if x + 1 < wc {
                        result[result_idx + result_stride + 1] += err * 1.0f32 / 16.0f32;
                    }
                }
            }
        }
    }

    pub(super) fn dither_and_quantize_highbd(
        result: &mut [f32],
        result_stride: usize,
        denoised: &mut [MaybeUninit<u16>],
        w: i32,
        h: i32,
        stride: usize,
        chroma_sub_w: i32,
        chroma_sub_h: i32,
        block_size: i32,
        block_normalization: f32,
    ) {
        let wc = (w >> chroma_sub_w) as usize;
        let hc = (h >> chroma_sub_h) as usize;
        let bs_w = (block_size >> chroma_sub_w) as usize;
        let bs_h = (block_size >> chroma_sub_h) as usize;
        for y in 0..hc {
            for x in 0..wc {
                let result_idx = (y + bs_h) * result_stride + x + bs_w;
                let cur = result[result_idx];
                let new_val = quantize_sample_f32(cur, block_normalization) as u16;
                let mut err = -(new_val as f32 / block_normalization - cur);
                if err.abs() < 1e-6f32 {
                    err = 0.0f32;
                }
                denoised[y * stride + x].write(new_val);
                if x + 1 < wc {
                    result[result_idx + 1] += err * 7.0f32 / 16.0f32;
                }
                if y + 1 < hc {
                    if x > 0 {
                        result[result_idx + result_stride - 1] += err * 3.0f32 / 16.0f32;
                    }
                    result[result_idx + result_stride] += err * 5.0f32 / 16.0f32;
                    if x + 1 < wc {
                        result[result_idx + result_stride + 1] += err * 1.0f32 / 16.0f32;
                    }
                }
            }
        }
    }

    pub(super) fn accumulate_wiener_block(
        result: &mut [f32],
        result_stride: usize,
        block: &[f32],
        plane: &[f32],
        window_function: &[f32],
        bs_w: usize,
        bs_h: usize,
        by: i32,
        bx: i32,
        offsy: i32,
        offsx: i32,
    ) {
        let base_y = ((by + 1) * bs_h as i32 + offsy) as usize;
        let base_x = ((bx + 1) * bs_w as i32 + offsx) as usize;
        for y in 0..bs_h {
            let y_result = base_y + y;
            let row_off = y * bs_w;
            for x in 0..bs_w {
                let x_result = base_x + x;
                let idx = row_off + x;
                result[y_result * result_stride + x_result] +=
                    (block[idx] + plane[idx]) * window_function[idx];
            }
        }
    }
}

// SAFETY: caller guarantees `eqns` points to a valid initialized
// `aom_equation_system_t`.
unsafe fn equation_system_clear(eqns: *mut aom_equation_system_t) {
    let n = (*eqns).n as usize;
    ::core::ptr::write_bytes((*eqns).A, 0, n * n);
    ::core::ptr::write_bytes((*eqns).x, 0, n);
    ::core::ptr::write_bytes((*eqns).b, 0, n);
}

// SAFETY: caller guarantees `dst` and `src` point to valid initialized
// `aom_equation_system_t` instances of matching dimension `(*dst).n`.
unsafe fn equation_system_copy(dst: *mut aom_equation_system_t, src: *const aom_equation_system_t) {
    let n = (*dst).n as usize;
    ::core::ptr::copy_nonoverlapping((*src).A, (*dst).A, n * n);
    ::core::ptr::copy_nonoverlapping((*src).x, (*dst).x, n);
    ::core::ptr::copy_nonoverlapping((*src).b, (*dst).b, n);
}

// SAFETY: caller guarantees `eqns` is valid for writes (it may be uninitialized).
unsafe fn equation_system_init(eqns: *mut aom_equation_system_t, n: i32) -> i32 {
    let nu = n as usize;
    let a = aom_malloc(
        ::core::mem::size_of::<f64>()
            .wrapping_mul(nu)
            .wrapping_mul(nu),
    ) as *mut f64;
    let b = aom_malloc(::core::mem::size_of::<f64>().wrapping_mul(nu)) as *mut f64;
    let x = aom_malloc(::core::mem::size_of::<f64>().wrapping_mul(nu)) as *mut f64;
    (*eqns).A = a;
    (*eqns).b = b;
    (*eqns).x = x;
    (*eqns).n = n;
    if a.is_null() || b.is_null() || x.is_null() {
        eprintln!("Failed to allocate system of equations of size {n}");
        aom_free(a.cast());
        aom_free(b.cast());
        aom_free(x.cast());
        ::core::ptr::write_bytes(eqns, 0, 1);
        return 0;
    }
    equation_system_clear(eqns);
    1
}

// SAFETY: caller guarantees `eqns` is either null or points to a valid
// `aom_equation_system_t` initialized by `equation_system_init`.
unsafe fn equation_system_free(eqns: *mut aom_equation_system_t) {
    if eqns.is_null() {
        return;
    }
    aom_free((*eqns).A.cast());
    aom_free((*eqns).b.cast());
    aom_free((*eqns).x.cast());
    ::core::ptr::write_bytes(eqns, 0, 1);
}

// SAFETY: caller guarantees `state` is valid for writes (may be uninitialized).
unsafe fn noise_state_init(state: *mut aom_noise_state_t, n: i32, bit_depth: i32) -> i32 {
    const K_NUM_BINS: i32 = 20;
    if equation_system_init(&raw mut (*state).eqns, n) == 0 {
        eprintln!("Failed initialization noise state with size {n}");
        return 0;
    }
    (*state).ar_gain = 1.0f64;
    (*state).num_observations = 0;
    aom_noise_strength_solver_init(&raw mut (*state).strength_solver, K_NUM_BINS, bit_depth)
}

// SAFETY: caller guarantees `data` points to `h` rows of `w` samples (`u16` if
// `use_highbd != 0`, `u8` otherwise) at `stride`.
unsafe fn plane_samples<'a>(
    data: *const u8,
    w: i32,
    h: i32,
    stride: i32,
    use_highbd: i32,
) -> core::PlaneSamples<'a> {
    let wu = w.max(0) as usize;
    let hu = h.max(0) as usize;
    let su = stride.max(0) as usize;
    let len = if hu > 0 && wu > 0 {
        (hu - 1) * su + wu
    } else {
        0
    };
    if use_highbd != 0 {
        core::PlaneSamples::U16(::core::slice::from_raw_parts(data.cast::<u16>(), len))
    } else {
        core::PlaneSamples::U8(::core::slice::from_raw_parts(data, len))
    }
}

// SAFETY: caller guarantees `lut` is either null or valid for writes (it may be
// uninitialized).
pub unsafe extern "C-unwind" fn aom_noise_strength_lut_init(
    lut: *mut aom_noise_strength_lut_t,
    num_points: i32,
) -> i32 {
    if lut.is_null() || num_points <= 0 {
        return 0;
    }
    (*lut).num_points = 0;
    let points = aom_malloc((num_points as usize).wrapping_mul(::core::mem::size_of::<[f64; 2]>()))
        as *mut [f64; 2];
    (*lut).points = points;
    if points.is_null() {
        return 0;
    }
    (*lut).num_points = num_points;
    ::core::ptr::write_bytes(points, 0, num_points as usize);
    1
}

// SAFETY: caller guarantees `lut` is either null or points to a valid
// `aom_noise_strength_lut_t` initialized by `aom_noise_strength_lut_init`.
pub unsafe extern "C-unwind" fn aom_noise_strength_lut_free(lut: *mut aom_noise_strength_lut_t) {
    if lut.is_null() {
        return;
    }
    aom_free((*lut).points.cast());
    ::core::ptr::write_bytes(lut, 0, 1);
}

// SAFETY: caller guarantees `lut` points to an initialized
// `aom_noise_strength_lut_t` with `num_points >= 1`.
pub unsafe extern "C-unwind" fn aom_noise_strength_lut_eval(
    lut: *const aom_noise_strength_lut_t,
    x: f64,
) -> f64 {
    let points = ::core::slice::from_raw_parts((*lut).points, (*lut).num_points as usize);
    core::noise_strength_lut_eval(points, x)
}

// SAFETY: caller guarantees `solver` points to an initialized
// `aom_noise_strength_solver_t`.
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_add_measurement(
    solver: *mut aom_noise_strength_solver_t,
    block_mean: f64,
    noise_std: f64,
) {
    let nb = (*solver).num_bins as usize;
    let a_mat = ::core::slice::from_raw_parts_mut((*solver).eqns.A, nb * nb);
    let b_vec = ::core::slice::from_raw_parts_mut((*solver).eqns.b, nb);
    core::noise_strength_solver_add_measurement(
        a_mat,
        b_vec,
        (*solver).min_intensity,
        (*solver).max_intensity,
        (*solver).num_bins,
        &mut (*solver).total,
        &mut (*solver).num_equations,
        block_mean,
        noise_std,
    );
}

// SAFETY: caller guarantees `solver` points to an initialized
// `aom_noise_strength_solver_t`.
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_solve(
    solver: *mut aom_noise_strength_solver_t,
) -> i32 {
    let nb = (*solver).num_bins as usize;
    let orig_a = ::core::slice::from_raw_parts((*solver).eqns.A, nb * nb);
    let b_vec = ::core::slice::from_raw_parts_mut((*solver).eqns.b, nb);
    let x_vec = ::core::slice::from_raw_parts_mut((*solver).eqns.x, nb);
    core::noise_strength_solver_solve(
        orig_a,
        b_vec,
        x_vec,
        nb,
        (*solver).num_equations,
        (*solver).total,
    )
}

// SAFETY: caller guarantees `solver` is either null or valid for writes (it may
// be uninitialized).
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_init(
    solver: *mut aom_noise_strength_solver_t,
    num_bins: i32,
    bit_depth: i32,
) -> i32 {
    if solver.is_null() {
        return 0;
    }
    ::core::ptr::write_bytes(solver, 0, 1);
    (*solver).num_bins = num_bins;
    (*solver).min_intensity = 0.0f64;
    (*solver).max_intensity = ((1 << bit_depth) - 1) as f64;
    (*solver).total = 0.0f64;
    (*solver).num_equations = 0;
    equation_system_init(&raw mut (*solver).eqns, num_bins)
}

// SAFETY: caller guarantees `solver` is either null or points to a valid
// `aom_noise_strength_solver_t`.
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_free(
    solver: *mut aom_noise_strength_solver_t,
) {
    if solver.is_null() {
        return;
    }
    equation_system_free(&raw mut (*solver).eqns);
}

// SAFETY: caller guarantees `solver` points to an initialized
// `aom_noise_strength_solver_t`.
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_get_center(
    solver: *const aom_noise_strength_solver_t,
    i: i32,
) -> f64 {
    core::noise_strength_solver_get_center(
        (*solver).min_intensity,
        (*solver).max_intensity,
        (*solver).num_bins,
        i,
    )
}

// SAFETY: caller guarantees `solver` points to a solved
// `aom_noise_strength_solver_t` and `lut` is valid for writes.
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_fit_piecewise(
    solver: *const aom_noise_strength_solver_t,
    max_output_points: i32,
    lut: *mut aom_noise_strength_lut_t,
) -> i32 {
    let nb = (*solver).num_bins;
    if aom_noise_strength_lut_init(lut, nb) == 0 {
        eprintln!("Failed to init lut");
        return 0;
    }
    let eqns_x = ::core::slice::from_raw_parts((*solver).eqns.x, nb as usize);
    let points = ::core::slice::from_raw_parts_mut((*lut).points, nb as usize);
    match core::fit_piecewise(
        eqns_x,
        (*solver).min_intensity,
        (*solver).max_intensity,
        nb,
        max_output_points,
        points,
    ) {
        Some(new_len) => {
            (*lut).num_points = new_len as i32;
            1
        }
        None => {
            aom_noise_strength_lut_free(lut);
            0
        }
    }
}

// SAFETY: caller guarantees `block_finder` is valid for writes (it may be
// uninitialized) and `block_size > 0`.
pub unsafe extern "C-unwind" fn aom_flat_block_finder_init(
    block_finder: *mut aom_flat_block_finder_t,
    block_size: i32,
    bit_depth: i32,
    use_highbd: i32,
) -> i32 {
    let bs = block_size as usize;
    let n = bs * bs;
    (*block_finder).A = ::core::ptr::null_mut();
    (*block_finder).AtA_inv = ::core::ptr::null_mut();
    let ata_inv_len = core::K_LOW_POLY_PARAMS * core::K_LOW_POLY_PARAMS;
    let a_len = core::K_LOW_POLY_PARAMS * n;

    let ata_inv = aom_malloc(ata_inv_len.wrapping_mul(::core::mem::size_of::<f64>())) as *mut f64;
    let a = aom_malloc(a_len.wrapping_mul(::core::mem::size_of::<f64>())) as *mut f64;
    if ata_inv.is_null() || a.is_null() {
        eprintln!("Failed to alloc A or AtA_inv for block_size={block_size}");
        aom_free(ata_inv.cast());
        aom_free(a.cast());
        return 0;
    }
    ::core::ptr::write_bytes(ata_inv, 0, ata_inv_len);
    ::core::ptr::write_bytes(a, 0, a_len);
    (*block_finder).A = a;
    (*block_finder).AtA_inv = ata_inv;
    (*block_finder).block_size = block_size;
    (*block_finder).normalization = ((1 << bit_depth) - 1) as f64;
    (*block_finder).use_highbd = use_highbd;

    let a_slice = ::core::slice::from_raw_parts_mut(a, a_len);
    let ata_inv_slice = ::core::slice::from_raw_parts_mut(ata_inv, ata_inv_len);
    core::flat_block_finder_init_matrices(bs, a_slice, ata_inv_slice)
}

// SAFETY: caller guarantees `block_finder` is either null or points to a valid
// `aom_flat_block_finder_t`.
pub unsafe extern "C-unwind" fn aom_flat_block_finder_free(
    block_finder: *mut aom_flat_block_finder_t,
) {
    if block_finder.is_null() {
        return;
    }
    aom_free((*block_finder).A.cast());
    aom_free((*block_finder).AtA_inv.cast());
    ::core::ptr::write_bytes(block_finder, 0, 1);
}

// SAFETY: caller guarantees `block_finder` is initialized, `data` points to an
// `h x w` plane (`u16` if `use_highbd != 0`, `u8` otherwise) at `stride`, and
// `plane` and `block` each point to `block_size * block_size` writable `f64`
// entries disjoint from each other.
pub unsafe extern "C-unwind" fn aom_flat_block_finder_extract_block(
    block_finder: *const aom_flat_block_finder_t,
    data: *const u8,
    w: i32,
    h: i32,
    stride: i32,
    offsx: i32,
    offsy: i32,
    plane: *mut f64,
    block: *mut f64,
) {
    let bs = (*block_finder).block_size as usize;
    let n = bs * bs;
    let a = ::core::slice::from_raw_parts((*block_finder).A, core::K_LOW_POLY_PARAMS * n);
    let ata_inv = ::core::slice::from_raw_parts(
        (*block_finder).AtA_inv,
        core::K_LOW_POLY_PARAMS * core::K_LOW_POLY_PARAMS,
    );
    // Zero-init caller scratch buffers in case they came from uninitialized `aom_malloc`.
    ::core::ptr::write_bytes(plane, 0, n);
    ::core::ptr::write_bytes(block, 0, n);
    let plane_slice = ::core::slice::from_raw_parts_mut(plane, n);
    let block_slice = ::core::slice::from_raw_parts_mut(block, n);
    let samples = plane_samples(data, w, h, stride, (*block_finder).use_highbd);
    core::flat_block_finder_extract_block(
        a,
        ata_inv,
        (*block_finder).block_size,
        (*block_finder).normalization,
        samples,
        w,
        h,
        stride as usize,
        offsx,
        offsy,
        plane_slice,
        block_slice,
    );
}

// SAFETY: caller guarantees `block_finder` is initialized, `data` points to an
// `h x w` plane at `stride`, and `flat_blocks` points to
// `ceil(w / block_size) * ceil(h / block_size)` writable (possibly uninitialized)
// bytes.
pub unsafe extern "C-unwind" fn aom_flat_block_finder_run(
    block_finder: *const aom_flat_block_finder_t,
    data: *const u8,
    w: i32,
    h: i32,
    stride: i32,
    flat_blocks: *mut u8,
) -> i32 {
    let bs = (*block_finder).block_size;
    let n = (bs as usize) * (bs as usize);
    let num_blocks_w = ((w + bs - 1) / bs) as usize;
    let num_blocks_h = ((h + bs - 1) / bs) as usize;
    let total_blocks = num_blocks_w * num_blocks_h;
    ::core::ptr::write_bytes(flat_blocks, 0, total_blocks);
    let flat_slice = ::core::slice::from_raw_parts_mut(flat_blocks, total_blocks);
    let a = ::core::slice::from_raw_parts((*block_finder).A, core::K_LOW_POLY_PARAMS * n);
    let ata_inv = ::core::slice::from_raw_parts(
        (*block_finder).AtA_inv,
        core::K_LOW_POLY_PARAMS * core::K_LOW_POLY_PARAMS,
    );
    let samples = plane_samples(data, w, h, stride, (*block_finder).use_highbd);
    core::flat_block_finder_run(
        a,
        ata_inv,
        bs,
        (*block_finder).normalization,
        samples,
        w,
        h,
        stride as usize,
        flat_slice,
    )
}

// SAFETY: caller guarantees `model` is valid for writes (it may be
// uninitialized).
pub unsafe extern "C-unwind" fn aom_noise_model_init(
    model: *mut aom_noise_model_t,
    params: aom_noise_model_params_t,
) -> i32 {
    let n = core::num_coeffs(params);
    let bit_depth = params.bit_depth;
    ::core::ptr::write_bytes(model, 0, 1);
    if params.lag < 1 {
        eprintln!("Invalid noise param: lag = {} must be >= 1", params.lag);
        return 0;
    }
    if params.lag > core::K_MAX_LAG {
        eprintln!(
            "Invalid noise param: lag = {} must be <= {}",
            params.lag,
            core::K_MAX_LAG
        );
        return 0;
    }
    if !(bit_depth == 8 || bit_depth == 10 || bit_depth == 12) {
        return 0;
    }
    (*model).params = params;
    for c in 0..3usize {
        let eq_n = n + if c > 0 { 1 } else { 0 };
        if noise_state_init(
            (&raw mut (*model).combined_state)
                .cast::<aom_noise_state_t>()
                .add(c),
            eq_n,
            bit_depth,
        ) == 0
        {
            eprintln!("Failed to allocate noise state for channel {c}");
            aom_noise_model_free(model);
            return 0;
        }
        if noise_state_init(
            (&raw mut (*model).latest_state)
                .cast::<aom_noise_state_t>()
                .add(c),
            eq_n,
            bit_depth,
        ) == 0
        {
            eprintln!("Failed to allocate noise state for channel {c}");
            aom_noise_model_free(model);
            return 0;
        }
    }
    (*model).n = n;
    let coords =
        aom_malloc(::core::mem::size_of::<[i32; 2]>().wrapping_mul(n as usize)) as *mut [i32; 2];
    (*model).coords = coords;
    if coords.is_null() {
        aom_noise_model_free(model);
        return 0;
    }
    ::core::ptr::write_bytes(coords, 0, n as usize);
    let coords_slice = ::core::slice::from_raw_parts_mut(coords, n as usize);
    if !core::init_model_coords(params, coords_slice) {
        aom_noise_model_free(model);
        return 0;
    }
    1
}

// SAFETY: caller guarantees `model` is either null or points to a valid
// `aom_noise_model_t` initialized by `aom_noise_model_init`.
pub unsafe extern "C-unwind" fn aom_noise_model_free(model: *mut aom_noise_model_t) {
    if model.is_null() {
        return;
    }
    aom_free((*model).coords.cast());
    let latest_ptr = (&raw mut (*model).latest_state).cast::<aom_noise_state_t>();
    let combined_ptr = (&raw mut (*model).combined_state).cast::<aom_noise_state_t>();
    for c in 0..3usize {
        equation_system_free(&raw mut (*latest_ptr.add(c)).eqns);
        equation_system_free(&raw mut (*combined_ptr.add(c)).eqns);
        equation_system_free(&raw mut (*latest_ptr.add(c)).strength_solver.eqns);
        equation_system_free(&raw mut (*combined_ptr.add(c)).strength_solver.eqns);
    }
    ::core::ptr::write_bytes(model, 0, 1);
}

// SAFETY: caller guarantees `noise_model` is initialized, `data` and `denoised`
// each point to 3 plane pointers (stopping at the first null channel), `stride`
// points to 3 plane strides, `chroma_sub_log2` points to 2 subsampling shifts,
// and `flat_blocks` covers `ceil(w / block_size) * ceil(h / block_size)` bytes.
pub unsafe extern "C-unwind" fn aom_noise_model_update(
    noise_model: *mut aom_noise_model_t,
    data: *const *const u8,
    denoised: *const *const u8,
    w: i32,
    h: i32,
    stride: *mut i32,
    chroma_sub_log2: *mut i32,
    flat_blocks: *const u8,
    block_size: i32,
) -> aom_noise_status_t {
    if block_size <= 1 {
        eprintln!("block_size = {block_size} must be > 1");
        return AOM_NOISE_STATUS_INVALID_ARGUMENT as aom_noise_status_t;
    }
    let lag = (*noise_model).params.lag;
    if block_size < lag * 2 + 1 {
        eprintln!("block_size = {block_size} must be >= {}", lag * 2 + 1);
        return AOM_NOISE_STATUS_INVALID_ARGUMENT as aom_noise_status_t;
    }

    let latest_ptr = (&raw mut (*noise_model).latest_state).cast::<aom_noise_state_t>();
    let combined_ptr = (&raw mut (*noise_model).combined_state).cast::<aom_noise_state_t>();
    for i in 0..3usize {
        let st = latest_ptr.add(i);
        equation_system_clear(&raw mut (*st).eqns);
        (*st).num_observations = 0;
        equation_system_clear(&raw mut (*st).strength_solver.eqns);
        (*st).strength_solver.num_equations = 0;
        (*st).strength_solver.total = 0.0f64;
    }

    let num_blocks_w = (w + block_size - 1) / block_size;
    let num_blocks_h = (h + block_size - 1) / block_size;
    let flat_slice =
        ::core::slice::from_raw_parts(flat_blocks, (num_blocks_w * num_blocks_h) as usize);
    let num_blocks = flat_slice.iter().filter(|&&v| v != 0).count();
    if num_blocks <= 1 {
        eprintln!("Not enough flat blocks to update noise estimate");
        return AOM_NOISE_STATUS_INSUFFICIENT_FLAT_BLOCKS as aom_noise_status_t;
    }

    let use_highbd = (*noise_model).params.use_highbd;
    let bit_depth = (*noise_model).params.bit_depth;
    let coords = ::core::slice::from_raw_parts((*noise_model).coords, (*noise_model).n as usize);
    let strides = ::core::slice::from_raw_parts(stride, 3);
    let sub_chroma = [*chroma_sub_log2.offset(0), *chroma_sub_log2.offset(1)];
    let data_ptrs = ::core::slice::from_raw_parts(data, 3);
    let denoised_ptrs = ::core::slice::from_raw_parts(denoised, 3);

    let mut y_model_different = false;

    for channel in 0..3usize {
        if data_ptrs[channel].is_null() || denoised_ptrs[channel].is_null() {
            break;
        }
        let is_chroma = usize::from(channel != 0);
        let sub = if channel > 0 { sub_chroma } else { [0, 0] };
        let wc = w >> sub[0];
        let hc = h >> sub[1];
        let ch_data = plane_samples(data_ptrs[channel], wc, hc, strides[channel], use_highbd);
        let ch_denoised =
            plane_samples(denoised_ptrs[channel], wc, hc, strides[channel], use_highbd);
        let alt = if channel > 0 {
            Some((
                plane_samples(data_ptrs[0], w, h, strides[0], use_highbd),
                plane_samples(denoised_ptrs[0], w, h, strides[0], use_highbd),
                strides[0] as usize,
            ))
        } else {
            None
        };

        let latest_ch = latest_ptr.add(channel);
        let eq_n = (*latest_ch).eqns.n as usize;
        let ok_obs = {
            let a_mat = ::core::slice::from_raw_parts_mut((*latest_ch).eqns.A, eq_n * eq_n);
            let b_vec = ::core::slice::from_raw_parts_mut((*latest_ch).eqns.b, eq_n);
            core::add_block_observations(
                lag,
                bit_depth,
                coords,
                a_mat,
                b_vec,
                eq_n,
                &mut (*latest_ch).num_observations,
                ch_data,
                ch_denoised,
                w,
                h,
                strides[channel] as usize,
                sub,
                alt,
                flat_slice,
                block_size,
                num_blocks_w,
                num_blocks_h,
            )
        };
        if ok_obs == 0 {
            eprintln!("Adding block observation failed");
            return AOM_NOISE_STATUS_INTERNAL_ERROR as aom_noise_status_t;
        }

        let solved_latest = {
            let a_mat = ::core::slice::from_raw_parts((*latest_ch).eqns.A, eq_n * eq_n);
            let b_vec = ::core::slice::from_raw_parts((*latest_ch).eqns.b, eq_n);
            let x_vec = ::core::slice::from_raw_parts_mut((*latest_ch).eqns.x, eq_n);
            core::ar_equation_system_solve(
                a_mat,
                b_vec,
                x_vec,
                eq_n,
                (*latest_ch).num_observations,
                &mut (*latest_ch).ar_gain,
                is_chroma,
            )
        };
        if solved_latest == 0 {
            if is_chroma != 0 {
                let a_mat = ::core::slice::from_raw_parts((*latest_ch).eqns.A, eq_n * eq_n);
                let b_vec = ::core::slice::from_raw_parts((*latest_ch).eqns.b, eq_n);
                let x_vec = ::core::slice::from_raw_parts_mut((*latest_ch).eqns.x, eq_n);
                core::set_chroma_coefficient_fallback_soln(a_mat, b_vec, x_vec, eq_n);
            } else {
                eprintln!("Solving latest noise equation system failed {channel}!");
                return AOM_NOISE_STATUS_INTERNAL_ERROR as aom_noise_status_t;
            }
        }

        {
            let luma_ch = latest_ptr;
            let luma_nb = (*luma_ch).strength_solver.num_bins;
            let luma_x =
                ::core::slice::from_raw_parts((*luma_ch).strength_solver.eqns.x, luma_nb as usize);
            let luma_min = (*luma_ch).strength_solver.min_intensity;
            let luma_max = (*luma_ch).strength_solver.max_intensity;
            let luma_gain = (*luma_ch).ar_gain;

            let nb = (*latest_ch).strength_solver.num_bins;
            let solver_a = ::core::slice::from_raw_parts_mut(
                (*latest_ch).strength_solver.eqns.A,
                (nb as usize) * (nb as usize),
            );
            let solver_b =
                ::core::slice::from_raw_parts_mut((*latest_ch).strength_solver.eqns.b, nb as usize);
            let coeffs = ::core::slice::from_raw_parts((*latest_ch).eqns.x, eq_n);
            core::add_noise_std_observations(
                channel,
                (*noise_model).n as usize,
                coeffs,
                luma_x,
                luma_min,
                luma_max,
                luma_nb,
                luma_gain,
                (*latest_ch).ar_gain,
                solver_a,
                solver_b,
                (*latest_ch).strength_solver.min_intensity,
                (*latest_ch).strength_solver.max_intensity,
                nb,
                &mut (*latest_ch).strength_solver.total,
                &mut (*latest_ch).strength_solver.num_equations,
                ch_data,
                ch_denoised,
                w,
                h,
                strides[channel] as usize,
                sub,
                alt.map(|(p, _, s)| (p, s)),
                flat_slice,
                block_size,
                num_blocks_w,
                num_blocks_h,
            );
        }

        if aom_noise_strength_solver_solve(&raw mut (*latest_ch).strength_solver) == 0 {
            eprintln!("Solving latest noise strength failed!");
            return AOM_NOISE_STATUS_INTERNAL_ERROR as aom_noise_status_t;
        }

        let combined_ch = combined_ptr.add(channel);
        if channel == 0 && (*combined_ch).strength_solver.num_equations > 0 {
            let nb = (*latest_ch).strength_solver.num_bins as usize;
            let latest_x = ::core::slice::from_raw_parts((*latest_ch).eqns.x, eq_n);
            let combined_x = ::core::slice::from_raw_parts((*combined_ch).eqns.x, eq_n);
            let latest_s_a =
                ::core::slice::from_raw_parts((*latest_ch).strength_solver.eqns.A, nb * nb);
            let latest_s_x = ::core::slice::from_raw_parts((*latest_ch).strength_solver.eqns.x, nb);
            let combined_s_x =
                ::core::slice::from_raw_parts((*combined_ch).strength_solver.eqns.x, nb);
            if core::is_noise_model_different(
                bit_depth,
                latest_x,
                combined_x,
                latest_s_a,
                latest_s_x,
                combined_s_x,
                nb,
            ) {
                y_model_different = true;
            }
        }

        if !y_model_different {
            (*combined_ch).num_observations += (*latest_ch).num_observations;
            {
                let dst_a = ::core::slice::from_raw_parts_mut((*combined_ch).eqns.A, eq_n * eq_n);
                let dst_b = ::core::slice::from_raw_parts_mut((*combined_ch).eqns.b, eq_n);
                let src_a = ::core::slice::from_raw_parts((*latest_ch).eqns.A, eq_n * eq_n);
                let src_b = ::core::slice::from_raw_parts((*latest_ch).eqns.b, eq_n);
                core::equation_system_add(dst_a, dst_b, src_a, src_b, eq_n);
            }
            let solved_combined = {
                let a_mat = ::core::slice::from_raw_parts((*combined_ch).eqns.A, eq_n * eq_n);
                let b_vec = ::core::slice::from_raw_parts((*combined_ch).eqns.b, eq_n);
                let x_vec = ::core::slice::from_raw_parts_mut((*combined_ch).eqns.x, eq_n);
                core::ar_equation_system_solve(
                    a_mat,
                    b_vec,
                    x_vec,
                    eq_n,
                    (*combined_ch).num_observations,
                    &mut (*combined_ch).ar_gain,
                    is_chroma,
                )
            };
            if solved_combined == 0 {
                if is_chroma != 0 {
                    let a_mat = ::core::slice::from_raw_parts((*combined_ch).eqns.A, eq_n * eq_n);
                    let b_vec = ::core::slice::from_raw_parts((*combined_ch).eqns.b, eq_n);
                    let x_vec = ::core::slice::from_raw_parts_mut((*combined_ch).eqns.x, eq_n);
                    core::set_chroma_coefficient_fallback_soln(a_mat, b_vec, x_vec, eq_n);
                } else {
                    eprintln!("Solving combined noise equation system failed {channel}!");
                    return AOM_NOISE_STATUS_INTERNAL_ERROR as aom_noise_status_t;
                }
            }
            {
                let nb = (*combined_ch).strength_solver.num_bins as usize;
                let dst_a = ::core::slice::from_raw_parts_mut(
                    (*combined_ch).strength_solver.eqns.A,
                    nb * nb,
                );
                let dst_b =
                    ::core::slice::from_raw_parts_mut((*combined_ch).strength_solver.eqns.b, nb);
                let src_a =
                    ::core::slice::from_raw_parts((*latest_ch).strength_solver.eqns.A, nb * nb);
                let src_b = ::core::slice::from_raw_parts((*latest_ch).strength_solver.eqns.b, nb);
                core::equation_system_add(dst_a, dst_b, src_a, src_b, nb);
                (*combined_ch).strength_solver.num_equations +=
                    (*latest_ch).strength_solver.num_equations;
                (*combined_ch).strength_solver.total += (*latest_ch).strength_solver.total;
            }
            if aom_noise_strength_solver_solve(&raw mut (*combined_ch).strength_solver) == 0 {
                eprintln!("Solving combined noise strength failed!");
                return AOM_NOISE_STATUS_INTERNAL_ERROR as aom_noise_status_t;
            }
        }
    }

    if y_model_different {
        AOM_NOISE_STATUS_DIFFERENT_NOISE_TYPE as aom_noise_status_t
    } else {
        AOM_NOISE_STATUS_OK as aom_noise_status_t
    }
}

// SAFETY: caller guarantees `noise_model` is an initialized `aom_noise_model_t`.
pub unsafe extern "C-unwind" fn aom_noise_model_save_latest(noise_model: *mut aom_noise_model_t) {
    let latest_ptr = (&raw mut (*noise_model).latest_state).cast::<aom_noise_state_t>();
    let combined_ptr = (&raw mut (*noise_model).combined_state).cast::<aom_noise_state_t>();
    for c in 0..3usize {
        let src = latest_ptr.add(c);
        let dst = combined_ptr.add(c);
        equation_system_copy(&raw mut (*dst).eqns, &raw const (*src).eqns);
        equation_system_copy(
            &raw mut (*dst).strength_solver.eqns,
            &raw const (*src).strength_solver.eqns,
        );
        (*dst).strength_solver.num_equations = (*src).strength_solver.num_equations;
        (*dst).num_observations = (*src).num_observations;
        (*dst).ar_gain = (*src).ar_gain;
    }
}

// SAFETY: caller guarantees `noise_model` is an initialized `aom_noise_model_t`
// and `film_grain` is valid for writes with an initialized `random_seed` field.
pub unsafe extern "C-unwind" fn aom_noise_model_get_grain_parameters(
    noise_model: *mut aom_noise_model_t,
    film_grain: *mut aom_film_grain_t,
) -> i32 {
    let params = (*noise_model).params;
    if params.lag > 3 {
        eprintln!("params.lag = {} > 3", params.lag);
        return 0;
    }
    let random_seed = (&raw const (*film_grain).random_seed).read();
    ::core::ptr::write_bytes(film_grain, 0, 1);
    (*film_grain).random_seed = random_seed;

    let combined = (&raw const (*noise_model).combined_state).cast::<aom_noise_state_t>();
    let make_ref = |c: usize| -> core::CombinedChannelRef<'_> {
        let st = &*combined.add(c);
        let nb = st.strength_solver.num_bins as usize;
        core::CombinedChannelRef {
            eqns_x: ::core::slice::from_raw_parts(st.eqns.x, st.eqns.n as usize),
            solver_a: ::core::slice::from_raw_parts(st.strength_solver.eqns.A, nb * nb),
            solver_x: ::core::slice::from_raw_parts(st.strength_solver.eqns.x, nb),
            min_intensity: st.strength_solver.min_intensity,
            max_intensity: st.strength_solver.max_intensity,
            num_bins: st.strength_solver.num_bins,
        }
    };
    let channels = [make_ref(0), make_ref(1), make_ref(2)];
    core::compute_grain_parameters(params, &channels, &mut *film_grain)
}

// SAFETY: caller guarantees `data`, `denoised`, `stride`, and `noise_psd` each
// point to 3 entries, `chroma_sub` points to 2 entries, non-null planes in
// `data` and `denoised` have dimensions `w >> sub_w` by `h >> sub_h` at their
// respective strides (`u16` samples if `use_highbd != 0`, `u8` otherwise), and
// `denoised` buffers do not alias `data`.
pub unsafe extern "C-unwind" fn aom_wiener_denoise_2d(
    data: *const *const u8,
    denoised: *mut *mut u8,
    w: i32,
    h: i32,
    stride: *mut i32,
    chroma_sub: *mut i32,
    noise_psd: *mut *mut f32,
    block_size: i32,
    bit_depth: i32,
    use_highbd: i32,
) -> i32 {
    let sub_x = *chroma_sub.offset(0);
    let sub_y = *chroma_sub.offset(1);
    if sub_x != sub_y {
        eprintln!("aom_wiener_denoise_2d doesn't handle different chroma subsampling");
        return 0;
    }

    let bs = block_size as usize;
    let num_blocks_w = (w + block_size - 1) / block_size;
    let num_blocks_h = (h + block_size - 1) / block_size;
    let result_stride = ((num_blocks_w + 2) * block_size) as usize;
    let result_height = ((num_blocks_h + 2) * block_size) as usize;
    let k_block_normalization = ((1 << bit_depth) - 1) as f32;

    let mut block_finder_full = ::core::mem::zeroed::<aom_flat_block_finder_t>();
    let mut block_finder_chroma = ::core::mem::zeroed::<aom_flat_block_finder_t>();
    let mut init_success = aom_flat_block_finder_init(
        &raw mut block_finder_full,
        block_size,
        bit_depth,
        use_highbd,
    );

    let mut result = Vec::new();
    let mut plane = Vec::new();
    let mut block_d = Vec::new();
    let mut plane_d = Vec::new();
    let result_len = result_stride * result_height;
    let bs_sq = bs * bs;
    if crate::platform::faults::fails()
        || result.try_reserve_exact(result_len).is_err()
        || plane.try_reserve_exact(bs_sq).is_err()
        || block_d.try_reserve_exact(bs_sq).is_err()
        || plane_d.try_reserve_exact(bs_sq).is_err()
    {
        init_success = 0;
    } else {
        result.resize(result_len, 0.0f32);
        plane.resize(bs_sq, 0.0f32);
        block_d.resize(bs_sq, 0.0f64);
        plane_d.resize(bs_sq, 0.0f64);
    }

    let block_ptr =
        aom_memalign(32, (2 * bs_sq).wrapping_mul(::core::mem::size_of::<f32>())) as *mut f32;
    let window_full = core::build_half_cos_window(bs);
    let tx_full = aom_noise_tx_malloc(block_size);

    let (window_chroma, tx_chroma) = if sub_x != 0 {
        init_success &= aom_flat_block_finder_init(
            &raw mut block_finder_chroma,
            block_size >> sub_x,
            bit_depth,
            use_highbd,
        );
        (
            core::build_half_cos_window((block_size >> sub_x) as usize),
            aom_noise_tx_malloc(block_size >> sub_x),
        )
    } else {
        (None, tx_full)
    };

    let have_windows = window_full.is_some() && (sub_x == 0 || window_chroma.is_some());
    if block_ptr.is_null() || tx_full.is_null() || tx_chroma.is_null() || !have_windows {
        init_success = 0;
    }

    if init_success != 0 {
        ::core::ptr::write_bytes(block_ptr, 0, 2 * bs_sq);
        let block_buf = ::core::slice::from_raw_parts_mut(block_ptr, 2 * bs_sq);
        let win_full = window_full.as_deref().unwrap();
        let win_chroma = window_chroma.as_deref().unwrap_or(win_full);

        for c in 0..3usize {
            let data_c = *data.add(c);
            let denoised_c = *denoised.add(c);
            if data_c.is_null() || denoised_c.is_null() {
                continue;
            }
            let chroma_sub_w = if c > 0 { sub_x } else { 0 };
            let chroma_sub_h = if c > 0 { sub_y } else { 0 };
            let window_function = if c == 0 { win_full } else { win_chroma };
            let tx = if c > 0 && sub_x > 0 {
                tx_chroma
            } else {
                tx_full
            };
            let bf = if c > 0 && sub_x != 0 {
                &block_finder_chroma
            } else {
                &block_finder_full
            };
            let bf_bs = bf.block_size as usize;
            let bf_n = bf_bs * bf_bs;
            let bf_a = ::core::slice::from_raw_parts(bf.A, core::K_LOW_POLY_PARAMS * bf_n);
            let bf_ata_inv = ::core::slice::from_raw_parts(
                bf.AtA_inv,
                core::K_LOW_POLY_PARAMS * core::K_LOW_POLY_PARAMS,
            );

            let stride_c = *stride.add(c);
            let wc = w >> chroma_sub_w;
            let hc = h >> chroma_sub_h;
            let samples_c = plane_samples(data_c, wc, hc, stride_c, use_highbd);
            let bs_w = block_size >> chroma_sub_w;
            let bs_h = block_size >> chroma_sub_h;
            let pixels_per_block = (bs_w * bs_h) as usize;

            result.fill(0.0f32);
            let mut offsy = 0i32;
            while offsy < bs_h {
                let mut offsx = 0i32;
                while offsx < bs_w {
                    for by in -1..num_blocks_h {
                        for bx in -1..num_blocks_w {
                            core::flat_block_finder_extract_block(
                                bf_a,
                                bf_ata_inv,
                                bf.block_size,
                                bf.normalization,
                                samples_c,
                                wc,
                                hc,
                                stride_c as usize,
                                bx * bs_w + offsx,
                                by * bs_h + offsy,
                                &mut plane_d[..pixels_per_block],
                                &mut block_d[..pixels_per_block],
                            );
                            for j in 0..pixels_per_block {
                                block_buf[j] = block_d[j] as f32;
                                plane[j] = plane_d[j] as f32;
                            }
                            core::pointwise_multiply(
                                &window_function[..pixels_per_block],
                                &mut block_buf[..pixels_per_block],
                            );
                            aom_noise_tx_forward(tx, block_buf.as_ptr());
                            aom_noise_tx_filter(tx, *noise_psd.add(c));
                            aom_noise_tx_inverse(tx, block_buf.as_mut_ptr());
                            core::pointwise_multiply(
                                &window_function[..pixels_per_block],
                                &mut plane[..pixels_per_block],
                            );
                            core::accumulate_wiener_block(
                                &mut result,
                                result_stride,
                                &block_buf[..pixels_per_block],
                                &plane[..pixels_per_block],
                                &window_function[..pixels_per_block],
                                bs_w as usize,
                                bs_h as usize,
                                by,
                                bx,
                                offsy,
                                offsx,
                            );
                        }
                    }
                    offsx += bs_w / 2;
                }
                offsy += bs_h / 2;
            }

            let out_len = if hc > 0 && wc > 0 {
                (hc as usize - 1) * (stride_c as usize) + (wc as usize)
            } else {
                0
            };
            if use_highbd != 0 {
                let dst = ::core::slice::from_raw_parts_mut(
                    denoised_c.cast::<MaybeUninit<u16>>(),
                    out_len,
                );
                core::dither_and_quantize_highbd(
                    &mut result,
                    result_stride,
                    dst,
                    w,
                    h,
                    stride_c as usize,
                    chroma_sub_w,
                    chroma_sub_h,
                    block_size,
                    k_block_normalization,
                );
            } else {
                let dst = ::core::slice::from_raw_parts_mut(
                    denoised_c.cast::<MaybeUninit<u8>>(),
                    out_len,
                );
                core::dither_and_quantize_lowbd(
                    &mut result,
                    result_stride,
                    dst,
                    w,
                    h,
                    stride_c as usize,
                    chroma_sub_w,
                    chroma_sub_h,
                    block_size,
                    k_block_normalization,
                );
            }
        }
    }

    aom_free(block_ptr.cast());
    aom_noise_tx_free(tx_full);
    aom_flat_block_finder_free(&raw mut block_finder_full);
    if sub_x != 0 {
        aom_flat_block_finder_free(&raw mut block_finder_chroma);
        aom_noise_tx_free(tx_chroma);
    }
    init_success
}

// SAFETY: returned `aom_denoise_and_model_t` (when non-null) owns its allocated
// buffers and must be freed with `aom_denoise_and_model_free`.
pub unsafe extern "C-unwind" fn aom_denoise_and_model_alloc(
    bit_depth: i32,
    block_size: i32,
    noise_level: f32,
) -> *mut aom_denoise_and_model_t {
    let ctx = aom_malloc(::core::mem::size_of::<aom_denoise_and_model_t>())
        as *mut aom_denoise_and_model_t;
    if ctx.is_null() {
        eprintln!("Unable to allocate denoise_and_model struct");
        return ::core::ptr::null_mut();
    }
    ::core::ptr::write_bytes(ctx, 0, 1);
    (*ctx).block_size = block_size;
    (*ctx).noise_level = noise_level;
    (*ctx).bit_depth = bit_depth;
    let psd_bytes = ::core::mem::size_of::<f32>()
        .wrapping_mul(block_size as usize)
        .wrapping_mul(block_size as usize);
    for c in 0..3usize {
        (*ctx).noise_psd[c] = aom_malloc(psd_bytes) as *mut f32;
    }
    if (*ctx).noise_psd[0].is_null()
        || (*ctx).noise_psd[1].is_null()
        || (*ctx).noise_psd[2].is_null()
    {
        eprintln!("Unable to allocate noise PSD buffers");
        aom_denoise_and_model_free(ctx);
        return ::core::ptr::null_mut();
    }
    ctx
}

// SAFETY: caller guarantees `ctx` is either null or an exclusively owned
// pointer returned by `aom_denoise_and_model_alloc`.
pub unsafe extern "C-unwind" fn aom_denoise_and_model_free(ctx: *mut aom_denoise_and_model_t) {
    if ctx.is_null() {
        return;
    }
    aom_free((*ctx).flat_blocks.cast());
    for i in 0..3usize {
        aom_free((*ctx).denoised[i].cast());
        aom_free((*ctx).noise_psd[i].cast());
    }
    aom_noise_model_free(&raw mut (*ctx).noise_model);
    aom_flat_block_finder_free(&raw mut (*ctx).flat_block_finder);
    aom_free(ctx.cast());
}

// SAFETY: caller guarantees `ctx` was allocated by
// `aom_denoise_and_model_alloc` and `sd` points to a valid `YV12_BUFFER_CONFIG`.
unsafe fn denoise_and_model_realloc_if_necessary(
    ctx: *mut aom_denoise_and_model_t,
    sd: *const YV12_BUFFER_CONFIG,
) -> i32 {
    let y_width = (*sd).c2rust_unnamed.c2rust_unnamed.y_width;
    let y_height = (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height;
    let uv_height = (*sd).c2rust_unnamed_0.c2rust_unnamed.uv_height;
    let y_stride = (*sd).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let uv_stride = (*sd).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    if (*ctx).width == y_width
        && (*ctx).height == y_height
        && (*ctx).y_stride == y_stride
        && (*ctx).uv_stride == uv_stride
    {
        return 1;
    }

    let use_highbd = i32::from((*sd).flags & YV12_FLAG_HIGHBITDEPTH != 0);
    let block_size = (*ctx).block_size;
    (*ctx).width = y_width;
    (*ctx).height = y_height;
    (*ctx).y_stride = y_stride;
    (*ctx).uv_stride = uv_stride;

    for i in 0..3usize {
        aom_free((*ctx).denoised[i].cast());
        (*ctx).denoised[i] = ::core::ptr::null_mut();
    }
    aom_free((*ctx).flat_blocks.cast());
    (*ctx).flat_blocks = ::core::ptr::null_mut();

    (*ctx).denoised[0] = aom_malloc(((y_stride * y_height) << use_highbd) as usize) as *mut u8;
    (*ctx).denoised[1] = aom_malloc(((uv_stride * uv_height) << use_highbd) as usize) as *mut u8;
    (*ctx).denoised[2] = aom_malloc(((uv_stride * uv_height) << use_highbd) as usize) as *mut u8;
    if (*ctx).denoised[0].is_null() || (*ctx).denoised[1].is_null() || (*ctx).denoised[2].is_null()
    {
        eprintln!("Unable to allocate denoise buffers");
        return 0;
    }
    (*ctx).num_blocks_w = (y_width + block_size - 1) / block_size;
    (*ctx).num_blocks_h = (y_height + block_size - 1) / block_size;
    (*ctx).flat_blocks =
        aom_malloc(((*ctx).num_blocks_w * (*ctx).num_blocks_h) as usize) as *mut u8;
    if (*ctx).flat_blocks.is_null() {
        eprintln!("Unable to allocate flat_blocks buffer");
        return 0;
    }

    aom_flat_block_finder_free(&raw mut (*ctx).flat_block_finder);
    if aom_flat_block_finder_init(
        &raw mut (*ctx).flat_block_finder,
        block_size,
        (*ctx).bit_depth,
        use_highbd,
    ) == 0
    {
        eprintln!("Unable to init flat block finder");
        return 0;
    }

    let params = aom_noise_model_params_t {
        shape: AOM_NOISE_SHAPE_SQUARE as aom_noise_shape,
        lag: 3,
        bit_depth: (*ctx).bit_depth,
        use_highbd,
    };
    aom_noise_model_free(&raw mut (*ctx).noise_model);
    if aom_noise_model_init(&raw mut (*ctx).noise_model, params) == 0 {
        eprintln!("Unable to init noise model");
        return 0;
    }

    let y_noise_level = aom_noise_psd_get_default_value(block_size, (*ctx).noise_level);
    let uv_noise_level =
        aom_noise_psd_get_default_value(block_size >> (*sd).subsampling_x, (*ctx).noise_level);
    let n = (block_size * block_size) as usize;
    let psd0 = ::core::slice::from_raw_parts_mut((*ctx).noise_psd[0].cast::<MaybeUninit<f32>>(), n);
    let psd1 = ::core::slice::from_raw_parts_mut((*ctx).noise_psd[1].cast::<MaybeUninit<f32>>(), n);
    let psd2 = ::core::slice::from_raw_parts_mut((*ctx).noise_psd[2].cast::<MaybeUninit<f32>>(), n);
    psd0.fill(MaybeUninit::new(y_noise_level));
    psd1.fill(MaybeUninit::new(uv_noise_level));
    psd2.fill(MaybeUninit::new(uv_noise_level));
    1
}

// SAFETY: caller guarantees `ctx` was allocated by
// `aom_denoise_and_model_alloc`, `sd` points to a valid `YV12_BUFFER_CONFIG`
// (writable when `apply_denoise != 0`), and `film_grain` is valid for writes
// with an initialized `random_seed` field.
pub unsafe extern "C-unwind" fn aom_denoise_and_model_run(
    ctx: *mut aom_denoise_and_model_t,
    sd: *const YV12_BUFFER_CONFIG,
    film_grain: *mut aom_film_grain_t,
    apply_denoise: i32,
) -> i32 {
    let block_size = (*ctx).block_size;
    let use_highbd = i32::from((*sd).flags & YV12_FLAG_HIGHBITDEPTH != 0);
    let decode_plane = |ptr: *mut u8| -> *mut u8 {
        if use_highbd != 0 {
            ::core::ptr::with_exposed_provenance_mut::<u16>(ptr.addr() << 1).cast::<u8>()
        } else {
            ptr
        }
    };
    let raw_data: [*mut u8; 3] = [
        decode_plane((*sd).c2rust_unnamed_4.c2rust_unnamed.y_buffer),
        decode_plane((*sd).c2rust_unnamed_4.c2rust_unnamed.u_buffer),
        decode_plane((*sd).c2rust_unnamed_4.c2rust_unnamed.v_buffer),
    ];
    let data: [*const u8; 3] = [raw_data[0], raw_data[1], raw_data[2]];
    let y_width = (*sd).c2rust_unnamed.c2rust_unnamed.y_width;
    let y_height = (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height;
    let uv_height = (*sd).c2rust_unnamed_0.c2rust_unnamed.uv_height;
    let mut strides = [
        (*sd).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        (*sd).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        (*sd).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
    ];
    let mut chroma_sub_log2 = [(*sd).subsampling_x, (*sd).subsampling_y];

    if denoise_and_model_realloc_if_necessary(ctx, sd) == 0 {
        eprintln!("Unable to realloc buffers");
        return 0;
    }

    aom_flat_block_finder_run(
        &raw const (*ctx).flat_block_finder,
        data[0],
        y_width,
        y_height,
        strides[0],
        (*ctx).flat_blocks,
    );

    if aom_wiener_denoise_2d(
        data.as_ptr(),
        (&raw mut (*ctx).denoised).cast::<*mut u8>(),
        y_width,
        y_height,
        strides.as_mut_ptr(),
        chroma_sub_log2.as_mut_ptr(),
        (&raw mut (*ctx).noise_psd).cast::<*mut f32>(),
        block_size,
        (*ctx).bit_depth,
        use_highbd,
    ) == 0
    {
        eprintln!("Unable to denoise image");
        return 0;
    }

    let status = aom_noise_model_update(
        &raw mut (*ctx).noise_model,
        data.as_ptr(),
        (&raw const (*ctx).denoised).cast::<*const u8>(),
        y_width,
        y_height,
        strides.as_mut_ptr(),
        chroma_sub_log2.as_mut_ptr(),
        (*ctx).flat_blocks,
        block_size,
    );

    let have_noise_estimate = if status as u32 == AOM_NOISE_STATUS_OK {
        true
    } else if status as u32 == AOM_NOISE_STATUS_DIFFERENT_NOISE_TYPE {
        aom_noise_model_save_latest(&raw mut (*ctx).noise_model);
        true
    } else {
        (*ctx).noise_model.combined_state[0]
            .strength_solver
            .num_equations
            > 0
    };

    (*film_grain).apply_grain = 0;
    if have_noise_estimate {
        if aom_noise_model_get_grain_parameters(&raw mut (*ctx).noise_model, film_grain) == 0 {
            eprintln!("Unable to get grain parameters.");
            return 0;
        }
        if (*film_grain).random_seed == 0 {
            (*film_grain).random_seed = 7391;
        }
        if apply_denoise != 0 {
            ::core::ptr::copy_nonoverlapping(
                (*ctx).denoised[0],
                raw_data[0],
                ((strides[0] * y_height) << use_highbd) as usize,
            );
            if (*sd).monochrome == 0 {
                ::core::ptr::copy_nonoverlapping(
                    (*ctx).denoised[1],
                    raw_data[1],
                    ((strides[1] * uv_height) << use_highbd) as usize,
                );
                ::core::ptr::copy_nonoverlapping(
                    (*ctx).denoised[2],
                    raw_data[2],
                    ((strides[2] * uv_height) << use_highbd) as usize,
                );
            }
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strength_solver_fit_and_lut_eval_miri_clean() {
        let mut solver = MaybeUninit::<aom_noise_strength_solver_t>::uninit();
        let mut lut = MaybeUninit::<aom_noise_strength_lut_t>::uninit();
        // SAFETY: tests uninit-to-init lifecycle, solving, piecewise fit, eval, and free.
        unsafe {
            assert_eq!(
                aom_noise_strength_solver_init(solver.as_mut_ptr(), 10, 8),
                1
            );
            let s = solver.as_mut_ptr();
            for i in 0..20 {
                let mean = (i as f64) * 12.0 + 5.0;
                let std = 1.5 + 0.01 * mean;
                aom_noise_strength_solver_add_measurement(s, mean, std);
            }
            assert_eq!(aom_noise_strength_solver_solve(s), 1);
            assert_eq!(
                aom_noise_strength_solver_fit_piecewise(s, 6, lut.as_mut_ptr()),
                1
            );
            let l = lut.as_mut_ptr();
            assert!((*l).num_points >= 2 && (*l).num_points <= 6);
            let v_mid = aom_noise_strength_lut_eval(l, 128.0);
            assert!(v_mid > 1.0 && v_mid < 5.0, "unexpected lut eval {v_mid}");
            aom_noise_strength_lut_free(l);
            aom_noise_strength_solver_free(s);
        }
    }

    #[test]
    fn flat_block_finder_and_noise_model_update_miri_clean() {
        const W: i32 = 32;
        const H: i32 = 32;
        const BS: i32 = 16;
        let mut noisy_y = vec![0u8; (W * H) as usize];
        let mut clean_y = vec![128u8; (W * H) as usize];
        let mut noisy_u = vec![128u8; ((W / 2) * (H / 2)) as usize];
        let clean_u = vec![128u8; ((W / 2) * (H / 2)) as usize];
        let mut noisy_v = vec![128u8; ((W / 2) * (H / 2)) as usize];
        let clean_v = vec![128u8; ((W / 2) * (H / 2)) as usize];
        // Deterministic pseudo-random low-amplitude noise on flat background.
        let mut state = 12345u32;
        let mut next_noise = || -> i32 {
            state = state.wrapping_mul(1103515245).wrapping_add(12345);
            ((state >> 16) % 11) as i32 - 5
        };
        for i in 0..noisy_y.len() {
            clean_y[i] = 128;
            noisy_y[i] = (128 + next_noise()) as u8;
        }
        for i in 0..noisy_u.len() {
            noisy_u[i] = (128 + next_noise() / 2) as u8;
            noisy_v[i] = (128 + next_noise() / 2) as u8;
        }

        let mut finder = MaybeUninit::<aom_flat_block_finder_t>::uninit();
        let mut model = MaybeUninit::<aom_noise_model_t>::uninit();
        let mut flat_blocks = vec![MaybeUninit::<u8>::uninit(); 4];
        // SAFETY: valid buffers; tests flat-block detection, model update, and grain parameter extraction.
        unsafe {
            assert_eq!(aom_flat_block_finder_init(finder.as_mut_ptr(), BS, 8, 0), 1);
            let nflat = aom_flat_block_finder_run(
                finder.as_ptr(),
                noisy_y.as_ptr(),
                W,
                H,
                W,
                flat_blocks.as_mut_ptr().cast::<u8>(),
            );
            assert!(nflat >= 2, "expected at least 2 flat blocks, got {nflat}");

            let params = aom_noise_model_params_t {
                shape: AOM_NOISE_SHAPE_SQUARE as aom_noise_shape,
                lag: 1,
                bit_depth: 8,
                use_highbd: 0,
            };
            assert_eq!(aom_noise_model_init(model.as_mut_ptr(), params), 1);
            let data = [noisy_y.as_ptr(), noisy_u.as_ptr(), noisy_v.as_ptr()];
            let denoised = [clean_y.as_ptr(), clean_u.as_ptr(), clean_v.as_ptr()];
            let mut strides = [W, W / 2, W / 2];
            let mut sub = [1, 1];
            let status = aom_noise_model_update(
                model.as_mut_ptr(),
                data.as_ptr(),
                denoised.as_ptr(),
                W,
                H,
                strides.as_mut_ptr(),
                sub.as_mut_ptr(),
                flat_blocks.as_ptr().cast::<u8>(),
                BS,
            );
            assert_eq!(status as u32, AOM_NOISE_STATUS_OK);

            let mut grain = MaybeUninit::<aom_film_grain_t>::zeroed().assume_init();
            grain.random_seed = 77;
            assert_eq!(
                aom_noise_model_get_grain_parameters(model.as_mut_ptr(), &raw mut grain),
                1
            );
            assert_eq!(grain.apply_grain, 1);
            assert_eq!(grain.random_seed, 77);
            assert!(grain.num_y_points >= 2);

            aom_noise_model_free(model.as_mut_ptr());
            aom_flat_block_finder_free(finder.as_mut_ptr());
        }
    }

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn denoise_and_film_grain_encode_end_to_end() {
        use crate::{EncodeConfig, EncodeFlags, Encoder, Frame, Packet, PixelFormat, Usage};

        const W: usize = 64;
        const H: usize = 64;
        let mut cfg = EncodeConfig::default_for(Usage::AllIntra).unwrap();
        cfg.set_size(W as u32, H as u32).set_threads(1).set_limit(1);
        let mut enc = Encoder::open(&cfg).unwrap();
        enc.set_option("cpu-used", "6").unwrap();
        enc.set_option("denoise-noise-level", "8").unwrap();

        let mut y_plane = vec![128u8; W * H];
        let mut state = 98765u32;
        for px in &mut y_plane {
            state = state.wrapping_mul(1103515245).wrapping_add(12345);
            let n = ((state >> 16) % 13) as i32 - 6;
            *px = (128 + n) as u8;
        }
        let u_plane = vec![128u8; (W / 2) * (H / 2)];
        let v_plane = vec![128u8; (W / 2) * (H / 2)];
        let frame = Frame::from_u8(
            W as u32,
            H as u32,
            PixelFormat::I420,
            [&y_plane, &u_plane, &v_plane],
            [W, W / 2, W / 2],
        )
        .unwrap();
        let mut pkts = enc.encode(&frame, 0, 1, EncodeFlags::NONE).unwrap();
        let mut got_frame = false;
        while let Some(pkt) = pkts.next_packet() {
            if matches!(pkt, Packet::Frame(_)) {
                got_frame = true;
            }
        }
        assert!(got_frame);
    }
}
