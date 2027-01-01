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

use crate::aom_dsp::noise_util::{
    aom_noise_tx_filter, aom_noise_tx_forward, aom_noise_tx_free, aom_noise_tx_inverse,
    aom_noise_tx_malloc,
};
use crate::aom_mem::aom_mem::{aom_free, aom_malloc};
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
    use crate::aom_dsp::noise_util::aom_noise_psd_get_default_value;
    use crate::platform::c_assert;
    use crate::types::{
        aom_film_grain_t, aom_noise_model_params_t, aom_noise_status_t, AOM_NOISE_SHAPE_DIAMOND,
        AOM_NOISE_SHAPE_SQUARE, AOM_NOISE_STATUS_DIFFERENT_NOISE_TYPE,
        AOM_NOISE_STATUS_INSUFFICIENT_FLAT_BLOCKS, AOM_NOISE_STATUS_INTERNAL_ERROR,
        AOM_NOISE_STATUS_INVALID_ARGUMENT, AOM_NOISE_STATUS_OK, PI,
    };

    use super::{index_and_score_t, kLowPolyNumParams};

    pub(super) const K_MAX_LAG: i32 = 4;
    pub(super) const K_LOW_POLY_PARAMS: usize = kLowPolyNumParams as usize;

    #[derive(Clone, Copy)]
    pub(super) enum PlaneSamples<'a> {
        U8(&'a [u8]),
        U16(&'a [u16]),
    }

    pub(super) enum OutputPlane<'a> {
        U8(&'a mut [MaybeUninit<u8>]),
        U16(&'a mut [MaybeUninit<u16>]),
    }

    pub(super) struct EqSystemRefMut<'a> {
        pub a: &'a mut [f64],
        pub b: &'a mut [f64],
        pub x: &'a mut [f64],
        pub n: usize,
    }

    impl EqSystemRefMut<'_> {
        pub(super) fn clear(&mut self) {
            self.a.fill(0.0);
            self.b.fill(0.0);
            self.x.fill(0.0);
        }

        pub(super) fn copy_from(&mut self, src: &EqSystemRefMut<'_>) {
            self.a.copy_from_slice(src.a);
            self.x.copy_from_slice(src.x);
            self.b.copy_from_slice(src.b);
        }
    }

    pub(super) struct StrengthSolverRefMut<'a> {
        pub eqns: EqSystemRefMut<'a>,
        pub min_intensity: f64,
        pub max_intensity: f64,
        pub num_bins: i32,
        pub total: &'a mut f64,
        pub num_equations: &'a mut i32,
    }

    pub(super) struct NoiseStateRefMut<'a> {
        pub eqns: EqSystemRefMut<'a>,
        pub strength_solver: StrengthSolverRefMut<'a>,
        pub num_observations: &'a mut i32,
        pub ar_gain: &'a mut f64,
    }

    pub(super) struct NoiseModelRefMut<'a> {
        pub params: aom_noise_model_params_t,
        pub n: usize,
        pub coords: &'a [[i32; 2]],
        pub latest_state: [NoiseStateRefMut<'a>; 3],
        pub combined_state: [NoiseStateRefMut<'a>; 3],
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
        let interior_x = offsx >= 0 && offsx + block_size <= w;
        match data {
            PlaneSamples::U8(s) => {
                for yi in 0..block_size {
                    let y = clamp(offsy + yi, 0, h - 1) as usize;
                    let row = &s[y * stride..];
                    let dst = &mut block[yi as usize * bs..(yi as usize + 1) * bs];
                    if interior_x {
                        let ox = offsx as usize;
                        for (d, &px) in dst.iter_mut().zip(&row[ox..ox + bs]) {
                            *d = px as f64 / normalization;
                        }
                    } else {
                        for xi in 0..block_size {
                            let x = clamp(offsx + xi, 0, w - 1) as usize;
                            dst[xi as usize] = row[x] as f64 / normalization;
                        }
                    }
                }
            }
            PlaneSamples::U16(s) => {
                for yi in 0..block_size {
                    let y = clamp(offsy + yi, 0, h - 1) as usize;
                    let row = &s[y * stride..];
                    let dst = &mut block[yi as usize * bs..(yi as usize + 1) * bs];
                    if interior_x {
                        let ox = offsx as usize;
                        for (d, &px) in dst.iter_mut().zip(&row[ox..ox + bs]) {
                            *d = px as f64 / normalization;
                        }
                    } else {
                        for xi in 0..block_size {
                            let x = clamp(offsx + xi, 0, w - 1) as usize;
                            dst[xi as usize] = row[x] as f64 / normalization;
                        }
                    }
                }
            }
        }
        let mut ata_inv_b = [0.0f64; K_LOW_POLY_PARAMS];
        for (bv, a_row) in block[..n].iter().zip(a[..n * 3].chunks_exact(3)) {
            let b = *bv;
            ata_inv_b[0] += b * a_row[0];
            ata_inv_b[1] += b * a_row[1];
            ata_inv_b[2] += b * a_row[2];
        }
        let mut plane_coords = [0.0f64; K_LOW_POLY_PARAMS];
        for r in 0..3 {
            plane_coords[r] = ata_inv[r * 3] * ata_inv_b[0]
                + ata_inv[r * 3 + 1] * ata_inv_b[1]
                + ata_inv[r * 3 + 2] * ata_inv_b[2];
        }
        let (p0, p1, p2) = (plane_coords[0], plane_coords[1], plane_coords[2]);
        for ((pl, bv), a_row) in plane[..n]
            .iter_mut()
            .zip(block[..n].iter_mut())
            .zip(a[..n * 3].chunks_exact(3))
        {
            let pv = a_row[0] * p0 + a_row[1] * p1 + a_row[2] * p2;
            *pl = pv;
            *bv -= pv;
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

    pub(super) fn validate_noise_model_params(params: aom_noise_model_params_t) -> Option<i32> {
        if params.lag < 1 {
            eprintln!("Invalid noise param: lag = {} must be >= 1", params.lag);
            return None;
        }
        if params.lag > K_MAX_LAG {
            eprintln!(
                "Invalid noise param: lag = {} must be <= {}",
                params.lag, K_MAX_LAG
            );
            return None;
        }
        let bit_depth = params.bit_depth;
        if !(bit_depth == 8 || bit_depth == 10 || bit_depth == 12) {
            return None;
        }
        Some(num_coeffs(params))
    }

    pub(super) fn validate_update_block_size(
        block_size: i32,
        lag: i32,
    ) -> Option<aom_noise_status_t> {
        if block_size <= 1 {
            eprintln!("block_size = {block_size} must be > 1");
            return Some(AOM_NOISE_STATUS_INVALID_ARGUMENT as aom_noise_status_t);
        }
        if block_size < lag * 2 + 1 {
            eprintln!("block_size = {block_size} must be >= {}", lag * 2 + 1);
            return Some(AOM_NOISE_STATUS_INVALID_ARGUMENT as aom_noise_status_t);
        }
        None
    }

    pub(super) fn noise_model_save_latest(model: &mut NoiseModelRefMut<'_>) {
        for c in 0..3usize {
            let src = &model.latest_state[c];
            let dst = &mut model.combined_state[c];
            dst.eqns.copy_from(&src.eqns);
            dst.strength_solver
                .eqns
                .copy_from(&src.strength_solver.eqns);
            *dst.strength_solver.num_equations = *src.strength_solver.num_equations;
            *dst.num_observations = *src.num_observations;
            *dst.ar_gain = *src.ar_gain;
        }
    }

    pub(super) fn noise_model_update(
        model: &mut NoiseModelRefMut<'_>,
        data_planes: [Option<PlaneSamples<'_>>; 3],
        denoised_planes: [Option<PlaneSamples<'_>>; 3],
        w: i32,
        h: i32,
        strides: [i32; 3],
        sub_chroma: [i32; 2],
        flat_slice: &[u8],
        block_size: i32,
    ) -> aom_noise_status_t {
        let lag = model.params.lag;
        let bit_depth = model.params.bit_depth;
        for st in &mut model.latest_state {
            st.eqns.clear();
            *st.num_observations = 0;
            st.strength_solver.eqns.clear();
            *st.strength_solver.num_equations = 0;
            *st.strength_solver.total = 0.0f64;
        }

        let num_blocks_w = (w + block_size - 1) / block_size;
        let num_blocks_h = (h + block_size - 1) / block_size;
        let num_blocks = flat_slice.iter().filter(|&&v| v != 0).count();
        if num_blocks <= 1 {
            eprintln!("Not enough flat blocks to update noise estimate");
            return AOM_NOISE_STATUS_INSUFFICIENT_FLAT_BLOCKS as aom_noise_status_t;
        }

        let mut y_model_different = false;

        for channel in 0..3usize {
            let (Some(ch_data), Some(ch_denoised)) =
                (data_planes[channel], denoised_planes[channel])
            else {
                break;
            };
            let is_chroma = usize::from(channel != 0);
            let sub = if channel > 0 { sub_chroma } else { [0, 0] };
            let alt = if channel > 0 {
                match (data_planes[0], denoised_planes[0]) {
                    (Some(d0), Some(dn0)) => Some((d0, dn0, strides[0] as usize)),
                    _ => None,
                }
            } else {
                None
            };

            let (luma_slice, rest_latest) = model.latest_state.split_at_mut(1);
            let latest_ch = if channel == 0 {
                &mut luma_slice[0]
            } else {
                &mut rest_latest[channel - 1]
            };
            let eq_n = latest_ch.eqns.n;
            let ok_obs = add_block_observations(
                lag,
                bit_depth,
                model.coords,
                latest_ch.eqns.a,
                latest_ch.eqns.b,
                eq_n,
                latest_ch.num_observations,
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
            );
            if ok_obs == 0 {
                eprintln!("Adding block observation failed");
                return AOM_NOISE_STATUS_INTERNAL_ERROR as aom_noise_status_t;
            }

            let solved_latest = ar_equation_system_solve(
                latest_ch.eqns.a,
                latest_ch.eqns.b,
                latest_ch.eqns.x,
                eq_n,
                *latest_ch.num_observations,
                latest_ch.ar_gain,
                is_chroma,
            );
            if solved_latest == 0 {
                if is_chroma != 0 {
                    set_chroma_coefficient_fallback_soln(
                        latest_ch.eqns.a,
                        latest_ch.eqns.b,
                        latest_ch.eqns.x,
                        eq_n,
                    );
                } else {
                    eprintln!("Solving latest noise equation system failed {channel}!");
                    return AOM_NOISE_STATUS_INTERNAL_ERROR as aom_noise_status_t;
                }
            }

            {
                let (luma_x, luma_min, luma_max, luma_nb, luma_gain, latest_ch) = if channel == 0 {
                    let ch0 = &mut luma_slice[0];
                    (&[][..], 0.0, 0.0, 0, *ch0.ar_gain, ch0)
                } else {
                    let luma_ch = &luma_slice[0];
                    (
                        &*luma_ch.strength_solver.eqns.x,
                        luma_ch.strength_solver.min_intensity,
                        luma_ch.strength_solver.max_intensity,
                        luma_ch.strength_solver.num_bins,
                        *luma_ch.ar_gain,
                        &mut rest_latest[channel - 1],
                    )
                };
                add_noise_std_observations(
                    channel,
                    model.n,
                    latest_ch.eqns.x,
                    luma_x,
                    luma_min,
                    luma_max,
                    luma_nb,
                    luma_gain,
                    *latest_ch.ar_gain,
                    latest_ch.strength_solver.eqns.a,
                    latest_ch.strength_solver.eqns.b,
                    latest_ch.strength_solver.min_intensity,
                    latest_ch.strength_solver.max_intensity,
                    latest_ch.strength_solver.num_bins,
                    latest_ch.strength_solver.total,
                    latest_ch.strength_solver.num_equations,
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

            let latest_ch = &mut model.latest_state[channel];
            let lnb = latest_ch.strength_solver.num_bins as usize;
            if noise_strength_solver_solve(
                latest_ch.strength_solver.eqns.a,
                latest_ch.strength_solver.eqns.b,
                latest_ch.strength_solver.eqns.x,
                lnb,
                *latest_ch.strength_solver.num_equations,
                *latest_ch.strength_solver.total,
            ) == 0
            {
                eprintln!("Solving latest noise strength failed!");
                return AOM_NOISE_STATUS_INTERNAL_ERROR as aom_noise_status_t;
            }

            let combined_ch = &mut model.combined_state[channel];
            if channel == 0 && *combined_ch.strength_solver.num_equations > 0 {
                let nb = latest_ch.strength_solver.num_bins as usize;
                if is_noise_model_different(
                    bit_depth,
                    latest_ch.eqns.x,
                    combined_ch.eqns.x,
                    latest_ch.strength_solver.eqns.a,
                    latest_ch.strength_solver.eqns.x,
                    combined_ch.strength_solver.eqns.x,
                    nb,
                ) {
                    y_model_different = true;
                }
            }

            if !y_model_different {
                *combined_ch.num_observations += *latest_ch.num_observations;
                equation_system_add(
                    combined_ch.eqns.a,
                    combined_ch.eqns.b,
                    latest_ch.eqns.a,
                    latest_ch.eqns.b,
                    eq_n,
                );
                let solved_combined = ar_equation_system_solve(
                    combined_ch.eqns.a,
                    combined_ch.eqns.b,
                    combined_ch.eqns.x,
                    eq_n,
                    *combined_ch.num_observations,
                    combined_ch.ar_gain,
                    is_chroma,
                );
                if solved_combined == 0 {
                    if is_chroma != 0 {
                        set_chroma_coefficient_fallback_soln(
                            combined_ch.eqns.a,
                            combined_ch.eqns.b,
                            combined_ch.eqns.x,
                            eq_n,
                        );
                    } else {
                        eprintln!("Solving combined noise equation system failed {channel}!");
                        return AOM_NOISE_STATUS_INTERNAL_ERROR as aom_noise_status_t;
                    }
                }
                let nb = combined_ch.strength_solver.num_bins as usize;
                equation_system_add(
                    combined_ch.strength_solver.eqns.a,
                    combined_ch.strength_solver.eqns.b,
                    latest_ch.strength_solver.eqns.a,
                    latest_ch.strength_solver.eqns.b,
                    nb,
                );
                *combined_ch.strength_solver.num_equations +=
                    *latest_ch.strength_solver.num_equations;
                *combined_ch.strength_solver.total += *latest_ch.strength_solver.total;
                if noise_strength_solver_solve(
                    combined_ch.strength_solver.eqns.a,
                    combined_ch.strength_solver.eqns.b,
                    combined_ch.strength_solver.eqns.x,
                    nb,
                    *combined_ch.strength_solver.num_equations,
                    *combined_ch.strength_solver.total,
                ) == 0
                {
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

    pub(super) fn wiener_denoise_2d(
        planes: [Option<(PlaneSamples<'_>, OutputPlane<'_>, &[f32], i32)>; 3],
        w: i32,
        h: i32,
        sub_x: i32,
        sub_y: i32,
        block_size: i32,
        bit_depth: i32,
        mut filter_tx: impl FnMut(bool, &mut [f32], &[f32]),
    ) -> i32 {
        let bs = block_size as usize;
        let num_blocks_w = (w + block_size - 1) / block_size;
        let num_blocks_h = (h + block_size - 1) / block_size;
        let result_stride = ((num_blocks_w + 2) * block_size) as usize;
        let result_height = ((num_blocks_h + 2) * block_size) as usize;
        let normalization = ((1 << bit_depth) - 1) as f64;
        let k_block_normalization = normalization as f32;

        let bs_sq = bs * bs;
        let result_len = result_stride * result_height;
        let ata_len = K_LOW_POLY_PARAMS * K_LOW_POLY_PARAMS;

        let mut bf_full_ata = Vec::new();
        let mut bf_full_a = Vec::new();
        let mut result = Vec::new();
        let mut plane = Vec::new();
        let mut block_d = Vec::new();
        let mut plane_d = Vec::new();
        let mut block_buf = Vec::new();

        // Preserve individual fault-injection points matching base `aom_wiener_denoise_2d`:
        // full finder `AtA_inv` + `A`, scratch vectors, `block_buf`, and chroma finder `AtA_inv` + `A`.
        let alloc_vec = |v: &mut Vec<f64>, len: usize| -> bool {
            if crate::platform::faults::fails() || v.try_reserve_exact(len).is_err() {
                return false;
            }
            v.resize(len, 0.0f64);
            true
        };
        if !alloc_vec(&mut bf_full_ata, ata_len)
            || !alloc_vec(&mut bf_full_a, K_LOW_POLY_PARAMS * bs_sq)
            || flat_block_finder_init_matrices(bs, &mut bf_full_a, &mut bf_full_ata) == 0
        {
            return 0;
        }
        if crate::platform::faults::fails()
            || result.try_reserve_exact(result_len).is_err()
            || plane.try_reserve_exact(bs_sq).is_err()
            || block_d.try_reserve_exact(bs_sq).is_err()
            || plane_d.try_reserve_exact(bs_sq).is_err()
        {
            return 0;
        }
        if crate::platform::faults::fails() || block_buf.try_reserve_exact(2 * bs_sq).is_err() {
            return 0;
        }
        result.resize(result_len, 0.0f32);
        plane.resize(bs_sq, 0.0f32);
        block_d.resize(bs_sq, 0.0f64);
        plane_d.resize(bs_sq, 0.0f64);
        block_buf.resize(2 * bs_sq, 0.0f32);

        let Some(win_full) = build_half_cos_window(bs) else {
            return 0;
        };

        let mut bf_chroma_ata = Vec::new();
        let mut bf_chroma_a = Vec::new();
        let win_chroma = if sub_x != 0 {
            let cbs = (block_size >> sub_x) as usize;
            let cbs_sq = cbs * cbs;
            if !alloc_vec(&mut bf_chroma_ata, ata_len)
                || !alloc_vec(&mut bf_chroma_a, K_LOW_POLY_PARAMS * cbs_sq)
                || flat_block_finder_init_matrices(cbs, &mut bf_chroma_a, &mut bf_chroma_ata) == 0
            {
                return 0;
            }
            let Some(w_c) = build_half_cos_window(cbs) else {
                return 0;
            };
            Some(w_c)
        } else {
            None
        };
        let win_chroma_slice = win_chroma.as_deref().unwrap_or(&win_full);

        for (c, plane_entry) in planes.into_iter().enumerate() {
            let Some((samples_c, dst_c, psd_c, stride_c)) = plane_entry else {
                continue;
            };
            let chroma_sub_w = if c > 0 { sub_x } else { 0 };
            let chroma_sub_h = if c > 0 { sub_y } else { 0 };
            let window_function = if c == 0 {
                &win_full[..]
            } else {
                win_chroma_slice
            };
            let use_chroma = c > 0 && sub_x > 0;
            let (bf_a, bf_ata, bf_bs) = if c > 0 && sub_x != 0 {
                (&bf_chroma_a[..], &bf_chroma_ata[..], block_size >> sub_x)
            } else {
                (&bf_full_a[..], &bf_full_ata[..], block_size)
            };

            let wc = w >> chroma_sub_w;
            let hc = h >> chroma_sub_h;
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
                            flat_block_finder_extract_block(
                                bf_a,
                                bf_ata,
                                bf_bs,
                                normalization,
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
                            pointwise_multiply(
                                &window_function[..pixels_per_block],
                                &mut block_buf[..pixels_per_block],
                            );
                            filter_tx(use_chroma, &mut block_buf[..pixels_per_block], psd_c);
                            pointwise_multiply(
                                &window_function[..pixels_per_block],
                                &mut plane[..pixels_per_block],
                            );
                            accumulate_wiener_block(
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

            match dst_c {
                OutputPlane::U16(dst) => dither_and_quantize_highbd(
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
                ),
                OutputPlane::U8(dst) => dither_and_quantize_lowbd(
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
                ),
            }
        }
        1
    }

    pub(super) fn fill_default_noise_psd(
        psd: [&mut [MaybeUninit<f32>]; 3],
        block_size: i32,
        subsampling_x: i32,
        noise_level: f32,
    ) {
        let y_noise_level = aom_noise_psd_get_default_value(block_size, noise_level);
        let uv_noise_level =
            aom_noise_psd_get_default_value(block_size >> subsampling_x, noise_level);
        psd[0].fill(MaybeUninit::new(y_noise_level));
        psd[1].fill(MaybeUninit::new(uv_noise_level));
        psd[2].fill(MaybeUninit::new(uv_noise_level));
    }
    pub(super) fn plane_len(w: i32, h: i32, stride: i32) -> usize {
        let (wu, hu, su) = (w.max(0) as usize, h.max(0) as usize, stride.max(0) as usize);
        if hu > 0 && wu > 0 {
            (hu - 1) * su + wu
        } else {
            0
        }
    }

    pub(super) fn build_grain_channels<'a>(
        m: &'a NoiseModelRefMut<'a>,
    ) -> [CombinedChannelRef<'a>; 3] {
        let ch = |c: usize| {
            let s = &m.combined_state[c];
            CombinedChannelRef {
                eqns_x: s.eqns.x,
                solver_a: s.strength_solver.eqns.a,
                solver_x: s.strength_solver.eqns.x,
                min_intensity: s.strength_solver.min_intensity,
                max_intensity: s.strength_solver.max_intensity,
                num_bins: s.strength_solver.num_bins,
            }
        };
        [ch(0), ch(1), ch(2)]
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_denoise_meta(
        ctx: &super::aom_denoise_and_model_t,
        yw: i32,
        yh: i32,
        uvh: i32,
        ys: i32,
        uvs: i32,
        hbd: i32,
        sub_x: i32,
        monochrome: i32,
    ) -> DenoiseRunMeta {
        DenoiseRunMeta {
            need_realloc: (ctx.width, ctx.height, ctx.y_stride, ctx.uv_stride) != (yw, yh, ys, uvs),
            yw,
            yh,
            uvh,
            ys,
            uvs,
            hbd,
            bs: ctx.block_size,
            sub_x,
            monochrome,
        }
    }

    pub(super) enum DenoiseOp<'a> {
        ReallocBufs(usize, usize),
        ReallocFlat(i32, i32),
        ReinitFinder,
        ReinitModel(aom_noise_model_params_t),
        FillDefaultPsd,
        FindFlat,
        WienerDenoise,
        UpdateModel(&'a mut (aom_noise_status_t, bool)),
        SaveLatest,
        GetGrain(&'a mut aom_film_grain_t),
        CopyDenoised(bool),
    }

    pub(super) struct DenoiseRunMeta {
        pub need_realloc: bool,
        pub yw: i32,
        pub yh: i32,
        pub uvh: i32,
        pub ys: i32,
        pub uvs: i32,
        pub hbd: i32,
        pub bs: i32,
        pub sub_x: i32,
        pub monochrome: i32,
    }

    pub(super) trait DenoiseOps {
        fn meta(&self) -> DenoiseRunMeta;
        fn bit_depth(&self) -> i32;
        fn op(&mut self, op: DenoiseOp<'_>) -> i32;
    }

    fn realloc_if_necessary_safe(ops: &mut impl DenoiseOps, m: &DenoiseRunMeta) -> bool {
        let (yb, uvb) = (
            ((m.ys * m.yh) << m.hbd) as usize,
            ((m.uvs * m.uvh) << m.hbd) as usize,
        );
        if ops.op(DenoiseOp::ReallocBufs(yb, uvb)) == 0 {
            eprintln!("Unable to allocate denoise buffers");
            return false;
        }
        let (nbw, nbh) = ((m.yw + m.bs - 1) / m.bs, (m.yh + m.bs - 1) / m.bs);
        if ops.op(DenoiseOp::ReallocFlat(nbw, nbh)) == 0 {
            eprintln!("Unable to allocate flat_blocks buffer");
            return false;
        }
        if ops.op(DenoiseOp::ReinitFinder) == 0 {
            eprintln!("Unable to init flat block finder");
            return false;
        }
        let params = aom_noise_model_params_t {
            shape: AOM_NOISE_SHAPE_SQUARE as super::aom_noise_shape,
            lag: 3,
            bit_depth: ops.bit_depth(),
            use_highbd: m.hbd,
        };
        if ops.op(DenoiseOp::ReinitModel(params)) == 0 {
            eprintln!("Unable to init noise model");
            return false;
        }
        ops.op(DenoiseOp::FillDefaultPsd);
        true
    }

    pub(super) fn denoise_and_model_run_safe(
        ops: &mut impl DenoiseOps,
        film_grain: &mut aom_film_grain_t,
        apply_denoise: i32,
    ) -> i32 {
        let m = ops.meta();
        if m.need_realloc && !realloc_if_necessary_safe(ops, &m) {
            eprintln!("Unable to realloc buffers");
            return 0;
        }
        ops.op(DenoiseOp::FindFlat);
        if ops.op(DenoiseOp::WienerDenoise) == 0 {
            eprintln!("Unable to denoise image");
            return 0;
        }
        let mut upd = (0 as aom_noise_status_t, false);
        ops.op(DenoiseOp::UpdateModel(&mut upd));
        let (status, has_eqns) = upd;
        let have_noise_estimate = if status as u32 == AOM_NOISE_STATUS_OK {
            true
        } else if status as u32 == AOM_NOISE_STATUS_DIFFERENT_NOISE_TYPE {
            ops.op(DenoiseOp::SaveLatest);
            true
        } else {
            has_eqns
        };
        film_grain.apply_grain = 0;
        if have_noise_estimate {
            if ops.op(DenoiseOp::GetGrain(film_grain)) == 0 {
                eprintln!("Unable to get grain parameters.");
                return 0;
            }
            if film_grain.random_seed == 0 {
                film_grain.random_seed = 7391;
            }
            if apply_denoise != 0 {
                ops.op(DenoiseOp::CopyDenoised(m.monochrome == 0));
            }
        }
        1
    }

    /// Bytes of a plane of `height` rows at `stride` samples, `None` if they don't fit a `usize`.
    pub(super) fn plane_bytes(stride: i32, height: i32, hbd: i32) -> Option<usize> {
        usize::try_from(stride)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?
            .checked_shl(hbd as u32)
    }

    pub(super) fn grid_len(w: i32, h: i32) -> Option<usize> {
        usize::try_from(w)
            .ok()?
            .checked_mul(usize::try_from(h).ok()?)
    }

    /// Number of `bs x bs` blocks that cover a `w x h` plane.
    pub(super) fn block_count(w: i32, h: i32, bs: i32) -> usize {
        (((w + bs - 1) / bs) * ((h + bs - 1) / bs)) as usize
    }

    /// Sizes of the buffers that an existing context carries over from the last frame.
    pub(super) struct CarriedCaps {
        pub denoised: [usize; 3],
        pub flat: usize,
        pub psd: usize,
        pub finder_ready: bool,
        pub model_ready: bool,
    }

    pub(super) fn carried_caps(
        c: &super::aom_denoise_and_model_t,
        m: &DenoiseRunMeta,
    ) -> CarriedCaps {
        let plane = |p: *mut u8, stride, height| {
            if m.need_realloc || p.is_null() {
                0
            } else {
                plane_bytes(stride, height, m.hbd).unwrap_or(0)
            }
        };
        CarriedCaps {
            denoised: [
                plane(c.denoised[0], m.ys, m.yh),
                plane(c.denoised[1], m.uvs, m.uvh),
                plane(c.denoised[2], m.uvs, m.uvh),
            ],
            flat: if m.need_realloc || c.flat_blocks.is_null() {
                0
            } else {
                grid_len(c.num_blocks_w, c.num_blocks_h).unwrap_or(0)
            },
            psd: if c.noise_psd.iter().all(|p| !p.is_null()) {
                grid_len(m.bs, m.bs).unwrap_or(0)
            } else {
                0
            },
            finder_ready: !c.flat_block_finder.A.is_null()
                && !c.flat_block_finder.AtA_inv.is_null()
                && c.flat_block_finder.block_size == m.bs,
            model_ready: !c.noise_model.coords.is_null()
                && c.noise_model.params.use_highbd == m.hbd,
        }
    }
}

// SAFETY: returns a `aom_malloc`-allocated buffer for `n` elements of `T` (zeroed when `zero` is true), or null on OOM.
#[inline]
unsafe fn alloc_typed<T>(n: usize, zero: bool) -> *mut T {
    let p = aom_malloc(n.wrapping_mul(size_of::<T>())) as *mut T;
    if zero && !p.is_null() {
        ::core::ptr::write_bytes(p, 0, n);
    }
    p
}

// SAFETY: caller guarantees `eqns` is valid for writes (it may be uninitialized).
unsafe fn equation_system_init(eqns: *mut aom_equation_system_t, n: i32) -> i32 {
    let nu = n as usize;
    let (a, b, x) = (
        alloc_typed(nu * nu, true),
        alloc_typed(nu, true),
        alloc_typed(nu, true),
    );
    ((*eqns).A, (*eqns).b, (*eqns).x, (*eqns).n) = (a, b, x, n);
    if a.is_null() || b.is_null() || x.is_null() {
        eprintln!("Failed to allocate system of equations of size {n}");
        equation_system_free(eqns);
        return 0;
    }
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

// SAFETY: caller guarantees `data` points to `h` rows of `w` samples (`u16` if
// `hbd != 0`, `u8` otherwise) at `stride`.
unsafe fn plane_samples<'a>(
    data: *const u8,
    w: i32,
    h: i32,
    stride: i32,
    hbd: i32,
) -> core::PlaneSamples<'a> {
    let len = core::plane_len(w, h, stride);
    if hbd != 0 {
        core::PlaneSamples::U16(::core::slice::from_raw_parts(data.cast(), len))
    } else {
        core::PlaneSamples::U8(::core::slice::from_raw_parts(data, len))
    }
}

// SAFETY: caller guarantees `nm` points to a validly initialized
// `aom_noise_model_t` with exclusively owned equation and solver buffers.
unsafe fn noise_model_ref_mut<'a>(nm: *mut aom_noise_model_t) -> core::NoiseModelRefMut<'a> {
    let m = &mut *nm;
    let map = |st: &'a mut aom_noise_state_t| {
        let mk = |e: &aom_equation_system_t, k| core::EqSystemRefMut {
            a: ::core::slice::from_raw_parts_mut(e.A, k * k),
            b: ::core::slice::from_raw_parts_mut(e.b, k),
            x: ::core::slice::from_raw_parts_mut(e.x, k),
            n: k,
        };
        let (en, ss) = (st.eqns.n as usize, &mut st.strength_solver);
        core::NoiseStateRefMut {
            eqns: mk(&st.eqns, en),
            strength_solver: core::StrengthSolverRefMut {
                eqns: mk(&ss.eqns, ss.num_bins as usize),
                min_intensity: ss.min_intensity,
                max_intensity: ss.max_intensity,
                num_bins: ss.num_bins,
                total: &mut ss.total,
                num_equations: &mut ss.num_equations,
            },
            num_observations: &mut st.num_observations,
            ar_gain: &mut st.ar_gain,
        }
    };
    let ([l0, l1, l2], [c0, c1, c2]) = (&mut m.latest_state, &mut m.combined_state);
    core::NoiseModelRefMut {
        params: m.params,
        n: m.n as usize,
        coords: ::core::slice::from_raw_parts(m.coords, m.n as usize),
        latest_state: [map(l0), map(l1), map(l2)],
        combined_state: [map(c0), map(c1), map(c2)],
    }
}

mod raw_denoise {
    use super::core::{DenoiseOp as O, DenoiseOps, DenoiseRunMeta};
    use super::*;

    pub(super) struct RawDenoiseOps {
        ctx: *mut aom_denoise_and_model_t,
        bit_depth: i32,
        noise_level: f32,
        raw: [*mut u8; 3],
        sts: [i32; 3],
        sub: [i32; 2],
        meta: DenoiseRunMeta,
        denoised_cap: [usize; 3],
        flat_cap: usize,
        finder_ready: bool,
        model_ready: bool,
        psd_cap: usize,
        psd_initialized: bool,
        flat_initialized: bool,
        denoised_initialized: bool,
    }

    impl RawDenoiseOps {
        // SAFETY: caller guarantees `ctx` was allocated by `aom_denoise_and_model_alloc`
        // (and when `!meta.need_realloc`, its `noise_psd` buffers were already initialized
        // on a prior frame), and `sd` is a valid frame buffer whose planes match `sd.flags`
        // high-bit-depth encoding and are writable when `apply_denoise != 0`.
        pub(super) unsafe fn new(
            ctx: *mut aom_denoise_and_model_t,
            sd: *const YV12_BUFFER_CONFIG,
        ) -> Self {
            assert!(!ctx.is_null() && !sd.is_null(), "denoise ctx or sd is null");
            let hbd = i32::from((*sd).flags & YV12_FLAG_HIGHBITDEPTH != 0);
            let dec = |p: *mut u8| {
                if hbd != 0 && !p.is_null() {
                    ::core::ptr::with_exposed_provenance_mut::<u16>(p.addr() << 1).cast::<u8>()
                } else {
                    p
                }
            };
            let bufs = &raw const (*sd).c2rust_unnamed_4.c2rust_unnamed;
            let (yw, yh, uvh, ys, uvs) = (
                (*sd).c2rust_unnamed.c2rust_unnamed.y_width,
                (*sd).c2rust_unnamed_0.c2rust_unnamed.y_height,
                (*sd).c2rust_unnamed_0.c2rust_unnamed.uv_height,
                (*sd).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                (*sd).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
            );
            let meta = core::build_denoise_meta(
                &*ctx,
                yw,
                yh,
                uvh,
                ys,
                uvs,
                hbd,
                (*sd).subsampling_x,
                i32::from((*sd).monochrome),
            );
            let caps = core::carried_caps(&*ctx, &meta);
            let psd_initialized = !meta.need_realloc && caps.psd > 0;
            Self {
                ctx,
                bit_depth: (*ctx).bit_depth,
                noise_level: (*ctx).noise_level,
                raw: [
                    dec((*bufs).y_buffer),
                    dec((*bufs).u_buffer),
                    dec((*bufs).v_buffer),
                ],
                sts: [ys, uvs, uvs],
                sub: [(*sd).subsampling_x, (*sd).subsampling_y],
                meta,
                denoised_cap: caps.denoised,
                flat_cap: caps.flat,
                finder_ready: caps.finder_ready,
                model_ready: caps.model_ready,
                psd_cap: caps.psd,
                psd_initialized,
                flat_initialized: false,
                denoised_initialized: false,
            }
        }
    }

    impl DenoiseOps for RawDenoiseOps {
        fn meta(&self) -> DenoiseRunMeta {
            DenoiseRunMeta { ..self.meta }
        }
        fn bit_depth(&self) -> i32 {
            self.bit_depth
        }

        fn op(&mut self, op: O<'_>) -> i32 {
            let (ctx, m, raw, bd, nl) = (
                self.ctx,
                &self.meta,
                self.raw,
                self.bit_depth,
                self.noise_level,
            );
            let need_y = core::plane_bytes(m.ys, m.yh, m.hbd).expect("denoise y size overflow");
            let uv_h_eff = m.uvh.max(m.yh >> self.sub[1]);
            let need_uv = if m.monochrome == 0 || !raw[1].is_null() || !raw[2].is_null() {
                core::plane_bytes(m.uvs, uv_h_eff, m.hbd).expect("denoise uv size overflow")
            } else {
                0
            };
            let need_flat = if m.bs > 0 {
                core::grid_len((m.yw + m.bs - 1) / m.bs, (m.yh + m.bs - 1) / m.bs)
                    .expect("flat blocks size overflow")
            } else {
                0
            };
            let need_psd = core::grid_len(m.bs, m.bs).expect("psd size overflow");
            let uv_caps_ok = (raw[1].is_null() || self.denoised_cap[1] >= need_uv)
                && (raw[2].is_null() || self.denoised_cap[2] >= need_uv)
                && (m.monochrome != 0
                    || (self.denoised_cap[1] >= need_uv && self.denoised_cap[2] >= need_uv));
            match &op {
                O::ReallocBufs(_, _) | O::ReinitFinder => {}
                O::ReinitModel(params) => {
                    assert!(
                        params.use_highbd == m.hbd && params.bit_depth == bd,
                        "ReinitModel bit depth / highbd must match frame buffer"
                    );
                }
                O::ReallocFlat(nbw, nbh) => {
                    assert!(*nbw > 0 && *nbh > 0, "invalid flat block dimensions");
                    let _ = (*nbw as usize)
                        .checked_mul(*nbh as usize)
                        .expect("flat_blocks overflow");
                }
                O::FillDefaultPsd => assert!(self.psd_cap >= need_psd),
                O::FindFlat => {
                    assert!(
                        self.finder_ready && self.flat_cap >= need_flat && !raw[0].is_null(),
                        "FindFlat requires initialized finder and sufficient flat_blocks buffer"
                    );
                }
                O::WienerDenoise => {
                    assert!(
                        self.psd_initialized
                            && self.denoised_cap[0] >= need_y
                            && uv_caps_ok
                            && self.psd_cap >= need_psd
                            && !raw[0].is_null(),
                        "WienerDenoise requires initialized PSD and allocated denoised buffers"
                    );
                }
                O::UpdateModel(_) => {
                    assert!(
                        self.model_ready
                            && self.flat_initialized
                            && self.denoised_initialized
                            && self.flat_cap >= need_flat
                            && self.denoised_cap[0] >= need_y
                            && uv_caps_ok
                            && !raw[0].is_null(),
                        "UpdateModel requires initialized model, flat_blocks, and denoised output"
                    );
                }
                O::SaveLatest | O::GetGrain(_) => {
                    assert!(self.model_ready, "noise model not initialized");
                }
                O::CopyDenoised(chroma) => {
                    assert!(
                        self.denoised_initialized
                            && self.denoised_cap[0] >= need_y
                            && !raw[0].is_null(),
                        "CopyDenoised requires initialized Y denoised buffer"
                    );
                    if *chroma {
                        assert!(
                            self.denoised_cap[1] >= need_uv
                                && self.denoised_cap[2] >= need_uv
                                && !raw[1].is_null()
                                && !raw[2].is_null(),
                            "CopyDenoised requires initialized UV denoised buffers"
                        );
                    }
                }
            }
            let data: [*const u8; 3] = [raw[0], raw[1], raw[2]];
            let (stsp, subp) = (self.sts.as_ptr().cast_mut(), self.sub.as_ptr().cast_mut());
            let mut psd_fill = None;
            // SAFETY: `ctx` and frame buffers `raw` (with bit depth matching `m.hbd`) were
            // validated in `RawDenoiseOps::new`; buffer capacities (`denoised_cap` for Y and
            // any non-null U/V planes, `flat_cap`, `psd_cap`), component readiness
            // (`finder_ready`, `model_ready`), and per-stage initialization (`psd_initialized`,
            // `flat_initialized`, `denoised_initialized`) are verified above before every
            // read/write.
            let rc = unsafe {
                match op {
                    O::ReallocBufs(yb, uvb) => {
                        for p in &mut (*ctx).denoised {
                            aom_free((*p).cast());
                            *p = ::core::ptr::null_mut();
                        }
                        aom_free((*ctx).flat_blocks.cast());
                        (*ctx).flat_blocks = ::core::ptr::null_mut();
                        (
                            (*ctx).width,
                            (*ctx).height,
                            (*ctx).y_stride,
                            (*ctx).uv_stride,
                        ) = (0, 0, 0, 0);
                        self.denoised_cap = [0; 3];
                        self.flat_cap = 0;
                        self.psd_initialized = false;
                        self.flat_initialized = false;
                        self.denoised_initialized = false;
                        (*ctx).denoised = [
                            alloc_typed(yb, true),
                            alloc_typed(uvb, true),
                            alloc_typed(uvb, true),
                        ];
                        if (*ctx).denoised.iter().all(|p| !p.is_null()) {
                            self.denoised_cap = [yb, uvb, uvb];
                            1
                        } else {
                            0
                        }
                    }
                    O::ReallocFlat(nbw, nbh) => {
                        aom_free((*ctx).flat_blocks.cast());
                        (*ctx).flat_blocks = ::core::ptr::null_mut();
                        self.flat_cap = 0;
                        self.flat_initialized = false;
                        let cap = (nbw as usize) * (nbh as usize);
                        ((*ctx).num_blocks_w, (*ctx).num_blocks_h, (*ctx).flat_blocks) =
                            (nbw, nbh, alloc_typed(cap, false));
                        if !(*ctx).flat_blocks.is_null() {
                            self.flat_cap = cap;
                            1
                        } else {
                            0
                        }
                    }
                    O::ReinitFinder => {
                        self.finder_ready = false;
                        aom_flat_block_finder_free(&raw mut (*ctx).flat_block_finder);
                        let ok = aom_flat_block_finder_init(
                            &raw mut (*ctx).flat_block_finder,
                            m.bs,
                            bd,
                            m.hbd,
                        );
                        self.finder_ready = ok != 0;
                        ok
                    }
                    O::ReinitModel(params) => {
                        self.model_ready = false;
                        aom_noise_model_free(&raw mut (*ctx).noise_model);
                        let ok = aom_noise_model_init(&raw mut (*ctx).noise_model, params);
                        self.model_ready = ok != 0;
                        ok
                    }
                    O::FillDefaultPsd => {
                        let p = (*ctx).noise_psd;
                        psd_fill = Some([
                            ::core::slice::from_raw_parts_mut(p[0].cast(), need_psd),
                            ::core::slice::from_raw_parts_mut(p[1].cast(), need_psd),
                            ::core::slice::from_raw_parts_mut(p[2].cast(), need_psd),
                        ]);
                        if self.denoised_cap[0] >= need_y
                            && uv_caps_ok
                            && self.flat_cap >= need_flat
                            && self.finder_ready
                            && self.model_ready
                        {
                            (
                                (*ctx).width,
                                (*ctx).height,
                                (*ctx).y_stride,
                                (*ctx).uv_stride,
                            ) = (m.yw, m.yh, m.ys, m.uvs);
                        }
                        1
                    }
                    O::FindFlat => {
                        let nflat = aom_flat_block_finder_run(
                            &raw const (*ctx).flat_block_finder,
                            data[0],
                            m.yw,
                            m.yh,
                            m.ys,
                            (*ctx).flat_blocks,
                        );
                        self.flat_initialized = true;
                        nflat
                    }
                    O::WienerDenoise => {
                        let ok = aom_wiener_denoise_2d(
                            data.as_ptr(),
                            (&raw mut (*ctx).denoised).cast(),
                            m.yw,
                            m.yh,
                            stsp,
                            subp,
                            (&raw mut (*ctx).noise_psd).cast(),
                            m.bs,
                            bd,
                            m.hbd,
                        );
                        if ok != 0 {
                            self.denoised_initialized = true;
                        }
                        ok
                    }
                    O::UpdateModel(out) => {
                        assert_eq!(
                            (*ctx).noise_model.params.use_highbd,
                            m.hbd,
                            "UpdateModel noise_model use_highbd mismatch"
                        );
                        let st = aom_noise_model_update(
                            &raw mut (*ctx).noise_model,
                            data.as_ptr(),
                            (&raw const (*ctx).denoised).cast(),
                            m.yw,
                            m.yh,
                            stsp,
                            subp,
                            (*ctx).flat_blocks,
                            m.bs,
                        );
                        *out = (
                            st,
                            (*ctx).noise_model.combined_state[0]
                                .strength_solver
                                .num_equations
                                > 0,
                        );
                        1
                    }
                    O::SaveLatest => {
                        aom_noise_model_save_latest(&raw mut (*ctx).noise_model);
                        1
                    }
                    O::GetGrain(fg) => {
                        aom_noise_model_get_grain_parameters(&raw mut (*ctx).noise_model, fg)
                    }
                    O::CopyDenoised(chroma) => {
                        assert!(!(*ctx).denoised[0].is_null());
                        ::core::ptr::copy_nonoverlapping((*ctx).denoised[0], raw[0], need_y);
                        if chroma {
                            for c in 1..3usize {
                                assert!(!(*ctx).denoised[c].is_null());
                                ::core::ptr::copy_nonoverlapping(
                                    (*ctx).denoised[c],
                                    raw[c],
                                    need_uv,
                                );
                            }
                        }
                        1
                    }
                }
            };
            if let Some(psds) = psd_fill {
                core::fill_default_noise_psd(psds, m.bs, m.sub_x, nl);
                self.psd_initialized = true;
            }
            rc
        }
    }
}

// SAFETY: caller guarantees `lut` is either null or valid for writes (it may be uninitialized).
pub unsafe extern "C-unwind" fn aom_noise_strength_lut_init(
    lut: *mut aom_noise_strength_lut_t,
    n: i32,
) -> i32 {
    if lut.is_null() || n <= 0 {
        return 0;
    }
    let pts = alloc_typed::<[f64; 2]>(n as usize, true);
    ((*lut).num_points, (*lut).points) = (if pts.is_null() { 0 } else { n }, pts);
    i32::from(!pts.is_null())
}

// SAFETY: caller guarantees `lut` is null or initialized by `aom_noise_strength_lut_init`.
pub unsafe extern "C-unwind" fn aom_noise_strength_lut_free(lut: *mut aom_noise_strength_lut_t) {
    if !lut.is_null() {
        aom_free((*lut).points.cast());
        ::core::ptr::write_bytes(lut, 0, 1);
    }
}

// SAFETY: caller guarantees `lut` is initialized with `num_points >= 1`.
pub unsafe extern "C-unwind" fn aom_noise_strength_lut_eval(
    lut: *const aom_noise_strength_lut_t,
    x: f64,
) -> f64 {
    core::noise_strength_lut_eval(
        ::core::slice::from_raw_parts((*lut).points, (*lut).num_points as usize),
        x,
    )
}

// SAFETY: caller guarantees `s` points to an initialized `aom_noise_strength_solver_t`.
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_add_measurement(
    s: *mut aom_noise_strength_solver_t,
    mean: f64,
    std: f64,
) {
    let (nb, sr) = ((*s).num_bins as usize, &mut *s);
    core::noise_strength_solver_add_measurement(
        ::core::slice::from_raw_parts_mut(sr.eqns.A, nb * nb),
        ::core::slice::from_raw_parts_mut(sr.eqns.b, nb),
        sr.min_intensity,
        sr.max_intensity,
        sr.num_bins,
        &mut sr.total,
        &mut sr.num_equations,
        mean,
        std,
    );
}

// SAFETY: caller guarantees `s` points to an initialized `aom_noise_strength_solver_t`.
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_solve(
    s: *mut aom_noise_strength_solver_t,
) -> i32 {
    let (nb, sr) = ((*s).num_bins as usize, &*s);
    core::noise_strength_solver_solve(
        ::core::slice::from_raw_parts(sr.eqns.A, nb * nb),
        ::core::slice::from_raw_parts_mut(sr.eqns.b, nb),
        ::core::slice::from_raw_parts_mut(sr.eqns.x, nb),
        nb,
        sr.num_equations,
        sr.total,
    )
}

// SAFETY: caller guarantees `s` is null or valid for writes (may be uninitialized).
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_init(
    s: *mut aom_noise_strength_solver_t,
    nb: i32,
    bd: i32,
) -> i32 {
    if s.is_null() {
        return 0;
    }
    ::core::ptr::write_bytes(s, 0, 1);
    ((*s).num_bins, (*s).max_intensity) = (nb, ((1 << bd) - 1) as f64);
    equation_system_init(&raw mut (*s).eqns, nb)
}

// SAFETY: caller guarantees `s` is null or points to a valid `aom_noise_strength_solver_t`.
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_free(
    s: *mut aom_noise_strength_solver_t,
) {
    if !s.is_null() {
        equation_system_free(&raw mut (*s).eqns);
    }
}

// SAFETY: caller guarantees `s` points to an initialized `aom_noise_strength_solver_t`.
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_get_center(
    s: *const aom_noise_strength_solver_t,
    i: i32,
) -> f64 {
    core::noise_strength_solver_get_center((*s).min_intensity, (*s).max_intensity, (*s).num_bins, i)
}

// SAFETY: caller guarantees `s` is a solved `aom_noise_strength_solver_t` and `lut` is writable.
pub unsafe extern "C-unwind" fn aom_noise_strength_solver_fit_piecewise(
    s: *const aom_noise_strength_solver_t,
    max_pts: i32,
    lut: *mut aom_noise_strength_lut_t,
) -> i32 {
    let nb = (*s).num_bins;
    if aom_noise_strength_lut_init(lut, nb) == 0 {
        eprintln!("Failed to init lut");
        return 0;
    }
    match core::fit_piecewise(
        ::core::slice::from_raw_parts((*s).eqns.x, nb as usize),
        (*s).min_intensity,
        (*s).max_intensity,
        nb,
        max_pts,
        ::core::slice::from_raw_parts_mut((*lut).points, nb as usize),
    ) {
        Some(len) => {
            (*lut).num_points = len as i32;
            1
        }
        None => {
            aom_noise_strength_lut_free(lut);
            0
        }
    }
}

// SAFETY: caller guarantees `bf` is valid for writes (may be uninitialized) and `bs > 0`.
pub unsafe extern "C-unwind" fn aom_flat_block_finder_init(
    bf: *mut aom_flat_block_finder_t,
    bs: i32,
    bd: i32,
    hbd: i32,
) -> i32 {
    let (bsu, k) = (bs as usize, core::K_LOW_POLY_PARAMS);
    let (al, il) = (k * bsu * bsu, k * k);
    ((*bf).A, (*bf).AtA_inv) = (::core::ptr::null_mut(), ::core::ptr::null_mut());
    let (inv, a) = (alloc_typed::<f64>(il, true), alloc_typed::<f64>(al, true));
    if inv.is_null() || a.is_null() {
        eprintln!("Failed to alloc A or AtA_inv for block_size={bs}");
        aom_free(inv.cast());
        aom_free(a.cast());
        return 0;
    }
    (
        (*bf).A,
        (*bf).AtA_inv,
        (*bf).block_size,
        (*bf).normalization,
        (*bf).use_highbd,
    ) = (a, inv, bs, ((1 << bd) - 1) as f64, hbd);
    core::flat_block_finder_init_matrices(
        bsu,
        ::core::slice::from_raw_parts_mut(a, al),
        ::core::slice::from_raw_parts_mut(inv, il),
    )
}

// SAFETY: caller guarantees `bf` is null or points to a valid `aom_flat_block_finder_t`.
pub unsafe extern "C-unwind" fn aom_flat_block_finder_free(bf: *mut aom_flat_block_finder_t) {
    if !bf.is_null() {
        aom_free((*bf).A.cast());
        aom_free((*bf).AtA_inv.cast());
        ::core::ptr::write_bytes(bf, 0, 1);
    }
}

// SAFETY: caller guarantees `bf` is initialized, `data` points to `h x w` samples at `st`,
// and `pl`/`blk` each point to `block_size^2` disjoint writable `f64`s.
pub unsafe extern "C-unwind" fn aom_flat_block_finder_extract_block(
    bf: *const aom_flat_block_finder_t,
    data: *const u8,
    w: i32,
    h: i32,
    st: i32,
    ox: i32,
    oy: i32,
    pl: *mut f64,
    blk: *mut f64,
) {
    let (bs, k) = ((*bf).block_size, core::K_LOW_POLY_PARAMS);
    let n = (bs as usize) * (bs as usize);
    ::core::ptr::write_bytes(pl, 0, n);
    ::core::ptr::write_bytes(blk, 0, n);
    core::flat_block_finder_extract_block(
        ::core::slice::from_raw_parts((*bf).A, k * n),
        ::core::slice::from_raw_parts((*bf).AtA_inv, k * k),
        bs,
        (*bf).normalization,
        plane_samples(data, w, h, st, (*bf).use_highbd),
        w,
        h,
        st as usize,
        ox,
        oy,
        ::core::slice::from_raw_parts_mut(pl, n),
        ::core::slice::from_raw_parts_mut(blk, n),
    );
}

// SAFETY: caller guarantees `bf` is initialized, `data` points to `h x w` samples at `st`,
// and `fb` points to `ceil(w / block_size) * ceil(h / block_size)` writable bytes.
pub unsafe extern "C-unwind" fn aom_flat_block_finder_run(
    bf: *const aom_flat_block_finder_t,
    data: *const u8,
    w: i32,
    h: i32,
    st: i32,
    fb: *mut u8,
) -> i32 {
    let (bs, k) = ((*bf).block_size, core::K_LOW_POLY_PARAMS);
    let (n, tot) = ((bs as usize) * (bs as usize), core::block_count(w, h, bs));
    ::core::ptr::write_bytes(fb, 0, tot);
    core::flat_block_finder_run(
        ::core::slice::from_raw_parts((*bf).A, k * n),
        ::core::slice::from_raw_parts((*bf).AtA_inv, k * k),
        bs,
        (*bf).normalization,
        plane_samples(data, w, h, st, (*bf).use_highbd),
        w,
        h,
        st as usize,
        ::core::slice::from_raw_parts_mut(fb, tot),
    )
}

// SAFETY: caller guarantees `model` is valid for writes (may be uninitialized).
pub unsafe extern "C-unwind" fn aom_noise_model_init(
    model: *mut aom_noise_model_t,
    params: aom_noise_model_params_t,
) -> i32 {
    ::core::ptr::write_bytes(model, 0, 1);
    let Some(n) = core::validate_noise_model_params(params) else {
        return 0;
    };
    (*model).params = params;
    for c in 0..3usize {
        for st in [
            (&raw mut (*model).combined_state)
                .cast::<aom_noise_state_t>()
                .add(c),
            (&raw mut (*model).latest_state)
                .cast::<aom_noise_state_t>()
                .add(c),
        ] {
            if equation_system_init(&raw mut (*st).eqns, n + i32::from(c > 0)) == 0
                || aom_noise_strength_solver_init(
                    &raw mut (*st).strength_solver,
                    20,
                    params.bit_depth,
                ) == 0
            {
                eprintln!("Failed to allocate noise state for channel {c}");
                aom_noise_model_free(model);
                return 0;
            }
            ((*st).ar_gain, (*st).num_observations) = (1.0, 0);
        }
    }
    let coords = alloc_typed::<[i32; 2]>(n as usize, true);
    ((*model).n, (*model).coords) = (n, coords);
    if coords.is_null()
        || !core::init_model_coords(
            params,
            ::core::slice::from_raw_parts_mut(coords, n as usize),
        )
    {
        aom_noise_model_free(model);
        return 0;
    }
    1
}

// SAFETY: caller guarantees `model` is null or initialized by `aom_noise_model_init`.
pub unsafe extern "C-unwind" fn aom_noise_model_free(model: *mut aom_noise_model_t) {
    if model.is_null() {
        return;
    }
    aom_free((*model).coords.cast());
    let (lp, cp) = (
        (&raw mut (*model).latest_state).cast::<aom_noise_state_t>(),
        (&raw mut (*model).combined_state).cast::<aom_noise_state_t>(),
    );
    for c in 0..3usize {
        for st in [lp.add(c), cp.add(c)] {
            equation_system_free(&raw mut (*st).eqns);
            equation_system_free(&raw mut (*st).strength_solver.eqns);
        }
    }
    ::core::ptr::write_bytes(model, 0, 1);
}

// SAFETY: caller guarantees `nm` is initialized, `data`/`den` point to 3 plane
// pointers, `st` to 3 strides, `sub` to 2 shifts, and `fb` covers the block grid.
pub unsafe extern "C-unwind" fn aom_noise_model_update(
    nm: *mut aom_noise_model_t,
    data: *const *const u8,
    den: *const *const u8,
    w: i32,
    h: i32,
    st: *mut i32,
    sub: *mut i32,
    fb: *const u8,
    bs: i32,
) -> aom_noise_status_t {
    if let Some(err) = core::validate_update_block_size(bs, (*nm).params.lag) {
        return err;
    }
    let (fs, sts, sc, hbd) = (
        ::core::slice::from_raw_parts(fb, core::block_count(w, h, bs)),
        [*st, *st.add(1), *st.add(2)],
        [*sub, *sub.add(1)],
        (*nm).params.use_highbd,
    );
    let (mut dp, mut dnp) = ([None; 3], [None; 3]);
    for c in 0..3usize {
        let (p0, p1) = (*data.add(c), *den.add(c));
        if p0.is_null() || p1.is_null() {
            break;
        }
        let s = if c > 0 { sc } else { [0, 0] };
        (dp[c], dnp[c]) = (
            Some(plane_samples(p0, w >> s[0], h >> s[1], sts[c], hbd)),
            Some(plane_samples(p1, w >> s[0], h >> s[1], sts[c], hbd)),
        );
    }
    core::noise_model_update(&mut noise_model_ref_mut(nm), dp, dnp, w, h, sts, sc, fs, bs)
}

// SAFETY: caller guarantees `nm` is an initialized `aom_noise_model_t`.
pub unsafe extern "C-unwind" fn aom_noise_model_save_latest(nm: *mut aom_noise_model_t) {
    core::noise_model_save_latest(&mut noise_model_ref_mut(nm));
}

// SAFETY: caller guarantees `nm` is initialized and `fg` is valid for writes with initialized `random_seed`.
pub unsafe extern "C-unwind" fn aom_noise_model_get_grain_parameters(
    nm: *mut aom_noise_model_t,
    fg: *mut aom_film_grain_t,
) -> i32 {
    let params = (*nm).params;
    if params.lag > 3 {
        eprintln!("params.lag = {} > 3", params.lag);
        return 0;
    }
    let seed = (&raw const (*fg).random_seed).read();
    ::core::ptr::write_bytes(fg, 0, 1);
    (*fg).random_seed = seed;
    let m = noise_model_ref_mut(nm);
    core::compute_grain_parameters(params, &core::build_grain_channels(&m), &mut *fg)
}

// SAFETY: caller guarantees `data`, `den`, `st`, and `psd` point to 3 entries,
// `sub` to 2 entries, non-null planes match `w >> sx` by `h >> sy` at `st`, and `den` does not alias `data`.
pub unsafe extern "C-unwind" fn aom_wiener_denoise_2d(
    data: *const *const u8,
    den: *mut *mut u8,
    w: i32,
    h: i32,
    st: *mut i32,
    sub: *mut i32,
    psd: *mut *mut f32,
    bs: i32,
    bd: i32,
    hbd: i32,
) -> i32 {
    let (sx, sy) = (*sub, *sub.add(1));
    if sx != sy {
        eprintln!("aom_wiener_denoise_2d doesn't handle different chroma subsampling");
        return 0;
    }
    let tx0 = aom_noise_tx_malloc(bs);
    let txc = if sx != 0 {
        aom_noise_tx_malloc(bs >> sx)
    } else {
        tx0
    };
    let mut ret = 0;
    if !tx0.is_null() && !txc.is_null() {
        let mut pl = [None, None, None];
        for c in 0..3usize {
            let (dp, dnp) = (*data.add(c), *den.add(c));
            if dp.is_null() || dnp.is_null() {
                continue;
            }
            let (shx, shy, s) = (
                if c > 0 { sx } else { 0 },
                if c > 0 { sy } else { 0 },
                *st.add(c),
            );
            let (wc, hc, bsc) = (w >> shx, h >> shy, (bs >> shx) as usize);
            let len = core::plane_len(wc, hc, s);
            let out = if hbd != 0 {
                core::OutputPlane::U16(::core::slice::from_raw_parts_mut(dnp.cast(), len))
            } else {
                core::OutputPlane::U8(::core::slice::from_raw_parts_mut(dnp.cast(), len))
            };
            pl[c] = Some((
                plane_samples(dp, wc, hc, s, hbd),
                out,
                ::core::slice::from_raw_parts(*psd.add(c), bsc * bsc),
                s,
            ));
        }
        ret = core::wiener_denoise_2d(pl, w, h, sx, sy, bs, bd, |uc, blk, p| {
            let tx = if uc { txc } else { tx0 };
            let n = ((*tx).block_size as usize) * ((*tx).block_size as usize);
            assert!(blk.len() >= n && p.len() >= n);
            aom_noise_tx_forward(tx, blk.as_ptr());
            aom_noise_tx_filter(tx, p.as_ptr());
            aom_noise_tx_inverse(tx, blk.as_mut_ptr());
        });
    }
    aom_noise_tx_free(tx0);
    if sx != 0 {
        aom_noise_tx_free(txc);
    }
    ret
}

// SAFETY: returned pointer (when non-null) owns its allocated buffers and must be freed with `aom_denoise_and_model_free`.
pub unsafe extern "C-unwind" fn aom_denoise_and_model_alloc(
    bd: i32,
    bs: i32,
    nl: f32,
) -> *mut aom_denoise_and_model_t {
    let ctx = alloc_typed::<aom_denoise_and_model_t>(1, true);
    if ctx.is_null() {
        eprintln!("Unable to allocate denoise_and_model struct");
        return ::core::ptr::null_mut();
    }
    ((*ctx).block_size, (*ctx).noise_level, (*ctx).bit_depth) = (bs, nl, bd);
    let n = (bs as usize).wrapping_mul(bs as usize);
    (*ctx).noise_psd = [
        alloc_typed(n, false),
        alloc_typed(n, false),
        alloc_typed(n, false),
    ];
    if (*ctx).noise_psd.iter().any(|p| p.is_null()) {
        eprintln!("Unable to allocate noise PSD buffers");
        aom_denoise_and_model_free(ctx);
        return ::core::ptr::null_mut();
    }
    ctx
}

// SAFETY: caller guarantees `ctx` is null or returned by `aom_denoise_and_model_alloc`.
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

// SAFETY: caller guarantees `ctx` was allocated by `aom_denoise_and_model_alloc`,
// `sd` is valid (writable if `apply_denoise != 0`), and `fg` is valid for writes with initialized `random_seed`.
pub unsafe extern "C-unwind" fn aom_denoise_and_model_run(
    ctx: *mut aom_denoise_and_model_t,
    sd: *const YV12_BUFFER_CONFIG,
    fg: *mut aom_film_grain_t,
    apply_denoise: i32,
) -> i32 {
    core::denoise_and_model_run_safe(
        &mut raw_denoise::RawDenoiseOps::new(ctx, sd),
        &mut *fg,
        apply_denoise,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::mem::MaybeUninit;

    #[test]
    fn plane_sizes_reject_negative_and_oversized_dimensions() {
        assert_eq!(core::plane_bytes(64, 32, 0), Some(2048));
        assert_eq!(core::plane_bytes(64, 32, 1), Some(4096));
        assert_eq!(core::plane_bytes(-64, 32, 0), None);
        assert_eq!(core::plane_bytes(64, -1, 1), None);
        assert_eq!(core::grid_len(3, 5), Some(15));
        assert_eq!(core::grid_len(-1, 5), None);
        assert_eq!(core::block_count(33, 32, 32), 2);
    }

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

    #[test]
    fn raw_denoise_rejects_unallocated_and_undersized_ops_miri_clean() {
        use super::core::{DenoiseOp, DenoiseOps};

        let mut y_buf = vec![128_u8; 32 * 32];
        let mut u_buf = vec![128_u8; 16 * 16];
        let mut v_buf = vec![128_u8; 16 * 16];
        let mut sd: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        sd.c2rust_unnamed.c2rust_unnamed.y_width = 32;
        sd.c2rust_unnamed_0.c2rust_unnamed.y_height = 32;
        sd.c2rust_unnamed_0.c2rust_unnamed.uv_height = 16;
        sd.c2rust_unnamed_3.c2rust_unnamed.y_stride = 32;
        sd.c2rust_unnamed_3.c2rust_unnamed.uv_stride = 16;
        sd.c2rust_unnamed_4.c2rust_unnamed.y_buffer = y_buf.as_mut_ptr();
        sd.c2rust_unnamed_4.c2rust_unnamed.u_buffer = u_buf.as_mut_ptr();
        sd.c2rust_unnamed_4.c2rust_unnamed.v_buffer = v_buf.as_mut_ptr();
        sd.subsampling_x = 1;
        sd.subsampling_y = 1;

        let ctx = unsafe { aom_denoise_and_model_alloc(8, 16, 4.0) };
        assert!(!ctx.is_null());
        {
            let mut ops = unsafe { raw_denoise::RawDenoiseOps::new(ctx, &sd) };

            // Probe 12: CopyDenoised before ReallocBufs.
            let p12 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ops.op(DenoiseOp::CopyDenoised(true));
            }));
            assert!(p12.is_err());

            // Probe 13: ReallocBufs(1, 1) then CopyDenoised (undersized heap buffers).
            assert_eq!(ops.op(DenoiseOp::ReallocBufs(1, 1)), 1);
            let p13 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ops.op(DenoiseOp::CopyDenoised(true));
            }));
            assert!(p13.is_err());

            // Probe 14: ReallocFlat(1, 1) then FindFlat (needs 2x2 = 4 flat blocks).
            assert_eq!(ops.op(DenoiseOp::ReinitFinder), 1);
            assert_eq!(ops.op(DenoiseOp::ReallocFlat(1, 1)), 1);
            let p14 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ops.op(DenoiseOp::FindFlat);
            }));
            assert!(p14.is_err());

            // Round 2 Probe 10: ReallocBufs then WienerDenoise without FillDefaultPsd.
            assert_eq!(ops.op(DenoiseOp::ReallocBufs(32 * 32, 16 * 16)), 1);
            let r2_p10 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ops.op(DenoiseOp::WienerDenoise);
            }));
            assert!(r2_p10.is_err());

            // Round 2 Probe 12: ReinitModel(use_highbd: 1) on 8-bit frame.
            let bad_params = aom_noise_model_params_t {
                shape: AOM_NOISE_SHAPE_SQUARE as aom_noise_shape,
                lag: 3,
                bit_depth: 8,
                use_highbd: 1,
            };
            let r2_p12 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ops.op(DenoiseOp::ReinitModel(bad_params));
            }));
            assert!(r2_p12.is_err());

            // Round 2 Probe 11: UpdateModel before WienerDenoise (even after valid ReinitModel + FindFlat).
            assert_eq!(ops.op(DenoiseOp::ReallocFlat(2, 2)), 1);
            let ok_params = aom_noise_model_params_t {
                shape: AOM_NOISE_SHAPE_SQUARE as aom_noise_shape,
                lag: 3,
                bit_depth: 8,
                use_highbd: 0,
            };
            assert_eq!(ops.op(DenoiseOp::ReinitModel(ok_params)), 1);
            ops.op(DenoiseOp::FindFlat);
            let mut upd = (0 as aom_noise_status_t, false);
            let r2_p11 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ops.op(DenoiseOp::UpdateModel(&mut upd));
            }));
            assert!(r2_p11.is_err());
        }
        unsafe { aom_denoise_and_model_free(ctx) };

        // Round 3 Probe D: monochrome frame with non-null U/V buffers and undersized UV denoised buffers.
        let mut mono_sd = sd;
        mono_sd.monochrome = 1;
        let ctx_mono = unsafe { aom_denoise_and_model_alloc(8, 16, 4.0) };
        assert!(!ctx_mono.is_null());
        {
            let mut ops_mono = unsafe { raw_denoise::RawDenoiseOps::new(ctx_mono, &mono_sd) };
            assert_eq!(ops_mono.op(DenoiseOp::ReallocBufs(32 * 32, 1)), 1);
            assert_eq!(ops_mono.op(DenoiseOp::FillDefaultPsd), 1);
            let r3_pd = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ops_mono.op(DenoiseOp::WienerDenoise);
            }));
            assert!(r3_pd.is_err());
        }
        unsafe { aom_denoise_and_model_free(ctx_mono) };

        // Round 4 regression: if ReinitModel fails after ReallocBufs (leaving noise_psd uninit),
        // ctx dimensions must remain unset so the next aom_denoise_and_model_run triggers
        // need_realloc and runs FillDefaultPsd before WienerDenoise (0 uninit reads under Miri).
        let ctx_fail = unsafe { aom_denoise_and_model_alloc(8, 16, 4.0) };
        assert!(!ctx_fail.is_null());
        {
            let mut ops_fail = unsafe { raw_denoise::RawDenoiseOps::new(ctx_fail, &sd) };
            assert_eq!(ops_fail.op(DenoiseOp::ReallocBufs(32 * 32, 16 * 16)), 1);
            assert_eq!(ops_fail.op(DenoiseOp::ReallocFlat(2, 2)), 1);
            assert_eq!(ops_fail.op(DenoiseOp::ReinitFinder), 1);
            let fail_params = aom_noise_model_params_t {
                shape: AOM_NOISE_SHAPE_SQUARE as aom_noise_shape,
                lag: 99,
                bit_depth: 8,
                use_highbd: 0,
            };
            assert_eq!(ops_fail.op(DenoiseOp::ReinitModel(fail_params)), 0);
        }
        unsafe {
            assert_eq!((*ctx_fail).width, 0);
            assert_eq!((*ctx_fail).height, 0);
            let mut fg: aom_film_grain_t = ::core::mem::zeroed();
            fg.random_seed = 7391;
            assert_eq!(aom_denoise_and_model_run(ctx_fail, &sd, &raw mut fg, 0), 1);
            assert_eq!((*ctx_fail).width, 32);
            assert_eq!((*ctx_fail).height, 32);
            aom_denoise_and_model_free(ctx_fail);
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
