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

use core::ffi::CStr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::avg::aom_satd_c;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_memalign};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12config::{aom_free_frame_buffer, aom_realloc_frame_buffer};
use crate::av1::common::av1_common_int::{av1_num_planes, set_mi_row_col, set_plane_n4};
use crate::av1::common::blockd::{get_bit_depth_info, is_cur_buf_hbd};
use crate::av1::common::common_data::{
    max_txsize_lookup, mi_size_high, mi_size_wide, num_pels_log2_lookup, tx_size_wide,
    txsize_to_bsize,
};
use crate::av1::common::idct::av1_inverse_transform_block;
use crate::av1::common::reconintra::av1_predict_intra_block;
use crate::av1::common::scan::av1_scan_orders;
use crate::av1::encoder::aq_variance::av1_get_variance_boost_block_variance;
use crate::av1::encoder::av1_quantize::{
    av1_frame_init_quantizer, av1_highbd_quantize_fp_facade, av1_quantize_fp_facade,
};
use crate::av1::encoder::encodeframe::av1_get_perpixel_variance_facade;
use crate::av1::encoder::encodemb::{av1_setup_quant, av1_subtract_block};
use crate::av1::encoder::encoder::set_mode_info_offsets;
use crate::av1::encoder::ethread::{
    av1_calc_mb_wiener_var_mt, av1_row_mt_sync_read, av1_row_mt_sync_read_dummy,
    av1_row_mt_sync_write, av1_row_mt_sync_write_dummy,
};
use crate::av1::encoder::hybrid_fwd_txfm::av1_quick_txfm;
use crate::av1::encoder::model_rd::model_rd_sse_fn;
use crate::av1::encoder::ratectrl::{av1_convert_q_to_qindex, av1_convert_qindex_to_q};
use crate::av1::encoder::rd::av1_get_deltaq_offset;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

pub const MB_WIENER_PRED_BUF_STRIDE: i32 = 128;
pub const VAR_BOOST_MAX_BOOST: f64 = 8.0f64;

#[forbid(unsafe_code)]
mod safe {
    use super::VAR_BOOST_MAX_BOOST;
    use crate::aom_dsp::aom_dsp_common::fclamp;
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_wide, num_pels_log2_lookup,
        txsize_to_bsize,
    };
    use crate::av1::encoder::types::{WeberStats, AV1_PROB_COST_SHIFT};
    use crate::platform::c_assert;
    use crate::types::*;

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
}

