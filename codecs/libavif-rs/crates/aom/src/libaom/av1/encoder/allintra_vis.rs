/*
 * Copyright (c) 2021, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/allintra_vis.c.

use crate::aom_dsp::avg::aom_satd_c;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::aom_free_frame_buffer;
use crate::av1::common::av1_common_int::{av1_num_planes, set_mi_row_col, set_plane_n4};
use crate::av1::common::blockd::{get_bit_depth_info, is_cur_buf_hbd};
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::encoder::av1_quantize::av1_frame_init_quantizer;
use crate::av1::encoder::model_rd::model_rd_sse_fn;
use crate::av1::encoder::types::*;
use crate::types::*;

pub const MB_WIENER_PRED_BUF_STRIDE: i32 = 128;
pub const VAR_BOOST_MAX_BOOST: f64 = 8.0f64;

#[forbid(unsafe_code)]
mod safe {
    use core::ffi::CStr;

    use super::VAR_BOOST_MAX_BOOST;
    use crate::aom_dsp::aom_dsp_common::fclamp;
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_wide, num_pels_log2_lookup,
        txsize_to_bsize,
    };
    use crate::av1::encoder::ratectrl::{av1_convert_q_to_qindex, av1_convert_qindex_to_q};
    use crate::av1::encoder::types::{WeberStats, AV1_PROB_COST_SHIFT};
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) const SOURCE_FILE: &CStr = c"upstream/aom/av1/encoder/allintra_vis.c";

    #[derive(Clone, Copy)]
    pub(super) struct WeberGrid<'a> {
        pub(super) stats: &'a [WeberStats],
        pub(super) mb_stride: usize,
        pub(super) weber_bsize: BLOCK_SIZE,
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
    }

    pub(super) fn wiener_pred_buf_size(is_high_bitdepth: i32) -> usize {
        c_assert!(
            (BLOCK_128X128 as i32) < BLOCK_SIZES_ALL as i32,
            c"MB_WIENER_PRED_BLOCK_SIZE < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/allintra_vis.c",
            45,
            c"av1_alloc_mb_wiener_var_pred_buf"
        );
        let buf_width = block_size_wide[BLOCK_128X128 as usize] as i32;
        let buf_height = block_size_high[BLOCK_128X128 as usize] as i32;
        c_assert!(
            buf_width == 128,
            c"buf_width == MB_WIENER_PRED_BUF_STRIDE",
            c"upstream/aom/av1/encoder/allintra_vis.c",
            48,
            c"av1_alloc_mb_wiener_var_pred_buf"
        );
        ((buf_width * buf_height) as usize).wrapping_mul(core::mem::size_of::<u8>())
            << is_high_bitdepth
    }

    pub(super) fn get_satd(
        grid: &WeberGrid<'_>,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> i64 {
        let mi_wide = mi_size_wide[bsize as usize] as i32;
        let mi_high = mi_size_high[bsize as usize] as i32;
        let mi_step = mi_size_wide[grid.weber_bsize as usize] as i32;
        let mut mb_count = 0i32;
        let mut satd = 0i64;
        let mut row = mi_row;
        while row < mi_row + mi_high {
            let mut col = mi_col;
            while col < mi_col + mi_wide {
                if row < grid.mi_rows && col < grid.mi_cols {
                    let idx = (row / mi_step) as usize * grid.mb_stride + (col / mi_step) as usize;
                    satd += grid.stats[idx].satd;
                    mb_count += 1;
                }
                col += mi_step;
            }
            row += mi_step;
        }
        if mb_count != 0 {
            satd = (satd / mb_count as i64) as i32 as i64;
        }
        satd = satd.max(1);
        satd as i32 as i64
    }

    pub(super) fn get_sse(
        grid: &WeberGrid<'_>,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> i64 {
        let mi_wide = mi_size_wide[bsize as usize] as i32;
        let mi_high = mi_size_high[bsize as usize] as i32;
        let mi_step = mi_size_wide[grid.weber_bsize as usize] as i32;
        let mut mb_count = 0i32;
        let mut distortion = 0i64;
        let mut row = mi_row;
        while row < mi_row + mi_high {
            let mut col = mi_col;
            while col < mi_col + mi_wide {
                if row < grid.mi_rows && col < grid.mi_cols {
                    let idx = (row / mi_step) as usize * grid.mb_stride + (col / mi_step) as usize;
                    distortion += grid.stats[idx].distortion;
                    mb_count += 1;
                }
                col += mi_step;
            }
            row += mi_step;
        }
        if mb_count != 0 {
            distortion = (distortion / mb_count as i64) as i32 as i64;
        }
        distortion = distortion.max(1);
        distortion as i32 as i64
    }

    pub(super) fn get_max_scale(
        grid: &WeberGrid<'_>,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> f64 {
        let mi_wide = mi_size_wide[bsize as usize] as i32;
        let mi_high = mi_size_high[bsize as usize] as i32;
        let mi_step = mi_size_wide[grid.weber_bsize as usize] as i32;
        let mut min_max_scale = 10.0f64;
        let mut row = mi_row;
        while row < mi_row + mi_high {
            let mut col = mi_col;
            while col < mi_col + mi_wide {
                if row < grid.mi_rows && col < grid.mi_cols {
                    let idx = (row / mi_step) as usize * grid.mb_stride + (col / mi_step) as usize;
                    let ms = grid.stats[idx].max_scale;
                    if ms >= 1.0f64 && ms < min_max_scale {
                        min_max_scale = ms;
                    }
                }
                col += mi_step;
            }
            row += mi_step;
        }
        min_max_scale
    }

    pub(super) fn get_window_wiener_var(
        grid: &WeberGrid<'_>,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> i32 {
        let mi_wide = mi_size_wide[bsize as usize] as i32;
        let mi_high = mi_size_high[bsize as usize] as i32;
        let mi_step = mi_size_wide[grid.weber_bsize as usize] as i32;
        let mut mb_count = 0i32;
        let mut base_num = 1.0f64;
        let mut base_den = 1.0f64;
        let mut base_reg = 1.0f64;
        let mut row = mi_row;
        while row < mi_row + mi_high {
            let mut col = mi_col;
            while col < mi_col + mi_wide {
                if row < grid.mi_rows && col < grid.mi_cols {
                    let idx = (row / mi_step) as usize * grid.mb_stride + (col / mi_step) as usize;
                    let ws = &grid.stats[idx];
                    base_num += ws.distortion as f64
                        * (ws.src_variance as f64).sqrt()
                        * (ws.rec_pix_max as i32 as f64);
                    base_den += (ws.rec_pix_max as i32 as f64 * (ws.src_variance as f64).sqrt()
                        - ws.src_pix_max as i32 as f64 * (ws.rec_variance as f64).sqrt())
                    .abs();
                    base_reg +=
                        (ws.distortion as f64).sqrt() * (ws.src_pix_max as f64).sqrt() * 0.1f64;
                    mb_count += 1;
                }
                col += mi_step;
            }
            row += mi_step;
        }
        let sb_wiener_var =
            ((base_num + base_reg) / (base_den + base_reg) / mb_count as f64) as i32;
        sb_wiener_var.max(1)
    }

    pub(super) fn get_var_perceptual_ai(
        grid: &WeberGrid<'_>,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> i32 {
        let mi_wide = mi_size_wide[bsize as usize] as i32;
        let mi_high = mi_size_high[bsize as usize] as i32;
        let mut sb_wiener_var = get_window_wiener_var(grid, bsize, mi_row, mi_col);
        if mi_row >= mi_high / 2 {
            let v = get_window_wiener_var(grid, bsize, mi_row - mi_high / 2, mi_col);
            if v < sb_wiener_var {
                sb_wiener_var = v;
            }
        }
        if mi_row <= grid.mi_rows - mi_high - mi_high / 2 {
            let v = get_window_wiener_var(grid, bsize, mi_row + mi_high / 2, mi_col);
            if v < sb_wiener_var {
                sb_wiener_var = v;
            }
        }
        if mi_col >= mi_wide / 2 {
            let v = get_window_wiener_var(grid, bsize, mi_row, mi_col - mi_wide / 2);
            if v < sb_wiener_var {
                sb_wiener_var = v;
            }
        }
        if mi_col <= grid.mi_cols - mi_wide - mi_wide / 2 {
            let v = get_window_wiener_var(grid, bsize, mi_row, mi_col + mi_wide / 2);
            if v < sb_wiener_var {
                sb_wiener_var = v;
            }
        }
        sb_wiener_var
    }

    pub(super) fn estimate_rate(
        qcoeff: &[tran_low_t],
        scan: &[i16],
        eob: i32,
        tx_size: TX_SIZE,
    ) -> i32 {
        c_assert!(
            (1 << num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32) >= eob,
            c"(1 << num_pels_log2_lookup[txsize_to_bsize[tx_size]]) >= eob",
            c"upstream/aom/av1/encoder/allintra_vis.c",
            251,
            c"rate_estimator"
        );
        let ln2 = 2.0f64.ln();
        let mut rate_cost = 1i32;
        for &pos in &scan[..eob as usize] {
            let abs_level = qcoeff[pos as usize].abs();
            rate_cost += ((abs_level as f64).ln_1p() / ln2) as i32 + 1 + i32::from(abs_level > 0);
        }
        rate_cost << AV1_PROB_COST_SHIFT
    }

    #[derive(Clone, Copy)]
    pub(super) struct WeberBlockAccum {
        pub(super) rec_pix_max: i16,
        pub(super) rec_variance: i64,
        pub(super) src_pix_max: i16,
        pub(super) src_variance: i64,
        pub(super) distortion: i64,
        pub(super) src_mean: i64,
        pub(super) rec_mean: i64,
        pub(super) dist_mean: i64,
    }

    impl WeberBlockAccum {
        #[inline]
        pub(super) fn new() -> Self {
            Self {
                rec_pix_max: 1,
                rec_variance: 0,
                src_pix_max: 1,
                src_variance: 0,
                distortion: 0,
                src_mean: 0,
                rec_mean: 0,
                dist_mean: 0,
            }
        }

        #[inline]
        pub(super) fn accumulate_row<T: Copy + Into<i32>>(&mut self, src: &[T], rec: &[T]) {
            for (&s, &r) in src.iter().zip(rec.iter()) {
                let src_pix: i32 = s.into();
                let rec_pix: i32 = r.into();
                let diff = src_pix - rec_pix;
                self.src_mean += src_pix as i64;
                self.rec_mean += rec_pix as i64;
                self.dist_mean += diff as i64;
                self.src_variance += (src_pix * src_pix) as i64;
                self.rec_variance += (rec_pix * rec_pix) as i64;
                if src_pix > self.src_pix_max as i32 {
                    self.src_pix_max = src_pix as i16;
                }
                if rec_pix > self.rec_pix_max as i32 {
                    self.rec_pix_max = rec_pix as i16;
                }
                self.distortion += (diff * diff) as i64;
            }
        }

        #[inline]
        pub(super) fn write_into(
            self,
            out: &mut WeberStats,
            pix_num: i64,
            satd: i64,
            qcoeff: &mut [tran_low_t],
        ) {
            qcoeff[0] = 0;
            let mut max_scale = 0i32;
            for &c in &qcoeff[1..] {
                let abs_c = c.abs();
                if abs_c > max_scale {
                    max_scale = abs_c;
                }
            }
            out.src_variance = self.src_variance - self.src_mean * self.src_mean / pix_num;
            out.rec_variance = self.rec_variance - self.rec_mean * self.rec_mean / pix_num;
            out.distortion = self.distortion - self.dist_mean * self.dist_mean / pix_num;
            out.satd = satd;
            out.max_scale = max_scale as f64;
            out.src_pix_max = self.src_pix_max;
            out.rec_pix_max = self.rec_pix_max;
        }
    }

    pub(super) fn estimate_wiener_var_norm(
        grid: &WeberGrid<'_>,
        norm_block_size: BLOCK_SIZE,
    ) -> i64 {
        c_assert!(
            (norm_block_size as i32) >= (BLOCK_16X16 as i32)
                && (norm_block_size as i32) <= (BLOCK_128X128 as i32),
            c"norm_block_size >= BLOCK_16X16 && norm_block_size <= BLOCK_128X128",
            c"upstream/aom/av1/encoder/allintra_vis.c",
            497,
            c"estimate_wiener_var_norm"
        );
        let norm_step = mi_size_wide[norm_block_size as usize] as i32;
        let mut sb_wiener_log = 0.0f64;
        let mut sb_count = 0.0f64;
        let mut mi_row = 0;
        while mi_row < grid.mi_rows {
            let mut mi_col = 0;
            while mi_col < grid.mi_cols {
                let sb_wiener_var = get_var_perceptual_ai(grid, norm_block_size, mi_row, mi_col);
                let satd = get_satd(grid, norm_block_size, mi_row, mi_col);
                let sse = get_sse(grid, norm_block_size, mi_row, mi_col);
                let scaled_satd = satd as f64 / (sse as f64).sqrt();
                sb_wiener_log += scaled_satd * (sb_wiener_var as f64).ln();
                sb_count += scaled_satd;
                mi_col += norm_step;
            }
            mi_row += norm_step;
        }
        let mut norm_factor = 1i64;
        if sb_count > 0.0f64 {
            norm_factor = (sb_wiener_log / sb_count).exp() as i64;
        }
        norm_factor.max(1)
    }

    pub(super) fn refine_wiener_var_norm(
        grid: &WeberGrid<'_>,
        norm_block_size: BLOCK_SIZE,
        mut norm_wiener_variance: i64,
    ) -> i64 {
        let norm_step = mi_size_wide[norm_block_size as usize] as i32;
        for _ in 0..2 {
            let mut sb_wiener_log = 0.0f64;
            let mut sb_count = 0.0f64;
            let mut mi_row = 0;
            while mi_row < grid.mi_rows {
                let mut mi_col = 0;
                while mi_col < grid.mi_cols {
                    let mut sb_wiener_var =
                        get_var_perceptual_ai(grid, norm_block_size, mi_row, mi_col);
                    let mut beta = norm_wiener_variance as f64 / sb_wiener_var as f64;
                    let raw_max_scale = get_max_scale(grid, norm_block_size, mi_row, mi_col);
                    let min_max_scale = if 1.0f64 > raw_max_scale {
                        1.0f64
                    } else {
                        raw_max_scale
                    };
                    if beta >= 4.0f64 {
                        beta = 4.0f64;
                    }
                    if beta <= 0.25f64 {
                        beta = 0.25f64;
                    }
                    if !(beta < 1.0f64 / min_max_scale) {
                        sb_wiener_var = (norm_wiener_variance as f64 / beta) as i32;
                        let satd = get_satd(grid, norm_block_size, mi_row, mi_col);
                        let sse = get_sse(grid, norm_block_size, mi_row, mi_col);
                        let scaled_satd = satd as f64 / (sse as f64).sqrt();
                        sb_wiener_log += scaled_satd * (sb_wiener_var as f64).ln();
                        sb_count += scaled_satd;
                    }
                    mi_col += norm_step;
                }
                mi_row += norm_step;
            }
            if sb_count > 0.0f64 {
                norm_wiener_variance = (sb_wiener_log / sb_count).exp() as i64;
            }
            norm_wiener_variance = norm_wiener_variance.max(1);
        }
        norm_wiener_variance
    }

    #[inline]
    pub(super) fn should_turn_off_intra_tools(
        base_qindex: i32,
        width: i32,
        height: i32,
        sum_rec_distortion: f64,
        sum_est_rate: f64,
    ) -> bool {
        const HIGH_QUALITY_QINDEX: i32 = 128;
        const HIGH_QUALITY_BPP: f64 = 2.0;
        const HIGH_QUALITY_DIST_PER_PIX: f64 = 4.0;
        let dist_per_pix = sum_rec_distortion / (width * height) as f64;
        let estimate_bpp = sum_est_rate / (width * height * 100) as f64;
        base_qindex < HIGH_QUALITY_QINDEX
            && estimate_bpp > HIGH_QUALITY_BPP
            && dist_per_pix < HIGH_QUALITY_DIST_PER_PIX
    }

    pub(super) fn parse_ext_rate_distribution(
        contents: &str,
        mi_rows: i32,
        mi_cols: i32,
        weber_bsize: BLOCK_SIZE,
        prep_rate_estimates: &[i32],
        ext_rate_distribution: &mut [f64],
    ) -> Option<f64> {
        let mb_step = mi_size_wide[weber_bsize as usize] as i32;
        const BLOCK_STEP: i32 = 4;
        let mut tokens = contents.split_ascii_whitespace();
        let mut ext_rate_sum = 0.0f64;
        let mut row = 0;
        while row < mi_rows {
            let mut col = 0;
            while col < mi_cols {
                let val: f32 = tokens.next()?.parse().ok()?;
                ext_rate_sum += val as f64;
                let idx = (row / mb_step * mi_cols + col / mb_step) as usize;
                ext_rate_distribution[idx] = val as f64;
                col += BLOCK_STEP;
            }
            row += BLOCK_STEP;
        }
        let mut uniform_rate_sum = 0i32;
        let mut row = 0;
        while row < mi_rows {
            let mut col = 0;
            while col < mi_cols {
                let mut rate_sum = 0i32;
                let mut r = 0;
                while r < BLOCK_STEP {
                    let mut c = 0;
                    while c < BLOCK_STEP {
                        let mi_row = row + r;
                        let mi_col = col + c;
                        let idx = (mi_row / mb_step * mi_cols + mi_col / mb_step) as usize;
                        rate_sum += prep_rate_estimates[idx];
                        c += mb_step;
                    }
                    r += mb_step;
                }
                uniform_rate_sum += rate_sum;
                col += BLOCK_STEP;
            }
            row += BLOCK_STEP;
        }
        Some(uniform_rate_sum as f64 / ext_rate_sum)
    }

    pub(super) fn rate_guided_scale(
        grid: &WeberGrid<'_>,
        ext_rate_distribution: &[f64],
        prep_rate_estimates: &[i32],
        ext_rate_scale: f64,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> f64 {
        let mb_step = mi_size_wide[grid.weber_bsize as usize] as i32;
        let block_step = mi_size_wide[BLOCK_16X16 as usize] as i32;
        let mut sb_rate_hific = 0.0f64;
        let mut sb_rate_uniform = 0.0f64;
        let mut row = mi_row;
        while row < mi_row + mi_size_wide[bsize as usize] as i32 {
            let mut col = mi_col;
            while col < mi_col + mi_size_high[bsize as usize] as i32 {
                sb_rate_hific += ext_rate_distribution
                    [(row / mb_step) as usize * grid.mb_stride + (col / mb_step) as usize];
                let mut r = 0;
                while r < block_step {
                    let mut c = 0;
                    while c < block_step {
                        let this_row = row + r;
                        let this_col = col + c;
                        sb_rate_uniform +=
                            prep_rate_estimates[(this_row / mb_step) as usize * grid.mb_stride
                                + (this_col / mb_step) as usize] as f64;
                        c += mb_step;
                    }
                    r += mb_step;
                }
                col += block_step;
            }
            row += block_step;
        }
        sb_rate_hific *= ext_rate_scale;
        let rate_diff = 1.0f64 * (sb_rate_hific - sb_rate_uniform) / sb_rate_uniform;
        let mut scale = 2.0f64.powf(rate_diff);
        scale = scale * scale;
        let raw_ms = get_max_scale(grid, bsize, mi_row, mi_col);
        let min_max_scale = if 1.0f64 > raw_ms { 1.0f64 } else { raw_ms };
        let inv = 1.0f64 / scale;
        1.0f64
            / if inv < min_max_scale {
                inv
            } else {
                min_max_scale
            }
    }

    #[inline]
    pub(super) fn perceptual_ai_beta(
        grid: &WeberGrid<'_>,
        norm_wiener_variance: i64,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> f64 {
        let sb_wiener_var = get_var_perceptual_ai(grid, bsize, mi_row, mi_col);
        let mut beta = norm_wiener_variance as f64 / sb_wiener_var as f64;
        let raw_ms = get_max_scale(grid, bsize, mi_row, mi_col);
        let min_max_scale = if 1.0f64 > raw_ms { 1.0f64 } else { raw_ms };
        let inv = 1.0f64 / beta;
        beta = 1.0f64
            / if inv < min_max_scale {
                inv
            } else {
                min_max_scale
            };
        if beta >= 4.0f64 {
            beta = 4.0f64;
        }
        if beta <= 0.25f64 {
            beta = 0.25f64;
        }
        beta
    }

    #[inline]
    pub(super) fn clamp_sbq_from_offset(
        base_qindex: i32,
        mut offset: i32,
        delta_q_res: i32,
        mult: i32,
    ) -> i32 {
        let max_offset = delta_q_res * mult;
        offset = offset.min(max_offset - 1).max(-max_offset + 1);
        let mut qindex = (base_qindex + offset).min(255).max(0);
        if base_qindex > MINQ {
            qindex = qindex.max(1);
        }
        qindex
    }

    #[inline]
    fn round_away_from_zero(v: f64) -> i32 {
        if v < 0.0f64 {
            (v - 0.5f64) as i32
        } else {
            (v + 0.5f64) as i32
        }
    }

    #[inline]
    pub(super) fn ur_model_delta_q(var: f64) -> (i32, i32) {
        const MODEL_CHANGE: [f64; 2] = [3.0f64, 3.0f64];
        const A: [f64; 2] = [-24.50f64 * 4.0f64, -17.20f64 * 4.0f64];
        const B: [f64; 2] = [0.004898f64, 0.003093f64];
        const C: [f64; 2] = [
            (29.932f64 + MODEL_CHANGE[0]) * 4.0f64,
            (42.100f64 + MODEL_CHANGE[1]) * 4.0f64,
        ];
        let v0 = A[0] * (-B[0] * var).exp() + C[0];
        let v1 = A[1] * (-B[1] * var).exp() + C[1];
        (round_away_from_zero(v0), round_away_from_zero(v1))
    }

    pub(super) fn finalize_ur_delta_q_map(
        mb_delta_q0: &[i32],
        mb_delta_q1: &[i32],
        raw_avg_sum: [i32; 2],
        cq_level: i32,
        deltaq_strength: u32,
        out: &mut [i32],
    ) {
        let count = mb_delta_q0.len() as f64;
        let delta_q_avg = [
            round_away_from_zero(raw_avg_sum[0] as f64 / count),
            round_away_from_zero(raw_avg_sum[1] as f64 / count),
        ];
        let (model_idx, scaling_factor) = if cq_level < delta_q_avg[0] {
            (0usize, cq_level as f64 / delta_q_avg[0] as f64)
        } else if cq_level < delta_q_avg[1] {
            (
                2usize,
                (cq_level - delta_q_avg[0]) as f64 / (delta_q_avg[1] - delta_q_avg[0]) as f64,
            )
        } else {
            (
                1usize,
                (MAXQ - cq_level) as f64 / (MAXQ - delta_q_avg[1]) as f64,
            )
        };
        let new_delta_q_avg =
            delta_q_avg[0] as f64 + scaling_factor * (delta_q_avg[1] - delta_q_avg[0]) as f64;
        let strength_scale = deltaq_strength as f64 / 100.0f64;

        if model_idx == 2 {
            for ((&q0, &q1), dst) in mb_delta_q0
                .iter()
                .zip(mb_delta_q1.iter())
                .zip(out.iter_mut())
            {
                let delta_q = q0 as f64 + scaling_factor * (q1 - q0) as f64;
                *dst = round_away_from_zero(strength_scale * (delta_q - new_delta_q_avg));
            }
        } else {
            let src = if model_idx == 0 {
                mb_delta_q0
            } else {
                mb_delta_q1
            };
            let avg = delta_q_avg[model_idx];
            for (&q, dst) in src.iter().zip(out.iter_mut()) {
                *dst = round_away_from_zero(strength_scale * scaling_factor * (q - avg) as f64);
            }
        }
    }

    #[inline]
    pub(super) fn sbq_user_rating_index(
        bsize: BLOCK_SIZE,
        mi_cols: i32,
        mi_row: i32,
        mi_col: i32,
    ) -> usize {
        let num_mi_w = mi_size_wide[bsize as usize] as i32;
        let num_mi_h = mi_size_high[bsize as usize] as i32;
        let num_cols = (mi_cols + num_mi_w - 1) / num_mi_w;
        (mi_row / num_mi_h * num_cols + mi_col / num_mi_w) as usize
    }

    #[inline]
    pub(super) fn sbq_user_rating_based(base_qindex: i32, delta_q: i32) -> i32 {
        (base_qindex + delta_q).clamp(1, 255)
    }

    #[inline]
    pub(super) fn variance_boost_qstep_ratio(mut variance: u32, deltaq_strength: u32) -> f64 {
        let mut strength = deltaq_strength as f64 / 100.0f64 * 3.0f64;
        strength = fclamp(strength, 0.0f64, 6.0f64);
        if variance == 0 {
            variance = 1;
        }
        let qstep_ratio = 0.15f64 * strength * (-(variance as f64).log2() + 10.0f64) + 1.0f64;
        fclamp(qstep_ratio, 1.0f64, VAR_BOOST_MAX_BOOST)
    }

    #[inline]
    pub(super) fn variance_boost_sb_qindex(base_qindex: i32, target_qindex: i32) -> i32 {
        let mut boost = ((base_qindex as f64 + 544.0f64) * (base_qindex - target_qindex) as f64
            / 1279.0f64)
            .round() as i32;
        if boost > 80 {
            boost = 80;
        }
        (base_qindex - boost).max(1)
    }

    #[inline]
    pub(super) fn check_alloc_or_report(
        setjmp: i32,
        ok: bool,
        debug_fmt: &'static CStr,
        release_msg: &'static CStr,
        line: u32,
        func: &'static CStr,
        mut report_err: impl FnMut(&'static CStr, Option<i32>),
    ) {
        c_assert!(
            setjmp != 0,
            c"((cm)->error)->setjmp",
            SOURCE_FILE,
            line,
            func
        );
        if !ok {
            if cfg!(debug_assertions) {
                report_err(debug_fmt, Some(line as i32));
            } else {
                report_err(release_msg, None);
            }
        }
    }

    pub(super) fn load_ext_rate_distribution(
        path: Option<&str>,
        mi_rows: i32,
        mi_cols: i32,
        weber_bsize: BLOCK_SIZE,
        prep: &[i32],
        ext: &mut [f64],
    ) -> Option<f64> {
        let Some(contents) = path.and_then(|p| std::fs::read_to_string(p).ok()) else {
            c_assert!(
                false,
                c"pfile != NULL",
                SOURCE_FILE,
                553,
                c"ext_rate_guided_quantization"
            );
            return None;
        };
        let Some(scale) =
            parse_ext_rate_distribution(&contents, mi_rows, mi_cols, weber_bsize, prep, ext)
        else {
            c_assert!(
                false,
                c"fields_converted == 1",
                SOURCE_FILE,
                563,
                c"ext_rate_guided_quantization"
            );
            return None;
        };
        Some(scale)
    }

    #[inline]
    pub(super) fn ur_grid_dims(
        sb_size: BLOCK_SIZE,
        mi_rows: i32,
        mi_cols: i32,
    ) -> (i32, i32, i32, i32, usize) {
        let num_mi_w = mi_size_wide[sb_size as usize] as i32;
        let num_mi_h = mi_size_high[sb_size as usize] as i32;
        let num_cols = (mi_cols + num_mi_w - 1) / num_mi_w;
        let num_rows = (mi_rows + num_mi_h - 1) / num_mi_h;
        (
            num_mi_w,
            num_mi_h,
            num_cols,
            num_rows,
            (num_rows * num_cols) as usize,
        )
    }

    #[inline]
    pub(super) fn alloc_pred_buf_safe(e: &mut super::env::AllIntraEnv) {
        let (ok, setjmp) = e.alloc_pred_buf();
        check_alloc_or_report(
            setjmp,
            ok,
            c"Failed to allocate td->wiener_tmp_pred_buf at %s:%d",
            c"Failed to allocate td->wiener_tmp_pred_buf",
            52,
            c"av1_alloc_mb_wiener_var_pred_buf",
            |msg, l| e.report_mem_error(msg, l),
        );
    }

    pub(super) fn init_wiener_var_buffer_safe(e: &mut super::env::AllIntraEnv) {
        let s = e.read_setup();
        e.set_weber_bsize(BLOCK_8X8);
        if s.has_weber_stats && (!s.enable_rg || (s.has_prep_rate && s.has_ext_rate)) {
            return;
        }
        let count = s.frame_grid_len;
        let func = c"av1_init_mb_wiener_var_buffer";
        let specs: [(u8, &CStr, &CStr, u32); 3] = [
            (
                0,
                c"Failed to allocate cpi->mb_weber_stats at %s:%d",
                c"Failed to allocate cpi->mb_weber_stats",
                78,
            ),
            (
                1,
                c"Failed to allocate cpi->prep_rate_estimates at %s:%d",
                c"Failed to allocate cpi->prep_rate_estimates",
                84,
            ),
            (
                2,
                c"Failed to allocate cpi->ext_rate_distribution at %s:%d",
                c"Failed to allocate cpi->ext_rate_distribution",
                89,
            ),
        ];
        let n = if s.enable_rg { 3 } else { 1 };
        for &(slot, dfmt, rmsg, line) in &specs[..n] {
            let (ok, setjmp) = e.alloc_zeroed_slot(slot, count);
            check_alloc_or_report(setjmp, ok, dfmt, rmsg, line, func, |msg, l| {
                e.report_mem_error(msg, l)
            });
        }
    }

    pub(super) fn init_ur_var_buffer_safe(e: &mut super::env::AllIntraEnv) {
        let s = e.read_setup();
        if s.has_mb_delta_q {
            return;
        }
        let (ok, setjmp) = e.alloc_zeroed_slot(3, s.ur_mb_len);
        check_alloc_or_report(
            setjmp,
            ok,
            c"Failed to allocate cpi->mb_delta_q at %s:%d",
            c"Failed to allocate cpi->mb_delta_q",
            782,
            c"av1_init_mb_ur_var_buffer",
            |msg, l| e.report_mem_error(msg, l),
        );
    }

    pub(super) fn calc_mb_wiener_var_row_safe(
        e: &mut super::env::AllIntraEnv,
        mi_row: i32,
        qcoeff: &mut [tran_low_t],
        sum_dist: &mut f64,
        sum_rate: &mut f64,
    ) {
        let s = e.read_setup();
        let layout = super::env::WienerRowLayout::new(s.weber_bsize, mi_row, s.mi_cols);
        let mut mt_unit_col = 0i32;
        let mut mi_col = 0i32;
        while mi_col < s.mi_cols {
            if mi_col % layout.mt_unit_step() == 0
                && e.row_sync_read(layout.mt_thread_id(), mt_unit_col)
            {
                break;
            }
            e.row_setup_block(mi_row, mi_col, layout.mi_width(), layout.mi_height());
            let mut best_mode = DC_PRED as PREDICTION_MODE;
            let mut best_intra_cost = i32::MAX;
            let mut mode = INTRA_MODE_START as PREDICTION_MODE;
            while (mode as i32) < INTRA_MODE_END as i32 {
                let cost = e.row_predict_txfm(mi_row, mi_col, &layout, mode);
                if cost < best_intra_cost {
                    best_intra_cost = cost;
                    best_mode = mode;
                }
                mode = mode.wrapping_add(1);
            }
            let _ = e.row_predict_txfm(mi_row, mi_col, &layout, best_mode);
            let grid_offset =
                (mi_row / layout.mb_step() * s.frame_mi_cols + mi_col / layout.mb_step()) as usize;
            if grid_offset < s.frame_grid_len {
                let rate = e.row_quant_and_inv_txfm(&layout, s.enable_rg);
                if s.enable_rg {
                    e.store_prep_rate(grid_offset, rate);
                }
                let mut acc = WeberBlockAccum::new();
                e.row_accum_block(mi_row, mi_col, layout.block_size() as usize, &mut acc);
                if s.auto_intra_tools_off {
                    *sum_dist += acc.distortion as f64;
                    *sum_rate += e.model_rd_est_rate(acc.distortion, layout.pix_num()) as f64;
                }
                let mut ws = WeberStats {
                    rec_pix_max: 0,
                    rec_variance: 0,
                    src_pix_max: 0,
                    src_variance: 0,
                    distortion: 0,
                    satd: 0,
                    max_scale: 0.0,
                    mb_wiener_variance: 0,
                };
                acc.write_into(
                    &mut ws,
                    layout.pix_num() as i64,
                    best_intra_cost as i64,
                    &mut qcoeff[..layout.coeff_count() as usize],
                );
                e.store_weber_stats(grid_offset, ws);
            }
            if (mi_col + layout.mb_step()) % layout.mt_unit_step() == 0
                || mi_col + layout.mb_step() >= s.mi_cols
            {
                e.row_sync_write(layout.mt_thread_id(), mt_unit_col, layout.mt_unit_cols());
                mt_unit_col += 1;
            }
            mi_col += layout.mb_step();
        }
    }

    pub(super) fn set_mb_wiener_variance_safe(e: &mut super::env::AllIntraEnv) {
        let s = e.read_setup();
        if !e.wiener_frame_setup() {
            e.report_mem_error(c"Failed to allocate frame buffer", None);
        }
        let (mut dist, mut rate) = (0.0f64, 0.0f64);
        if s.use_mt_wiener {
            e.wiener_run_mt(&mut dist, &mut rate);
        } else {
            let step = mi_size_wide[s.weber_bsize as usize] as i32;
            let mut sd = crate::platform::Aligned32([0i16; 1024]);
            let mut co = crate::platform::Aligned32([0 as tran_low_t; 1024]);
            let mut qc = crate::platform::Aligned32([0 as tran_low_t; 1024]);
            let mut dq = crate::platform::Aligned32([0 as tran_low_t; 1024]);
            e.wiener_set_dummy_sync();
            let mut r = 0i32;
            while r < s.frame_mi_rows {
                e.wiener_run_st_row(
                    r, &mut sd.0, &mut co.0, &mut qc.0, &mut dq.0, &mut dist, &mut rate,
                );
                r += step;
            }
        }
        let s2 = e.read_setup();
        if s2.auto_intra_tools_off
            && should_turn_off_intra_tools(s2.base_qindex, s2.cm_w, s2.cm_h, dist, rate)
        {
            e.disable_intra_tools();
        }
        if s.enable_rg {
            e.load_ext_rate_dist(s.frame_mi_rows, s.frame_mi_cols, s.weber_bsize);
        }
        let norm = e.with_weber_grid(|grid, _, _| {
            refine_wiener_var_norm(&grid, s.sb_size, estimate_wiener_var_norm(&grid, s.sb_size))
        });
        e.wiener_finish(norm);
    }

    pub(super) fn get_sbq_perceptual_ai_safe(
        e: &super::env::AllIntraEnv,
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
    ) -> i32 {
        let s = e.read_setup();
        e.with_weber_grid(|grid, ext, prep| {
            if s.enable_rg {
                let scale = rate_guided_scale(
                    &grid,
                    ext.unwrap_or(&[]),
                    prep.unwrap_or(&[]),
                    s.ext_rate_scale,
                    bsize,
                    mi_row,
                    mi_col,
                );
                clamp_sbq_from_offset(
                    s.base_qindex,
                    e.deltaq_offset(s.bit_depth, s.base_qindex, scale),
                    s.delta_q_res,
                    10,
                )
            } else {
                let beta = perceptual_ai_beta(&grid, s.norm_wiener_variance, bsize, mi_row, mi_col);
                clamp_sbq_from_offset(
                    s.base_qindex,
                    e.deltaq_offset(s.bit_depth, s.base_qindex, beta),
                    s.delta_q_res,
                    20,
                )
            }
        })
    }

    pub(super) fn set_mb_ur_variance_safe(e: &mut super::env::AllIntraEnv) {
        let s = e.read_setup();
        let (num_mi_w, num_mi_h, num_cols, num_rows, total) =
            ur_grid_dims(s.sb_size, s.mi_rows, s.mi_cols);
        let func = c"av1_set_mb_ur_variance";
        if let Err((slot, setjmp)) = e.ur_alloc(total) {
            let (dfmt, rmsg, line) = if slot == 0 {
                (
                    c"Failed to allocate mb_delta_q[0] at %s:%d",
                    c"Failed to allocate mb_delta_q[0]",
                    956,
                )
            } else {
                (
                    c"Failed to allocate mb_delta_q[1] at %s:%d",
                    c"Failed to allocate mb_delta_q[1]",
                    958,
                )
            };
            check_alloc_or_report(setjmp, false, dfmt, rmsg, line, func, |msg, l| {
                e.report_mem_error(msg, l)
            });
            return;
        }
        let mut delta_q_avg = [0i32; 2];
        for row in 0..num_rows {
            for col in 0..num_cols {
                let mut var = 0.0f64;
                let mut num_of_var = 0.0f64;
                let mut mi_row = row * num_mi_h;
                while mi_row < s.mi_rows && mi_row < (row + 1) * num_mi_h {
                    let mut mi_col = col * num_mi_w;
                    while mi_col < s.mi_cols && mi_col < (col + 1) * num_mi_w {
                        let bv = e.ur_block_var(mi_row << 2, mi_col << 2).max(1);
                        var += (bv as f64).ln();
                        num_of_var += 1.0f64;
                        mi_col += 2;
                    }
                    mi_row += 2;
                }
                var = (var / num_of_var).exp();
                let (d0, d1) = ur_model_delta_q(var);
                e.ur_store_q((row * num_cols + col) as usize, d0, d1);
                delta_q_avg[0] += d0;
                delta_q_avg[1] += d1;
            }
        }
        e.ur_finalize_and_free(delta_q_avg, s.cq_level, s.deltaq_strength);
    }

    pub(super) fn get_sbq_user_rating_based_safe(
        e: &super::env::AllIntraEnv,
        mi_row: i32,
        mi_col: i32,
    ) -> i32 {
        let s = e.read_setup();
        if s.base_qindex == MINQ || s.base_qindex == MAXQ {
            return s.base_qindex;
        }
        let idx = sbq_user_rating_index(s.sb_size, s.mi_cols, mi_row, mi_col);
        sbq_user_rating_based(s.base_qindex, e.read_mb_delta_q(idx))
    }

    pub(super) fn get_sbq_variance_boost_safe(e: &super::env::AllIntraEnv) -> i32 {
        let s = e.read_setup();
        sbq_variance_boost_core(
            s.sb_size,
            s.base_qindex,
            s.bit_depth,
            e.variance_boost_block_var(),
            s.deltaq_strength,
        )
    }

    #[inline]
    pub(super) fn sbq_variance_boost_core(
        sb_size: BLOCK_SIZE,
        base_qindex: i32,
        bit_depth: aom_bit_depth_t,
        variance: u32,
        deltaq_strength: u32,
    ) -> i32 {
        c_assert!(
            sb_size as i32 == BLOCK_64X64 as i32,
            c"cm->seq_params->sb_size == BLOCK_64X64",
            SOURCE_FILE,
            1081,
            c"av1_get_sbq_variance_boost"
        );
        let qstep_ratio = variance_boost_qstep_ratio(variance, deltaq_strength);
        let target_q = av1_convert_qindex_to_q(base_qindex, bit_depth) / qstep_ratio;
        variance_boost_sb_qindex(base_qindex, av1_convert_q_to_qindex(target_q, bit_depth))
    }
}

mod env {
    use core::ffi::CStr;

    use super::*;
    use crate::av1::common::common_data::{
        max_txsize_lookup, mi_size_high, mi_size_wide, num_pels_log2_lookup, tx_size_wide,
        txsize_to_bsize,
    };

    #[derive(Clone, Copy)]
    pub(super) struct WienerRowLayout {
        tx_size: TX_SIZE,
        block_size: i32,
        coeff_count: i32,
        mb_step: i32,
        mi_width: i32,
        mi_height: i32,
        pix_num: i32,
        mt_thread_id: i32,
        mt_unit_step: i32,
        mt_unit_cols: i32,
    }

    impl WienerRowLayout {
        #[inline]
        pub(super) fn new(bsize: BLOCK_SIZE, mi_row: i32, mi_cols: i32) -> Self {
            assert!(
                (bsize as usize) < BLOCK_SIZES_ALL as usize,
                "weber_bsize {bsize} out of range"
            );
            let tx_size = max_txsize_lookup[bsize as usize];
            assert!(
                (tx_size as usize) < TX_SIZES_ALL as usize,
                "tx_size {tx_size} out of range"
            );
            let block_size = tx_size_wide[tx_size as usize];
            let coeff_count = block_size * block_size;
            let pix_num =
                1 << num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32;
            assert!(
                block_size > 0
                    && block_size <= MB_WIENER_PRED_BUF_STRIDE
                    && coeff_count > 0
                    && coeff_count <= 1024
                    && pix_num > 0
                    && pix_num <= 1024,
                "weber block layout exceeds scratch capacity"
            );
            let mb_step = mi_size_wide[bsize as usize] as i32;
            let mt_unit_step = mi_size_wide[BLOCK_64X64 as usize] as i32;
            Self {
                tx_size,
                block_size,
                coeff_count,
                mb_step,
                mi_width: mb_step,
                mi_height: mi_size_high[bsize as usize] as i32,
                pix_num,
                mt_thread_id: mi_row / mb_step,
                mt_unit_step,
                mt_unit_cols: (mi_cols + (mt_unit_step >> 1)) / mt_unit_step,
            }
        }
        #[inline]
        pub(super) fn block_size(&self) -> i32 {
            self.block_size
        }
        #[inline]
        pub(super) fn coeff_count(&self) -> i32 {
            self.coeff_count
        }
        #[inline]
        pub(super) fn mb_step(&self) -> i32 {
            self.mb_step
        }
        #[inline]
        pub(super) fn mi_width(&self) -> i32 {
            self.mi_width
        }
        #[inline]
        pub(super) fn mi_height(&self) -> i32 {
            self.mi_height
        }
        #[inline]
        pub(super) fn pix_num(&self) -> i32 {
            self.pix_num
        }
        #[inline]
        pub(super) fn mt_thread_id(&self) -> i32 {
            self.mt_thread_id
        }
        #[inline]
        pub(super) fn mt_unit_step(&self) -> i32 {
            self.mt_unit_step
        }
        #[inline]
        pub(super) fn mt_unit_cols(&self) -> i32 {
            self.mt_unit_cols
        }
    }

    #[derive(Clone, Copy)]
    pub(super) struct SetupSnap {
        pub(super) weber_bsize: BLOCK_SIZE,
        pub(super) sb_size: BLOCK_SIZE,
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) cm_w: i32,
        pub(super) cm_h: i32,
        pub(super) frame_mi_rows: i32,
        pub(super) frame_mi_cols: i32,
        pub(super) frame_grid_len: usize,
        pub(super) ur_mb_len: usize,
        pub(super) base_qindex: i32,
        pub(super) bit_depth: aom_bit_depth_t,
        pub(super) delta_q_res: i32,
        pub(super) cq_level: i32,
        pub(super) deltaq_strength: u32,
        pub(super) norm_wiener_variance: i64,
        pub(super) ext_rate_scale: f64,
        pub(super) enable_rg: bool,
        pub(super) auto_intra_tools_off: bool,
        pub(super) has_weber_stats: bool,
        pub(super) has_prep_rate: bool,
        pub(super) has_ext_rate: bool,
        pub(super) has_mb_delta_q: bool,
        pub(super) use_mt_wiener: bool,
    }

    #[derive(Clone, Copy)]
    pub(super) struct EnvPtrs {
        pub(super) cpi: *mut AV1_COMP,
        pub(super) cm: *mut AV1_COMMON,
        pub(super) td: *mut ThreadData,
        pub(super) x: *mut MACROBLOCK,
        pub(super) xd: *mut MACROBLOCKD,
        pub(super) src_diff: *mut i16,
        pub(super) coeff: *mut tran_low_t,
        pub(super) qcoeff: *mut tran_low_t,
        pub(super) dqcoeff: *mut tran_low_t,
        pub(super) pred_buffer: *mut u8,
    }

    impl EnvPtrs {
        pub(super) const fn cpi(cpi: *mut AV1_COMP) -> Self {
            Self {
                cpi,
                cm: core::ptr::null_mut(),
                td: core::ptr::null_mut(),
                x: core::ptr::null_mut(),
                xd: core::ptr::null_mut(),
                src_diff: core::ptr::null_mut(),
                coeff: core::ptr::null_mut(),
                qcoeff: core::ptr::null_mut(),
                dqcoeff: core::ptr::null_mut(),
                pred_buffer: core::ptr::null_mut(),
            }
        }
        pub(super) const fn cm_td(cm: *mut AV1_COMMON, td: *mut ThreadData) -> Self {
            let mut s = Self::cpi(core::ptr::null_mut());
            s.cm = cm;
            s.td = td;
            s
        }
        pub(super) const fn cpi_x(cpi: *const AV1_COMP, x: *const MACROBLOCK) -> Self {
            let mut s = Self::cpi(cpi as *mut AV1_COMP);
            s.x = x as *mut MACROBLOCK;
            s
        }
        #[allow(clippy::too_many_arguments)]
        pub(super) const fn row(
            cpi: *mut AV1_COMP,
            x: *mut MACROBLOCK,
            xd: *mut MACROBLOCKD,
            src_diff: *mut i16,
            coeff: *mut tran_low_t,
            qcoeff: *mut tran_low_t,
            dqcoeff: *mut tran_low_t,
            pred_buffer: *mut u8,
        ) -> Self {
            Self {
                cpi,
                cm: nul(),
                td: nul(),
                x,
                xd,
                src_diff,
                coeff,
                qcoeff,
                dqcoeff,
                pred_buffer,
            }
        }
    }

    impl Default for EnvPtrs {
        fn default() -> Self {
            Self::cpi(core::ptr::null_mut())
        }
    }

    #[derive(Clone, Copy, Default)]
    struct EnvCaps {
        mb_delta_q_cap: usize,
        weber_stats_cap: usize,
        prep_rate_cap: usize,
        ext_rate_cap: usize,
        mi_rows: i32,
        mi_cols: i32,
        src_max_y: i64,
        src_max_x: i64,
        sync_rows: i32,
    }

    pub(super) struct AllIntraEnv {
        p: EnvPtrs,
        caps: EnvCaps,
        ur_q0: *mut i32,
        ur_q1: *mut i32,
        ur_len: usize,
    }

    #[cold]
    #[inline(never)]
    fn invalid_allintra_arg(msg: &'static str) -> ! {
        panic!("{msg}");
    }

    const OP_ALLOC_PRED_BUF: u8 = 0;
    const OP_REPORT_MEM_ERROR: u8 = 1;
    const OP_SET_WEBER_BSIZE: u8 = 2;
    const OP_ALLOC_ZEROED_SLOT: u8 = 3;
    const OP_ROW_SYNC_READ: u8 = 4;
    const OP_ROW_SYNC_WRITE: u8 = 5;
    const OP_ROW_SETUP_BLOCK: u8 = 6;
    const OP_ROW_PREDICT_TXFM: u8 = 7;
    const OP_ROW_QUANT_INV_TXFM: u8 = 8;
    const OP_STORE_PREP_RATE: u8 = 9;
    const OP_ROW_ACCUM_BLOCK: u8 = 10;
    const OP_MODEL_RD_RATE: u8 = 11;
    const OP_STORE_WEBER_STATS: u8 = 12;
    const OP_WIENER_FRAME_SETUP: u8 = 13;
    const OP_WIENER_RUN_MT: u8 = 14;
    const OP_WIENER_SET_DUMMY_SYNC: u8 = 15;
    const OP_WIENER_RUN_ST_ROW: u8 = 16;
    const OP_DISABLE_INTRA_TOOLS: u8 = 17;
    const OP_LOAD_EXT_RATE_DIST: u8 = 18;
    const OP_WIENER_FINISH: u8 = 19;
    const OP_DELTAQ_OFFSET: u8 = 20;
    const OP_UR_ALLOC: u8 = 21;
    const OP_UR_BLOCK_VAR: u8 = 22;
    const OP_UR_STORE_Q: u8 = 23;
    const OP_UR_FINALIZE_FREE: u8 = 24;
    const OP_READ_MB_DELTA_Q: u8 = 25;
    const OP_VARIANCE_BOOST_BLOCK_VAR: u8 = 26;

    enum Op<'a> {
        AllocPredBuf,
        ReportMemError(&'static CStr, Option<i32>),
        SetWeberBsize(BLOCK_SIZE),
        AllocZeroedSlot(u8, usize),
        RowSyncRead(i32, i32),
        RowSyncWrite(i32, i32, i32),
        RowSetupBlock(i32, i32, i32, i32),
        RowPredictTxfm(i32, i32, WienerRowLayout, PREDICTION_MODE),
        RowQuantInvTxfm(WienerRowLayout, bool),
        StorePrepRate(usize, i32),
        RowAccumBlock(i32, i32, usize, &'a mut safe::WeberBlockAccum),
        ModelRdRate(i64, i32),
        StoreWeberStats(usize, WeberStats),
        WienerFrameSetup,
        WienerRunMt(&'a mut f64, &'a mut f64),
        WienerSetDummySync,
        WienerRunStRow(
            i32,
            &'a mut [i16; 1024],
            &'a mut [tran_low_t; 1024],
            &'a mut [tran_low_t; 1024],
            &'a mut [tran_low_t; 1024],
            &'a mut f64,
            &'a mut f64,
        ),
        DisableIntraTools,
        LoadExtRateDist(i32, i32, BLOCK_SIZE),
        WienerFinish(i64),
        DeltaqOffset(aom_bit_depth_t, i32, f64),
        UrAlloc(usize),
        UrBlockVar(i32, i32),
        UrStoreQ(usize, i32, i32),
        UrFinalizeFree([i32; 2], i32, u32),
        ReadMbDeltaQ(usize),
        VarianceBoostBlockVar,
    }

    enum Res {
        Unit,
        Bool(bool),
        I32(i32),
        U32(u32),
        Alloc(bool, i32),
        UrAlloc(Result<(), (u8, i32)>),
    }

    use crate::aom::aom_codec::aom_internal_error as int_err;
    use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer as realloc_fb;
    use crate::av1::common::idct::av1_inverse_transform_block as inv_txfm;
    use crate::av1::common::reconintra::av1_predict_intra_block as pred_intra;
    use crate::av1::encoder::aq_variance::av1_get_variance_boost_block_variance as vb_var;
    use crate::av1::encoder::av1_quantize::{
        av1_highbd_quantize_fp_facade as hbd_qfp, av1_quantize_fp_facade as qfp,
    };
    use crate::av1::encoder::encodeframe::av1_get_perpixel_variance_facade as pp_var;
    use crate::av1::encoder::encodemb::av1_subtract_block as sub_blk;
    use crate::av1::encoder::encoder::set_mode_info_offsets as set_mi_off;
    use crate::av1::encoder::ethread::{
        av1_calc_mb_wiener_var_mt as wiener_mt, av1_row_mt_sync_read as sync_rd,
        av1_row_mt_sync_read_dummy as sync_rd_dummy, av1_row_mt_sync_write as sync_wr,
        av1_row_mt_sync_write_dummy as sync_wr_dummy,
    };
    use crate::av1::encoder::hybrid_fwd_txfm::av1_quick_txfm as quick_txfm;
    use crate::av1::encoder::rd::av1_get_deltaq_offset as dq_off;
    use core::ptr::null_mut as nul;
    use core::slice::{from_raw_parts as rslice, from_raw_parts_mut as rslice_mut};

    fn read_setup_inner(c: *mut AV1_COMP) -> SetupSnap {
        if c.is_null() {
            return SetupSnap {
                weber_bsize: BLOCK_8X8,
                sb_size: BLOCK_64X64,
                mi_rows: 0,
                mi_cols: 0,
                cm_w: 0,
                cm_h: 0,
                frame_mi_rows: 0,
                frame_mi_cols: 0,
                frame_grid_len: 0,
                ur_mb_len: 0,
                base_qindex: 0,
                bit_depth: AOM_BITS_8,
                delta_q_res: 0,
                cq_level: 0,
                deltaq_strength: 0,
                norm_wiener_variance: 0,
                ext_rate_scale: 0.0,
                enable_rg: false,
                auto_intra_tools_off: false,
                has_weber_stats: false,
                has_prep_rate: false,
                has_ext_rate: false,
                has_mb_delta_q: false,
                use_mt_wiener: false,
            };
        }
        // SAFETY: `c` is non-null and satisfies `AllIntraEnv::new`; only immutable
        // sub-structs (`oxcf`/`frame_info`/`quant_params`/`delta_q_info`) and
        // disjoint leaf raw fields (including `seq_params`) are read (never
        // `&*cpi`/`&*cm`/`&*seq_params`).
        let (ox, fi, qp, dq, sq_fields, r0, r1, fl) = unsafe {
            let (cm, mt) = (&raw const (*c).common, &raw const (*c).mt_info);
            let nw = (&raw const (*mt).num_mod_workers[MOD_AI as usize])
                .read()
                .min((&raw const (*mt).num_workers).read());
            let r0 = (
                (&raw const (*c).weber_bsize).read(),
                (&raw const (*cm).mi_params.mi_rows).read(),
                (&raw const (*cm).mi_params.mi_cols).read(),
                (&raw const (*cm).width).read(),
                (&raw const (*cm).height).read(),
            );
            let r1 = (
                (&raw const (*c).norm_wiener_variance).read(),
                (&raw const (*c).ext_rate_scale).read(),
                nw,
            );
            let fl = (
                !(&raw const (*c).mb_weber_stats).read().is_null(),
                !(&raw const (*c).prep_rate_estimates).read().is_null(),
                !(&raw const (*c).ext_rate_distribution).read().is_null(),
                !(&raw const (*c).mb_delta_q).read().is_null(),
            );
            let s = (&raw const (*cm).seq_params).read();
            let sq_fields = if s.is_null() {
                (BLOCK_64X64, AOM_BITS_8)
            } else {
                (
                    (&raw const (*s).sb_size).read(),
                    (&raw const (*s).bit_depth).read(),
                )
            };
            (
                &(*c).oxcf,
                &(*c).frame_info,
                &(*cm).quant_params,
                &(*cm).delta_q_info,
                sq_fields,
                r0,
                r1,
                fl,
            )
        };
        SetupSnap {
            weber_bsize: r0.0,
            sb_size: sq_fields.0,
            mi_rows: r0.1,
            mi_cols: r0.2,
            cm_w: r0.3,
            cm_h: r0.4,
            frame_mi_rows: fi.mi_rows,
            frame_mi_cols: fi.mi_cols,
            frame_grid_len: (fi.mi_rows.max(0) as usize).saturating_mul(fi.mi_cols.max(0) as usize),
            ur_mb_len: (fi.mb_rows.max(0) as usize).saturating_mul(fi.mb_cols.max(0) as usize),
            base_qindex: qp.base_qindex,
            bit_depth: sq_fields.1,
            delta_q_res: dq.delta_q_res,
            cq_level: ox.rc_cfg.cq_level,
            deltaq_strength: ox.q_cfg.deltaq_strength,
            norm_wiener_variance: r1.0,
            ext_rate_scale: r1.1,
            enable_rg: ox.enable_rate_guide_deltaq != 0,
            auto_intra_tools_off: ox.intra_mode_cfg.auto_intra_tools_off,
            has_weber_stats: fl.0,
            has_prep_rate: fl.1,
            has_ext_rate: fl.2,
            has_mb_delta_q: fl.3,
            use_mt_wiener: r1.2 > 1 && !ox.intra_mode_cfg.auto_intra_tools_off,
        }
    }

    #[inline]
    fn exec_op<const TAG: u8>(e: &mut AllIntraEnv, op: Op<'_>) -> Res {
        let (p, c, caps) = (&e.p, e.p.cpi, &e.caps);
        let hbd_dst = |h: bool, pb: *mut u8| {
            if h {
                ((pb as *mut u16) as usize >> 1) as *mut u8
            } else {
                pb
            }
        };
        let chk_mi_block = |r: i32, col: i32, bs: usize| {
            if r < 0 || col < 0 || r >= caps.mi_rows || col >= caps.mi_cols {
                invalid_allintra_arg("MI coord out of frame bounds");
            }
            if bs == 0 || bs > MB_WIENER_PRED_BUF_STRIDE as usize {
                invalid_allintra_arg("block size out of range");
            }
            let py = i64::from(r)
                .checked_mul(i64::from(MI_SIZE))
                .and_then(|v| v.checked_add(bs as i64));
            let px = i64::from(col)
                .checked_mul(i64::from(MI_SIZE))
                .and_then(|v| v.checked_add(bs as i64));
            if py.is_none_or(|v| v > caps.src_max_y) || px.is_none_or(|v| v > caps.src_max_x) {
                invalid_allintra_arg("block exceeds source bounds");
            }
        };
        let null_ret = match (TAG, &op) {
            (OP_ALLOC_PRED_BUF, Op::AllocPredBuf) if p.cm.is_null() || p.td.is_null() => {
                Some(Res::Alloc(false, 0))
            }
            (
                OP_ALLOC_PRED_BUF | OP_REPORT_MEM_ERROR | OP_DELTAQ_OFFSET | OP_UR_STORE_Q
                | OP_UR_FINALIZE_FREE,
                _,
            ) => None,
            (OP_ROW_QUANT_INV_TXFM, Op::RowQuantInvTxfm(l, _))
                if p.x.is_null()
                    || p.xd.is_null()
                    || p.coeff.is_null()
                    || p.qcoeff.is_null()
                    || p.dqcoeff.is_null()
                    || p.pred_buffer.is_null()
                    || l.pix_num <= 0
                    || l.pix_num > 1024
                    || (l.tx_size as usize) >= TX_SIZES_ALL as usize =>
            {
                Some(Res::I32(0))
            }
            (OP_ROW_QUANT_INV_TXFM, _) => None,
            (OP_ALLOC_ZEROED_SLOT, _) if c.is_null() => Some(Res::Alloc(false, 0)),
            (OP_ROW_SYNC_READ | OP_WIENER_FRAME_SETUP, _) if c.is_null() => Some(Res::Bool(false)),
            (OP_ROW_PREDICT_TXFM, _)
                if c.is_null()
                    || p.x.is_null()
                    || p.xd.is_null()
                    || p.src_diff.is_null()
                    || p.coeff.is_null()
                    || p.pred_buffer.is_null() =>
            {
                Some(Res::I32(0))
            }
            (OP_MODEL_RD_RATE, _) if c.is_null() || p.x.is_null() => Some(Res::I32(0)),
            (OP_READ_MB_DELTA_Q, _) if c.is_null() => Some(Res::I32(0)),
            (OP_UR_ALLOC, _) if c.is_null() => Some(Res::UrAlloc(Err((0, 0)))),
            (OP_UR_BLOCK_VAR, _) if c.is_null() => Some(Res::U32(0)),
            (OP_VARIANCE_BOOST_BLOCK_VAR, _) if c.is_null() || p.x.is_null() => Some(Res::U32(0)),
            (OP_ROW_SETUP_BLOCK, Op::RowSetupBlock(r, col, w, h))
                if c.is_null()
                    || p.x.is_null()
                    || p.xd.is_null()
                    || *r < 0
                    || *col < 0
                    || *w <= 0
                    || *h <= 0 =>
            {
                Some(Res::Unit)
            }
            (OP_ROW_ACCUM_BLOCK, _) if c.is_null() || p.xd.is_null() || p.pred_buffer.is_null() => {
                Some(Res::Unit)
            }
            _ if c.is_null() => Some(Res::Unit),
            _ => None,
        };
        if let Some(r) = null_ret {
            return r;
        }
        match (TAG, &op) {
            (OP_STORE_PREP_RATE, Op::StorePrepRate(off, _)) => {
                if *off >= caps.prep_rate_cap {
                    invalid_allintra_arg("prep_rate_estimates index out of range");
                }
            }
            (OP_STORE_WEBER_STATS, Op::StoreWeberStats(off, _)) => {
                if *off >= caps.weber_stats_cap {
                    invalid_allintra_arg("mb_weber_stats index out of range");
                }
            }
            (OP_ROW_ACCUM_BLOCK, Op::RowAccumBlock(r, col, bs, _)) => chk_mi_block(*r, *col, *bs),
            (OP_ROW_PREDICT_TXFM, Op::RowPredictTxfm(r, col, l, _)) => {
                chk_mi_block(*r, *col, l.block_size as usize)
            }
            (OP_UR_BLOCK_VAR, Op::UrBlockVar(ro, co)) => {
                let py = i64::from(*ro).checked_add(8);
                let px = i64::from(*co).checked_add(8);
                if *ro < 0
                    || *co < 0
                    || py.is_none_or(|v| v > caps.src_max_y)
                    || px.is_none_or(|v| v > caps.src_max_x)
                {
                    invalid_allintra_arg("ur_block_var exceeds source bounds");
                }
            }
            (OP_ROW_SYNC_READ, Op::RowSyncRead(tid, col))
            | (OP_ROW_SYNC_WRITE, Op::RowSyncWrite(tid, col, _)) => {
                if *tid < 0 || *col < 0 || *tid >= caps.mi_rows {
                    invalid_allintra_arg("row_sync tid out of range");
                }
                if caps.sync_rows > 0 && *tid >= caps.sync_rows {
                    invalid_allintra_arg("row_sync tid out of allocated sync rows");
                }
            }
            _ => {}
        }
        let slot_sz = |s: u8| {
            [
                size_of::<WeberStats>(),
                size_of::<i32>(),
                size_of::<f64>(),
                size_of::<i32>(),
            ][(s as usize).min(3)]
        };
        let mk_b2d = |buf, stride| buf_2d {
            buf,
            buf0: nul(),
            width: 0,
            height: 0,
            stride,
        };
        // SAFETY: all required pointers were null-checked and all indices,
        // capacities, and frame coordinates were validated above against
        // `AllIntraEnv`'s stored capacities/dims; shared `cpi`/`cm`/`ppi` use
        // disjoint raw projections.
        unsafe {
            let p = &e.p;
            match (TAG, op) {
                (OP_ALLOC_PRED_BUF, Op::AllocPredBuf) => {
                    let h = is_cur_buf_hbd(&raw mut (*p.td).mb.e_mbd);
                    let q = aom_memalign(32, safe::wiener_pred_buf_size(h)) as *mut u8;
                    (&raw mut (*p.td).wiener_tmp_pred_buf).write(q);
                    Res::Alloc(!q.is_null(), (*(&raw const (*p.cm).error).read()).setjmp)
                }
                (OP_REPORT_MEM_ERROR, Op::ReportMemError(m, l)) => {
                    let err = if !p.cm.is_null() {
                        (&raw const (*p.cm).error).read()
                    } else if !c.is_null() {
                        (&raw const (*c).common.error).read()
                    } else {
                        nul()
                    };
                    if !err.is_null() {
                        let (mp, sf) = (m.as_ptr(), safe::SOURCE_FILE.as_ptr());
                        match l {
                            Some(l) => int_err(err, AOM_CODEC_MEM_ERROR, mp, sf, l),
                            None => int_err(err, AOM_CODEC_MEM_ERROR, mp),
                        }
                    }
                    Res::Unit
                }
                (OP_DELTAQ_OFFSET, Op::DeltaqOffset(bd, bq, b)) => Res::I32(dq_off(bd, bq, b)),
                (OP_UR_STORE_Q, Op::UrStoreQ(i, d0, d1)) => {
                    if i < e.ur_len && !e.ur_q0.is_null() && !e.ur_q1.is_null() {
                        (e.ur_q0.add(i).write(d0), e.ur_q1.add(i).write(d1));
                    }
                    Res::Unit
                }
                (OP_UR_FINALIZE_FREE, Op::UrFinalizeFree(avg, cq, st)) => {
                    let q0 = core::mem::replace(&mut e.ur_q0, nul());
                    let q1 = core::mem::replace(&mut e.ur_q1, nul());
                    let n = core::mem::replace(&mut e.ur_len, 0);
                    if !q0.is_null() && !q1.is_null() {
                        let dst = if c.is_null() {
                            nul()
                        } else {
                            (&raw const (*c).mb_delta_q).read()
                        };
                        if !dst.is_null() {
                            if n > e.caps.mb_delta_q_cap {
                                aom_free(q0.cast());
                                aom_free(q1.cast());
                                panic!(
                                    "ur_finalize_and_free: ur_len {n} exceeds mb_delta_q capacity {}",
                                    e.caps.mb_delta_q_cap
                                );
                            }
                            let (a, b, d) = (rslice(q0, n), rslice(q1, n), rslice_mut(dst, n));
                            safe::finalize_ur_delta_q_map(a, b, avg, cq, st, d);
                        }
                        aom_free(q0.cast());
                        aom_free(q1.cast());
                    }
                    Res::Unit
                }
                (OP_SET_WEBER_BSIZE, Op::SetWeberBsize(bs)) => {
                    (&raw mut (*c).weber_bsize).write(bs);
                    Res::Unit
                }
                (OP_ALLOC_ZEROED_SLOT, Op::AllocZeroedSlot(s, n)) => {
                    let sj = (*(&raw const (*c).common.error).read()).setjmp;
                    let q = aom_calloc(n, slot_sz(s));
                    let cap = if q.is_null() { 0 } else { n };
                    match s {
                        0 => {
                            (&raw mut (*c).mb_weber_stats).write(q.cast());
                            e.caps.weber_stats_cap = cap;
                        }
                        1 => {
                            (&raw mut (*c).prep_rate_estimates).write(q.cast());
                            e.caps.prep_rate_cap = cap;
                        }
                        2 => {
                            (&raw mut (*c).ext_rate_distribution).write(q.cast());
                            e.caps.ext_rate_cap = cap;
                        }
                        _ => {
                            (&raw mut (*c).mb_delta_q).write(q.cast());
                            e.caps.mb_delta_q_cap = cap;
                        }
                    }
                    Res::Alloc(!q.is_null(), sj)
                }
                (OP_ROW_SYNC_READ, Op::RowSyncRead(tid, col)) => {
                    let pp = (&raw const (*c).ppi).read();
                    let mt = &raw const (*c).mt_info;
                    let f = (&raw const (*mt).intra_mt.intra_sync_read_ptr)
                        .read()
                        .unwrap();
                    if !core::ptr::fn_addr_eq(
                        f,
                        sync_rd_dummy as unsafe extern "C-unwind" fn(_, _, _),
                    ) {
                        assert!(
                            !pp.is_null() && tid < e.caps.sync_rows,
                            "row_sync_read tid={tid} out of sync bounds 0..{}",
                            e.caps.sync_rows
                        );
                    }
                    let sy = if pp.is_null() {
                        nul()
                    } else {
                        &raw mut (*pp).intra_row_mt_sync
                    };
                    f(sy, tid, col);
                    let w0 = (&raw const (*mt).num_mod_workers[MOD_AI as usize]).read();
                    let mut ex = false;
                    if w0.min((&raw const (*mt).num_workers).read()) > 1 {
                        let m = (&raw const (*mt).enc_row_mt.mutex_).read();
                        crate::platform::sync_op(crate::platform::SyncOp::MutexLock(m));
                        ex = (&raw const (*mt).enc_row_mt.mb_wiener_mt_exit).read();
                        crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(m));
                    }
                    Res::Bool(ex)
                }
                (OP_ROW_SYNC_WRITE, Op::RowSyncWrite(tid, col, cols)) => {
                    let pp = (&raw const (*c).ppi).read();
                    let f = (&raw const (*c).mt_info.intra_mt.intra_sync_write_ptr)
                        .read()
                        .unwrap();
                    if !core::ptr::fn_addr_eq(
                        f,
                        sync_wr_dummy as unsafe extern "C-unwind" fn(_, _, _, _),
                    ) {
                        assert!(
                            !pp.is_null() && tid < e.caps.sync_rows,
                            "row_sync_write tid={tid} out of sync bounds 0..{}",
                            e.caps.sync_rows
                        );
                    }
                    let sy = if pp.is_null() {
                        nul()
                    } else {
                        &raw mut (*pp).intra_row_mt_sync
                    };
                    f(sy, tid, col, cols);
                    Res::Unit
                }
                (OP_ROW_SETUP_BLOCK, Op::RowSetupBlock(r, col, w, h)) => {
                    let (cm, xd) = (&raw mut (*c).common, p.xd);
                    let (mp, ext) = (&raw mut (*cm).mi_params, &raw mut (*c).mbmi_ext_info);
                    let (mr, mc) = (
                        (&raw const (*mp).mi_rows).read(),
                        (&raw const (*mp).mi_cols).read(),
                    );
                    validate_mi_setup(
                        r,
                        col,
                        w,
                        h,
                        (
                            !(&raw const (*mp).mi_grid_base).read().is_null(),
                            !(&raw const (*mp).tx_type_map).read().is_null(),
                            !(&raw const (*mp).mi_alloc).read().is_null(),
                            !(&raw const (*ext).frame_base).read().is_null(),
                        ),
                        (
                            (&raw const (*mp).mi_stride).read(),
                            (&raw const (*mp).mi_grid_size).read(),
                            (&raw const (*mp).mi_alloc_stride).read(),
                            (&raw const (*mp).mi_alloc_size).read(),
                            (&raw const (*mp).mi_alloc_bsize).read(),
                        ),
                        (
                            (&raw const (*ext).stride).read(),
                            (&raw const (*ext).alloc_size).read(),
                        ),
                        (
                            (&raw const (*xd).mi_stride).read(),
                            (&raw const (*xd).tile.mi_row_start).read(),
                            (&raw const (*xd).tile.mi_col_start).read(),
                            (&raw const (*xd).plane[1].subsampling_x).read(),
                            (&raw const (*xd).plane[1].subsampling_y).read(),
                        ),
                    );
                    set_mi_off(mp, ext, p.x, xd, r, col);
                    set_mi_row_col(
                        xd,
                        &raw mut (*xd).tile,
                        r,
                        h,
                        col,
                        w,
                        (r + h).min(mr),
                        (col + w).min(mc),
                    );
                    set_plane_n4(xd, w, h, av1_num_planes(cm));
                    let m = (*xd).mi.read();
                    (*m).bsize = (&raw const (*c).weber_bsize).read();
                    (*m).motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
                    if (*xd).up_available {
                        (*xd).above_mbmi = nul();
                    }
                    if (*xd).left_available {
                        (*xd).left_mbmi = nul();
                    }
                    Res::Unit
                }
                (OP_ROW_PREDICT_TXFM, Op::RowPredictTxfm(r, col, l, m)) => {
                    let (src, sq, xd) = (
                        (&raw const (*c).source).read(),
                        (&raw const (*c).common.seq_params).read(),
                        p.xd,
                    );
                    if src.is_null() {
                        return Res::I32(0);
                    }
                    let yb = (&raw const (*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer).read();
                    if yb.is_null() {
                        return Res::I32(0);
                    }
                    let st = (&raw const (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride).read();
                    let (mb, b, t, s) = (
                        yb.wrapping_offset((r * MI_SIZE * st + col * MI_SIZE) as isize),
                        l.block_size,
                        l.tx_size,
                        MB_WIENER_PRED_BUF_STRIDE,
                    );
                    let d = hbd_dst(is_cur_buf_hbd(xd) != 0, p.pred_buffer);
                    let (sbs, ief) = (
                        (&raw const (*sq).sb_size).read(),
                        (&raw const (*sq).enable_intra_edge_filter).read() as i32,
                    );
                    let (wb, pd, fim) = (
                        (&raw const (*c).weber_bsize).read(),
                        (&raw const (*c).do_border_pad).read(),
                        FILTER_INTRA_MODES as u8,
                    );
                    pred_intra(xd, sbs, ief, b, b, t, m, 0, 0, fim, mb, st, d, s, 0, 0, 0);
                    sub_blk(
                        p.x,
                        b,
                        b,
                        p.src_diff,
                        b as isize,
                        mb,
                        st as isize,
                        d,
                        s as isize,
                        0,
                        wb,
                        0,
                        0,
                        0,
                        pd,
                    );
                    quick_txfm(0, t, get_bit_depth_info(xd), p.src_diff, b, p.coeff);
                    Res::I32(aom_satd_c(p.coeff, l.coeff_count))
                }
                (OP_ROW_QUANT_INV_TXFM, Op::RowQuantInvTxfm(l, rg)) => {
                    let qp = crate::av1::encoder::encodemb::core_impl::build_quant_param(
                        l.tx_size,
                        0,
                        AV1_XFORM_QUANT_FP as i32,
                        0,
                    );
                    let (h, xd, mut eob) = (is_cur_buf_hbd(p.xd) != 0, p.xd, 0u16);
                    let (d, pl0) = (hbd_dst(h, p.pred_buffer), &raw const (*p.x).plane[0]);
                    let so = (&raw const av1_scan_orders)
                        .cast::<[SCAN_ORDER; 16]>()
                        .offset(l.tx_size as isize);
                    let sc = so.cast::<SCAN_ORDER>().offset(DCT_DCT as isize);
                    let qf = if h { hbd_qfp } else { qfp };
                    qf(
                        p.coeff,
                        l.pix_num as isize,
                        pl0,
                        p.qcoeff,
                        p.dqcoeff,
                        &raw mut eob,
                        sc,
                        &raw const qp,
                    );
                    inv_txfm(
                        xd,
                        p.dqcoeff,
                        0,
                        0,
                        l.tx_size,
                        d,
                        MB_WIENER_PRED_BUF_STRIDE,
                        eob as i32,
                        0,
                    );
                    let pn = l.pix_num as usize;
                    let rt = if rg {
                        safe::estimate_rate(
                            rslice(p.qcoeff, pn),
                            rslice((*sc).scan, pn),
                            eob as i32,
                            l.tx_size,
                        )
                    } else {
                        0
                    };
                    Res::I32(rt)
                }
                (OP_STORE_PREP_RATE, Op::StorePrepRate(off, rate)) => {
                    let q = (&raw const (*c).prep_rate_estimates).read();
                    if !q.is_null() {
                        q.add(off).write(rate);
                    }
                    Res::Unit
                }
                (OP_ROW_ACCUM_BLOCK, Op::RowAccumBlock(r, col, bs, acc)) => {
                    let src = (&raw const (*c).source).read();
                    if src.is_null() {
                        return Res::Unit;
                    }
                    let yb = (&raw const (*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer).read();
                    if yb.is_null() {
                        return Res::Unit;
                    }
                    let st = (&raw const (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride).read();
                    let base_off = (r as isize)
                        .checked_mul(MI_SIZE as isize)
                        .and_then(|v| v.checked_mul(st as isize))
                        .and_then(|v| v.checked_add(col as isize * MI_SIZE as isize))
                        .expect("row_accum_block offset overflow");
                    let mb = yb.offset(base_off);
                    let h = is_cur_buf_hbd(p.xd) != 0;
                    let dst = hbd_dst(h, p.pred_buffer);
                    for row in 0..bs {
                        let (so, ro) = (
                            row as isize * st as isize,
                            row as isize * MB_WIENER_PRED_BUF_STRIDE as isize,
                        );
                        if h {
                            let a = (CONVERT_TO_SHORTPTR(mb) as *const u16).offset(so);
                            let b = (CONVERT_TO_SHORTPTR(dst) as *const u16).offset(ro);
                            acc.accumulate_row(rslice(a, bs), rslice(b, bs));
                        } else {
                            acc.accumulate_row(
                                rslice(mb.offset(so), bs),
                                rslice(dst.offset(ro), bs),
                            );
                        }
                    }
                    Res::Unit
                }
                (OP_MODEL_RD_RATE, Op::ModelRdRate(dist, pn)) => {
                    let (mut er, mut ed, wb) = (0i32, 0i64, (&raw const (*c).weber_bsize).read());
                    let f = model_rd_sse_fn[MODELRD_LEGACY as usize].unwrap();
                    f(c, p.x, wb, 0, dist, pn, &raw mut er, &raw mut ed);
                    Res::I32(er)
                }
                (OP_STORE_WEBER_STATS, Op::StoreWeberStats(off, ws)) => {
                    let q = (&raw const (*c).mb_weber_stats).read();
                    if !q.is_null() {
                        q.add(off).write(ws);
                    }
                    Res::Unit
                }
                (OP_WIENER_FRAME_SETUP, Op::WienerFrameSetup) => {
                    let (cm, sq) = (&raw mut (*c).common, (*c).common.seq_params);
                    let (fb, w, h) = (&raw mut (*(*cm).cur_frame).buf, (*cm).width, (*cm).height);
                    let (sx, sy, hb) = (
                        (*sq).subsampling_x,
                        (*sq).subsampling_y,
                        (*sq).use_highbitdepth as i32,
                    );
                    let (bp, al, ap) = (
                        (*c).oxcf.border_in_pixels,
                        (*cm).features.byte_alignment,
                        (*c).alloc_pyramid,
                    );
                    let ok =
                        realloc_fb(fb, w, h, sx, sy, hb, bp, al, nul(), None, nul(), ap, 0) == 0;
                    if ok {
                        av1_alloc_mb_wiener_var_pred_buf(cm, &raw mut (*c).td);
                        ((*c).norm_wiener_variance, (*cm).quant_params.base_qindex) =
                            (0, (*c).oxcf.rc_cfg.cq_level);
                        let (xd, mut mbmi) = (
                            &raw mut (*c).td.mb.e_mbd,
                            core::mem::zeroed::<MB_MODE_INFO>(),
                        );
                        let mut mp: *mut MB_MODE_INFO = &raw mut mbmi;
                        (*xd).mi = &raw mut mp;
                        av1_frame_init_quantizer(c);
                        (*xd).mi = nul();
                    }
                    Res::Bool(ok)
                }
                (OP_WIENER_RUN_MT, Op::WienerRunMt(d, r)) => {
                    let mt = &raw mut (*c).mt_info;
                    (*mt).intra_mt.intra_sync_read_ptr = Some(sync_rd);
                    (*mt).intra_mt.intra_sync_write_ptr = Some(sync_wr);
                    let nw = (*mt).num_mod_workers[MOD_AI as usize].min((*mt).num_workers);
                    wiener_mt(c, nw, d, r);
                    Res::Unit
                }
                (OP_WIENER_SET_DUMMY_SYNC, Op::WienerSetDummySync) => {
                    (*c).mt_info.intra_mt.intra_sync_read_ptr = Some(sync_rd_dummy);
                    (*c).mt_info.intra_mt.intra_sync_write_ptr = Some(sync_wr_dummy);
                    Res::Unit
                }
                (OP_WIENER_RUN_ST_ROW, Op::WienerRunStRow(r, sd, co, qc, dq, d, rt)) => {
                    let (x, pb) = (&raw mut (*c).td.mb, (*c).td.wiener_tmp_pred_buf);
                    let (a, b, e, f) = (
                        sd.as_mut_ptr(),
                        co.as_mut_ptr(),
                        qc.as_mut_ptr(),
                        dq.as_mut_ptr(),
                    );
                    av1_calc_mb_wiener_var_row(c, x, &raw mut (*x).e_mbd, r, a, b, e, f, d, rt, pb);
                    Res::Unit
                }
                (OP_DISABLE_INTRA_TOOLS, Op::DisableIntraTools) => {
                    let g = &mut (*c).oxcf.intra_mode_cfg;
                    g.enable_smooth_intra = false;
                    g.enable_paeth_intra = false;
                    g.enable_cfl_intra = false;
                    g.enable_diagonal_intra = false;
                    Res::Unit
                }
                (OP_LOAD_EXT_RATE_DIST, Op::LoadExtRateDist(mr, mc, wb)) => {
                    let n = e.caps.prep_rate_cap.min(e.caps.ext_rate_cap);
                    let (f, prp, exp) = (
                        (*c).oxcf.rate_distribution_info,
                        (*c).prep_rate_estimates,
                        (*c).ext_rate_distribution,
                    );
                    let path = (!f.is_null())
                        .then(|| CStr::from_ptr(f).to_str().ok())
                        .flatten();
                    if n > 0 && !prp.is_null() && !exp.is_null() {
                        let (pr, ex) = (rslice(prp, n), rslice_mut(exp, n));
                        if let Some(sc) = safe::load_ext_rate_distribution(path, mr, mc, wb, pr, ex)
                        {
                            (*c).ext_rate_scale = sc;
                        }
                    }
                    Res::Unit
                }
                (OP_WIENER_FINISH, Op::WienerFinish(norm)) => {
                    (*c).norm_wiener_variance = norm;
                    aom_free_frame_buffer(&raw mut (*(*c).common.cur_frame).buf);
                    av1_dealloc_mb_wiener_var_pred_buf(&raw mut (*c).td);
                    Res::Unit
                }
                (OP_UR_ALLOC, Op::UrAlloc(n)) => {
                    aom_free(core::mem::replace(&mut e.ur_q0, nul()).cast());
                    aom_free(core::mem::replace(&mut e.ur_q1, nul()).cast());
                    e.ur_len = 0;
                    let sj = (*(*c).common.error).setjmp;
                    let q0 = aom_calloc(n, size_of::<i32>()) as *mut i32;
                    if q0.is_null() {
                        return Res::UrAlloc(Err((0, sj)));
                    }
                    let q1 = aom_calloc(n, size_of::<i32>()) as *mut i32;
                    if q1.is_null() {
                        aom_free(q0.cast());
                        return Res::UrAlloc(Err((1, sj)));
                    }
                    (e.ur_q0, e.ur_q1, e.ur_len) = (q0, q1, n);
                    Res::UrAlloc(Ok(()))
                }
                (OP_UR_BLOCK_VAR, Op::UrBlockVar(ro, co)) => {
                    let (xd, src) = (&raw const (*c).td.mb.e_mbd, (*c).source);
                    if src.is_null() {
                        return Res::U32(0);
                    }
                    let yb = (*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
                    if yb.is_null() {
                        return Res::U32(0);
                    }
                    let ys = (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride;
                    let off = (ro as isize)
                        .checked_mul(ys as isize)
                        .and_then(|v| v.checked_add(co as isize))
                        .expect("ur_block_var offset overflow");
                    let mut b = mk_b2d(yb.offset(off), ys);
                    Res::U32(pp_var(c, xd, &raw mut b, BLOCK_8X8, AOM_PLANE_Y))
                }
                (OP_READ_MB_DELTA_Q, Op::ReadMbDeltaQ(i)) => {
                    let q = (&raw const (*c).mb_delta_q).read();
                    Res::I32(if !q.is_null() && i < e.caps.mb_delta_q_cap {
                        q.add(i).read()
                    } else {
                        0
                    })
                }
                (OP_VARIANCE_BOOST_BLOCK_VAR, Op::VarianceBoostBlockVar) => {
                    Res::U32(vb_var(c, p.x))
                }
                _ => unreachable!(),
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn validate_mi_setup(
        r: i32,
        col: i32,
        bw: i32,
        bh: i32,
        non_null: (bool, bool, bool, bool),
        mp: (i32, i32, i32, i32, BLOCK_SIZE),
        ext: (i32, i32),
        xd: (i32, i32, i32, i32, i32),
    ) {
        let (has_grid, has_tx, has_alloc, has_ext) = non_null;
        let (mi_stride, mi_grid_size, mi_alloc_stride, mi_alloc_size, mi_alloc_bsize) = mp;
        if !has_grid
            || !has_tx
            || !has_alloc
            || (mi_alloc_bsize as usize) >= BLOCK_SIZES_ALL as usize
        {
            invalid_allintra_arg("row_setup_block uninitialized MI tables");
        }
        let s1d = i32::from(mi_size_wide[mi_alloc_bsize as usize]);
        let g = i64::from(r)
            .checked_mul(i64::from(mi_stride))
            .and_then(|v| v.checked_add(i64::from(col)));
        let a = i64::from(r / s1d)
            .checked_mul(i64::from(mi_alloc_stride))
            .and_then(|v| v.checked_add(i64::from(col / s1d)));
        let grid_sz = i64::from(mi_grid_size);
        let Some(g) = g.filter(|&v| v >= 0 && v < grid_sz) else {
            invalid_allintra_arg("row_setup_block MI grid coord out of allocation");
        };
        if a.is_none_or(|v| v < 0 || v >= i64::from(mi_alloc_size)) {
            invalid_allintra_arg("row_setup_block MI alloc coord out of allocation");
        }
        let ext_off = i64::from(r / s1d)
            .checked_mul(i64::from(ext.0))
            .and_then(|v| v.checked_add(i64::from(col / s1d)));
        if has_ext {
            if ext_off.is_none_or(|v| v < 0 || v >= i64::from(ext.1)) {
                invalid_allintra_arg("row_setup_block ext MI coord out of allocation");
            }
        } else if ext_off != Some(0) {
            invalid_allintra_arg("row_setup_block null ext MI base");
        }
        let (xd_stride_i32, tile_r0, tile_c0, ss_x, ss_y) = xd;
        let xs = i64::from(xd_stride_i32);
        let up = r > tile_r0;
        let left = col > tile_c0;
        if (up && (g - xs < 0 || g - xs >= grid_sz)) || (left && g < 1) {
            invalid_allintra_arg("row_setup_block neighbor MI coord out of bounds");
        }
        let chroma_ref = ((r & 1) != 0 || (bh & 1) == 0 || ss_y == 0)
            && ((col & 1) != 0 || (bw & 1) == 0 || ss_x == 0);
        if chroma_ref {
            let cu = if ss_y != 0 && bh < i32::from(mi_size_high[BLOCK_8X8 as usize]) {
                r - 1 > tile_r0
            } else {
                up
            };
            let cl = if ss_x != 0 && bw < i32::from(mi_size_wide[BLOCK_8X8 as usize]) {
                col - 1 > tile_c0
            } else {
                left
            };
            let base = g - i64::from(r & ss_y) * xs - i64::from(col & ss_x);
            if cu {
                let idx = base - xs + i64::from(ss_x);
                if idx < 0 || idx >= grid_sz {
                    invalid_allintra_arg("row_setup_block chroma_above MI out of bounds");
                }
            }
            if cl {
                let idx = base + i64::from(ss_y) * xs - 1;
                if idx < 0 || idx >= grid_sz {
                    invalid_allintra_arg("row_setup_block chroma_left MI out of bounds");
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(super) fn compute_src_bounds(
        y_width: i32,
        y_height: i32,
        y_stride: i32,
        border: i32,
        flags: i32,
        buffer_alloc: usize,
        buffer_alloc_sz: usize,
        y_buffer: usize,
    ) -> (i64, i64) {
        let b = i64::from(border.max(0));
        let base_x = i64::from(y_width.max(0)).saturating_add(b);
        let base_y = i64::from(y_height.max(0)).saturating_add(b);
        if buffer_alloc != 0 && y_buffer != 0 && buffer_alloc_sz > 0 && y_stride > 0 {
            let sample_bytes = if (flags & YV12_FLAG_HIGHBITDEPTH) != 0 {
                2usize
            } else {
                1usize
            };
            let y_addr = if sample_bytes == 2 {
                y_buffer.wrapping_shl(1)
            } else {
                y_buffer
            };
            if y_addr >= buffer_alloc && y_addr - buffer_alloc <= buffer_alloc_sz {
                let avail_samples = (buffer_alloc_sz - (y_addr - buffer_alloc)) / sample_bytes;
                let stride = y_stride as usize;
                let border_u = border.max(0) as usize;
                if stride > border_u {
                    let alloc_x = (stride - border_u) as i64;
                    let alloc_y = if avail_samples >= stride - border_u {
                        (avail_samples.saturating_add(border_u) / stride) as i64
                    } else {
                        0
                    };
                    return (alloc_x, alloc_y);
                }
                return (0, 0);
            }
        }
        (base_x, base_y)
    }

    fn build_caps(
        fi_mi: (i32, i32),
        fi_mb: (i32, i32),
        has: [bool; 4],
        cm_mi: (i32, i32),
        src_max: (i64, i64),
        sync_rows: i32,
    ) -> EnvCaps {
        let grid_cap = (fi_mi.0.max(0) as usize).saturating_mul(fi_mi.1.max(0) as usize);
        let ur_cap = (fi_mb.0.max(0) as usize).saturating_mul(fi_mb.1.max(0) as usize);
        EnvCaps {
            weber_stats_cap: if has[0] { grid_cap } else { 0 },
            prep_rate_cap: if has[1] { grid_cap } else { 0 },
            ext_rate_cap: if has[2] { grid_cap } else { 0 },
            mb_delta_q_cap: if has[3] { ur_cap } else { 0 },
            mi_rows: fi_mi.0.max(cm_mi.0),
            mi_cols: fi_mi.1.max(cm_mi.1),
            src_max_x: src_max.0,
            src_max_y: src_max.1,
            sync_rows,
        }
    }

    impl AllIntraEnv {
        // SAFETY: caller guarantees every non-null pointer in `p` satisfies the
        // preconditions of the `pub unsafe extern "C-unwind" fn` entrypoint
        // constructing this adapter, with concurrent workers touching only
        // disjoint per-row slots and thread-local scratch buffers, and with
        // non-null `coeff`, `qcoeff`, `dqcoeff`, and `pred_buffer` scratch
        // buffers 32-byte aligned (as required by x86-64 AVX2 quantize/txfm
        // kernels and satisfied by `Aligned32` / `aom_memalign(32, ...)`).
        pub(super) unsafe fn new(p: EnvPtrs) -> Self {
            let caps = if p.cpi.is_null() {
                EnvCaps::default()
            } else {
                let (c, cm, fi) = (
                    p.cpi,
                    &raw const (*p.cpi).common,
                    &raw const (*p.cpi).frame_info,
                );
                let src = (&raw const (*c).source).read();
                let s_max = if src.is_null() {
                    (0, 0)
                } else {
                    compute_src_bounds(
                        (&raw const (*src).c2rust_unnamed.c2rust_unnamed.y_width).read(),
                        (&raw const (*src).c2rust_unnamed_0.c2rust_unnamed.y_height).read(),
                        (&raw const (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride).read(),
                        (&raw const (*src).border).read(),
                        (&raw const (*src).flags).read(),
                        (&raw const (*src).buffer_alloc).read().addr(),
                        (&raw const (*src).buffer_alloc_sz).read(),
                        (&raw const (*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
                            .read()
                            .addr(),
                    )
                };
                let pp = (&raw const (*c).ppi).read();
                let sr = if pp.is_null() {
                    0
                } else {
                    (&raw const (*pp).intra_row_mt_sync.rows).read()
                };
                build_caps(
                    (
                        (&raw const (*fi).mi_rows).read(),
                        (&raw const (*fi).mi_cols).read(),
                    ),
                    (
                        (&raw const (*fi).mb_rows).read(),
                        (&raw const (*fi).mb_cols).read(),
                    ),
                    [
                        !(&raw const (*c).mb_weber_stats).read().is_null(),
                        !(&raw const (*c).prep_rate_estimates).read().is_null(),
                        !(&raw const (*c).ext_rate_distribution).read().is_null(),
                        !(&raw const (*c).mb_delta_q).read().is_null(),
                    ],
                    (
                        (&raw const (*cm).mi_params.mi_rows).read(),
                        (&raw const (*cm).mi_params.mi_cols).read(),
                    ),
                    s_max,
                    sr,
                )
            };
            Self {
                p,
                caps,
                ur_q0: nul(),
                ur_q1: nul(),
                ur_len: 0,
            }
        }

        pub(super) fn read_setup(&self) -> SetupSnap {
            read_setup_inner(self.p.cpi)
        }

        #[inline]
        fn exec<const TAG: u8>(&mut self, op: Op<'_>) -> Res {
            exec_op::<TAG>(self, op)
        }

        pub(super) fn with_weber_grid<R>(
            &self,
            f: impl FnOnce(safe::WeberGrid<'_>, Option<&[f64]>, Option<&[i32]>) -> R,
        ) -> R {
            if self.p.cpi.is_null() {
                return f(
                    safe::WeberGrid {
                        stats: &[],
                        mb_stride: 0,
                        weber_bsize: BLOCK_8X8,
                        mi_rows: 0,
                        mi_cols: 0,
                    },
                    None,
                    None,
                );
            }
            // SAFETY: `self.p.cpi` is non-null and each slice length uses `self.caps`'s
            // tracked slot capacity (`weber_stats_cap`, `ext_rate_cap`, `prep_rate_cap`),
            // which is initialized from `frame_info` under `AllIntraEnv::new`'s caller
            // contract and updated on every `alloc_zeroed_slot` call.
            let (st, mc, wb, mr, mcol, ext, prep) = unsafe {
                let (c, cm) = (self.p.cpi, &raw const (*self.p.cpi).common);
                let mc = (&raw const (*c).frame_info.mi_cols).read().max(0) as usize;
                let (wp, ep, pp) = (
                    (&raw const (*c).mb_weber_stats).read(),
                    (&raw const (*c).ext_rate_distribution).read(),
                    (&raw const (*c).prep_rate_estimates).read(),
                );
                let st = if self.caps.weber_stats_cap == 0 || wp.is_null() {
                    &[][..]
                } else {
                    rslice(wp, self.caps.weber_stats_cap)
                };
                (
                    st,
                    mc,
                    (&raw const (*c).weber_bsize).read(),
                    (&raw const (*cm).mi_params.mi_rows).read(),
                    (&raw const (*cm).mi_params.mi_cols).read(),
                    (!ep.is_null() && self.caps.ext_rate_cap > 0)
                        .then(|| rslice(ep, self.caps.ext_rate_cap)),
                    (!pp.is_null() && self.caps.prep_rate_cap > 0)
                        .then(|| rslice(pp, self.caps.prep_rate_cap)),
                )
            };
            f(
                safe::WeberGrid {
                    stats: st,
                    mb_stride: mc,
                    weber_bsize: wb,
                    mi_rows: mr,
                    mi_cols: mcol,
                },
                ext,
                prep,
            )
        }

        #[inline]
        pub(super) fn alloc_pred_buf(&mut self) -> (bool, i32) {
            match self.exec::<OP_ALLOC_PRED_BUF>(Op::AllocPredBuf) {
                Res::Alloc(ok, sj) => (ok, sj),
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn report_mem_error(&mut self, msg: &'static CStr, line: Option<i32>) {
            let _ = self.exec::<OP_REPORT_MEM_ERROR>(Op::ReportMemError(msg, line));
        }
        #[inline]
        pub(super) fn set_weber_bsize(&mut self, bs: BLOCK_SIZE) {
            let _ = self.exec::<OP_SET_WEBER_BSIZE>(Op::SetWeberBsize(bs));
        }
        #[inline]
        pub(super) fn alloc_zeroed_slot(&mut self, slot: u8, count: usize) -> (bool, i32) {
            match self.exec::<OP_ALLOC_ZEROED_SLOT>(Op::AllocZeroedSlot(slot, count)) {
                Res::Alloc(ok, sj) => (ok, sj),
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn row_sync_read(&mut self, tid: i32, col: i32) -> bool {
            match self.exec::<OP_ROW_SYNC_READ>(Op::RowSyncRead(tid, col)) {
                Res::Bool(b) => b,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn row_sync_write(&mut self, tid: i32, col: i32, cols: i32) {
            let _ = self.exec::<OP_ROW_SYNC_WRITE>(Op::RowSyncWrite(tid, col, cols));
        }
        #[inline]
        pub(super) fn row_setup_block(&mut self, r: i32, c: i32, w: i32, h: i32) {
            let _ = self.exec::<OP_ROW_SETUP_BLOCK>(Op::RowSetupBlock(r, c, w, h));
        }
        #[inline]
        pub(super) fn row_predict_txfm(
            &mut self,
            r: i32,
            c: i32,
            l: &WienerRowLayout,
            mode: PREDICTION_MODE,
        ) -> i32 {
            match self.exec::<OP_ROW_PREDICT_TXFM>(Op::RowPredictTxfm(r, c, *l, mode)) {
                Res::I32(v) => v,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn row_quant_and_inv_txfm(
            &mut self,
            l: &WienerRowLayout,
            enable_rg: bool,
        ) -> i32 {
            match self.exec::<OP_ROW_QUANT_INV_TXFM>(Op::RowQuantInvTxfm(*l, enable_rg)) {
                Res::I32(v) => v,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn store_prep_rate(&mut self, off: usize, rate: i32) {
            let _ = self.exec::<OP_STORE_PREP_RATE>(Op::StorePrepRate(off, rate));
        }
        #[inline]
        pub(super) fn row_accum_block(
            &mut self,
            r: i32,
            c: i32,
            bs: usize,
            acc: &mut safe::WeberBlockAccum,
        ) {
            let _ = self.exec::<OP_ROW_ACCUM_BLOCK>(Op::RowAccumBlock(r, c, bs, acc));
        }
        #[inline]
        pub(super) fn model_rd_est_rate(&mut self, dist: i64, pix_num: i32) -> i32 {
            match self.exec::<OP_MODEL_RD_RATE>(Op::ModelRdRate(dist, pix_num)) {
                Res::I32(v) => v,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn store_weber_stats(&mut self, off: usize, ws: WeberStats) {
            let _ = self.exec::<OP_STORE_WEBER_STATS>(Op::StoreWeberStats(off, ws));
        }
        #[inline]
        pub(super) fn wiener_frame_setup(&mut self) -> bool {
            match self.exec::<OP_WIENER_FRAME_SETUP>(Op::WienerFrameSetup) {
                Res::Bool(b) => b,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn wiener_run_mt(&mut self, dist: &mut f64, rate: &mut f64) {
            let _ = self.exec::<OP_WIENER_RUN_MT>(Op::WienerRunMt(dist, rate));
        }
        #[inline]
        pub(super) fn wiener_set_dummy_sync(&mut self) {
            let _ = self.exec::<OP_WIENER_SET_DUMMY_SYNC>(Op::WienerSetDummySync);
        }
        #[inline]
        #[allow(clippy::too_many_arguments)]
        pub(super) fn wiener_run_st_row(
            &mut self,
            r: i32,
            sd: &mut [i16; 1024],
            co: &mut [tran_low_t; 1024],
            qc: &mut [tran_low_t; 1024],
            dq: &mut [tran_low_t; 1024],
            dist: &mut f64,
            rate: &mut f64,
        ) {
            let _ = self
                .exec::<OP_WIENER_RUN_ST_ROW>(Op::WienerRunStRow(r, sd, co, qc, dq, dist, rate));
        }
        #[inline]
        pub(super) fn disable_intra_tools(&mut self) {
            let _ = self.exec::<OP_DISABLE_INTRA_TOOLS>(Op::DisableIntraTools);
        }
        #[inline]
        pub(super) fn load_ext_rate_dist(&mut self, mr: i32, mc: i32, wb: BLOCK_SIZE) {
            let _ = self.exec::<OP_LOAD_EXT_RATE_DIST>(Op::LoadExtRateDist(mr, mc, wb));
        }
        #[inline]
        pub(super) fn wiener_finish(&mut self, norm: i64) {
            let _ = self.exec::<OP_WIENER_FINISH>(Op::WienerFinish(norm));
        }
        #[inline]
        pub(super) fn deltaq_offset(&self, bd: aom_bit_depth_t, base_q: i32, beta: f64) -> i32 {
            let mut copy = Self {
                p: EnvPtrs { ..self.p },
                caps: self.caps,
                ur_q0: core::ptr::null_mut(),
                ur_q1: core::ptr::null_mut(),
                ur_len: 0,
            };
            match copy.exec::<OP_DELTAQ_OFFSET>(Op::DeltaqOffset(bd, base_q, beta)) {
                Res::I32(v) => v,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn ur_alloc(&mut self, total: usize) -> Result<(), (u8, i32)> {
            match self.exec::<OP_UR_ALLOC>(Op::UrAlloc(total)) {
                Res::UrAlloc(r) => r,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn ur_block_var(&mut self, ro: i32, co: i32) -> u32 {
            match self.exec::<OP_UR_BLOCK_VAR>(Op::UrBlockVar(ro, co)) {
                Res::U32(v) => v,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn ur_store_q(&mut self, idx: usize, d0: i32, d1: i32) {
            let _ = self.exec::<OP_UR_STORE_Q>(Op::UrStoreQ(idx, d0, d1));
        }
        #[inline]
        pub(super) fn ur_finalize_and_free(&mut self, avg: [i32; 2], cq: i32, strength: u32) {
            let _ = self.exec::<OP_UR_FINALIZE_FREE>(Op::UrFinalizeFree(avg, cq, strength));
        }
        #[inline]
        pub(super) fn read_mb_delta_q(&self, idx: usize) -> i32 {
            let mut copy = Self {
                p: EnvPtrs { ..self.p },
                caps: self.caps,
                ur_q0: core::ptr::null_mut(),
                ur_q1: core::ptr::null_mut(),
                ur_len: 0,
            };
            match copy.exec::<OP_READ_MB_DELTA_Q>(Op::ReadMbDeltaQ(idx)) {
                Res::I32(v) => v,
                _ => unreachable!(),
            }
        }
        #[inline]
        pub(super) fn variance_boost_block_var(&self) -> u32 {
            let mut copy = Self {
                p: EnvPtrs { ..self.p },
                caps: self.caps,
                ur_q0: core::ptr::null_mut(),
                ur_q1: core::ptr::null_mut(),
                ur_len: 0,
            };
            match copy.exec::<OP_VARIANCE_BOOST_BLOCK_VAR>(Op::VarianceBoostBlockVar) {
                Res::U32(v) => v,
                _ => unreachable!(),
            }
        }
    }
}

// SAFETY: caller guarantees `cm` and `td` point to valid structures with
// `(*(*cm).error).setjmp != 0` installed to catch `AOM_CODEC_MEM_ERROR`.
pub unsafe extern "C-unwind" fn av1_alloc_mb_wiener_var_pred_buf(
    cm: *mut AV1_COMMON,
    td: *mut ThreadData,
) {
    safe::alloc_pred_buf_safe(&mut env::AllIntraEnv::new(env::EnvPtrs::cm_td(cm, td)));
}

// SAFETY: caller guarantees `td` points to a valid `ThreadData` whose
// `wiener_tmp_pred_buf` is null or was allocated by `av1_alloc_mb_wiener_var_pred_buf`.
pub unsafe extern "C-unwind" fn av1_dealloc_mb_wiener_var_pred_buf(td: *mut ThreadData) {
    aom_free(core::mem::replace(&mut (*td).wiener_tmp_pred_buf, core::ptr::null_mut()).cast());
}

// SAFETY: caller guarantees `cpi` points to an exclusively accessible
// `AV1_COMP` during frame setup with `(*(*cpi).common.error).setjmp != 0`.
pub unsafe extern "C-unwind" fn av1_init_mb_wiener_var_buffer(cpi: *mut AV1_COMP) {
    safe::init_wiener_var_buffer_safe(&mut env::AllIntraEnv::new(env::EnvPtrs::cpi(cpi)));
}

// SAFETY: caller guarantees `cpi` is valid, `x`/`xd` and all scratch buffers
// (`src_diff`, `coeff`, `qcoeff`, `dqcoeff`, `pred_buffer`, `sum_rec_distortion`,
// `sum_est_rate`) are exclusively owned by this worker thread, and no other
// thread writes to row `mi_row / mb_step` of `mb_weber_stats` or
// `prep_rate_estimates`. Uses field-level raw projections on `cpi`/`cm` so
// concurrent worker threads never alias `&mut AV1_COMP` or `&mut [WeberStats]`.
pub unsafe extern "C-unwind" fn av1_calc_mb_wiener_var_row(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    xd: *mut MACROBLOCKD,
    mi_row: i32,
    src_diff: *mut i16,
    coeff: *mut tran_low_t,
    qcoeff: *mut tran_low_t,
    dqcoeff: *mut tran_low_t,
    sum_rec_distortion: *mut f64,
    sum_est_rate: *mut f64,
    pred_buffer: *mut u8,
) {
    let mut mbmi: MB_MODE_INFO = core::mem::zeroed();
    let mut mp: *mut MB_MODE_INFO = &raw mut mbmi;
    (*xd).mi = &raw mut mp;
    let mut e = env::AllIntraEnv::new(env::EnvPtrs::row(
        cpi,
        x,
        xd,
        src_diff,
        coeff,
        qcoeff,
        dqcoeff,
        pred_buffer,
    ));
    let qc = core::slice::from_raw_parts_mut(qcoeff, 1024);
    safe::calc_mb_wiener_var_row_safe(
        &mut e,
        mi_row,
        qc,
        &mut *sum_rec_distortion,
        &mut *sum_est_rate,
    );
    (*xd).mi = core::ptr::null_mut();
}

// SAFETY: caller guarantees `cpi` points to an exclusively accessible `AV1_COMP`
// during single-threaded frame setup with `(*(*cpi).common.error).setjmp != 0`.
pub unsafe extern "C-unwind" fn av1_set_mb_wiener_variance(cpi: *mut AV1_COMP) {
    safe::set_mb_wiener_variance_safe(&mut env::AllIntraEnv::new(env::EnvPtrs::cpi(cpi)));
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` whose
// `mb_weber_stats` (and `ext_rate_distribution`/`prep_rate_estimates` when
// rate-guided deltaq is enabled) are initialized and read-only during tile encoding.
pub unsafe extern "C-unwind" fn av1_get_sbq_perceptual_ai(
    cpi: *const AV1_COMP,
    bsize: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    safe::get_sbq_perceptual_ai_safe(
        &env::AllIntraEnv::new(env::EnvPtrs::cpi(cpi as *mut AV1_COMP)),
        bsize,
        mi_row,
        mi_col,
    )
}

// SAFETY: caller guarantees `cpi` points to an exclusively accessible `AV1_COMP`
// during frame setup with `(*(*cpi).common.error).setjmp != 0`.
pub unsafe extern "C-unwind" fn av1_init_mb_ur_var_buffer(cpi: *mut AV1_COMP) {
    safe::init_ur_var_buffer_safe(&mut env::AllIntraEnv::new(env::EnvPtrs::cpi(cpi)));
}

// SAFETY: caller guarantees `cpi` points to an exclusively accessible `AV1_COMP`
// during single-threaded frame setup with `mb_delta_q` allocated and
// `(*(*cpi).common.error).setjmp != 0`.
pub unsafe extern "C-unwind" fn av1_set_mb_ur_variance(cpi: *mut AV1_COMP) {
    safe::set_mb_ur_variance_safe(&mut env::AllIntraEnv::new(env::EnvPtrs::cpi(cpi)));
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` whose
// `mb_delta_q` buffer covers the superblock grid and is read-only during tile encoding.
pub unsafe extern "C-unwind" fn av1_get_sbq_user_rating_based(
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    safe::get_sbq_user_rating_based_safe(
        &env::AllIntraEnv::new(env::EnvPtrs::cpi(cpi as *mut AV1_COMP)),
        mi_row,
        mi_col,
    )
}

// SAFETY: caller guarantees `cpi` and `x` point to valid structures with
// `sb_size == BLOCK_64X64`, `fn_ptr[BLOCK_8X8].vf` initialized, and
// `(*x).plane[0].src.buf` covering a 64x64 superblock at `src.stride`.
pub unsafe extern "C-unwind" fn av1_get_sbq_variance_boost(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
) -> i32 {
    safe::get_sbq_variance_boost_safe(&env::AllIntraEnv::new(env::EnvPtrs::cpi_x(cpi, x)))
}

#[cfg(test)]
mod tests {
    use super::{aom_free, safe};
    use crate::av1::encoder::types::{WeberStats, AV1_COMP, MACROBLOCK};
    use crate::types::*;
    use core::mem::MaybeUninit;

    #[test]
    fn weber_accum_and_grid_metrics() {
        let mut acc = safe::WeberBlockAccum::new();
        acc.accumulate_row(&[10u8, 20, 30, 40], &[12u8, 18, 30, 44]);
        let mut qcoeff = [5 as tran_low_t, -12, 7, 0];
        // SAFETY: zeroed `WeberStats` is valid.
        let mut ws: WeberStats = unsafe { MaybeUninit::zeroed().assume_init() };
        acc.write_into(&mut ws, 4, 99, &mut qcoeff);
        assert_eq!(qcoeff[0], 0);
        assert_eq!(ws.satd, 99);
        assert_eq!(ws.max_scale, 12.0);
        assert_eq!(ws.src_pix_max, 40);
        assert_eq!(ws.rec_pix_max, 44);
        assert!(ws.src_variance > 0);
        assert!(ws.distortion > 0);

        let stats = [ws; 16];
        let grid = safe::WeberGrid {
            stats: &stats,
            mb_stride: 4,
            weber_bsize: BLOCK_8X8 as BLOCK_SIZE,
            mi_rows: 8,
            mi_cols: 8,
        };
        assert_eq!(safe::get_satd(&grid, BLOCK_16X16 as BLOCK_SIZE, 0, 0), 99);
        assert_eq!(
            safe::get_max_scale(&grid, BLOCK_16X16 as BLOCK_SIZE, 0, 0),
            10.0
        );
        let norm = safe::estimate_wiener_var_norm(&grid, BLOCK_16X16 as BLOCK_SIZE);
        assert!(norm >= 1);
        let refined = safe::refine_wiener_var_norm(&grid, BLOCK_16X16 as BLOCK_SIZE, norm);
        assert!(refined >= 1);
    }

    #[test]
    fn variance_boost_and_ur_helpers() {
        let ratio = safe::variance_boost_qstep_ratio(0, 100);
        assert!(ratio >= 1.0 && ratio <= super::VAR_BOOST_MAX_BOOST);
        assert_eq!(safe::variance_boost_sb_qindex(100, 100), 100);
        assert_eq!(safe::clamp_sbq_from_offset(100, 200, 1, 10), 109);
        assert_eq!(safe::clamp_sbq_from_offset(10, -50, 10, 10), 1);
        assert_eq!(safe::clamp_sbq_from_offset(100, 5, 0, 10), 101);

        let (d0, d1) = safe::ur_model_delta_q(50.0);
        let mut out = [0i32; 2];
        safe::finalize_ur_delta_q_map(
            &[d0, d0 + 10],
            &[d1, d1 + 20],
            [d0 * 2 + 10, d1 * 2 + 20],
            100,
            100,
            &mut out,
        );
        assert!(out[0] <= out[1]);
    }

    #[test]
    fn allintra_env_null_and_oob_guards_miri() {
        let mut e = unsafe { super::env::AllIntraEnv::new(super::env::EnvPtrs::default()) };
        assert_eq!(e.alloc_pred_buf(), (false, 0));
        assert_eq!(e.read_mb_delta_q(0), 0);
        assert_eq!(e.read_mb_delta_q(usize::MAX), 0);
        assert_eq!(e.ur_block_var(-1, -1), 0);
        let l = super::env::WienerRowLayout::new(BLOCK_8X8, 0, 16);
        assert_eq!(e.row_predict_txfm(-1, 0, &l, DC_PRED as PREDICTION_MODE), 0);
        assert_eq!(e.row_quant_and_inv_txfm(&l, true), 0);
        let mut acc = safe::WeberBlockAccum::new();
        e.row_accum_block(-1, 0, 256, &mut acc);
        e.row_setup_block(-1, 0, 0, 0);
        e.report_mem_error(c"noop", None);
        let len = e.with_weber_grid(|g, ext, prep| {
            assert!(ext.is_none());
            assert!(prep.is_none());
            g.stats.len()
        });
        assert_eq!(len, 0);
    }

    struct CpiSlotCleanup(Box<AV1_COMP>);
    impl Drop for CpiSlotCleanup {
        fn drop(&mut self) {
            // SAFETY: frees any test-allocated slot pointers owned by `self.0`.
            unsafe {
                aom_free(
                    core::mem::replace(&mut self.0.mb_weber_stats, core::ptr::null_mut()).cast(),
                );
                aom_free(
                    core::mem::replace(&mut self.0.prep_rate_estimates, core::ptr::null_mut())
                        .cast(),
                );
                aom_free(
                    core::mem::replace(&mut self.0.ext_rate_distribution, core::ptr::null_mut())
                        .cast(),
                );
                aom_free(core::mem::replace(&mut self.0.mb_delta_q, core::ptr::null_mut()).cast());
            }
        }
    }

    #[test]
    #[should_panic(expected = "exceeds mb_delta_q capacity 4")]
    fn allintra_env_ur_finalize_exceeds_map_capacity_panics_miri() {
        let mut err: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err.setjmp = 1;
        let mut guard = CpiSlotCleanup(Box::new(unsafe { core::mem::zeroed() }));
        guard.0.common.error = &raw mut err;
        guard.0.frame_info.mb_rows = 2;
        guard.0.frame_info.mb_cols = 2;
        let mut e =
            unsafe { super::env::AllIntraEnv::new(super::env::EnvPtrs::cpi(&raw mut *guard.0)) };
        assert_eq!(e.alloc_zeroed_slot(3, 4), (true, 1));
        assert!(e.ur_alloc(64).is_ok());
        e.ur_finalize_and_free([0, 0], 100, 100);
    }

    #[test]
    #[should_panic(expected = "prep_rate_estimates index out of range")]
    fn allintra_env_store_prep_rate_oob_panics_miri() {
        let mut err: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err.setjmp = 1;
        let mut guard = CpiSlotCleanup(Box::new(unsafe { core::mem::zeroed() }));
        guard.0.common.error = &raw mut err;
        guard.0.frame_info.mi_rows = 16;
        guard.0.frame_info.mi_cols = 16;
        let mut e =
            unsafe { super::env::AllIntraEnv::new(super::env::EnvPtrs::cpi(&raw mut *guard.0)) };
        assert_eq!(e.alloc_zeroed_slot(1, 1), (true, 1));
        e.store_prep_rate(5, 42);
    }

    #[test]
    #[should_panic(expected = "mb_weber_stats index out of range")]
    fn allintra_env_store_weber_stats_oob_panics_miri() {
        let mut err: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err.setjmp = 1;
        let mut guard = CpiSlotCleanup(Box::new(unsafe { core::mem::zeroed() }));
        guard.0.common.error = &raw mut err;
        guard.0.frame_info.mi_rows = 16;
        guard.0.frame_info.mi_cols = 16;
        let mut e =
            unsafe { super::env::AllIntraEnv::new(super::env::EnvPtrs::cpi(&raw mut *guard.0)) };
        assert_eq!(e.alloc_zeroed_slot(0, 1), (true, 1));
        let ws: WeberStats = unsafe { core::mem::zeroed() };
        e.store_weber_stats(2, ws);
    }

    #[test]
    #[should_panic(expected = "MI coord out of frame bounds")]
    fn allintra_env_row_accum_block_oob_panics_miri() {
        let mut cpi: Box<AV1_COMP> = Box::new(unsafe { core::mem::zeroed() });
        let mut src: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        src.c2rust_unnamed.c2rust_unnamed.y_width = 64;
        src.c2rust_unnamed_0.c2rust_unnamed.y_height = 64;
        cpi.common.mi_params.mi_rows = 16;
        cpi.common.mi_params.mi_cols = 16;
        cpi.source = &raw mut src;
        let mut xd: Box<MACROBLOCKD> = Box::new(unsafe { core::mem::zeroed() });
        let mut pred = [0u8; 64];
        let mut e = unsafe {
            super::env::AllIntraEnv::new(super::env::EnvPtrs::row(
                &raw mut *cpi,
                core::ptr::null_mut(),
                &raw mut *xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                pred.as_mut_ptr(),
            ))
        };
        let mut acc = safe::WeberBlockAccum::new();
        e.row_accum_block(100, 0, 8, &mut acc);
    }

    #[test]
    #[should_panic(expected = "MI coord out of frame bounds")]
    fn allintra_env_row_predict_txfm_oob_panics_miri() {
        let mut cpi: Box<AV1_COMP> = Box::new(unsafe { core::mem::zeroed() });
        let mut src: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        src.c2rust_unnamed.c2rust_unnamed.y_width = 64;
        src.c2rust_unnamed_0.c2rust_unnamed.y_height = 64;
        cpi.common.mi_params.mi_rows = 16;
        cpi.common.mi_params.mi_cols = 16;
        cpi.source = &raw mut src;
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { core::mem::zeroed() });
        let mut xd: Box<MACROBLOCKD> = Box::new(unsafe { core::mem::zeroed() });
        let mut sd = [0i16; 64];
        let mut co = [0 as tran_low_t; 64];
        let mut pred = [0u8; 64];
        let mut e = unsafe {
            super::env::AllIntraEnv::new(super::env::EnvPtrs::row(
                &raw mut *cpi,
                &raw mut *x,
                &raw mut *xd,
                sd.as_mut_ptr(),
                co.as_mut_ptr(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                pred.as_mut_ptr(),
            ))
        };
        let l = super::env::WienerRowLayout::new(BLOCK_8X8, 0, 16);
        let _ = e.row_predict_txfm(100, 0, &l, DC_PRED as PREDICTION_MODE);
    }

    #[test]
    #[should_panic(expected = "row_sync tid out of range")]
    fn allintra_env_row_sync_oob_tid_panics_miri() {
        let mut cpi: Box<AV1_COMP> = Box::new(unsafe { core::mem::zeroed() });
        cpi.common.mi_params.mi_rows = 16;
        cpi.common.mi_params.mi_cols = 16;
        let mut e =
            unsafe { super::env::AllIntraEnv::new(super::env::EnvPtrs::cpi(&raw mut *cpi)) };
        let _ = e.row_sync_read(20, 0);
    }

    #[test]
    fn allintra_env_with_weber_grid_respects_allocated_slot_cap_miri() {
        let mut err: aom_internal_error_info = unsafe { core::mem::zeroed() };
        err.setjmp = 1;
        let mut guard = CpiSlotCleanup(Box::new(unsafe { core::mem::zeroed() }));
        guard.0.common.error = &raw mut err;
        guard.0.frame_info.mi_rows = 16;
        guard.0.frame_info.mi_cols = 16;
        let mut e =
            unsafe { super::env::AllIntraEnv::new(super::env::EnvPtrs::cpi(&raw mut *guard.0)) };
        assert_eq!(e.alloc_zeroed_slot(0, 1), (true, 1));
        let (len, satd) = e.with_weber_grid(|g, ext, prep| {
            assert!(ext.is_none());
            assert!(prep.is_none());
            (g.stats.len(), g.stats[0].satd)
        });
        assert_eq!(len, 1);
        assert_eq!(satd, 0);
    }

    #[test]
    #[should_panic(expected = "ur_block_var exceeds source bounds")]
    fn allintra_env_ur_block_var_oob_panics_miri() {
        let mut cpi: Box<AV1_COMP> = Box::new(unsafe { core::mem::zeroed() });
        let mut src: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        src.c2rust_unnamed.c2rust_unnamed.y_width = 64;
        src.c2rust_unnamed_0.c2rust_unnamed.y_height = 64;
        src.c2rust_unnamed_3.c2rust_unnamed.y_stride = 64;
        cpi.source = &raw mut src;
        let mut e =
            unsafe { super::env::AllIntraEnv::new(super::env::EnvPtrs::cpi(&raw mut *cpi)) };
        let _ = e.ur_block_var(1000, 0);
    }

    #[cfg(all(not(miri), feature = "encode", feature = "decode"))]
    #[test]
    fn allintra_4thread_deltaq3_auto_intra_tools_off_roundtrip() {
        use crate::{
            DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame,
            Packet, PixelFormat, Usage,
        };

        let width = 64usize;
        let height = 64usize;
        let mut cfg = EncodeConfig::default_for(Usage::AllIntra).expect("default allintra");
        cfg.set_size(width as u32, height as u32)
            .set_limit(1)
            .set_threads(4);

        let mut enc = Encoder::open(&cfg).expect("open 4-thread allintra encoder");
        enc.set_control(EncoderControl::CpuUsed(6))
            .expect("cpu_used");
        enc.set_control(EncoderControl::DeltaqMode(3))
            .expect("deltaq_mode=3");
        enc.set_option("auto-intra-tools-off", "1")
            .expect("auto-intra-tools-off=1");

        let cw = width / 2;
        let ch = height / 2;
        let mut y = vec![0u8; width * height];
        for r in 0..height {
            for c in 0..width {
                y[r * width + c] = ((r * 3 + c * 5) & 0xff) as u8;
            }
        }
        let u = vec![128u8; cw * ch];
        let v = vec![128u8; cw * ch];
        let frame = Frame::from_u8(
            width as u32,
            height as u32,
            PixelFormat::I420,
            [&y, &u, &v],
            [width, cw, cw],
        )
        .expect("build frame");

        let mut packets = Vec::new();
        {
            let mut pkts = enc
                .encode(&frame, 0, 1, EncodeFlags::NONE)
                .expect("encode frame");
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    packets.push(fp.data.to_vec());
                }
            }
        }
        loop {
            let mut emitted = 0usize;
            {
                let mut pkts = enc.flush(-1, 0, EncodeFlags::NONE).expect("flush encoder");
                while let Some(pkt) = pkts.next_packet() {
                    if let Packet::Frame(fp) = pkt {
                        packets.push(fp.data.to_vec());
                        emitted += 1;
                    }
                }
            }
            if emitted == 0 {
                break;
            }
        }
        drop(enc);
        assert_eq!(packets.len(), 1);

        let mut dec = Decoder::open(DecodeConfig {
            threads: 1,
            allow_lowbitdepth: true,
        })
        .expect("open decoder");
        dec.decode(&packets[0]).expect("decode packet");
        let pic = dec
            .next_picture()
            .expect("next picture")
            .expect("decoded frame");
        assert_eq!(pic.width(), width as u32);
        assert_eq!(pic.height(), height as u32);
    }

    #[test]
    fn allintra_env_compute_src_bounds_shrink_miri() {
        // Original 256x256 YV12 allocation (border=32, stride=320, 4:2:0) shrunk
        // to y_width=64, y_height=64 in lookahead: `compute_src_bounds` reflects
        // the real backing allocation rather than the shrunk crop dimensions.
        let stride = 320i32;
        let border = 32i32;
        let y_plane_sz = (256usize + 2 * border as usize) * stride as usize;
        let total_sz = y_plane_sz + y_plane_sz / 2;
        let base_addr = 0x10_0000usize;
        let y_buf_addr = base_addr + (border as usize) * (stride as usize) + (border as usize);
        let (max_x, max_y) = super::env::compute_src_bounds(
            64, 64, stride, border, 0, base_addr, total_sz, y_buf_addr,
        );
        assert_eq!(max_x, i64::from(stride - border));
        assert!(max_y >= 256 + i64::from(border));

        // High-bitdepth (`YV12_FLAG_HIGHBITDEPTH`, 2 bytes/sample, halved y_buffer addr).
        let hbd_total_sz = total_sz * 2;
        let hbd_y_buf_addr =
            (base_addr >> 1) + (border as usize) * (stride as usize) + (border as usize);
        let (hbd_x, hbd_y) = super::env::compute_src_bounds(
            64,
            64,
            stride,
            border,
            YV12_FLAG_HIGHBITDEPTH,
            base_addr,
            hbd_total_sz,
            hbd_y_buf_addr,
        );
        assert_eq!(hbd_x, max_x);
        assert_eq!(hbd_y, max_y);
    }

    #[test]
    #[should_panic(expected = "row_setup_block MI grid coord out of allocation")]
    fn allintra_env_row_setup_block_oob_mi_panics_miri() {
        let mut cpi: Box<AV1_COMP> = Box::new(unsafe { core::mem::zeroed() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { core::mem::zeroed() });
        let mut xd: Box<MACROBLOCKD> = Box::new(unsafe { core::mem::zeroed() });
        let mut mi_alloc: [MB_MODE_INFO; 4] = unsafe { core::mem::zeroed() };
        let mut mi_grid: [*mut MB_MODE_INFO; 4] = [core::ptr::null_mut(); 4];
        let mut tx_map: [TX_TYPE; 4] = [0; 4];
        cpi.common.mi_params.mi_rows = 2;
        cpi.common.mi_params.mi_cols = 2;
        cpi.common.mi_params.mi_stride = 2;
        cpi.common.mi_params.mi_grid_size = 4;
        cpi.common.mi_params.mi_alloc_size = 4;
        cpi.common.mi_params.mi_alloc_stride = 2;
        cpi.common.mi_params.mi_alloc_bsize = BLOCK_4X4;
        cpi.common.mi_params.mi_grid_base = mi_grid.as_mut_ptr();
        cpi.common.mi_params.mi_alloc = mi_alloc.as_mut_ptr();
        cpi.common.mi_params.tx_type_map = tx_map.as_mut_ptr();
        let mut e = unsafe {
            super::env::AllIntraEnv::new(super::env::EnvPtrs::row(
                &raw mut *cpi,
                &raw mut *x,
                &raw mut *xd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
            ))
        };
        e.row_setup_block(10, 0, 2, 2);
    }

    #[test]
    fn allintra_env_row_quant_and_inv_txfm_builds_null_qmatrix_miri() {
        crate::av1::common::av1_rtcd::av1_rtcd();
        let mut cpi: Box<AV1_COMP> = Box::new(unsafe { core::mem::zeroed() });
        let mut x: Box<MACROBLOCK> = Box::new(unsafe { core::mem::zeroed() });
        let mut xd: Box<MACROBLOCKD> = Box::new(unsafe { core::mem::zeroed() });
        let cur_buf: YV12_BUFFER_CONFIG = unsafe { core::mem::zeroed() };
        let mut mi: MB_MODE_INFO = unsafe { core::mem::zeroed() };
        let mut mi_ptr: *mut MB_MODE_INFO = &raw mut mi;
        xd.cur_buf = &raw const cur_buf;
        xd.mi = &raw mut mi_ptr;
        xd.bd = 8;
        let mut zbin = crate::platform::Aligned32([0i16; 8]);
        let mut round_fp = crate::platform::Aligned32([8i16; 8]);
        let mut quant_fp = crate::platform::Aligned32([16384i16; 8]);
        let mut quant_shift = crate::platform::Aligned32([0i16; 8]);
        let mut dequant = crate::platform::Aligned32([8i16; 8]);
        x.plane[0].zbin_QTX = zbin.0.as_mut_ptr();
        x.plane[0].round_fp_QTX = round_fp.0.as_mut_ptr();
        x.plane[0].quant_fp_QTX = quant_fp.0.as_mut_ptr();
        x.plane[0].quant_shift_QTX = quant_shift.0.as_mut_ptr();
        x.plane[0].dequant_QTX = dequant.0.as_mut_ptr();

        let mut coeff = crate::platform::Aligned32([0 as tran_low_t; 1024]);
        coeff.0[0] = 64;
        let mut qcoeff = crate::platform::Aligned32([0 as tran_low_t; 1024]);
        let mut dqcoeff = crate::platform::Aligned32([0 as tran_low_t; 1024]);
        let mut pred = crate::platform::Aligned32([128u8; 32 * 32]);
        let mut e = unsafe {
            super::env::AllIntraEnv::new(super::env::EnvPtrs::row(
                &raw mut *cpi,
                &raw mut *x,
                &raw mut *xd,
                core::ptr::null_mut(),
                coeff.0.as_mut_ptr(),
                qcoeff.0.as_mut_ptr(),
                dqcoeff.0.as_mut_ptr(),
                pred.0.as_mut_ptr(),
            ))
        };
        let layout = super::env::WienerRowLayout::new(BLOCK_8X8, 0, 16);
        let rate = e.row_quant_and_inv_txfm(&layout, true);
        assert!(rate > 0);
        assert_ne!(qcoeff.0[0], 0);
    }

    // Upstream libaom's `reconintra.c:1260` has a debug-only `c_assert!(n_left_px >= 0)`
    // when `frame_info.mi_rows > cm.mi_params.mi_rows`, so this shrink test matches
    // upstream release behavior.
    #[cfg(all(
        not(miri),
        not(debug_assertions),
        feature = "encode",
        feature = "decode"
    ))]
    #[test]
    fn allintra_shrink_256_to_64_deltaq3_roundtrip() {
        use crate::{
            DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame,
            Packet, PixelFormat, Usage,
        };

        let make_frame = |w: usize, h: usize, seed: usize| {
            let cw = w / 2;
            let ch = h / 2;
            let mut y = vec![0u8; w * h];
            for r in 0..h {
                for c in 0..w {
                    y[r * w + c] = ((r * 3 + c * 5 + seed * 17) & 0xff) as u8;
                }
            }
            let u = vec![128u8; cw * ch];
            let v = vec![128u8; cw * ch];
            (y, u, v)
        };

        for (threads, auto_off) in [(1u32, false), (4u32, true)] {
            let mut cfg = EncodeConfig::default_for(Usage::AllIntra).expect("default allintra");
            cfg.set_size(256, 256).set_limit(2).set_threads(threads);

            let mut enc = Encoder::open(&cfg).expect("open encoder");
            enc.set_control(EncoderControl::CpuUsed(6))
                .expect("cpu_used");
            enc.set_control(EncoderControl::DeltaqMode(3))
                .expect("deltaq_mode=3");
            if auto_off {
                enc.set_option("auto-intra-tools-off", "1")
                    .expect("auto-intra-tools-off=1");
            }

            let mut packets = Vec::new();
            let (y0, u0, v0) = make_frame(256, 256, 0);
            let f0 = Frame::from_u8(
                256,
                256,
                PixelFormat::I420,
                [&y0, &u0, &v0],
                [256, 128, 128],
            )
            .expect("frame0");
            {
                let mut pkts = enc.encode(&f0, 0, 1, EncodeFlags::NONE).expect("encode 0");
                while let Some(pkt) = pkts.next_packet() {
                    if let Packet::Frame(fp) = pkt {
                        packets.push(fp.data.to_vec());
                    }
                }
            }

            cfg.set_size(64, 64);
            enc.set_config(&cfg).expect("set_config shrink 256->64");
            let (y1, u1, v1) = make_frame(64, 64, 1);
            let f1 = Frame::from_u8(64, 64, PixelFormat::I420, [&y1, &u1, &v1], [64, 32, 32])
                .expect("frame1");
            {
                let mut pkts = enc.encode(&f1, 1, 1, EncodeFlags::NONE).expect("encode 1");
                while let Some(pkt) = pkts.next_packet() {
                    if let Packet::Frame(fp) = pkt {
                        packets.push(fp.data.to_vec());
                    }
                }
            }
            loop {
                let mut emitted = 0usize;
                {
                    let mut pkts = enc.flush(-1, 0, EncodeFlags::NONE).expect("flush");
                    while let Some(pkt) = pkts.next_packet() {
                        if let Packet::Frame(fp) = pkt {
                            packets.push(fp.data.to_vec());
                            emitted += 1;
                        }
                    }
                }
                if emitted == 0 {
                    break;
                }
            }
            drop(enc);
            assert_eq!(packets.len(), 2, "threads={threads} auto_off={auto_off}");

            let mut dec = Decoder::open(DecodeConfig {
                threads: 1,
                allow_lowbitdepth: true,
            })
            .expect("open decoder");
            for (idx, (pkt, expected)) in
                packets.iter().zip([(256u32, 256u32), (64, 64)]).enumerate()
            {
                dec.decode(pkt).expect("decode shrunk packet");
                let pic = dec
                    .next_picture()
                    .expect("next picture")
                    .expect("decoded frame");
                assert_eq!(
                    (pic.width(), pic.height()),
                    expected,
                    "frame {idx} threads={threads}"
                );
            }
        }
    }

    // Upstream libaom's `reconintra.c:1260` has a debug-only `c_assert!(n_left_px >= 0)`
    // when `rc_resize_mode=2` shrinks a frame below `frame_info.mi_rows`, so this test
    // verifies release-mode encoding and decoding across random downscales.
    #[cfg(all(
        not(miri),
        not(debug_assertions),
        feature = "encode",
        feature = "decode"
    ))]
    #[test]
    fn allintra_rc_resize_mode_2_deltaq3_roundtrip() {
        use crate::aom::aom_encoder::{enc_config_default, enc_encode, enc_next_packet, enc_open};
        use crate::aom::aom_image::{build_frame_image, PlaneRef};
        use crate::{DecodeConfig, Decoder, Packet, PixelFormat, Usage};

        let w = 160usize;
        let h = 128usize;
        let cw = w / 2;
        let ch = h / 2;
        let mut cfg = enc_config_default(Usage::AllIntra as u32).expect("default allintra");
        cfg.0.g_w = w as u32;
        cfg.0.g_h = h as u32;
        cfg.0.g_limit = 4;
        cfg.0.g_threads = 1;
        cfg.0.rc_resize_mode = 2;

        let mut ctx = enc_open(&cfg.0, 0).expect("open resize encoder");
        ctx.control_int(AOME_SET_CPUUSED as i32, 6)
            .expect("cpu_used");
        ctx.control_uint(AV1E_SET_DELTAQ_MODE as i32, 3)
            .expect("deltaq_mode=3");

        let mut packets = Vec::new();
        for i in 0..4usize {
            let mut y = vec![0u8; w * h];
            for r in 0..h {
                for c in 0..w {
                    y[r * w + c] = ((r * 7 + c * 11 + i * 29) & 0xff) as u8;
                }
            }
            let u = vec![128u8; cw * ch];
            let v = vec![128u8; cw * ch];
            let img = build_frame_image(
                w as u32,
                h as u32,
                false,
                PixelFormat::I420,
                [
                    Some(PlaneRef::from_u8(&y, w)),
                    Some(PlaneRef::from_u8(&u, cw)),
                    Some(PlaneRef::from_u8(&v, cw)),
                ],
            );
            enc_encode(&mut ctx, Some(&img), i as i64, 1, 0).expect("encode resize frame");
            while let Some(pkt) = enc_next_packet(&mut ctx) {
                if let Packet::Frame(fp) = pkt {
                    packets.push(fp.data.to_vec());
                }
            }
        }
        loop {
            let mut emitted = 0usize;
            enc_encode(&mut ctx, None, -1, 0, 0).expect("flush");
            while let Some(pkt) = enc_next_packet(&mut ctx) {
                if let Packet::Frame(fp) = pkt {
                    packets.push(fp.data.to_vec());
                    emitted += 1;
                }
            }
            if emitted == 0 {
                break;
            }
        }
        drop(ctx);
        assert_eq!(packets.len(), 4);

        let mut dec = Decoder::open(DecodeConfig {
            threads: 1,
            allow_lowbitdepth: true,
        })
        .expect("open decoder");
        for pkt in &packets {
            dec.decode(pkt).expect("decode resize packet");
            let pic = dec
                .next_picture()
                .expect("next picture")
                .expect("decoded frame");
            assert!(pic.width() > 0 && pic.width() <= w as u32);
            assert!(pic.height() > 0 && pic.height() <= h as u32);
        }
    }
}