// SAFETY: caller guarantees `error` points to an initialized
// `aom_internal_error_info` with `setjmp != 0`.
unsafe fn alloc_calloc_checked<T>(
    error: *mut aom_internal_error_info,
    count: usize,
    debug_fmt: &CStr,
    release_msg: &CStr,
    line: u32,
    func: &CStr,
) -> *mut T {
    c_assert!(
        (*error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/allintra_vis.c",
        line,
        func
    );
    let ptr = aom_calloc(count, core::mem::size_of::<T>()) as *mut T;
    if ptr.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                debug_fmt.as_ptr(),
                c"upstream/aom/av1/encoder/allintra_vis.c".as_ptr(),
                line as i32,
            );
        } else {
            aom_internal_error(error, AOM_CODEC_MEM_ERROR, release_msg.as_ptr());
        }
    }
    ptr
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` whose
// `mb_weber_stats` covers `frame_info.mi_rows * frame_info.mi_cols` initialized
// entries (no concurrent writer to `mb_weber_stats`).
unsafe fn weber_grid<'a>(cpi: *const AV1_COMP) -> safe::WeberGrid<'a> {
    let cm = &raw const (*cpi).common;
    let frame_mi_rows = (&raw const (*cpi).frame_info.mi_rows).read() as usize;
    let frame_mi_cols = (&raw const (*cpi).frame_info.mi_cols).read() as usize;
    let len = frame_mi_rows * frame_mi_cols;
    let stats_ptr = (&raw const (*cpi).mb_weber_stats).read();
    let stats = if len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(stats_ptr, len)
    };
    safe::WeberGrid {
        stats,
        mb_stride: frame_mi_cols,
        weber_bsize: (&raw const (*cpi).weber_bsize).read(),
        mi_rows: (&raw const (*cm).mi_params.mi_rows).read(),
        mi_cols: (&raw const (*cm).mi_params.mi_cols).read(),
    }
}

// SAFETY: caller guarantees `cm` and `td` point to valid structures with
// `(*(*cm).error).setjmp != 0` installed to catch `AOM_CODEC_MEM_ERROR`.
pub unsafe extern "C-unwind" fn av1_alloc_mb_wiener_var_pred_buf(
    cm: *mut AV1_COMMON,
    td: *mut ThreadData,
) {
    let is_high_bitdepth = is_cur_buf_hbd(&raw mut (*td).mb.e_mbd);
    let buf_size = safe::wiener_pred_buf_size(is_high_bitdepth);
    let error = (*cm).error;
    c_assert!(
        (*error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/allintra_vis.c",
        52,
        c"av1_alloc_mb_wiener_var_pred_buf"
    );
    (*td).wiener_tmp_pred_buf = aom_memalign(32, buf_size) as *mut u8;
    if (*td).wiener_tmp_pred_buf.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate td->wiener_tmp_pred_buf at %s:%d".as_ptr(),
                c"upstream/aom/av1/encoder/allintra_vis.c".as_ptr(),
                52,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate td->wiener_tmp_pred_buf".as_ptr(),
            );
        }
    }
}

// SAFETY: caller guarantees `td` points to a valid `ThreadData` whose
// `wiener_tmp_pred_buf` is null or was allocated by `av1_alloc_mb_wiener_var_pred_buf`.
pub unsafe extern "C-unwind" fn av1_dealloc_mb_wiener_var_pred_buf(td: *mut ThreadData) {
    aom_free((*td).wiener_tmp_pred_buf.cast::<core::ffi::c_void>());
    (*td).wiener_tmp_pred_buf = core::ptr::null_mut();
}

// SAFETY: caller guarantees `cpi` points to an exclusively accessible
// `AV1_COMP` during frame setup with `(*(*cpi).common.error).setjmp != 0`.
pub unsafe extern "C-unwind" fn av1_init_mb_wiener_var_buffer(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    (*cpi).weber_bsize = BLOCK_8X8;
    if (*cpi).oxcf.enable_rate_guide_deltaq != 0 {
        if !(*cpi).mb_weber_stats.is_null()
            && !(*cpi).prep_rate_estimates.is_null()
            && !(*cpi).ext_rate_distribution.is_null()
        {
            return;
        }
    } else if !(*cpi).mb_weber_stats.is_null() {
        return;
    }
    let count = ((*cpi).frame_info.mi_rows * (*cpi).frame_info.mi_cols) as usize;
    let error = (*cm).error;
    let func = c"av1_init_mb_wiener_var_buffer";
    (*cpi).mb_weber_stats = alloc_calloc_checked(
        error,
        count,
        c"Failed to allocate cpi->mb_weber_stats at %s:%d",
        c"Failed to allocate cpi->mb_weber_stats",
        78,
        func,
    );
    if (*cpi).oxcf.enable_rate_guide_deltaq != 0 {
        (*cpi).prep_rate_estimates = alloc_calloc_checked(
            error,
            count,
            c"Failed to allocate cpi->prep_rate_estimates at %s:%d",
            c"Failed to allocate cpi->prep_rate_estimates",
            84,
            func,
        );
        (*cpi).ext_rate_distribution = alloc_calloc_checked(
            error,
            count,
            c"Failed to allocate cpi->ext_rate_distribution at %s:%d",
            c"Failed to allocate cpi->ext_rate_distribution",
            89,
            func,
        );
    }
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
    let cm = &raw mut (*cpi).common;
    let source = (&raw const (*cpi).source).read();
    let buffer = (&raw const (*source).c2rust_unnamed_4.c2rust_unnamed.y_buffer).read();
    let buf_stride = (&raw const (*source).c2rust_unnamed_3.c2rust_unnamed.y_stride).read();

    let mut mbmi: MB_MODE_INFO = core::mem::zeroed();
    let mut mbmi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
    (*xd).mi = &raw mut mbmi_ptr;

    let bsize = (&raw const (*cpi).weber_bsize).read();
    let tx_size = max_txsize_lookup[bsize as usize];
    let block_size = tx_size_wide[tx_size as usize];
    let coeff_count = block_size * block_size;
    let mb_step = mi_size_wide[bsize as usize] as i32;
    let mi_width = mi_size_wide[bsize as usize] as i32;
    let mi_height = mi_size_high[bsize as usize] as i32;
    let bd_info = get_bit_depth_info(xd);
    let ppi = (&raw const (*cpi).ppi).read();
    let intra_row_mt_sync = &raw mut (*ppi).intra_row_mt_sync;
    let mi_rows = (&raw const (*cm).mi_params.mi_rows).read();
    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let frame_mi_cols = (&raw const (*cpi).frame_info.mi_cols).read();
    let seq = (&raw const (*cm).seq_params).read();
    let sb_size = (&raw const (*seq).sb_size).read();
    let enable_intra_edge_filter = (&raw const (*seq).enable_intra_edge_filter).read() as i32;
    let do_border_pad = (&raw const (*cpi).do_border_pad).read();
    let enable_rate_guide_deltaq = (&raw const (*cpi).oxcf.enable_rate_guide_deltaq).read();
    let auto_intra_tools_off = (&raw const (*cpi).oxcf.intra_mode_cfg.auto_intra_tools_off).read();
    let sync_read = (&raw const (*cpi).mt_info.intra_mt.intra_sync_read_ptr)
        .read()
        .expect("non-null function pointer");
    let sync_write = (&raw const (*cpi).mt_info.intra_mt.intra_sync_write_ptr)
        .read()
        .expect("non-null function pointer");
    let num_ai_workers = (&raw const (*cpi).mt_info.num_mod_workers[MOD_AI as usize])
        .read()
        .min((&raw const (*cpi).mt_info.num_workers).read());
    let row_mt_mutex = (&raw const (*cpi).mt_info.enc_row_mt.mutex_).read();
    let mt_thread_id = mi_row / mb_step;
    let mt_unit_step = mi_size_wide[BLOCK_64X64 as usize] as i32;
    let mt_unit_cols = (mi_cols + (mt_unit_step >> 1)) / mt_unit_step;
    let mut mt_unit_col = 0i32;

    let is_high_bitdepth = is_cur_buf_hbd(xd) != 0;
    let dst_buffer_stride = MB_WIENER_PRED_BUF_STRIDE;
    let dst_buffer: *mut u8 = if is_high_bitdepth {
        ((pred_buffer as *mut u16) as usize >> 1) as *mut u8
    } else {
        pred_buffer
    };

    let scan_order: *const SCAN_ORDER = &*(*(&raw const av1_scan_orders)
        .cast::<[SCAN_ORDER; 16]>()
        .offset(tx_size as isize))
    .as_ptr()
    .offset(DCT_DCT as isize);
    let pix_num = 1 << num_pels_log2_lookup[txsize_to_bsize[tx_size as usize] as usize] as i32;
    let num_planes = av1_num_planes(cm);
    let weber_base = (&raw const (*cpi).mb_weber_stats).read();
    let prep_rate_base = (&raw const (*cpi).prep_rate_estimates).read();

    let mut mi_col = 0i32;
    while mi_col < mi_cols {
        if mi_col % mt_unit_step == 0 {
            sync_read(intra_row_mt_sync, mt_thread_id, mt_unit_col);
            if num_ai_workers > 1 {
                crate::platform::sync_op(crate::platform::SyncOp::MutexLock(row_mt_mutex));
                let exit = (&raw const (*cpi).mt_info.enc_row_mt.mb_wiener_mt_exit).read();
                crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(row_mt_mutex));
                if exit {
                    break;
                }
            }
        }

        let mut best_mode = DC_PRED as PREDICTION_MODE;
        let mut best_intra_cost = i32::MAX;
        set_mode_info_offsets(
            &raw mut (*cm).mi_params,
            &raw mut (*cpi).mbmi_ext_info,
            x,
            xd,
            mi_row,
            mi_col,
        );
        set_mi_row_col(
            xd,
            &raw mut (*xd).tile,
            mi_row,
            mi_height,
            mi_col,
            mi_width,
            (mi_row + mi_height).min(mi_rows),
            (mi_col + mi_width).min(mi_cols),
        );
        set_plane_n4(xd, mi_width, mi_height, num_planes);
        (**(*xd).mi).bsize = bsize;
        (**(*xd).mi).motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
        if (*xd).up_available {
            (*xd).above_mbmi = core::ptr::null_mut();
        }
        if (*xd).left_available {
            (*xd).left_mbmi = core::ptr::null_mut();
        }

        let mb_buffer =
            buffer.wrapping_offset((mi_row * MI_SIZE * buf_stride + mi_col * MI_SIZE) as isize);
        let mut mode = INTRA_MODE_START as PREDICTION_MODE;
        while (mode as i32) < INTRA_MODE_END as i32 {
            av1_predict_intra_block(
                xd,
                sb_size,
                enable_intra_edge_filter,
                block_size,
                block_size,
                tx_size,
                mode,
                0,
                0,
                FILTER_INTRA_MODES as FILTER_INTRA_MODE,
                mb_buffer,
                buf_stride,
                dst_buffer,
                dst_buffer_stride,
                0,
                0,
                0,
            );
            av1_subtract_block(
                x,
                block_size,
                block_size,
                src_diff,
                block_size as isize,
                mb_buffer,
                buf_stride as isize,
                dst_buffer,
                dst_buffer_stride as isize,
                PLANE_TYPE_Y as i32,
                bsize,
                0,
                0,
                DCT_DCT as TX_TYPE,
                do_border_pad,
            );
            av1_quick_txfm(0, tx_size, bd_info, src_diff, block_size, coeff);
            let intra_cost = aom_satd_c(coeff, coeff_count);
            if intra_cost < best_intra_cost {
                best_intra_cost = intra_cost;
                best_mode = mode;
            }
            mode = mode.wrapping_add(1);
        }

        av1_predict_intra_block(
            xd,
            sb_size,
            enable_intra_edge_filter,
            block_size,
            block_size,
            tx_size,
            best_mode,
            0,
            0,
            FILTER_INTRA_MODES as FILTER_INTRA_MODE,
            mb_buffer,
            buf_stride,
            dst_buffer,
            dst_buffer_stride,
            0,
            0,
            0,
        );
        av1_subtract_block(
            x,
            block_size,
            block_size,
            src_diff,
            block_size as isize,
            mb_buffer,
            buf_stride as isize,
            dst_buffer,
            dst_buffer_stride as isize,
            PLANE_TYPE_Y as i32,
            bsize,
            0,
            0,
            DCT_DCT as TX_TYPE,
            do_border_pad,
        );
        av1_quick_txfm(0, tx_size, bd_info, src_diff, block_size, coeff);

        let p: *const MACROBLOCK_PLANE = &raw const (*x).plane[0];
        let mut eob: u16 = 0;
        let mut quant_param: QUANT_PARAM = core::mem::zeroed();
        av1_setup_quant(
            tx_size,
            0,
            AV1_XFORM_QUANT_FP as i32,
            0,
            &raw mut quant_param,
        );
        if is_high_bitdepth {
            av1_highbd_quantize_fp_facade(
                coeff,
                pix_num as isize,
                p,
                qcoeff,
                dqcoeff,
                &raw mut eob,
                scan_order,
                &raw mut quant_param,
            );
        } else {
            av1_quantize_fp_facade(
                coeff,
                pix_num as isize,
                p,
                qcoeff,
                dqcoeff,
                &raw mut eob,
                scan_order,
                &raw mut quant_param,
            );
        }

        let grid_offset = (mi_row / mb_step * frame_mi_cols + mi_col / mb_step) as isize;
        if enable_rate_guide_deltaq != 0 {
            let qcoeff_slice = core::slice::from_raw_parts(qcoeff, pix_num as usize);
            let scan_slice = core::slice::from_raw_parts((*scan_order).scan, pix_num as usize);
            let rate_cost = safe::estimate_rate(qcoeff_slice, scan_slice, eob as i32, tx_size);
            prep_rate_base.offset(grid_offset).write(rate_cost);
        }

        av1_inverse_transform_block(
            xd,
            dqcoeff,
            0,
            DCT_DCT as TX_TYPE,
            tx_size,
            dst_buffer,
            dst_buffer_stride,
            eob as i32,
            0,
        );

        let mut acc = safe::WeberBlockAccum::new();
        let bs_u = block_size as usize;
        if is_high_bitdepth {
            let src16 = CONVERT_TO_SHORTPTR(mb_buffer) as *const u16;
            let rec16 = CONVERT_TO_SHORTPTR(dst_buffer) as *const u16;
            for r in 0..bs_u {
                let s_row = core::slice::from_raw_parts(
                    src16.offset(r as isize * buf_stride as isize),
                    bs_u,
                );
                let r_row = core::slice::from_raw_parts(
                    rec16.offset(r as isize * dst_buffer_stride as isize),
                    bs_u,
                );
                acc.accumulate_row(s_row, r_row);
            }
        } else {
            for r in 0..bs_u {
                let s_row = core::slice::from_raw_parts(
                    mb_buffer.offset(r as isize * buf_stride as isize),
                    bs_u,
                );
                let r_row = core::slice::from_raw_parts(
                    dst_buffer.offset(r as isize * dst_buffer_stride as isize),
                    bs_u,
                );
                acc.accumulate_row(s_row, r_row);
            }
        }

        if auto_intra_tools_off {
            *sum_rec_distortion += acc.distortion as f64;
            let mut est_block_rate = 0i32;
            let mut est_block_dist = 0i64;
            model_rd_sse_fn[MODELRD_LEGACY as usize].expect("non-null function pointer")(
                cpi,
                x,
                bsize,
                0,
                acc.distortion,
                pix_num,
                &raw mut est_block_rate,
                &raw mut est_block_dist,
            );
            *sum_est_rate += est_block_rate as f64;
        }

        let qcoeff_mut = core::slice::from_raw_parts_mut(qcoeff, coeff_count as usize);
        let ws = &mut *weber_base.offset(grid_offset);
        acc.write_into(ws, pix_num as i64, best_intra_cost as i64, qcoeff_mut);

        if (mi_col + mb_step) % mt_unit_step == 0 || mi_col + mb_step >= mi_cols {
            sync_write(intra_row_mt_sync, mt_thread_id, mt_unit_col, mt_unit_cols);
            mt_unit_col += 1;
        }
        mi_col += mb_step;
    }
    (*xd).mi = core::ptr::null_mut();
}

// SAFETY: caller guarantees `cpi` is exclusively accessible and
// `sum_rec_distortion` / `sum_est_rate` are valid for reads and writes.
unsafe fn calc_mb_wiener_var(
    cpi: *mut AV1_COMP,
    sum_rec_distortion: *mut f64,
    sum_est_rate: *mut f64,
) {
    let x = &raw mut (*cpi).td.mb;
    let xd = &raw mut (*x).e_mbd;
    let bsize = (*cpi).weber_bsize;
    let mb_step = mi_size_wide[bsize as usize] as i32;
    let mut src_diff = crate::platform::Aligned32([0i16; 1024]);
    let mut coeff = crate::platform::Aligned32([0 as tran_low_t; 1024]);
    let mut qcoeff = crate::platform::Aligned32([0 as tran_low_t; 1024]);
    let mut dqcoeff = crate::platform::Aligned32([0 as tran_low_t; 1024]);
    let mut mi_row = 0i32;
    while mi_row < (*cpi).frame_info.mi_rows {
        av1_calc_mb_wiener_var_row(
            cpi,
            x,
            xd,
            mi_row,
            src_diff.0.as_mut_ptr(),
            coeff.0.as_mut_ptr(),
            qcoeff.0.as_mut_ptr(),
            dqcoeff.0.as_mut_ptr(),
            sum_rec_distortion,
            sum_est_rate,
            (*cpi).td.wiener_tmp_pred_buf,
        );
        mi_row += mb_step;
    }
}

// SAFETY: caller guarantees `cpi` is exclusively accessible during single-threaded
// frame setup, with `rate_distribution_info` pointing to a NUL-terminated path
// and `prep_rate_estimates`/`ext_rate_distribution` covering `mi_rows * mi_cols`.
unsafe fn ext_rate_guided_quantization(cpi: *mut AV1_COMP) {
    let filename = (*cpi).oxcf.rate_distribution_info;
    let contents = if filename.is_null() {
        None
    } else {
        CStr::from_ptr(filename)
            .to_str()
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
    };
    let Some(contents) = contents else {
        c_assert!(
            false,
            c"pfile != NULL",
            c"upstream/aom/av1/encoder/allintra_vis.c",
            553,
            c"ext_rate_guided_quantization"
        );
        return;
    };
    let mi_rows = (*cpi).frame_info.mi_rows;
    let mi_cols = (*cpi).frame_info.mi_cols;
    let len = (mi_rows * mi_cols) as usize;
    let prep = core::slice::from_raw_parts((*cpi).prep_rate_estimates, len);
    let ext = core::slice::from_raw_parts_mut((*cpi).ext_rate_distribution, len);
    let Some(scale) = safe::parse_ext_rate_distribution(
        &contents,
        mi_rows,
        mi_cols,
        (*cpi).weber_bsize,
        prep,
        ext,
    ) else {
        c_assert!(
            false,
            c"fields_converted == 1",
            c"upstream/aom/av1/encoder/allintra_vis.c",
            563,
            c"ext_rate_guided_quantization"
        );
        return;
    };
    (*cpi).ext_rate_scale = scale;
}

// SAFETY: caller guarantees `cpi` points to an exclusively accessible `AV1_COMP`
// during single-threaded frame setup with `(*(*cpi).common.error).setjmp != 0`.
pub unsafe extern "C-unwind" fn av1_set_mb_wiener_variance(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let seq_params = (*cm).seq_params;
    if aom_realloc_frame_buffer(
        &raw mut (*(*cm).cur_frame).buf,
        (*cm).width,
        (*cm).height,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        (*seq_params).use_highbitdepth as i32,
        (*cpi).oxcf.border_in_pixels,
        (*cm).features.byte_alignment,
        core::ptr::null_mut(),
        None,
        core::ptr::null_mut(),
        (*cpi).alloc_pyramid,
        0,
    ) != 0
    {
        aom_internal_error(
            (*cm).error,
            AOM_CODEC_MEM_ERROR,
            c"Failed to allocate frame buffer".as_ptr(),
        );
    }
    av1_alloc_mb_wiener_var_pred_buf(cm, &raw mut (*cpi).td);
    (*cpi).norm_wiener_variance = 0;

    let x = &raw mut (*cpi).td.mb;
    let xd = &raw mut (*x).e_mbd;
    let mut mbmi: MB_MODE_INFO = core::mem::zeroed();
    let mut mbmi_ptr: *mut MB_MODE_INFO = &raw mut mbmi;
    (*xd).mi = &raw mut mbmi_ptr;
    (*cm).quant_params.base_qindex = (*cpi).oxcf.rc_cfg.cq_level;
    av1_frame_init_quantizer(cpi);

    let mut sum_rec_distortion = 0.0f64;
    let mut sum_est_rate = 0.0f64;
    let mt_info = &raw mut (*cpi).mt_info;
    let num_workers = (*mt_info).num_mod_workers[MOD_AI as usize].min((*mt_info).num_workers);
    let intra_mt = &raw mut (*mt_info).intra_mt;
    (*intra_mt).intra_sync_read_ptr = Some(av1_row_mt_sync_read_dummy);
    (*intra_mt).intra_sync_write_ptr = Some(av1_row_mt_sync_write_dummy);
    if num_workers > 1 && !(*cpi).oxcf.intra_mode_cfg.auto_intra_tools_off {
        (*intra_mt).intra_sync_read_ptr = Some(av1_row_mt_sync_read);
        (*intra_mt).intra_sync_write_ptr = Some(av1_row_mt_sync_write);
        av1_calc_mb_wiener_var_mt(
            cpi,
            num_workers,
            &raw mut sum_rec_distortion,
            &raw mut sum_est_rate,
        );
    } else {
        calc_mb_wiener_var(cpi, &raw mut sum_rec_distortion, &raw mut sum_est_rate);
    }

    if (*cpi).oxcf.intra_mode_cfg.auto_intra_tools_off
        && safe::should_turn_off_intra_tools(
            (*cm).quant_params.base_qindex,
            (*cm).width,
            (*cm).height,
            sum_rec_distortion,
            sum_est_rate,
        )
    {
        (*cpi).oxcf.intra_mode_cfg.enable_smooth_intra = false;
        (*cpi).oxcf.intra_mode_cfg.enable_paeth_intra = false;
        (*cpi).oxcf.intra_mode_cfg.enable_cfl_intra = false;
        (*cpi).oxcf.intra_mode_cfg.enable_diagonal_intra = false;
    }

    if (*cpi).oxcf.enable_rate_guide_deltaq != 0 {
        ext_rate_guided_quantization(cpi);
    }

    let norm_block_size = (*(*cm).seq_params).sb_size;
    let grid = weber_grid(cpi);
    let initial_norm = safe::estimate_wiener_var_norm(&grid, norm_block_size);
    let refined_norm = safe::refine_wiener_var_norm(&grid, norm_block_size, initial_norm);
    (*cpi).norm_wiener_variance = refined_norm;

    (*xd).mi = core::ptr::null_mut();
    aom_free_frame_buffer(&raw mut (*(*cm).cur_frame).buf);
    av1_dealloc_mb_wiener_var_pred_buf(&raw mut (*cpi).td);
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
    let cm = &raw const (*cpi).common;
    let base_qindex = (&raw const (*cm).quant_params.base_qindex).read();
    let bit_depth = (&raw const (*(*cm).seq_params).bit_depth).read();
    let delta_q_res = (&raw const (*cm).delta_q_info.delta_q_res).read();
    let grid = weber_grid(cpi);

    if (&raw const (*cpi).oxcf.enable_rate_guide_deltaq).read() != 0 {
        let len = grid.stats.len();
        let ext =
            core::slice::from_raw_parts((&raw const (*cpi).ext_rate_distribution).read(), len);
        let prep = core::slice::from_raw_parts((&raw const (*cpi).prep_rate_estimates).read(), len);
        let ext_scale = (&raw const (*cpi).ext_rate_scale).read();
        let scale = safe::rate_guided_scale(&grid, ext, prep, ext_scale, bsize, mi_row, mi_col);
        let offset = av1_get_deltaq_offset(bit_depth, base_qindex, scale);
        return safe::clamp_sbq_from_offset(base_qindex, offset, delta_q_res, 10);
    }

    let norm_var = (&raw const (*cpi).norm_wiener_variance).read();
    let beta = safe::perceptual_ai_beta(&grid, norm_var, bsize, mi_row, mi_col);
    let offset = av1_get_deltaq_offset(bit_depth, base_qindex, beta);
    safe::clamp_sbq_from_offset(base_qindex, offset, delta_q_res, 20)
}

// SAFETY: caller guarantees `cpi` points to an exclusively accessible `AV1_COMP`
// during frame setup with `(*(*cpi).common.error).setjmp != 0`.
pub unsafe extern "C-unwind" fn av1_init_mb_ur_var_buffer(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    if !(*cpi).mb_delta_q.is_null() {
        return;
    }
    let count = ((*cpi).frame_info.mb_rows * (*cpi).frame_info.mb_cols) as usize;
    (*cpi).mb_delta_q = alloc_calloc_checked(
        (*cm).error,
        count,
        c"Failed to allocate cpi->mb_delta_q at %s:%d",
        c"Failed to allocate cpi->mb_delta_q",
        782,
        c"av1_init_mb_ur_var_buffer",
    );
}

// SAFETY: caller guarantees `cpi` points to an exclusively accessible `AV1_COMP`
// during single-threaded frame setup with `mb_delta_q` allocated and
// `(*(*cpi).common.error).setjmp != 0`.
pub unsafe extern "C-unwind" fn av1_set_mb_ur_variance(cpi: *mut AV1_COMP) {
    let cm = &raw const (*cpi).common;
    let mi_rows = (*cm).mi_params.mi_rows;
    let mi_cols = (*cm).mi_params.mi_cols;
    let xd = &raw const (*cpi).td.mb.e_mbd;
    let source = (*cpi).source;
    let y_buffer = (*source).c2rust_unnamed_4.c2rust_unnamed.y_buffer;
    let y_stride = (*source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let block_size = (*(*cm).seq_params).sb_size as usize;
    let num_mi_w = mi_size_wide[block_size] as i32;
    let num_mi_h = mi_size_high[block_size] as i32;
    let num_cols = (mi_cols + num_mi_w - 1) / num_mi_w;
    let num_rows = (mi_rows + num_mi_h - 1) / num_mi_h;
    let total = (num_rows * num_cols) as usize;
    let error = (*cm).error;
    let func = c"av1_set_mb_ur_variance";

    let mb_delta_q0: *mut i32 = alloc_calloc_checked(
        error,
        total,
        c"Failed to allocate mb_delta_q[0] at %s:%d",
        c"Failed to allocate mb_delta_q[0]",
        956,
        func,
    );
    c_assert!(
        (*error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/allintra_vis.c",
        958,
        func
    );
    let mb_delta_q1 = aom_calloc(total, core::mem::size_of::<i32>()) as *mut i32;
    if mb_delta_q1.is_null() {
        aom_free(mb_delta_q0.cast::<core::ffi::c_void>());
        if cfg!(debug_assertions) {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate mb_delta_q[1] at %s:%d".as_ptr(),
                c"upstream/aom/av1/encoder/allintra_vis.c".as_ptr(),
                958,
            );
        } else {
            aom_internal_error(
                error,
                AOM_CODEC_MEM_ERROR,
                c"Failed to allocate mb_delta_q[1]".as_ptr(),
            );
        }
    }

    let q0_slice = core::slice::from_raw_parts_mut(mb_delta_q0, total);
    let q1_slice = core::slice::from_raw_parts_mut(mb_delta_q1, total);
    let mut delta_q_avg = [0i32; 2];

    for row in 0..num_rows {
        for col in 0..num_cols {
            let mut var = 0.0f64;
            let mut num_of_var = 0.0f64;
            let mut mi_row = row * num_mi_h;
            while mi_row < mi_rows && mi_row < (row + 1) * num_mi_h {
                let mut mi_col = col * num_mi_w;
                while mi_col < mi_cols && mi_col < (col + 1) * num_mi_w {
                    let row_offset_y = mi_row << 2;
                    let col_offset_y = mi_col << 2;
                    let mut buf = buf_2d {
                        buf: y_buffer
                            .wrapping_offset((row_offset_y * y_stride + col_offset_y) as isize),
                        buf0: core::ptr::null_mut(),
                        width: 0,
                        height: 0,
                        stride: y_stride,
                    };
                    let block_variance = av1_get_perpixel_variance_facade(
                        cpi,
                        xd,
                        &raw mut buf,
                        BLOCK_8X8,
                        AOM_PLANE_Y,
                    )
                    .max(1);
                    var += (block_variance as f64).ln();
                    num_of_var += 1.0f64;
                    mi_col += 2;
                }
                mi_row += 2;
            }
            var = (var / num_of_var).exp();
            let (d0, d1) = safe::ur_model_delta_q(var);
            let index = (row * num_cols + col) as usize;
            q0_slice[index] = d0;
            q1_slice[index] = d1;
            delta_q_avg[0] += d0;
            delta_q_avg[1] += d1;
        }
    }

    let out = core::slice::from_raw_parts_mut((*cpi).mb_delta_q, total);
    safe::finalize_ur_delta_q_map(
        q0_slice,
        q1_slice,
        delta_q_avg,
        (*cpi).oxcf.rc_cfg.cq_level,
        (*cpi).oxcf.q_cfg.deltaq_strength,
        out,
    );

    aom_free(mb_delta_q0.cast::<core::ffi::c_void>());
    aom_free(mb_delta_q1.cast::<core::ffi::c_void>());
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` whose
// `mb_delta_q` buffer covers the superblock grid and is read-only during tile encoding.
pub unsafe extern "C-unwind" fn av1_get_sbq_user_rating_based(
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_col: i32,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let base_qindex = (&raw const (*cm).quant_params.base_qindex).read();
    if base_qindex == MINQ || base_qindex == MAXQ {
        return base_qindex;
    }
    let bsize = (&raw const (*(*cm).seq_params).sb_size).read();
    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let index = safe::sbq_user_rating_index(bsize, mi_cols, mi_row, mi_col);
    let delta_q = (&raw const (*cpi).mb_delta_q).read().add(index).read();
    safe::sbq_user_rating_based(base_qindex, delta_q)
}

// SAFETY: caller guarantees `cpi` and `x` point to valid structures with
// `sb_size == BLOCK_64X64`, `fn_ptr[BLOCK_8X8].vf` initialized, and
// `(*x).plane[0].src.buf` covering a 64x64 superblock at `src.stride`.
pub unsafe extern "C-unwind" fn av1_get_sbq_variance_boost(
    cpi: *const AV1_COMP,
    x: *const MACROBLOCK,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let base_qindex = (&raw const (*cm).quant_params.base_qindex).read();
    let seq = (&raw const (*cm).seq_params).read();
    let bit_depth = (&raw const (*seq).bit_depth).read();
    c_assert!(
        (&raw const (*seq).sb_size).read() as i32 == BLOCK_64X64 as i32,
        c"cm->seq_params->sb_size == BLOCK_64X64",
        c"upstream/aom/av1/encoder/allintra_vis.c",
        1081,
        c"av1_get_sbq_variance_boost"
    );
    let variance = av1_get_variance_boost_block_variance(cpi, x);
    let deltaq_strength = (&raw const (*cpi).oxcf.q_cfg.deltaq_strength).read();
    let qstep_ratio = safe::variance_boost_qstep_ratio(variance, deltaq_strength);
    let base_q = av1_convert_qindex_to_q(base_qindex, bit_depth);
    let target_q = base_q / qstep_ratio;
    let target_qindex = av1_convert_q_to_qindex(target_q, bit_depth);
    safe::variance_boost_sb_qindex(base_qindex, target_qindex)
}

#[cfg(test)]
mod tests {
    use super::safe;
    use crate::av1::encoder::types::WeberStats;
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
}
