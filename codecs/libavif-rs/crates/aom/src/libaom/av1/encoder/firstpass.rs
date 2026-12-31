/*
 * Copyright (c) 2016, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/firstpass.c.

use ::core::ffi::c_void;
use ::core::ptr;

use crate::aom_dsp::aom_dsp_rtcd::aom_highbd_10_mse16x16;
#[cfg(target_arch = "aarch64")]
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_highbd_10_mse16x8, aom_highbd_10_mse8x16, aom_highbd_10_mse8x8, aom_highbd_12_mse16x16,
    aom_highbd_12_mse16x8, aom_highbd_12_mse8x16, aom_highbd_12_mse8x8, aom_highbd_8_mse16x16,
    aom_highbd_8_mse16x8, aom_highbd_8_mse8x16, aom_highbd_8_mse8x8,
};
#[cfg(target_arch = "x86_64")]
use crate::aom_dsp::variance::{
    aom_highbd_10_mse16x8_c, aom_highbd_10_mse8x16_c, aom_highbd_10_mse8x8_c,
    aom_highbd_12_mse16x16_c, aom_highbd_12_mse16x8_c, aom_highbd_12_mse8x16_c,
    aom_highbd_12_mse8x8_c, aom_highbd_8_mse16x16_c, aom_highbd_8_mse16x8_c,
    aom_highbd_8_mse8x16_c, aom_highbd_8_mse8x8_c,
};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR as sp16;
use crate::aom_scale::generic::yv12extend::aom_extend_frame_borders_c;
use crate::av1::common::entropy::av1_default_coef_probs;
use crate::av1::common::entropymode::av1_init_mode_probs;
use crate::av1::common::entropymv::av1_init_mv_probs;
use crate::av1::common::mv::{kZeroFullMv, kZeroMv};
use crate::av1::common::reconintra::av1_predict_intra_block as pred_in;
use crate::av1::encoder::encodemb::av1_subtract_txb;
use crate::av1::encoder::encoder::av1_ref_frame_flag_list;
use crate::av1::encoder::mcomp::search_method_lookup;
use crate::av1::encoder::ratectrl::av1_find_qindex;
use crate::av1::encoder::types::*;
use crate::types::*;

#[derive(Copy, Clone)]
#[repr(C)]
pub struct intra_pred_block_pass1_args {
    pub seq_params: *const SequenceHeader,
    pub x: *mut MACROBLOCK,
    pub do_border_pad: bool,
}

pub const FIRST_PASS_Q: f64 = 10.0;
pub const INTRA_MODE_PENALTY: i32 = 1024;
pub const NEW_MV_MODE_PENALTY: i32 = 32;
pub const DARK_THRESH: i32 = 64;
pub const NCOUNT_INTRA_THRESH: i32 = 8192;
pub const NCOUNT_INTRA_FACTOR: i32 = 3;
pub const INVALID_FP_STATS_TO_PREDICT_FLAT_GOP: i32 = -1;
pub const UL_INTRA_THRESH: i32 = 50;
pub const INVALID_ROW: i32 = -1;

#[forbid(unsafe_code)]
mod core {
    use crate::av1::common::common_data::{
        block_size_high, block_size_wide, mi_size_high, mi_size_high_log2, mi_size_wide,
        mi_size_wide_log2, subsize_lookup,
    };
    use crate::av1::common::mv::core::get_mv_from_fullmv;
    use crate::av1::common::mv::{kZeroFullMv, kZeroMv};
    use crate::av1::encoder::encoder_utils::size_in_mi;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    use super::{
        av1_ref_frame_flag_list, DARK_THRESH, INTRA_MODE_PENALTY,
        INVALID_FP_STATS_TO_PREDICT_FLAT_GOP, INVALID_ROW, NCOUNT_INTRA_FACTOR,
        NCOUNT_INTRA_THRESH, UL_INTRA_THRESH,
    };

    #[inline]
    pub(super) fn is_zero_mv(mv: MV) -> bool {
        mv.row == 0 && mv.col == 0
    }

    #[inline]
    pub(super) fn is_equal_mv(a: MV, b: MV) -> bool {
        a.row == b.row && a.col == b.col
    }

    #[inline]
    pub(super) fn get_fp_block_size(is_screen_content_type: i32) -> BLOCK_SIZE {
        if is_screen_content_type != 0 {
            BLOCK_8X8
        } else {
            BLOCK_16X16
        }
    }

    #[inline]
    pub(super) fn zero_firstpass_stats() -> FIRSTPASS_STATS {
        FIRSTPASS_STATS {
            frame: 0.0,
            weight: 0.0,
            intra_error: 0.0,
            frame_avg_wavelet_energy: 0.0,
            coded_error: 0.0,
            sr_coded_error: 0.0,
            lt_coded_error: 0.0,
            pcnt_inter: 0.0,
            pcnt_motion: 0.0,
            pcnt_second_ref: 0.0,
            pcnt_neutral: 0.0,
            intra_skip_pct: 0.0,
            inactive_zone_rows: 0.0,
            inactive_zone_cols: 0.0,
            MVr: 0.0,
            mvr_abs: 0.0,
            MVc: 0.0,
            mvc_abs: 0.0,
            MVrv: 0.0,
            MVcv: 0.0,
            mv_in_out_count: 0.0,
            new_mv_count: 0.0,
            duration: 1.0,
            count: 0.0,
            raw_error_stdev: 0.0,
            is_flash: 0,
            noise_var: 0.0,
            cor_coeff: 1.0,
            log_intra_error: 0.0,
            log_coded_error: 0.0,
        }
    }

    #[inline]
    pub(super) fn all_zero_firstpass_stats() -> FIRSTPASS_STATS {
        FIRSTPASS_STATS {
            frame: 0.0,
            weight: 0.0,
            intra_error: 0.0,
            frame_avg_wavelet_energy: 0.0,
            coded_error: 0.0,
            sr_coded_error: 0.0,
            lt_coded_error: 0.0,
            pcnt_inter: 0.0,
            pcnt_motion: 0.0,
            pcnt_second_ref: 0.0,
            pcnt_neutral: 0.0,
            intra_skip_pct: 0.0,
            inactive_zone_rows: 0.0,
            inactive_zone_cols: 0.0,
            MVr: 0.0,
            mvr_abs: 0.0,
            MVc: 0.0,
            mvc_abs: 0.0,
            MVrv: 0.0,
            MVcv: 0.0,
            mv_in_out_count: 0.0,
            new_mv_count: 0.0,
            duration: 0.0,
            count: 0.0,
            raw_error_stdev: 0.0,
            is_flash: 0,
            noise_var: 0.0,
            cor_coeff: 0.0,
            log_intra_error: 0.0,
            log_coded_error: 0.0,
        }
    }

    #[inline]
    pub(super) fn accumulate_stats(section: &mut FIRSTPASS_STATS, frame: &FIRSTPASS_STATS) {
        section.frame += frame.frame;
        section.weight += frame.weight;
        section.intra_error += frame.intra_error;
        section.log_intra_error += frame.intra_error.ln_1p();
        section.log_coded_error += frame.coded_error.ln_1p();
        section.frame_avg_wavelet_energy += frame.frame_avg_wavelet_energy;
        section.coded_error += frame.coded_error;
        section.sr_coded_error += frame.sr_coded_error;
        section.lt_coded_error += frame.lt_coded_error;
        section.pcnt_inter += frame.pcnt_inter;
        section.pcnt_motion += frame.pcnt_motion;
        section.pcnt_second_ref += frame.pcnt_second_ref;
        section.pcnt_neutral += frame.pcnt_neutral;
        section.intra_skip_pct += frame.intra_skip_pct;
        section.inactive_zone_rows += frame.inactive_zone_rows;
        section.inactive_zone_cols += frame.inactive_zone_cols;
        section.MVr += frame.MVr;
        section.mvr_abs += frame.mvr_abs;
        section.MVc += frame.MVc;
        section.mvc_abs += frame.mvc_abs;
        section.MVrv += frame.MVrv;
        section.MVcv += frame.MVcv;
        section.mv_in_out_count += frame.mv_in_out_count;
        section.new_mv_count += frame.new_mv_count;
        section.count += frame.count;
        section.duration += frame.duration;
    }

    #[inline]
    pub(super) fn get_unit_rows(fp_block_size: BLOCK_SIZE, mb_rows: i32) -> i32 {
        let height_mi_log2 = i32::from(mi_size_high_log2[fp_block_size as usize]);
        let mb_height_mi_log2 = i32::from(mi_size_high_log2[BLOCK_16X16 as usize]);
        if height_mi_log2 > mb_height_mi_log2 {
            mb_rows >> (height_mi_log2 - mb_height_mi_log2)
        } else {
            mb_rows << (mb_height_mi_log2 - height_mi_log2)
        }
    }

    #[inline]
    pub(super) fn get_unit_cols(fp_block_size: BLOCK_SIZE, mb_cols: i32) -> i32 {
        let width_mi_log2 = i32::from(mi_size_wide_log2[fp_block_size as usize]);
        let mb_width_mi_log2 = i32::from(mi_size_wide_log2[BLOCK_16X16 as usize]);
        if width_mi_log2 > mb_width_mi_log2 {
            mb_cols >> (width_mi_log2 - mb_width_mi_log2)
        } else {
            mb_cols << (mb_width_mi_log2 - width_mi_log2)
        }
    }

    #[inline]
    pub(super) fn get_num_mbs(fp_block_size: BLOCK_SIZE, num_mbs_16x16: i32) -> i32 {
        let width_mi_log2 = i32::from(mi_size_wide_log2[fp_block_size as usize]);
        let height_mi_log2 = i32::from(mi_size_high_log2[fp_block_size as usize]);
        let mb_width_mi_log2 = i32::from(mi_size_wide_log2[BLOCK_16X16 as usize]);
        let mb_height_mi_log2 = i32::from(mi_size_high_log2[BLOCK_16X16 as usize]);
        debug_assert_eq!(width_mi_log2, height_mi_log2);
        if width_mi_log2 > mb_width_mi_log2 {
            num_mbs_16x16
                >> ((width_mi_log2 - mb_width_mi_log2) + (height_mi_log2 - mb_height_mi_log2))
        } else {
            num_mbs_16x16
                << ((mb_width_mi_log2 - width_mi_log2) + (mb_height_mi_log2 - height_mi_log2))
        }
    }

    #[inline]
    pub(super) fn get_search_range(width: i32, height: i32) -> i32 {
        let mut sr = 0i32;
        let dim = width.min(height).max(1 << 2);
        while (dim << sr) < MAX_FULL_PEL_VAL {
            sr += 1;
        }
        sr
    }

    #[inline]
    pub(super) fn get_bsize(
        mi_rows: i32,
        mi_cols: i32,
        fp_block_size: BLOCK_SIZE,
        unit_row: i32,
        unit_col: i32,
    ) -> BLOCK_SIZE {
        let unit_width = i32::from(mi_size_wide[fp_block_size as usize]);
        let unit_height = i32::from(mi_size_high[fp_block_size as usize]);
        let is_half_width = unit_width * unit_col + unit_width / 2 >= mi_cols;
        let is_half_height = unit_height * unit_row + unit_height / 2 >= mi_rows;
        let max_dim = i32::from(block_size_wide[fp_block_size as usize])
            .max(i32::from(block_size_high[fp_block_size as usize]));
        let square_block_size = match max_dim {
            4 => 0,
            8 => 1,
            16 => 2,
            32 => 3,
            64 => 4,
            128 => 5,
            _ => unreachable!("First pass block size is not supported!"),
        };
        if is_half_width && is_half_height {
            subsize_lookup[PARTITION_SPLIT as usize][square_block_size]
        } else if is_half_width {
            subsize_lookup[PARTITION_VERT as usize][square_block_size]
        } else if is_half_height {
            subsize_lookup[PARTITION_HORZ as usize][square_block_size]
        } else {
            fp_block_size
        }
    }

    #[inline]
    pub(super) fn raw_motion_error_stdev(raw_motion_err_list: &[i32]) -> f64 {
        if raw_motion_err_list.is_empty() {
            return 0.0;
        }
        let mut sum_raw_err = 0i64;
        for &err in raw_motion_err_list {
            sum_raw_err += i64::from(err);
        }
        let count_f = raw_motion_err_list.len() as f64;
        let raw_err_avg = (sum_raw_err as f64) / count_f;
        let mut sum_sq = 0.0f64;
        for &err in raw_motion_err_list {
            let diff = (err as f64) - raw_err_avg;
            sum_sq += diff * diff;
        }
        (sum_sq / count_f).sqrt()
    }

    #[inline]
    pub(super) fn update_intra_block_stats(
        stats: &mut FRAME_STATS,
        unit_row: i32,
        unit_col: i32,
        raw_intra_error: i32,
        raw_level_sample: i32,
        use_highbitdepth: bool,
        bit_depth: aom_bit_depth_t,
    ) -> Result<i32, ()> {
        let mut this_intra_error = raw_intra_error;
        if use_highbitdepth {
            match bit_depth {
                8 => {}
                10 => this_intra_error >>= 4,
                12 => this_intra_error >>= 8,
                _ => return Err(()),
            }
        }
        if this_intra_error < UL_INTRA_THRESH {
            stats.intra_skip_count += 1;
        } else if unit_col > 0 && stats.image_data_start_row == INVALID_ROW {
            stats.image_data_start_row = unit_row;
        }
        let log_intra = (this_intra_error as f64).ln_1p();
        if log_intra < 10.0 {
            stats.intra_factor += 1.0 + (10.0 - log_intra) * 0.05;
        } else {
            stats.intra_factor += 1.0;
        }

        let mut level_sample = raw_level_sample;
        if use_highbitdepth {
            match bit_depth {
                8 => {}
                10 => level_sample >>= 2,
                12 => level_sample >>= 4,
                _ => return Err(()),
            }
        }
        if level_sample < DARK_THRESH && log_intra < 9.0 {
            stats.brightness_factor += 1.0 + 0.01 * ((DARK_THRESH - level_sample) as f64);
        } else {
            stats.brightness_factor += 1.0;
        }
        this_intra_error += INTRA_MODE_PENALTY;
        stats.intra_error += i64::from(this_intra_error);
        Ok(this_intra_error)
    }

    #[inline]
    pub(super) fn accumulate_mv_stats(
        best_mv: MV,
        mv: FULLPEL_MV,
        mb_row: i32,
        mb_col: i32,
        mb_rows: i32,
        mb_cols: i32,
        last_non_zero_mv: &mut MV,
        stats: &mut FRAME_STATS,
    ) {
        if is_zero_mv(best_mv) {
            return;
        }
        stats.mv_count += 1;
        if !is_equal_mv(best_mv, *last_non_zero_mv) {
            stats.new_mv_count += 1;
        }
        *last_non_zero_mv = best_mv;
        if mb_row < mb_rows / 2 {
            if mv.row > 0 {
                stats.sum_in_vectors -= 1;
            } else if mv.row < 0 {
                stats.sum_in_vectors += 1;
            }
        } else if mb_row > mb_rows / 2 {
            if mv.row > 0 {
                stats.sum_in_vectors += 1;
            } else if mv.row < 0 {
                stats.sum_in_vectors -= 1;
            }
        }
        if mb_col < mb_cols / 2 {
            if mv.col > 0 {
                stats.sum_in_vectors -= 1;
            } else if mv.col < 0 {
                stats.sum_in_vectors += 1;
            }
        } else if mb_col > mb_cols / 2 {
            if mv.col > 0 {
                stats.sum_in_vectors += 1;
            } else if mv.col < 0 {
                stats.sum_in_vectors -= 1;
            }
        }
    }

    #[inline]
    pub(super) fn accumulate_inter_motion_stats(
        this_intra_error: i32,
        motion_error: i32,
        best_mv: MV,
        mv: FULLPEL_MV,
        unit_row: i32,
        unit_col: i32,
        unit_rows: i32,
        unit_cols: i32,
        last_non_zero_mv: &mut MV,
        stats: &mut FRAME_STATS,
    ) {
        if (this_intra_error - INTRA_MODE_PENALTY) * 9 <= motion_error * 10
            && this_intra_error < 2 * INTRA_MODE_PENALTY
        {
            stats.neutral_count += 1.0;
        } else if this_intra_error > NCOUNT_INTRA_THRESH
            && this_intra_error < NCOUNT_INTRA_FACTOR * motion_error
        {
            let denom = if (this_intra_error as f64) < 0.0 {
                (this_intra_error as f64) - 0.000001
            } else {
                (this_intra_error as f64) + 0.000001
            };
            stats.neutral_count += (motion_error as f64) / denom;
        }
        let r = i32::from(best_mv.row);
        let c = i32::from(best_mv.col);
        stats.sum_mvr += r;
        stats.sum_mvr_abs += r.abs();
        stats.sum_mvc += c;
        stats.sum_mvc_abs += c.abs();
        stats.sum_mvrs += i64::from(r * r);
        stats.sum_mvcs += i64::from(c * c);
        stats.inter_count += 1;
        accumulate_mv_stats(
            best_mv,
            mv,
            unit_row,
            unit_col,
            unit_rows,
            unit_cols,
            last_non_zero_mv,
            stats,
        );
    }

    #[inline]
    pub(super) fn build_firstpass_stats(
        stats: &FRAME_STATS,
        raw_err_stdev: f64,
        frame_number: i32,
        ts_duration: i64,
        num_mbs_16x16: i32,
        fp_block_size: BLOCK_SIZE,
        width: i32,
        height: i32,
    ) -> FIRSTPASS_STATS {
        let num_mbs = get_num_mbs(fp_block_size, num_mbs_16x16);
        let min_err = 200.0 * (num_mbs as f64).sqrt();
        let mut fps = all_zero_firstpass_stats();
        fps.weight = stats.intra_factor * stats.brightness_factor;
        fps.frame = frame_number as f64;
        fps.coded_error = ((stats.coded_error >> 8) as f64) + min_err;
        fps.sr_coded_error = ((stats.sr_coded_error >> 8) as f64) + min_err;
        fps.lt_coded_error = ((stats.lt_coded_error >> 8) as f64) + min_err;
        fps.intra_error = ((stats.intra_error >> 8) as f64) + min_err;
        fps.frame_avg_wavelet_energy = stats.frame_avg_wavelet_energy as f64;
        fps.count = 1.0;
        fps.pcnt_inter = (stats.inter_count as f64) / (num_mbs as f64);
        fps.pcnt_second_ref = (stats.second_ref_count as f64) / (num_mbs as f64);
        fps.pcnt_neutral = stats.neutral_count / (num_mbs as f64);
        fps.intra_skip_pct = (stats.intra_skip_count as f64) / (num_mbs as f64);
        fps.inactive_zone_rows = stats.image_data_start_row as f64;
        fps.inactive_zone_cols = 0.0;
        fps.raw_error_stdev = raw_err_stdev;
        fps.is_flash = 0;
        fps.noise_var = 0.0;
        fps.cor_coeff = 1.0;

        if stats.mv_count > 0 {
            let mv_cnt = stats.mv_count as f64;
            fps.MVr = (stats.sum_mvr as f64) / mv_cnt;
            fps.mvr_abs = (stats.sum_mvr_abs as f64) / mv_cnt;
            fps.MVc = (stats.sum_mvc as f64) / mv_cnt;
            fps.mvc_abs = (stats.sum_mvc_abs as f64) / mv_cnt;
            fps.MVrv = ((stats.sum_mvrs as f64)
                - (stats.sum_mvr as f64) * (stats.sum_mvr as f64) / mv_cnt)
                / mv_cnt;
            fps.MVcv = ((stats.sum_mvcs as f64)
                - (stats.sum_mvc as f64) * (stats.sum_mvc as f64) / mv_cnt)
                / mv_cnt;
            fps.mv_in_out_count = (stats.sum_in_vectors as f64) / ((stats.mv_count * 2) as f64);
            fps.new_mv_count = stats.new_mv_count as f64;
            fps.pcnt_motion = mv_cnt / (num_mbs as f64);
        }
        fps.duration = ts_duration as f64;

        let num_mbs_16_f = num_mbs_16x16 as f64;
        let f_w = width as f64;
        let f_h = height as f64;
        fps.coded_error /= num_mbs_16_f;
        fps.sr_coded_error /= num_mbs_16_f;
        fps.lt_coded_error /= num_mbs_16_f;
        fps.intra_error /= num_mbs_16_f;
        fps.frame_avg_wavelet_energy /= num_mbs_16_f;
        fps.log_coded_error = fps.coded_error.ln_1p();
        fps.log_intra_error = fps.intra_error.ln_1p();
        fps.MVr /= f_h;
        fps.mvr_abs /= f_h;
        fps.MVc /= f_w;
        fps.mvc_abs /= f_w;
        fps.MVrv /= f_h * f_h;
        fps.MVcv /= f_w * f_w;
        fps.new_mv_count /= num_mbs_16_f;
        fps
    }

    pub(super) fn accumulate_frame_stats(mb_stats: &[FRAME_STATS]) -> FRAME_STATS {
        let mut stats = FRAME_STATS {
            intra_error: 0,
            frame_avg_wavelet_energy: 0,
            coded_error: 0,
            sr_coded_error: 0,
            lt_coded_error: 0,
            mv_count: 0,
            inter_count: 0,
            second_ref_count: 0,
            neutral_count: 0.0,
            intra_skip_count: 0,
            image_data_start_row: INVALID_ROW,
            new_mv_count: 0,
            sum_in_vectors: 0,
            sum_mvr: 0,
            sum_mvc: 0,
            sum_mvr_abs: 0,
            sum_mvc_abs: 0,
            sum_mvrs: 0,
            sum_mvcs: 0,
            intra_factor: 0.0,
            brightness_factor: 0.0,
        };
        for mb_stat in mb_stats {
            stats.brightness_factor += mb_stat.brightness_factor;
            stats.coded_error += mb_stat.coded_error;
            stats.frame_avg_wavelet_energy += mb_stat.frame_avg_wavelet_energy;
            if stats.image_data_start_row == INVALID_ROW
                && mb_stat.image_data_start_row != INVALID_ROW
            {
                stats.image_data_start_row = mb_stat.image_data_start_row;
            }
            stats.inter_count += mb_stat.inter_count;
            stats.intra_error += mb_stat.intra_error;
            stats.intra_factor += mb_stat.intra_factor;
            stats.intra_skip_count += mb_stat.intra_skip_count;
            stats.mv_count += mb_stat.mv_count;
            stats.neutral_count += mb_stat.neutral_count;
            stats.new_mv_count += mb_stat.new_mv_count;
            stats.second_ref_count += mb_stat.second_ref_count;
            stats.sr_coded_error += mb_stat.sr_coded_error;
            stats.lt_coded_error += mb_stat.lt_coded_error;
            stats.sum_in_vectors += mb_stat.sum_in_vectors;
            stats.sum_mvc += mb_stat.sum_mvc;
            stats.sum_mvc_abs += mb_stat.sum_mvc_abs;
            stats.sum_mvcs += mb_stat.sum_mvcs;
            stats.sum_mvr += mb_stat.sum_mvr;
            stats.sum_mvr_abs += mb_stat.sum_mvr_abs;
            stats.sum_mvrs += mb_stat.sum_mvrs;
        }
        stats
    }

    #[inline]
    pub(super) fn finalize_frame_stats(
        stats: &mut FRAME_STATS,
        unit_rows: i32,
        unit_cols: i32,
        num_mbs: i32,
    ) {
        if stats.image_data_start_row > unit_rows / 2 || stats.image_data_start_row == INVALID_ROW {
            stats.image_data_start_row = unit_rows / 2;
        }
        if stats.image_data_start_row > 0 {
            stats.intra_skip_count =
                (stats.intra_skip_count - stats.image_data_start_row * unit_cols * 2).max(0);
        }
        stats.intra_factor /= num_mbs as f64;
        stats.brightness_factor /= num_mbs as f64;
    }

    #[inline]
    pub(super) fn should_update_sr_ref(
        sr_update_lag: i32,
        frame_number: u32,
        pcnt_inter: f64,
        intra_error: f64,
        coded_error: f64,
    ) -> bool {
        let denom = if coded_error < 0.0 {
            coded_error - 0.000001
        } else {
            coded_error + 0.000001
        };
        sr_update_lag > 3 || (frame_number > 0 && pcnt_inter > 0.20 && intra_error / denom > 2.0)
    }

    #[inline]
    pub(super) fn get_unit_rows_in_tile(
        mi_row_start: i32,
        mi_row_end: i32,
        fp_block_size: BLOCK_SIZE,
    ) -> i32 {
        let unit_height_log2 = i32::from(mi_size_high_log2[fp_block_size as usize]);
        let mi_rows = mi_row_end - mi_row_start;
        (mi_rows + (1 << unit_height_log2) - 1) >> unit_height_log2
    }

    #[inline]
    pub(super) fn get_unit_cols_in_tile(
        mi_col_start: i32,
        mi_col_end: i32,
        fp_block_size: BLOCK_SIZE,
    ) -> i32 {
        let unit_width_log2 = i32::from(mi_size_wide_log2[fp_block_size as usize]);
        let mi_cols = mi_col_end - mi_col_start;
        (mi_cols + (1 << unit_width_log2) - 1) >> unit_width_log2
    }

    #[inline]
    pub(super) fn firstpass_info_move_cur(
        cur_index: i32,
        future_count: i32,
        past_count: i32,
        buf_size: i32,
    ) -> Option<(i32, i32, i32)> {
        if future_count > 1 && buf_size > 0 && cur_index >= 0 {
            let next = ((i64::from(cur_index) + 1) % i64::from(buf_size)) as i32;
            Some((next, future_count - 1, past_count.checked_add(1)?))
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn firstpass_info_pop_indices(
        start_index: i32,
        stats_count: i32,
        past_count: i32,
        buf_size: i32,
    ) -> Option<(i32, i32, i32)> {
        if stats_count > 0 && past_count > 0 && buf_size > 0 && start_index >= 0 {
            let next = ((i64::from(start_index) + 1) % i64::from(buf_size)) as i32;
            Some((next, stats_count - 1, past_count - 1))
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn firstpass_info_push_index(
        start_index: i32,
        stats_count: i32,
        buf_size: i32,
    ) -> Option<i32> {
        if stats_count >= 0 && start_index >= 0 && buf_size > 0 && stats_count < buf_size {
            Some(((i64::from(start_index) + i64::from(stats_count)) % i64::from(buf_size)) as i32)
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn firstpass_info_peek_index(
        cur_index: i32,
        past_count: i32,
        future_count: i32,
        buf_size: i32,
        offset_from_cur: i32,
    ) -> Option<i32> {
        if buf_size <= 0 {
            return None;
        }
        let off = i64::from(offset_from_cur);
        if off >= -i64::from(past_count) && off < i64::from(future_count) {
            Some(((i64::from(cur_index) + off) % i64::from(buf_size)) as i32)
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn firstpass_info_future_count(future_count: i32, offset_from_cur: i32) -> i32 {
        if offset_from_cur < future_count {
            future_count - offset_from_cur
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn compute_unit_grid(
        mb_rows: i32,
        mb_cols: i32,
        forced_max_w: i32,
        forced_max_h: i32,
        fp_block_size: BLOCK_SIZE,
    ) -> (i32, i32) {
        let max_mb_cols = if forced_max_w != 0 {
            (size_in_mi(forced_max_w) + 2) >> 2
        } else {
            mb_cols
        };
        let max_mb_rows = if forced_max_h != 0 {
            (size_in_mi(forced_max_h) + 2) >> 2
        } else {
            mb_rows
        };
        (
            get_unit_rows(fp_block_size, max_mb_rows),
            get_unit_cols(fp_block_size, max_mb_cols),
        )
    }

    #[inline]
    pub(super) fn assert_search_method_idempotent(ok: bool) {
        c_assert!(
            ok,
            c"search_method_lookup[search_method] == search_method && \"The search_method_lookup table should be idempotent.\"",
            c"upstream/aom/av1/encoder/firstpass.c",
            286,
            c"av1_get_first_pass_search_site_config"
        );
    }

    #[inline]
    pub(super) fn assert_bsize_valid(bsize: BLOCK_SIZE) {
        c_assert!(
            bsize < BLOCK_SIZES_ALL,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/firstpass.c",
            449,
            c"first_pass_predict_intra_block_for_luma_plane"
        );
    }

    #[inline]
    pub(super) fn assert_setjmp_firstpass_data(ok: bool, line: u32) {
        c_assert!(
            ok,
            c"((cm)->error)->setjmp",
            c"upstream/aom/av1/encoder/firstpass.c",
            line,
            c"setup_firstpass_data"
        );
    }

    #[inline]
    pub(super) fn assert_first_pass_source(ok: bool) {
        c_assert!(
            ok,
            c"cpi->source != NULL",
            c"upstream/aom/av1/encoder/firstpass.c",
            1354,
            c"av1_first_pass"
        );
    }

    #[inline]
    pub(super) fn assert_first_pass_frames(this_ok: bool, last_ok: bool) {
        c_assert!(
            this_ok,
            c"this_frame != NULL",
            c"upstream/aom/av1/encoder/firstpass.c",
            1420,
            c"av1_first_pass"
        );
        c_assert!(
            last_ok,
            c"frame_is_intra_only(cm) || (last_frame != NULL)",
            c"upstream/aom/av1/encoder/firstpass.c",
            1421,
            c"av1_first_pass"
        );
    }

    #[inline]
    pub(super) fn assert_info_init(ok: bool) {
        c_assert!(
            ok,
            c"IMPLIES(ext_stats_buf == NULL, ext_stats_buf_size == 0)",
            c"upstream/aom/av1/encoder/firstpass.c",
            1563,
            c"av1_firstpass_info_init"
        );
    }

    #[inline]
    pub(super) fn assert_info_counts(future: i32, past: i32, total: i32) {
        c_assert!(
            future + past == total,
            c"firstpass_info->future_stats_count + firstpass_info->past_stats_count == firstpass_info->stats_count",
            c"upstream/aom/av1/encoder/firstpass.c",
            1601,
            c"av1_firstpass_info_move_cur_index"
        );
    }

    #[inline]
    pub(super) fn assert_fp_stats_non_null(ok: bool) {
        c_assert!(
            ok,
            c"fp_stats != NULL",
            c"upstream/aom/av1/encoder/firstpass.h",
            550,
            c"is_fp_wavelet_energy_invalid"
        );
    }

    pub(super) struct RowParams {
        pub(super) fp_block_size: BLOCK_SIZE,
        pub(super) unit_row: i32,
        pub(super) unit_row_in_tile: i32,
        pub(super) unit_col_start: i32,
        pub(super) unit_cols_in_tile: i32,
        pub(super) unit_w: i32,
        pub(super) unit_h_l2: i32,
        pub(super) row_off: isize,
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) mb_rows: i32,
        pub(super) mb_cols: i32,
        pub(super) frame_number: u32,
        pub(super) intra_only: bool,
        pub(super) use_hbd: bool,
        pub(super) bit_depth: aom_bit_depth_t,
        pub(super) deltaq_perceptual: bool,
        pub(super) skip_ms_thresh: i32,
        pub(super) skip_zeromv_ms: bool,
        pub(super) has_last2: bool,
        pub(super) has_golden: bool,
        pub(super) recon_yoffset0: i32,
        pub(super) src_yoffset0: i32,
        pub(super) recon_uvoffset0: i32,
        pub(super) fp_w: i32,
        pub(super) fp_h: i32,
        pub(super) uv_w: i32,
    }

    impl RowParams {
        #[allow(clippy::too_many_arguments)]
        pub(super) fn extract(
            mi: &CommonModeInfoParams,
            tile: &TileInfo,
            sp: &SequenceHeader,
            oxcf: &AV1EncoderConfig,
            fp_sf: &FIRST_PASS_SPEED_FEATURES,
            this_dims: (i32, i32, i32, i32, i32, i32),
            src_y_stride: i32,
            fp_block_size: BLOCK_SIZE,
            unit_row: i32,
            frame_number: u32,
            flags: (bool, bool, bool),
        ) -> Self {
            let (y_w, uv_w_f, y_h, uv_h_f, this_y_stride, this_uv_stride) = this_dims;
            let (intra_only, has_last2, has_golden) = flags;
            let fp_w = i32::from(block_size_wide[fp_block_size as usize]);
            let fp_h = i32::from(block_size_high[fp_block_size as usize]);
            let unit_w = i32::from(mi_size_wide[fp_block_size as usize]);
            let unit_w_l2 = i32::from(mi_size_wide_log2[fp_block_size as usize]);
            let unit_h_l2 = i32::from(mi_size_high_log2[fp_block_size as usize]);
            let unit_cols = mi.mb_cols * 4 / unit_w;
            let unit_row_in_tile = unit_row - (tile.mi_row_start >> unit_h_l2);
            let unit_col_start = tile.mi_col_start >> unit_w_l2;
            let unit_cols_in_tile =
                get_unit_cols_in_tile(tile.mi_col_start, tile.mi_col_end, fp_block_size);
            let uv_w = fp_w >> i32::from(y_w > uv_w_f);
            let uv_h = fp_h >> i32::from(y_h > uv_h_f);
            Self {
                fp_block_size,
                unit_row,
                unit_row_in_tile,
                unit_col_start,
                unit_cols_in_tile,
                unit_w,
                unit_h_l2,
                row_off: (unit_row * unit_cols + unit_col_start) as isize,
                mi_rows: mi.mi_rows,
                mi_cols: mi.mi_cols,
                mb_rows: mi.mb_rows,
                mb_cols: mi.mb_cols,
                frame_number,
                intra_only,
                use_hbd: sp.use_highbitdepth != 0,
                bit_depth: sp.bit_depth,
                deltaq_perceptual: u32::from(oxcf.q_cfg.deltaq_mode) == DELTA_Q_PERCEPTUAL,
                skip_ms_thresh: fp_sf.skip_motion_search_threshold,
                skip_zeromv_ms: fp_sf.skip_zeromv_motion_search != 0,
                has_last2,
                has_golden,
                recon_yoffset0: unit_row * this_y_stride * fp_h + unit_col_start * fp_w,
                src_yoffset0: unit_row * src_y_stride * fp_h + unit_col_start * fp_w,
                recon_uvoffset0: unit_row * this_uv_stride * uv_h + unit_col_start * uv_w,
                fp_w,
                fp_h,
                uv_w,
            }
        }
    }

    #[inline]
    pub(super) fn prepare_row_mb(
        x: &mut MACROBLOCK,
        ctx: &PICK_MODE_CONTEXT,
        num_planes: i32,
        unit_row_in_tile: i32,
    ) {
        for i in 0..num_planes as usize {
            x.plane[i].coeff = ctx.coeff[i];
            x.plane[i].qcoeff = ctx.qcoeff[i];
            x.plane[i].eobs = ctx.eobs[i];
            x.plane[i].txb_entropy_ctx = ctx.txb_entropy_ctx[i];
            x.plane[i].dqcoeff = ctx.dqcoeff[i];
        }
        x.e_mbd.up_available = unit_row_in_tile != 0;
    }

    #[inline]
    pub(super) fn setup_intra_block_fields(
        mbmi: &mut MB_MODE_INFO,
        bsize: BLOCK_SIZE,
        ss_x: i32,
        ss_y: i32,
    ) -> (i32, i32, i32, i32, BLOCK_SIZE) {
        mbmi.bsize = bsize;
        mbmi.ref_frame[0] = INTRA_FRAME as _;
        mbmi.set_segment_id(0);
        mbmi.mode = DC_PRED as _;
        mbmi.tx_size = TX_4X4 as _;
        mbmi.skip_txfm = 0;
        let bw = i32::from(mi_size_wide[bsize as usize]);
        let bh = i32::from(mi_size_high[bsize as usize]);
        let pw = i32::from(block_size_wide[bsize as usize]);
        let ph = i32::from(block_size_high[bsize as usize]);
        let pbs = crate::av1::common::blockd::get_plane_block_size(bsize, ss_x, ss_y);
        (bw, bh, pw, ph, pbs)
    }

    #[inline]
    pub(super) fn setup_inter_mbmi(mbmi: &mut MB_MODE_INFO, bmv: MV) {
        mbmi.mode = NEWMV as _;
        mbmi.mv[0].as_mv = bmv;
        mbmi.tx_size = TX_4X4 as _;
        mbmi.ref_frame = [LAST_FRAME as _, NONE_FRAME as _];
    }

    #[inline]
    pub(super) fn make_stats_pkt(stats: *mut FIRSTPASS_STATS) -> aom_codec_cx_pkt {
        aom_codec_cx_pkt {
            kind: AOM_CODEC_STATS_PKT,
            data: aom_codec_cx_pkt_data {
                twopass_stats: aom_fixed_buf_t {
                    buf: stats.cast::<core::ffi::c_void>(),
                    sz: core::mem::size_of::<FIRSTPASS_STATS>(),
                },
            },
        }
    }

    #[inline]
    pub(super) fn intra_pred_offsets(
        blk_row: i32,
        blk_col: i32,
        ds: i32,
        ss: i32,
    ) -> (isize, isize) {
        (
            ((blk_row * ds + blk_col) << MI_SIZE_LOG2) as isize,
            ((blk_row * ss + blk_col) << MI_SIZE_LOG2) as isize,
        )
    }

    #[inline]
    pub(super) fn first_pass_ref_flags() -> i32 {
        i32::from(av1_ref_frame_flag_list[LAST_FRAME as usize])
            | i32::from(av1_ref_frame_flag_list[GOLDEN_FRAME as usize])
            | i32::from(av1_ref_frame_flag_list[LAST2_FRAME as usize])
    }

    #[inline]
    pub(super) fn effective_num_mbs(
        resize_mode: RESIZE_MODE,
        initial_mbs: i32,
        mi_mbs: i32,
    ) -> i32 {
        if u32::from(resize_mode) != RESIZE_NONE {
            initial_mbs
        } else {
            mi_mbs
        }
    }

    #[inline]
    pub(super) fn run_tile_rows<C>(
        ctx: &mut C,
        tile_rows: i32,
        tile_cols: i32,
        fp_bs: BLOCK_SIZE,
        mut row_range: impl FnMut(&mut C, isize) -> (i32, i32),
        mut run_row: impl FnMut(&mut C, isize, i32),
    ) {
        let uh = i32::from(mi_size_high[fp_bs as usize]);
        let uhl2 = i32::from(mi_size_high_log2[fp_bs as usize]);
        for tr in 0..tile_rows {
            for tc in 0..tile_cols {
                let idx = (tr * tile_cols + tc) as isize;
                let (mut r, end) = row_range(ctx, idx);
                while r < end {
                    run_row(ctx, idx, r >> uhl2);
                    r += uh;
                }
            }
        }
    }

    #[inline]
    pub(super) fn mse_fn_for_bsize(
        hbd: i32,
        bsize: BLOCK_SIZE,
        bd: i32,
    ) -> crate::types::aom_variance_fn_t {
        if hbd != 0 {
            super::highbd_get_block_variance_fn(bsize, bd)
        } else {
            match bsize as u32 {
                3 => *crate::aom_dsp::aom_dsp_rtcd::aom_mse8x8,
                5 => *crate::aom_dsp::aom_dsp_rtcd::aom_mse16x8,
                4 => *crate::aom_dsp::aom_dsp_rtcd::aom_mse8x16,
                _ => *crate::aom_dsp::aom_dsp_rtcd::aom_mse16x16,
            }
        }
    }

    pub(super) enum RowOp {
        SyncRead(i32),
        SyncWrite(i32),
        ReadTopMv,
        WriteTopMv(MV),
        ReadStat(i32),
        WriteStat(i32, FRAME_STATS),
        IntraBlock(i32, BLOCK_SIZE, i32, i32),
        InterInit(i32, BLOCK_SIZE, i32, i32, i32),
        MotionSearch(BLOCK_SIZE, MV),
        RefSearch(bool, BLOCK_SIZE, i32),
        InterFinalize(i32, BLOCK_SIZE, i32, i32, Option<MV>),
        AdvanceSrc,
    }

    pub(super) enum RowRes {
        Unit,
        Bool(bool),
        Mv(MV),
        Stat(FRAME_STATS),
        Intra(i32, i32, i64),
        InterInit(i32, i32),
        Search(i32, FULLPEL_MV),
        I32(i32),
    }

    #[inline(always)]
    pub(super) fn first_pass_row_core(p: &RowParams, mut host: impl FnMut(RowOp) -> RowRes) {
        let unit_rows = get_unit_rows(p.fp_block_size, p.mb_rows);
        let unit_cols = get_unit_cols(p.fp_block_size, p.mb_cols);
        let mut best_ref_mv = kZeroMv;
        let mut last_mv = MV { row: 0, col: 0 };
        let mut recon_yoffset = p.recon_yoffset0;
        let mut src_yoffset = p.src_yoffset0;
        let mut recon_uvoffset = p.recon_uvoffset0;
        let mut raw_motion_err_counts = 0i32;

        for col_in_tile in 0..p.unit_cols_in_tile {
            let unit_col = p.unit_col_start + col_in_tile;
            let RowRes::Bool(exit) = host(RowOp::SyncRead(col_in_tile)) else {
                unreachable!();
            };
            if exit {
                return;
            }
            if col_in_tile == 0 {
                let RowRes::Mv(m) = host(RowOp::ReadTopMv) else {
                    unreachable!();
                };
                last_mv = m;
            }
            let RowRes::Stat(mut stat) = host(RowOp::ReadStat(col_in_tile)) else {
                unreachable!();
            };
            let bsize = get_bsize(p.mi_rows, p.mi_cols, p.fp_block_size, p.unit_row, unit_col);
            let RowRes::Intra(raw_intra_err, raw_level, wavelet) = host(RowOp::IntraBlock(
                unit_col,
                bsize,
                recon_yoffset,
                recon_uvoffset,
            )) else {
                unreachable!();
            };
            let this_intra_error = match update_intra_block_stats(
                &mut stat,
                p.unit_row,
                unit_col,
                raw_intra_err,
                raw_level,
                p.use_hbd,
                p.bit_depth,
            ) {
                Ok(e) => {
                    if p.deltaq_perceptual {
                        stat.frame_avg_wavelet_energy += wavelet;
                    } else {
                        stat.frame_avg_wavelet_energy =
                            i64::from(INVALID_FP_STATS_TO_PREDICT_FLAT_GOP);
                    }
                    e
                }
                Err(()) => {
                    c_assert!(
                        false,
                        c"0 && \"seq_params->bit_depth should be AOM_BITS_8, \" \"AOM_BITS_10 or AOM_BITS_12\"",
                        c"upstream/aom/av1/encoder/firstpass.c",
                        552,
                        c"firstpass_intra_prediction"
                    );
                    -1
                }
            };

            if !p.intra_only {
                let ref_mv = best_ref_mv;
                let RowRes::InterInit(mut motion_error, raw_motion_error) = host(RowOp::InterInit(
                    unit_col,
                    bsize,
                    recon_yoffset,
                    src_yoffset,
                    raw_motion_err_counts,
                )) else {
                    unreachable!();
                };
                let mut mv = kZeroFullMv;
                if raw_motion_error > p.skip_ms_thresh {
                    let RowRes::Search(err, m) = host(RowOp::MotionSearch(bsize, ref_mv)) else {
                        unreachable!();
                    };
                    if err < motion_error {
                        motion_error = err;
                        mv = m;
                    }
                    if !p.skip_zeromv_ms && !is_zero_mv(ref_mv) {
                        let RowRes::Search(err0, m0) = host(RowOp::MotionSearch(bsize, kZeroMv))
                        else {
                            unreachable!();
                        };
                        if err0 < motion_error {
                            motion_error = err0;
                            mv = m0;
                        }
                    }
                }
                if p.frame_number > 2 && p.has_last2 {
                    let RowRes::I32(last2_err) = host(RowOp::RefSearch(true, bsize, recon_yoffset))
                    else {
                        unreachable!();
                    };
                    stat.lt_coded_error += i64::from(last2_err.min(this_intra_error));
                }
                let mut gf_motion_error = motion_error;
                if p.frame_number > 1 && p.has_golden {
                    let RowRes::I32(gf_err) = host(RowOp::RefSearch(false, bsize, recon_yoffset))
                    else {
                        unreachable!();
                    };
                    gf_motion_error = gf_err;
                }
                if gf_motion_error < motion_error && gf_motion_error < this_intra_error {
                    stat.second_ref_count += 1;
                }
                if p.frame_number > 1 && p.has_golden {
                    stat.sr_coded_error += i64::from(gf_motion_error.min(this_intra_error));
                } else {
                    stat.sr_coded_error += i64::from(motion_error);
                }

                best_ref_mv = kZeroMv;
                let this_inter_error = if motion_error <= this_intra_error {
                    best_ref_mv = get_mv_from_fullmv(&mv);
                    host(RowOp::InterFinalize(
                        unit_col,
                        bsize,
                        recon_yoffset,
                        recon_uvoffset,
                        Some(best_ref_mv),
                    ));
                    accumulate_inter_motion_stats(
                        this_intra_error,
                        motion_error,
                        best_ref_mv,
                        mv,
                        p.unit_row,
                        unit_col,
                        unit_rows,
                        unit_cols,
                        &mut last_mv,
                        &mut stat,
                    );
                    motion_error
                } else {
                    host(RowOp::InterFinalize(
                        unit_col,
                        bsize,
                        recon_yoffset,
                        recon_uvoffset,
                        None,
                    ));
                    this_intra_error
                };
                if col_in_tile == 0 {
                    host(RowOp::WriteTopMv(last_mv));
                }
                stat.coded_error += i64::from(this_inter_error);
                raw_motion_err_counts += 1;
            } else {
                stat.sr_coded_error += i64::from(this_intra_error);
                stat.coded_error += i64::from(this_intra_error);
                stat.lt_coded_error += i64::from(this_intra_error);
            }

            host(RowOp::WriteStat(col_in_tile, stat));
            host(RowOp::AdvanceSrc);
            recon_yoffset += p.fp_w;
            src_yoffset += p.fp_w;
            recon_uvoffset += p.uv_w;
            host(RowOp::SyncWrite(col_in_tile));
        }
    }
}

#[inline]
pub(crate) extern "C-unwind" fn get_fp_block_size(is_screen_content_type: i32) -> BLOCK_SIZE {
    core::get_fp_block_size(is_screen_content_type)
}

// SAFETY: caller guarantees `section` is valid for writes (it may be uninitialized).
pub unsafe extern "C-unwind" fn av1_twopass_zero_stats(section: *mut FIRSTPASS_STATS) {
    section.write(core::zero_firstpass_stats());
}

// SAFETY: caller guarantees `section` and `frame` point to initialized
// `FIRSTPASS_STATS` that do not alias each other mutably (read `frame` by copy
// so `section == frame` is also sound).
pub unsafe extern "C-unwind" fn av1_accumulate_stats(
    section: *mut FIRSTPASS_STATS,
    frame: *const FIRSTPASS_STATS,
) {
    let v = *frame;
    core::accumulate_stats(&mut *section, &v);
}

// SAFETY: caller guarantees `cpi` points to an initialized `AV1_COMP` with
// valid `ppi` and `ppi->twopass.stats_buf_ctx`.
pub unsafe extern "C-unwind" fn av1_end_first_pass(cpi: *mut AV1_COMP) {
    env::FpEnv::new(env::RawFp::Cpi(cpi)).run_end_first_pass();
}

#[cfg(target_arch = "aarch64")]
#[inline]
fn highbd_get_block_variance_fn(bsize: BLOCK_SIZE, bd: i32) -> aom_variance_fn_t {
    match bd {
        10 => match bsize as u32 {
            3 => *aom_highbd_10_mse8x8,
            5 => *aom_highbd_10_mse16x8,
            4 => *aom_highbd_10_mse8x16,
            _ => *aom_highbd_10_mse16x16,
        },
        12 => match bsize as u32 {
            3 => *aom_highbd_12_mse8x8,
            5 => *aom_highbd_12_mse16x8,
            4 => *aom_highbd_12_mse8x16,
            _ => *aom_highbd_12_mse16x16,
        },
        _ => match bsize as u32 {
            3 => *aom_highbd_8_mse8x8,
            5 => *aom_highbd_8_mse16x8,
            4 => *aom_highbd_8_mse8x16,
            _ => *aom_highbd_8_mse16x16,
        },
    }
}

#[cfg(target_arch = "x86_64")]
#[inline]
fn highbd_get_block_variance_fn(bsize: BLOCK_SIZE, bd: i32) -> aom_variance_fn_t {
    match bd {
        10 => match bsize as u32 {
            3 => Some(aom_highbd_10_mse8x8_c),
            5 => Some(aom_highbd_10_mse16x8_c),
            4 => Some(aom_highbd_10_mse8x16_c),
            _ => *aom_highbd_10_mse16x16,
        },
        12 => match bsize as u32 {
            3 => Some(aom_highbd_12_mse8x8_c),
            5 => Some(aom_highbd_12_mse16x8_c),
            4 => Some(aom_highbd_12_mse8x16_c),
            _ => Some(aom_highbd_12_mse16x16_c),
        },
        _ => match bsize as u32 {
            3 => Some(aom_highbd_8_mse8x8_c),
            5 => Some(aom_highbd_8_mse16x8_c),
            4 => Some(aom_highbd_8_mse8x16_c),
            _ => Some(aom_highbd_8_mse16x16_c),
        },
    }
}

// SAFETY: invoked by `av1_foreach_transformed_block_in_plane` with `arg`
// pointing to a valid `intra_pred_block_pass1_args` for the worker's `MACROBLOCK`.
unsafe extern "C-unwind" fn first_pass_intra_pred_and_calc_diff(
    pl: i32,
    _blk: i32,
    br: i32,
    bc: i32,
    pbs: BLOCK_SIZE,
    tx: TX_SIZE,
    arg: *mut c_void,
) {
    let a = &*arg.cast::<intra_pred_block_pass1_args>();
    let (x, xd, sp) = (a.x, &raw mut (*a.x).e_mbd, &*a.seq_params);
    let (pd, p) = (&(*xd).plane[pl as usize], &(*x).plane[pl as usize]);
    let (do_, so) = core::intra_pred_offsets(br, bc, pd.dst.stride, p.src.stride);
    let (sb, ss, db, ds) = (
        p.src.buf.offset(so),
        p.src.stride,
        pd.dst.buf.offset(do_),
        pd.dst.stride,
    );
    let (w, h, e, m) = (
        i32::from(pd.width),
        i32::from(pd.height),
        i32::from(sp.enable_intra_edge_filter),
        (**(*xd).mi).mode,
    );
    let (s, fi) = (sp.sb_size, FILTER_INTRA_MODES as _);
    pred_in(xd, s, e, w, h, tx, m, 0, 0, fi, sb, ss, db, ds, bc, br, pl);
    av1_subtract_txb(x, pl, pbs, bc, br, tx, DCT_DCT as _, a.do_border_pad);
}

mod env {
    use ::core::mem::MaybeUninit;
    use ::core::ptr::{null as np, null_mut as nm};

    use super::*;
    use crate::av1::encoder::av1_quantize::av1_frame_init_quantizer as init_q;
    use crate::av1::encoder::encodeframe::av1_alloc_tile_data as alloc_td;
    use crate::av1::encoder::encoder::av1_set_mv_search_params as set_msp;
    use crate::av1::encoder::encoder_utils::release_scaled_references as rel_refs;
    use crate::av1::encoder::rd::av1_initialize_rd_consts as init_rd;
    use crate::av1::encoder::superres_scale::av1_setup_frame_size as set_fs;

    pub(super) enum RawFp {
        Cpi(*mut AV1_COMP),
        Row(
            *mut AV1_COMP,
            *mut ThreadData,
            *mut TileDataEnc,
            i32,
            BLOCK_SIZE,
        ),
        Info(*mut FIRSTPASS_INFO),
        InfoInit(*mut FIRSTPASS_INFO, *mut FIRSTPASS_STATS, i32),
        InfoPush(*mut FIRSTPASS_INFO, *const FIRSTPASS_STATS),
    }

    #[derive(Clone, Copy)]
    pub(super) struct Ptrs {
        pub(super) c: *mut AV1_COMP,
        pub(super) t: *mut ThreadData,
        pub(super) e: *mut TileDataEnc,
        pub(super) b: BLOCK_SIZE,
        pub(super) f: *mut FIRSTPASS_INFO,
        pub(super) x: *mut FIRSTPASS_STATS,
        pub(super) i: *const FIRSTPASS_STATS,
    }

    pub(super) struct State {
        pub(super) cm: *mut AV1_COMMON,
        pub(super) mp: *const CommonModeInfoParams,
        pub(super) ppi: *mut AV1_PRIMARY,
        pub(super) tp: *mut TWO_PASS,
        pub(super) sc: *mut STATS_BUFFER_CTX,
        pub(super) x: *mut MACROBLOCK,
        pub(super) xd: *mut MACROBLOCKD,
        pub(super) ti: *const TileInfo,
        pub(super) refs: [*const YV12_BUFFER_CONFIG; 2],
        pub(super) ms: *mut FRAME_STATS,
        pub(super) el: *mut i32,
        pub(super) tb: [*mut u8; 3],
        pub(super) lb: [*mut u8; 3],
        pub(super) sr: Option<unsafe extern "C-unwind" fn(*mut AV1EncRowMultiThreadSync, i32, i32)>,
        pub(super) sw:
            Option<unsafe extern "C-unwind" fn(*mut AV1EncRowMultiThreadSync, i32, i32, i32)>,
        pub(super) ss: *const search_site_config,
        pub(super) fms: MaybeUninit<FULLPEL_MOTION_SEARCH_PARAMS>,
        pub(super) fr: [*const YV12_BUFFER_CONFIG; 3],
    }

    impl State {
        #[inline(always)]
        fn empty() -> Self {
            Self {
                cm: nm(),
                mp: np(),
                ppi: nm(),
                tp: nm(),
                sc: nm(),
                x: nm(),
                xd: nm(),
                ti: np(),
                refs: [np(); 2],
                ms: nm(),
                el: nm(),
                tb: [nm(); 3],
                lb: [nm(); 3],
                sr: None,
                sw: None,
                ss: np(),
                fms: MaybeUninit::uninit(),
                fr: [np(); 3],
            }
        }
    }

    pub(super) type CpiCfgCb<'a> = &'a mut dyn FnMut(
        (
            &AV1EncoderConfig,
            &CommonModeInfoParams,
            &SequenceHeader,
            &CommonTileParams,
        ),
        (i32, i32, i32, i32, u32, i32, i32),
        (bool, bool, bool, bool, bool, bool, bool),
    );
    pub(super) type RowCfgCb<'a> = &'a mut dyn FnMut(
        (
            &CommonModeInfoParams,
            &TileInfo,
            &SequenceHeader,
            &AV1EncoderConfig,
            &FIRST_PASS_SPEED_FEATURES,
        ),
        ([i32; 2], [i32; 2], [i32; 2], i32),
        (u32, bool, bool, bool),
        ((i32, i32, i32, i32, i32, i32), (bool, bool, bool, bool)),
    );

    pub(super) enum Op<'a> {
        CpiFn(unsafe extern "C-unwind" fn(*mut AV1_COMP)),
        CpiCfg(CpiCfgCb<'a>),
        TpPkt(bool),
        TpWr(FIRSTPASS_STATS),
        TpPush,
        TpAcc(FIRSTPASS_STATS),
        TpAdv,
        TpReset,
        TpShift,
        FdFree,
        FdNull,
        FdAlloc(usize, usize, bool),
        IntErr(*const ::core::ffi::c_char),
        WithStM(usize, &'a mut dyn FnMut(&mut [FRAME_STATS])),
        WithSt(usize, &'a mut dyn FnMut(&[FRAME_STATS])),
        WithEl(usize, &'a mut dyn FnMut(&[i32])),
        SetRff(i32),
        SetSc,
        SetSf,
        SetBs(BLOCK_SIZE),
        InitTd,
        SrLag(Option<i32>),
        EndFp(u32, i32),
        FpScale,
        FpFrame(
            BLOCK_SIZE,
            i32,
            i32,
            bool,
            (i32, i32, i32, i32, bool, aom_tune_metric),
        ),
        WithFc(&'a mut dyn FnMut(&mut FRAME_CONTEXT, i32)),
        FpMtSet(bool),
        FpTRng(isize),
        FpStRow(isize, i32, BLOCK_SIZE),
        FpFreeSd(i32),
        FpCpRef(i32, i32),
        FpExt(i32),
        RowCfg(RowCfgCb<'a>),
        RowBind(isize),
        RowPrep((i32, i32, i32, i32, i32)),
        RowSync(i32, i32, i32),
        RowMv(Option<MV>),
        RowSt(i32, Option<FRAME_STATS>),
        RowInPrep(
            (
                i32,
                BLOCK_SIZE,
                i32,
                i32,
                usize,
                i32,
                i32,
                i32,
                i32,
                i32,
                i32,
                i32,
                bool,
            ),
        ),
        RowTxb(BLOCK_SIZE, bool),
        RowCp(i32, i32, bool),
        RowRec(BLOCK_SIZE),
        RowMet(bool, bool, i32, i32, i32),
        RowInter((i32, i32, i32, i32, i32, i32, aom_variance_fn_t)),
        RowSites(SEARCH_METHODS, i32),
        RowSrch((BLOCK_SIZE, MV, FULLPEL_MV, i32, i32)),
        RowSse(BLOCK_SIZE, FULLPEL_MV, MV),
        RowRef(bool, i32, aom_variance_fn_t),
        RowPre(isize, isize, usize),
        RowFin((i32, BLOCK_SIZE, MV, i32, bool)),
        RowAdv(isize, isize, usize),
        InfoInit(bool, i32),
        InfoAcc(isize),
        InfoRead,
        InfoCur(i32, i32, i32),
        InfoStart(i32, i32, i32),
        InfoPush(isize),
    }

    pub(super) enum Res {
        Unit,
        Bool(bool),
        I32(i32),
        Pair(i32, i32),
        Mv(MV),
        Stat(FRAME_STATS),
        InPrep(i32, i32, BLOCK_SIZE),
        Intra(i32, i32, i64),
        Srch(i32, FULLPEL_MV),
        Info(i32, i32, i32, i32, i32, i32, bool),
    }

    pub(super) use super::exec_fp;

    #[cold]
    #[inline(never)]
    fn invalid_state(msg: &'static str) -> ! {
        panic!("firstpass::env invariant violated: {msg}");
    }

    struct CpiSnap {
        rm: RESIZE_MODE,
        imbs: i32,
        mbs: i32,
        mb_rows: i32,
        mb_cols: i32,
        max_w: i32,
        max_h: i32,
        w: i32,
        h: i32,
        rff: i32,
        fnum: u32,
        np: i32,
        tr: i32,
        tc: i32,
        alloc_t: i32,
        bd: aom_bit_depth_t,
        pass: aom_enc_pass,
        q_args: (i32, i32, i32, i32, bool, aom_tune_metric),
        has_tot: bool,
        lap: bool,
        has_pkt: bool,
        ducky: bool,
        setjmp: bool,
        io: bool,
        has_src: bool,
    }

    pub(super) struct FpEnv {
        raw: RawFp,
        ptrs: Ptrs,
        st: State,
    }

    impl FpEnv {
        #[inline(always)]
        fn unpack(raw: &RawFp) -> Ptrs {
            let mut p = Ptrs {
                c: nm(),
                t: nm(),
                e: nm(),
                b: BLOCK_4X4,
                f: nm(),
                x: nm(),
                i: np(),
            };
            match *raw {
                RawFp::Cpi(c) => p.c = c,
                RawFp::Row(c, t, e, _, b) => (p.c, p.t, p.e, p.b) = (c, t, e, b),
                RawFp::Info(f) => p.f = f,
                RawFp::InfoInit(f, x, _) => (p.f, p.x) = (f, x),
                RawFp::InfoPush(f, i) => (p.f, p.i) = (f, i),
            }
            p
        }

        // SAFETY: caller guarantees the pointers inside `raw` satisfy the exact
        // preconditions of the corresponding `firstpass.rs` entry point (and for
        // `RawFp::Row`, disjoint worker ownership of the row stripe; for
        // `RawFp::InfoInit`, `ext` has at least `ext_sz` initialized elements
        // when non-null).
        #[inline(always)]
        pub(super) unsafe fn new(raw: RawFp) -> Self {
            Self {
                ptrs: Self::unpack(&raw),
                raw,
                st: State::empty(),
            }
        }

        #[inline(always)]
        fn exec(&mut self, op: Op<'_>) -> Res {
            exec_fp(self.ptrs, &mut self.st, op)
        }

        #[inline(always)]
        fn check_cpi(&self) {
            match self.raw {
                RawFp::Cpi(c) if !c.is_null() => {}
                _ => invalid_state("expected non-null Cpi"),
            }
        }

        fn snap_cpi(&mut self) -> CpiSnap {
            let mut out = None;
            self.exec(Op::CpiCfg(&mut |(oxcf, mp, sp, tiles), i, fl| {
                out = Some(CpiSnap {
                    rm: oxcf.resize_cfg.resize_mode,
                    imbs: i.0,
                    mbs: mp.MBs,
                    mb_rows: mp.mb_rows,
                    mb_cols: mp.mb_cols,
                    max_w: oxcf.frm_dim_cfg.forced_max_frame_width,
                    max_h: oxcf.frm_dim_cfg.forced_max_frame_height,
                    w: i.1,
                    h: i.2,
                    rff: i.3,
                    fnum: i.4,
                    np: i.5,
                    tr: tiles.rows,
                    tc: tiles.cols,
                    alloc_t: i.6,
                    bd: sp.bit_depth,
                    pass: oxcf.pass,
                    q_args: (
                        oxcf.q_cfg.qm_minlevel,
                        oxcf.q_cfg.qm_maxlevel,
                        i32::from(oxcf.q_cfg.enable_chroma_deltaq),
                        i32::from(oxcf.q_cfg.enable_hdr_deltaq),
                        u32::from(oxcf.mode) == ALLINTRA,
                        oxcf.tune_cfg.tuning,
                    ),
                    has_tot: fl.0,
                    lap: fl.1,
                    has_pkt: fl.2,
                    ducky: fl.3,
                    setjmp: fl.4,
                    io: fl.5,
                    has_src: fl.6,
                });
            }));
            out.unwrap()
        }

        #[inline(always)]
        fn checked_grid_count(ur: i32, uc: i32) -> usize {
            if ur < 0 || uc < 0 {
                invalid_state("negative unit grid dimensions");
            }
            let prod = i64::from(ur)
                .checked_mul(i64::from(uc))
                .unwrap_or_else(|| invalid_state("unit grid overflow"));
            usize::try_from(prod).unwrap_or_else(|_| invalid_state("unit grid usize overflow"))
        }

        fn setup_data(&mut self, cnt: usize) {
            self.exec(Op::FdNull);
            let sj = self.snap_cpi().setjmp;
            core::assert_setjmp_firstpass_data(sj, 1102);
            let Res::Bool(ok1) = self.exec(Op::FdAlloc(cnt, size_of::<i32>(), false)) else {
                unreachable!()
            };
            if !ok1 {
                self.exec(Op::IntErr(
                    c"Failed to allocate firstpass_data->raw_motion_err_list".as_ptr(),
                ));
            }
            let sj2 = self.snap_cpi().setjmp;
            core::assert_setjmp_firstpass_data(sj2, 1105);
            let Res::Bool(ok2) = self.exec(Op::FdAlloc(cnt, size_of::<FRAME_STATS>(), true)) else {
                unreachable!()
            };
            if !ok2 {
                self.exec(Op::IntErr(
                    c"Failed to allocate firstpass_data->mb_stats".as_ptr(),
                ));
            }
            if cnt > 0 {
                self.exec(Op::WithStM(cnt, &mut |sl| {
                    for s in sl {
                        s.image_data_start_row = INVALID_ROW;
                    }
                }));
            }
        }

        fn accum_frame(&mut self, cnt: usize, intra_only: bool) -> (FRAME_STATS, f64) {
            let mut stats = core::accumulate_frame_stats(&[]);
            if cnt > 0 {
                self.exec(Op::WithSt(cnt, &mut |sl| {
                    stats = core::accumulate_frame_stats(sl)
                }));
            }
            let mut sd = 0.0;
            if !intra_only && cnt > 0 {
                self.exec(Op::WithEl(cnt, &mut |sl| {
                    sd = core::raw_motion_error_stdev(sl)
                }));
            }
            (stats, sd)
        }

        fn update_stats(
            &mut self,
            stats: &FRAME_STATS,
            sd: f64,
            fnum: i32,
            tsd: i64,
            bs: BLOCK_SIZE,
        ) -> FIRSTPASS_STATS {
            let c = self.snap_cpi();
            let nmbs = core::effective_num_mbs(c.rm, c.imbs, c.mbs);
            let fps = core::build_firstpass_stats(stats, sd, fnum, tsd, nmbs, bs, c.w, c.h);
            self.exec(Op::TpWr(fps));
            if !c.lap {
                if c.has_pkt {
                    self.exec(Op::TpPkt(false));
                }
            } else {
                self.exec(Op::TpPush);
            }
            if c.has_tot {
                self.exec(Op::TpAcc(fps));
            }
            let Res::Bool(at_end) = self.exec(Op::TpAdv) else {
                unreachable!()
            };
            if !c.ducky && at_end {
                if c.pass == AOM_RC_FIRST_PASS {
                    self.exec(Op::TpReset);
                } else if c.lap {
                    self.exec(Op::TpShift);
                }
            }
            fps
        }

        #[inline]
        pub(super) fn run_end_first_pass(&mut self) {
            self.check_cpi();
            let c = self.snap_cpi();
            if c.has_tot && !c.lap && c.has_pkt {
                self.exec(Op::TpPkt(true));
            }
        }

        #[inline]
        pub(super) fn run_noop(&mut self, ts_duration: i64) {
            self.check_cpi();
            let c = self.snap_cpi();
            let (ur, uc) =
                core::compute_unit_grid(c.mb_rows, c.mb_cols, c.max_w, c.max_h, BLOCK_16X16);
            let cnt = Self::checked_grid_count(ur, uc);
            self.setup_data(cnt);
            let (stats, _) = self.accum_frame(cnt, true);
            self.exec(Op::FdFree);
            self.update_stats(&stats, 1.0, c.fnum as i32, ts_duration, BLOCK_16X16);
        }

        #[inline]
        pub(super) fn run_first_pass(&mut self, ts_duration: i64) {
            self.check_cpi();
            let c0 = self.snap_cpi();
            let qi = av1_find_qindex(FIRST_PASS_Q, c0.bd, 0, QINDEX_RANGE - 1);
            self.exec(Op::SetRff(core::first_pass_ref_flags()));
            if c0.io {
                core::assert_first_pass_source(c0.has_src);
                self.exec(Op::SetSc);
            }
            let Res::I32(scr) = self.exec(Op::SetSf) else {
                unreachable!()
            };
            let bs = core::get_fp_block_size(scr);
            self.exec(Op::SetBs(bs));
            let c1 = self.snap_cpi();
            let (ur, uc) = core::compute_unit_grid(c1.mb_rows, c1.mb_cols, c1.max_w, c1.max_h, bs);
            let cnt = Self::checked_grid_count(ur, uc);
            self.setup_data(cnt);
            if c1.alloc_t != c1.tc * c1.tr {
                self.exec(Op::CpiFn(alloc_td));
            }
            let Res::Bool(mt) = self.exec(Op::InitTd) else {
                unreachable!()
            };
            let (mut has_lf, mut has_gf, mut has_l2) = (false, false, false);
            if !c0.io {
                let Res::Pair(lf, g2) = self.exec(Op::FpScale) else {
                    unreachable!()
                };
                (has_lf, has_gf, has_l2) = (lf != 0, (g2 & 1) != 0, (g2 & 2) != 0);
            }
            self.exec(Op::CpiFn(set_fs));
            self.exec(Op::CpiFn(set_msp));
            let Res::Bool(tf_ok) = self.exec(Op::FpFrame(bs, qi, c0.np, c0.io, c1.q_args)) else {
                unreachable!()
            };
            core::assert_first_pass_frames(tf_ok, c0.io || has_lf);
            self.exec(Op::CpiFn(init_q));
            self.exec(Op::WithFc(&mut |fc, base_q| {
                av1_default_coef_probs(fc, base_q);
                av1_init_mode_probs(fc);
                av1_init_mv_probs(fc);
            }));
            self.exec(Op::CpiFn(init_rd));
            if mt {
                self.exec(Op::FpMtSet(true));
            } else {
                self.exec(Op::FpMtSet(false));
                core::run_tile_rows(
                    self,
                    c1.tr,
                    c1.tc,
                    bs,
                    |s, i| {
                        let Res::Pair(st, en) = s.exec(Op::FpTRng(i)) else {
                            unreachable!()
                        };
                        (st, en)
                    },
                    |s, i, r| {
                        s.exec(Op::FpStRow(i, r, bs));
                    },
                );
            }
            let (mut stats, sd) = self.accum_frame(cnt, c0.io);
            let c2 = self.snap_cpi();
            self.exec(Op::FdFree);
            self.exec(Op::FpFreeSd(c0.np));
            let nmbs16 = core::effective_num_mbs(c2.rm, c2.imbs, c2.mbs);
            core::finalize_frame_stats(&mut stats, ur, uc, core::get_num_mbs(bs, nmbs16));
            let fps = self.update_stats(&stats, sd, c2.fnum as i32, ts_duration, bs);
            if fps.pcnt_inter < 0.2 && has_l2 {
                self.exec(Op::FpCpRef(LAST2_FRAME, GOLDEN_FRAME));
            }
            let Res::I32(lag) = self.exec(Op::SrLag(None)) else {
                unreachable!()
            };
            if core::should_update_sr_ref(
                lag,
                c2.fnum,
                fps.pcnt_inter,
                fps.intra_error,
                fps.coded_error,
            ) {
                if has_gf {
                    self.exec(Op::FpCpRef(GOLDEN_FRAME, LAST_FRAME));
                }
                self.exec(Op::SrLag(Some(1)));
            } else {
                self.exec(Op::SrLag(Some(lag + 1)));
            }
            self.exec(Op::FpExt(c0.np));
            if c2.fnum == 0 {
                self.exec(Op::FpCpRef(GOLDEN_FRAME, LAST_FRAME));
                self.exec(Op::FpCpRef(LAST2_FRAME, LAST_FRAME));
            }
            self.exec(Op::EndFp(c2.fnum.wrapping_add(1), c0.rff));
            if !c0.io {
                self.exec(Op::CpiFn(rel_refs));
            }
        }

        fn run_row_search(
            &mut self,
            bs: BLOCK_SIZE,
            rmv: MV,
            fine: i32,
            step: i32,
        ) -> (i32, FULLPEL_MV) {
            let smv = crate::av1::common::mv::core::get_fullmv_from_mv(&rmv);
            let Res::Pair(rs, sc_s) = self.exec(Op::RowSites(NSTEP as _, -1)) else {
                unreachable!()
            };
            if rs != sc_s {
                let sm = search_method_lookup[NSTEP as usize];
                core::assert_search_method_idempotent(search_method_lookup[sm as usize] == sm);
                self.exec(Op::RowSites(sm, rs));
            }
            let Res::Srch(mut err, bm) = self.exec(Op::RowSrch((bs, rmv, smv, fine, step))) else {
                unreachable!()
            };
            if err < i32::MAX {
                let Res::I32(pe) = self.exec(Op::RowSse(bs, bm, rmv)) else {
                    unreachable!()
                };
                err = pe + NEW_MV_MODE_PENALTY;
            }
            (err, bm)
        }

        #[inline]
        pub(super) fn run_row(&mut self) {
            let (urow, rbs) = match self.raw {
                RawFp::Row(c, t, e, r, b) if !c.is_null() && !t.is_null() && !e.is_null() => (r, b),
                _ => invalid_state("expected non-null Row"),
            };
            let (mut p_opt, mut bdr, mut ri, mut rb) =
                (None, 0, (0, 0, 0, 0, 0, 0), (false, false, false, false));
            self.exec(Op::RowCfg(
                &mut |(mp, tile, sp, oxcf, fp_sf), (w, h, s, ss), (fnm, io, l2, gf), (a, b)| {
                    (bdr, ri, rb) = (oxcf.border_in_pixels, a, b);
                    p_opt = Some(core::RowParams::extract(
                        mp,
                        tile,
                        sp,
                        oxcf,
                        fp_sf,
                        (w[0], w[1], h[0], h[1], s[0], s[1]),
                        ss,
                        rbs,
                        urow,
                        fnm,
                        (io, l2, gf),
                    ));
                },
            ));
            let p = p_opt.unwrap();
            let qi = av1_find_qindex(FIRST_PASS_Q, p.bit_depth, 0, QINDEX_RANGE - 1);
            let ((np, hbd, xd_bd, red_step, cm_w, cm_h), (hw, fine_b, dis_rec, bp)) = (ri, rb);
            self.exec(Op::RowBind(p.row_off));
            let (step, fine) = (
                red_step + core::get_search_range(cm_w, cm_h),
                i32::from(fine_b),
            );
            self.exec(Op::RowPrep((
                np,
                p.unit_row_in_tile,
                p.unit_row << p.unit_h_l2,
                p.fp_h >> MI_SIZE_LOG2,
                bdr,
            )));
            core::first_pass_row_core(&p, |op| {
                use super::core::{RowOp, RowRes};
                match op {
                    RowOp::SyncRead(col) => {
                        self.exec(Op::RowSync(p.unit_row_in_tile, col, -1));
                        let ex = if hw {
                            let Res::Bool(v) = self.exec(Op::RowSync(-1, 0, 0)) else {
                                unreachable!()
                            };
                            v
                        } else {
                            false
                        };
                        RowRes::Bool(ex)
                    }
                    RowOp::SyncWrite(col) => {
                        self.exec(Op::RowSync(p.unit_row_in_tile, col, p.unit_cols_in_tile));
                        RowRes::Unit
                    }
                    RowOp::ReadTopMv => {
                        let Res::Mv(m) = self.exec(Op::RowMv(None)) else {
                            unreachable!()
                        };
                        RowRes::Mv(m)
                    }
                    RowOp::WriteTopMv(m) => {
                        self.exec(Op::RowMv(Some(m)));
                        RowRes::Unit
                    }
                    RowOp::ReadStat(col) => {
                        let Res::Stat(s) = self.exec(Op::RowSt(col, None)) else {
                            unreachable!()
                        };
                        RowRes::Stat(s)
                    }
                    RowOp::WriteStat(col, s) => {
                        self.exec(Op::RowSt(col, Some(s)));
                        RowRes::Unit
                    }
                    RowOp::IntraBlock(ucol, bsize, yo, uvo) => {
                        let Res::InPrep(pw, ph, pbs) = self.exec(Op::RowInPrep((
                            ucol,
                            bsize,
                            yo,
                            uvo,
                            np as usize,
                            qi,
                            p.unit_row * p.unit_w,
                            ucol * p.unit_w,
                            p.mi_rows,
                            p.mi_cols,
                            cm_w,
                            cm_h,
                            bp,
                        ))) else {
                            unreachable!()
                        };
                        if dis_rec {
                            core::assert_bsize_valid(bsize);
                            self.exec(Op::RowTxb(pbs, bp));
                            self.exec(Op::RowCp(pw, ph, p.use_hbd));
                        } else {
                            self.exec(Op::RowRec(bsize));
                        }
                        let Res::Intra(re, lv, wv) = self.exec(Op::RowMet(
                            p.use_hbd,
                            p.deltaq_perceptual,
                            hbd,
                            p.fp_h / 8,
                            p.fp_w / 8,
                        )) else {
                            unreachable!()
                        };
                        RowRes::Intra(re, lv, wv)
                    }
                    RowOp::InterInit(ucol, bsize, ry, sy, cnt) => {
                        let vf = core::mse_fn_for_bsize(hbd, bsize, xd_bd);
                        let Res::Pair(me, rme) = self.exec(Op::RowInter((
                            ucol * p.unit_w,
                            p.fp_w >> MI_SIZE_LOG2,
                            bdr,
                            ry,
                            sy,
                            cnt,
                            vf,
                        ))) else {
                            unreachable!()
                        };
                        RowRes::InterInit(me, rme)
                    }
                    RowOp::MotionSearch(bsize, rmv) => {
                        let (e, m) = self.run_row_search(bsize, rmv, fine, step);
                        RowRes::Search(e, m)
                    }
                    RowOp::RefSearch(is_l2, bsize, ry) => {
                        let vf = core::mse_fn_for_bsize(hbd, bsize, xd_bd);
                        let Res::I32(zerr) = self.exec(Op::RowRef(is_l2, ry, vf)) else {
                            unreachable!()
                        };
                        let (merr, _) = self.run_row_search(bsize, kZeroMv, fine, step);
                        RowRes::I32(zerr.min(merr))
                    }
                    RowOp::InterFinalize(ucol, bsize, ry, ruv, mvo) => {
                        self.exec(Op::RowPre(ry as isize, ruv as isize, np as usize));
                        if let Some(mv) = mvo {
                            self.exec(Op::RowFin((
                                ucol * p.unit_w,
                                bsize,
                                mv,
                                p.unit_row * p.unit_w,
                                !dis_rec,
                            )));
                        }
                        RowRes::Unit
                    }
                    RowOp::AdvanceSrc => {
                        self.exec(Op::RowAdv(p.fp_w as isize, p.uv_w as isize, np as usize));
                        RowRes::Unit
                    }
                }
            });
        }

        #[inline]
        pub(super) fn run_info_init(&mut self) -> aom_codec_err_t {
            let (fi_ok, ext_null, sz) = match self.raw {
                RawFp::InfoInit(fi, ext, sz) => (!fi.is_null(), ext.is_null(), sz),
                _ => invalid_state("expected InfoInit"),
            };
            if !fi_ok {
                invalid_state("null firstpass_info");
            }
            core::assert_info_init(!ext_null || sz == 0);
            if ext_null {
                self.exec(Op::InfoInit(true, 0));
                if sz == 0 {
                    AOM_CODEC_OK
                } else {
                    AOM_CODEC_ERROR
                }
            } else {
                if sz < 0 {
                    return AOM_CODEC_ERROR;
                }
                self.exec(Op::InfoInit(false, sz));
                for i in 0..sz {
                    self.exec(Op::InfoAcc(i as isize));
                }
                AOM_CODEC_OK
            }
        }

        #[inline]
        pub(super) fn run_info_move_cur(&mut self) -> aom_codec_err_t {
            match self.raw {
                RawFp::Info(fi) if !fi.is_null() => {}
                _ => invalid_state("expected non-null Info"),
            }
            let Res::Info(_, cur, cnt, past, fut, bsz, _) = self.exec(Op::InfoRead) else {
                unreachable!()
            };
            core::assert_info_counts(fut, past, cnt);
            let Some((c, f, p)) = core::firstpass_info_move_cur(cur, fut, past, bsz) else {
                return AOM_CODEC_ERROR;
            };
            self.exec(Op::InfoCur(c, f, p));
            AOM_CODEC_OK
        }

        #[inline]
        pub(super) fn run_info_pop(&mut self) -> aom_codec_err_t {
            match self.raw {
                RawFp::Info(fi) if !fi.is_null() => {}
                _ => invalid_state("expected non-null Info"),
            }
            let Res::Info(start, _, cnt, past, _, bsz, _) = self.exec(Op::InfoRead) else {
                unreachable!()
            };
            let Some((s, c, p)) = core::firstpass_info_pop_indices(start, cnt, past, bsz) else {
                return AOM_CODEC_ERROR;
            };
            self.exec(Op::InfoStart(s, c, p));
            AOM_CODEC_OK
        }

        #[inline]
        pub(super) fn run_info_push(&mut self) -> aom_codec_err_t {
            match self.raw {
                RawFp::InfoPush(fi, inp) if !fi.is_null() && !inp.is_null() => {}
                _ => invalid_state("expected non-null InfoPush"),
            }
            let Res::Info(start, _, cnt, _, fut, bsz, has_buf) = self.exec(Op::InfoRead) else {
                unreachable!()
            };
            if !has_buf || cnt.checked_add(1).is_none() || fut.checked_add(1).is_none() {
                return AOM_CODEC_ERROR;
            }
            let Some(idx) = core::firstpass_info_push_index(start, cnt, bsz) else {
                return AOM_CODEC_ERROR;
            };
            self.exec(Op::InfoPush(idx as isize));
            AOM_CODEC_OK
        }
    }
}

#[inline(always)]
fn exec_fp(p: env::Ptrs, s: &mut env::State, op: env::Op<'_>) -> env::Res {
    use crate::aom::aom_codec::aom_internal_error as int_err;
    use crate::aom::aom_encoder::aom_codec_pkt_list_add as pkt_add;
    use crate::aom_dsp::aom_convolve::{
        aom_convolve_copy_c as cp8, aom_highbd_convolve_copy_c as cp16,
    };
    use crate::aom_dsp::variance::aom_get_mb_ss_c as mb_ss;
    use crate::av1::common::av1_common_int::{
        assign_frame_buffer_p as set_fb, av1_num_planes as npl, frame_is_intra_only as is_io,
        get_ref_frame_map_idx as midx, get_ref_scale_factors_const as rsf, set_mi_offsets as mio,
        set_mi_row_col as mirc, set_plane_n4 as pln4,
    };
    use crate::av1::common::blockd::{av1_setup_block_planes as blk_pl, is_cur_buf_hbd as hbd};
    use crate::av1::common::reconinter::{
        av1_setup_dst_planes as dst_pl, av1_setup_pre_planes as pre_pl,
    };
    use crate::av1::common::scale::av1_is_scaled as is_sc;
    use crate::av1::encoder::av1_quantize::av1_set_quantizer as set_q;
    use crate::av1::encoder::dwt::av1_haar_ac_sad_mxn_uint8_input as haar;
    use crate::av1::encoder::encodeframe::{
        av1_init_tile_data as init_td, av1_setup_src_planes as src_pl,
    };
    use crate::av1::encoder::encodeframe_utils::{
        av1_alloc_src_diff_buf as alloc_sd, av1_dealloc_src_diff_buf as free_sd,
    };
    use crate::av1::encoder::encodemb::{
        av1_encode_intra_block_plane as enc_in, av1_encode_sby_pass1 as enc_s1,
        av1_foreach_transformed_block_in_plane as txb_fe,
    };
    use crate::av1::encoder::encoder::{
        av1_set_screen_content_options as set_sc, get_ref_frame_yv12_buf as ryv12,
        set_pixels_to_frame_edge as px_e,
    };
    use crate::av1::encoder::encoder_utils::av1_scale_references as sc_refs;
    use crate::av1::encoder::ethread::{
        av1_fp_encode_tiles_row_mt as fp_mt, av1_row_mt_sync_read as mt_r,
        av1_row_mt_sync_read_dummy as mt_rd, av1_row_mt_sync_write as mt_w,
        av1_row_mt_sync_write_dummy as mt_wd,
    };
    use crate::av1::encoder::mcomp::{
        av1_full_pixel_search as full_ps, av1_get_mvpred_sse as mvp_sse,
        av1_make_default_fullpel_ms_params as mk_fms, av1_refresh_search_site_config as ref_ss,
        av1_set_mv_col_limits as mv_cl, av1_set_mv_row_limits as mv_rl,
    };
    use crate::av1::encoder::rd::av1_get_scaled_ref_frame as sc_rf;
    use crate::av1::encoder::reconinter_enc::av1_enc_build_inter_predictor as bld_ip;
    use crate::av1::encoder::speed_features::av1_set_speed_features_framesize_independent as set_sf;
    use crate::platform::{sync_op, SyncOp};
    use ::core::ptr::{null as np, null_mut as nm};
    use ::core::slice::{from_raw_parts as rp, from_raw_parts_mut as rpm};
    use env::{Op as O, Res as R};

    let (c, t, e, f, fms) = (p.c, p.t, p.e, p.f, s.fms.as_mut_ptr());
    let (mut s1, mut s2, mut bm, mut out) = (0u32, 0u32, kZeroFullMv, R::Unit);
    let mut b0 = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    let (ns, dr, py) = (NSTEP as _, DRY_RUN_NORMAL as _, AOM_PLANE_Y);
    let az = core::all_zero_firstpass_stats();
    // SAFETY: `p` pointers were established by `FpEnv::new` and every safe
    // `FpEnv::run_*` method validates variant, non-nullness, capacities, and
    // overflow-safe bounds before calling `exec_fp`. All `cpi`/`cm`/`xd` and
    // self-referential `FIRSTPASS_INFO` accesses use disjoint raw projections.
    unsafe {
        match op {
            O::CpiFn(g) => g(c),
            O::CpiCfg(g) => {
                let (m, q) = (&raw mut (*c).common, (*c).ppi);
                let (tp, x) = (&raw mut (*q).twopass, &raw mut (*c).td.mb);
                let sc = (*tp).stats_buf_ctx;
                (s.cm, s.mp, s.ppi, s.tp) = (m, &raw const (*m).mi_params, q, tp);
                (s.sc, s.x, s.xd) = (sc, x, &raw mut (*x).e_mbd);
                let r = (&(*c).oxcf, &(*m).mi_params, &*(*m).seq_params, &(*m).tiles);
                let i = (
                    (*c).initial_mbs,
                    (*m).width,
                    (*m).height,
                    (*c).ref_frame_flags,
                    (*m).current_frame.frame_number,
                    npl(m),
                    (*c).allocated_tiles,
                );
                let fl = (
                    !(*sc).total_stats.is_null(),
                    (*q).lap_enabled != 0,
                    !(*q).output_pkt_list.is_null(),
                    (*c).use_ducky_encode != 0,
                    (*(*m).error).setjmp != 0,
                    is_io(m) != 0,
                    !(*c).source.is_null(),
                );
                g(r, i, fl);
            }
            O::TpPkt(tot) => {
                let mut pk = core::make_stats_pkt(if tot {
                    (*s.sc).total_stats
                } else {
                    (*s.sc).stats_in_end
                });
                pkt_add((*s.ppi).output_pkt_list, &raw mut pk);
            }
            O::TpWr(v) => (*s.sc).stats_in_end.write(v),
            O::TpPush => {
                av1_firstpass_info_push(&raw mut (*s.tp).firstpass_info, (*s.sc).stats_in_end);
            }
            O::TpAcc(v) => av1_accumulate_stats((*s.sc).total_stats, &raw const v),
            O::TpAdv => {
                (*s.sc).stats_in_end = (*s.sc).stats_in_end.add(1);
                out = R::Bool((*s.sc).stats_in_end >= (*s.sc).stats_in_buf_end);
            }
            O::TpReset => (*s.sc).stats_in_end = (*s.sc).stats_in_start,
            O::TpShift => {
                let (si, st) = ((*c).twopass_frame.stats_in, (*s.sc).stats_in_start);
                let n = (*s.sc).stats_in_end.offset_from(si);
                if n > 0 {
                    ptr::copy(si, st, n as usize);
                }
                ((*c).twopass_frame.stats_in, (*s.sc).stats_in_end) = (st, st.offset(n));
            }
            O::FdFree => av1_free_firstpass_data(&raw mut (*c).firstpass_data),
            O::FdNull => {
                (
                    (*c).firstpass_data.raw_motion_err_list,
                    (*c).firstpass_data.mb_stats,
                ) = (nm(), nm())
            }
            O::FdAlloc(n, sz, st) => {
                let q = aom_calloc(n, sz);
                if st {
                    (*c).firstpass_data.mb_stats = q.cast();
                } else {
                    (*c).firstpass_data.raw_motion_err_list = q.cast();
                }
                out = R::Bool(!q.is_null());
            }
            O::IntErr(m) => int_err((*s.cm).error, AOM_CODEC_MEM_ERROR, m),
            O::WithStM(n, g) => g(rpm((*c).firstpass_data.mb_stats, n)),
            O::WithSt(n, g) => g(rp((*c).firstpass_data.mb_stats, n)),
            O::WithEl(n, g) => g(rp((*c).firstpass_data.raw_motion_err_list, n)),
            O::SetRff(a) => (*c).ref_frame_flags = a,
            O::SetSc => {
                (*s.xd).cur_buf = (*c).source;
                set_sc(c, &raw mut (*s.cm).features);
            }
            O::SetSf => {
                set_sf(c, (*c).oxcf.speed);
                out = R::I32((*c).is_screen_content_type);
            }
            O::SetBs(b) => (*c).fp_block_size = b,
            O::InitTd => {
                init_td(c);
                s.fr = [np(); 3];
                out = R::Bool((*c).mt_info.num_workers > 1);
            }
            O::SrLag(v) => {
                if let Some(a) = v {
                    (*s.tp).sr_update_lag = a;
                }
                out = R::I32((*s.tp).sr_update_lag);
            }
            O::EndFp(u, a) => ((*s.cm).current_frame.frame_number, (*c).ref_frame_flags) = (u, a),
            O::FpScale => {
                sc_refs(c, EIGHTTAP_REGULAR, 0, 0);
                let g = |rf| {
                    if is_sc(rsf(s.cm, rf as _)) != 0 {
                        sc_rf(c, rf) as _
                    } else {
                        ryv12(s.cm, rf as _)
                    }
                };
                s.fr = [g(LAST_FRAME), g(GOLDEN_FRAME), g(LAST2_FRAME)];
                out = R::Pair(
                    i32::from(!s.fr[0].is_null()),
                    i32::from(!s.fr[1].is_null()) | (i32::from(!s.fr[2].is_null()) << 1),
                );
            }
            O::FpFrame(b, qi, k, io, q) => {
                let (sp, tf) = ((*s.cm).seq_params, &raw mut (*(*s.cm).cur_frame).buf);
                mio(s.mp, s.xd, 0, 0);
                ((**(*s.xd).mi).bsize, (*c).rc.frames_to_key) = (b, i32::MAX);
                set_q(s.cm, q.0, q.1, qi, q.2, q.3, q.4, q.5);
                blk_pl(s.xd, (*sp).subsampling_x, (*sp).subsampling_y, k);
                src_pl(s.x, (*c).source, 0, 0, k, b);
                dst_pl(
                    (&raw mut (*s.xd).plane).cast(),
                    (*sp).sb_size,
                    tf,
                    0,
                    0,
                    0,
                    k,
                );
                if !io {
                    pre_pl(s.xd, 0, s.fr[0], 0, 0, np(), k);
                }
                mio(s.mp, s.xd, 0, 0);
                (*s.xd).cfl.store_y = 0;
                out = R::Bool(!tf.is_null());
            }
            O::WithFc(g) => g(&mut *(*s.cm).fc, (*s.cm).quant_params.base_qindex),
            O::FpMtSet(mt) => {
                let m = &raw mut (*c).mt_info.enc_row_mt;
                ((*m).sync_read_ptr, (*m).sync_write_ptr) = if mt {
                    (Some(mt_r as _), Some(mt_w as _))
                } else {
                    (Some(mt_rd as _), Some(mt_wd as _))
                };
                if mt {
                    fp_mt(c);
                } else {
                    alloc_sd(s.cm, s.x);
                }
            }
            O::FpTRng(i) => {
                let ti = &(*(*c).tile_data.offset(i)).tile_info;
                out = R::Pair(ti.mi_row_start, ti.mi_row_end);
            }
            O::FpStRow(i, r, b) => {
                av1_first_pass_row(c, &raw mut (*c).td, (*c).tile_data.offset(i), r, b)
            }
            O::FpFreeSd(k) => free_sd(s.x, k),
            O::FpCpRef(d, sr) => {
                let (di, si, rm) = (
                    midx(s.cm, d as _),
                    midx(s.cm, sr as _),
                    (&raw mut (*s.cm).ref_frame_map).cast::<*mut RefCntBuffer>(),
                );
                if di != INVALID_IDX {
                    set_fb(rm.offset(di as _), *rm.offset(si as _));
                }
            }
            O::FpExt(k) => {
                aom_extend_frame_borders_c(&raw mut (*(*s.cm).cur_frame).buf, k);
                let rm = (&raw mut (*s.cm).ref_frame_map).cast::<*mut RefCntBuffer>();
                set_fb(
                    rm.offset(midx(s.cm, LAST_FRAME as _) as _),
                    (*s.cm).cur_frame,
                );
            }
            O::RowCfg(g) => {
                let (m, x, ti) = (
                    &raw mut (*c).common,
                    &raw mut (*t).mb,
                    &raw const (*e).tile_info,
                );
                (s.cm, s.mp, s.x, s.xd, s.ti) =
                    (m, &raw const (*m).mi_params, x, &raw mut (*x).e_mbd, ti);
                let gr = |rf| {
                    let q = sc_rf(c, rf) as *const YV12_BUFFER_CONFIG;
                    if q.is_null() {
                        ryv12(m, rf as _)
                    } else {
                        q
                    }
                };
                let (tf, lf, gf, l2) = (
                    &(*(*m).cur_frame).buf,
                    gr(LAST_FRAME),
                    gr(GOLDEN_FRAME),
                    gr(LAST2_FRAME),
                );
                (s.refs, s.tb) = ([gf, l2], tf.c2rust_unnamed_4.buffers);
                s.lb = if lf.is_null() {
                    [nm(); 3]
                } else {
                    (*lf).c2rust_unnamed_4.buffers
                };
                let d = (
                    tf.c2rust_unnamed.widths,
                    tf.c2rust_unnamed_0.heights,
                    tf.c2rust_unnamed_3.strides,
                    (*(*c).source).c2rust_unnamed_3.strides[0],
                );
                let fl = (
                    (*m).current_frame.frame_number,
                    is_io(m) != 0,
                    !l2.is_null(),
                    !gf.is_null(),
                );
                let a = (
                    npl(m),
                    hbd(s.xd),
                    (*s.xd).bd,
                    (*c).sf.fp_sf.reduce_mv_step_param,
                    (*m).width,
                    (*m).height,
                );
                let b = (
                    (*(*c).ppi).p_mt_info.num_workers > 1,
                    (*c).is_screen_content_type != 0 && (*m).features.allow_intrabc,
                    (*c).sf.fp_sf.disable_recon != 0,
                    (*c).do_border_pad,
                );
                let r = (
                    &(*m).mi_params,
                    &*ti,
                    &*(*m).seq_params,
                    &(*c).oxcf,
                    &(*c).sf.fp_sf,
                );
                g(r, d, fl, (a, b));
            }
            O::RowBind(off) => {
                let er = &raw const (*c).mt_info.enc_row_mt;
                (s.ms, s.el) = (
                    (*c).firstpass_data.mb_stats.offset(off),
                    (*c).firstpass_data.raw_motion_err_list.offset(off),
                );
                (s.sr, s.sw) = ((*er).sync_read_ptr, (*er).sync_write_ptr);
            }
            O::RowPrep((k, urt, rmi, fh, bdr)) => {
                core::prepare_row_mb(&mut *s.x, &*(*t).firstpass_ctx, k, urt);
                mv_rl(s.mp, &raw mut (*s.x).mv_limits, rmi, fh, bdr);
                src_pl(s.x, (*c).source, rmi, (*s.ti).mi_col_start, k, p.b);
                (*s.x).plane[0].src_diff.write_bytes(0, 256);
            }
            O::RowSync(u, col, n) => {
                if u < 0 {
                    let mx = (*c).mt_info.enc_row_mt.mutex_;
                    sync_op(SyncOp::MutexLock(mx));
                    out = R::Bool((*c).mt_info.enc_row_mt.firstpass_mt_exit);
                    sync_op(SyncOp::MutexUnlock(mx));
                } else if n < 0 {
                    s.sr.unwrap()(&raw mut (*e).row_mt_sync, u, col);
                } else {
                    s.sw.unwrap()(&raw mut (*e).row_mt_sync, u, col, n);
                }
            }
            O::RowMv(m) => {
                if let Some(v) = m {
                    (*e).firstpass_top_mv = v;
                } else {
                    out = R::Mv((*e).firstpass_top_mv);
                }
            }
            O::RowSt(col, v) => {
                if let Some(st) = v {
                    *s.ms.offset(col as _) = st;
                } else {
                    out = R::Stat(*s.ms.offset(col as _));
                }
            }
            O::RowInPrep((uc, bs, yo, uvo, k, qi, r0, c0, mr, mc, w, h, bp)) => {
                mio(s.mp, s.xd, r0, c0);
                for i in 0..k {
                    (*s.xd).plane[i].dst.buf = s.tb[i].offset(if i == 0 { yo } else { uvo } as _);
                }
                ((*s.xd).left_available, (*s.xd).lossless[0]) = (uc != 0, i32::from(qi == 0));
                let (sx, sy) = (
                    (*s.xd).plane[0].subsampling_x,
                    (*s.xd).plane[0].subsampling_y,
                );
                let (bw, bh, pw, ph, pbs) =
                    core::setup_intra_block_fields(&mut **(*s.xd).mi, bs, sx, sy);
                mirc(s.xd, s.ti, r0, bh, c0, bw, mr, mc);
                px_e(s.x, bw, bh, c0, r0, mc, mr, w, h, bp);
                pln4(s.xd, bw, bh, k as _);
                out = R::InPrep(pw, ph, pbs);
            }
            O::RowTxb(pbs, bp) => {
                let mut a = intra_pred_block_pass1_args {
                    seq_params: (*s.cm).seq_params,
                    x: s.x,
                    do_border_pad: bp,
                };
                let cb = Some(first_pass_intra_pred_and_calc_diff as _);
                txb_fe(s.xd, pbs, py, cb, (&raw mut a).cast());
            }
            O::RowCp(pw, ph, hb) => {
                let (sp, dp) = (&(*s.x).plane[0].src, &(*s.xd).plane[0].dst);
                let (sb, ss, db, ds) = (sp.buf, sp.stride as _, dp.buf, dp.stride as _);
                if hb {
                    cp16(sp16(sb) as _, ss, sp16(db), ds, pw, ph);
                } else {
                    cp8(sb, ss, db, ds, pw, ph);
                }
            }
            O::RowRec(bs) => enc_in(c, s.x, bs, 0, dr, 0 as _),
            O::RowMet(hb, dq, hi, fh, fw) => {
                let sb = (*s.x).plane[0].src.buf;
                let lv = if hb {
                    i32::from(*sp16(sb))
                } else {
                    i32::from(*sb)
                };
                let wv = if dq {
                    haar(sb, (*s.x).plane[0].src.stride, hi, fh, fw)
                } else {
                    0
                };
                out = R::Intra(mb_ss((*s.x).plane[0].src_diff) as i32, lv, wv);
            }
            O::RowInter((mc, fw, bdr, ry, sy, cnt, vf)) => {
                let (uls, vf) = ((*c).unscaled_last_source, vf.unwrap());
                (*s.xd).plane[0].pre[0].buf = s.lb[0].offset(ry as _);
                mv_cl(s.mp, &raw mut (*s.x).mv_limits, mc, fw, bdr);
                let (sb, ss, pb, ps) = (
                    (*s.x).plane[0].src.buf,
                    (*s.x).plane[0].src.stride,
                    (*s.xd).plane[0].pre[0].buf,
                    (*s.xd).plane[0].pre[0].stride,
                );
                let (ub, us) = (
                    (*uls).c2rust_unnamed_4.buffers[0].offset(sy as _),
                    (*uls).c2rust_unnamed_3.strides[0],
                );
                vf(sb, ss, pb, ps, &raw mut s1);
                vf(sb, ss, ub, us, &raw mut s2);
                *s.el.offset(cnt as _) = s2 as i32;
                out = R::Pair(s1 as i32, s2 as i32);
            }
            O::RowSites(sm, rs) => {
                if rs < 0 {
                    let sc = (&raw const (*c).mv_search_params.search_site_cfg
                        [SS_CFG_FPF as usize])
                        .cast::<search_site_config>();
                    s.ss = sc;
                    out = R::Pair((*s.xd).plane[0].pre[0].stride, (*sc).stride);
                } else {
                    let cb = (&raw mut (*s.x).search_site_cfg_buf).cast::<search_site_config>();
                    if rs != (*cb.offset(sm as _)).stride {
                        ref_ss(cb, sm, rs);
                    }
                    s.ss = cb.cast_const();
                }
            }
            O::RowSrch((bs, rmv, smv, fi, step)) => {
                fms.write(::core::mem::zeroed());
                mk_fms(fms, c, s.x, bs, &raw const rmv, smv, s.ss, ns, fi);
                out = R::Srch(
                    full_ps(smv, fms, step, nm(), &raw mut bm, &raw mut b0, nm()),
                    bm,
                );
            }
            O::RowSse(bs, bm, rmv) => {
                (*fms).mv_cost_params.ref_mv = &raw const rmv;
                let (mut vf, b) = ((*(*c).ppi).fn_ptr[bs as usize], &(*fms).ms_buffers);
                out = R::I32(mvp_sse(
                    &raw mut (*fms).mv_cost_params,
                    bm,
                    &raw mut vf,
                    b.src,
                    b.ref_0,
                ));
            }
            O::RowRef(l2, ry, vf) => {
                pre_pl(s.xd, 0, s.refs[usize::from(l2)], 0, 0, np(), 1);
                let pb = (*s.xd).plane[0].pre[0].buf.offset(ry as _);
                (*s.xd).plane[0].pre[0].buf = pb;
                let (sb, ss, ps) = (
                    (*s.x).plane[0].src.buf,
                    (*s.x).plane[0].src.stride,
                    (*s.xd).plane[0].pre[0].stride,
                );
                vf.unwrap()(sb, ss, pb, ps, &raw mut s1);
                out = R::I32(s1 as i32);
            }
            O::RowPre(ry, ruv, k) => {
                for i in 0..k {
                    (*s.xd).plane[i].pre[0].buf = s.lb[i].offset(if i == 0 { ry } else { ruv });
                }
            }
            O::RowFin((mc, bs, mv, mr, rec)) => {
                core::setup_inter_mbmi(&mut **(*s.xd).mi, mv);
                if rec {
                    bld_ip(s.cm, s.xd, mr, mc, np(), bs, py, py);
                    enc_s1(c, s.x, bs);
                }
            }
            O::RowAdv(fw, uvw, k) => {
                for i in 0..k {
                    let b = &raw mut (*s.x).plane[i].src.buf;
                    *b = (*b).offset(if i == 0 { fw } else { uvw });
                }
            }
            O::InfoInit(st, sz) => {
                (&raw mut (*f).total_stats).write(az);
                ((*f).start_index, (*f).cur_index, (*f).past_stats_count) = (0, 0, 0);
                let (b, n, k) = if st {
                    ((&raw mut (*f).static_stats_buf).cast(), 49, 0)
                } else {
                    (p.x, sz, sz)
                };
                (
                    (*f).stats_buf,
                    (*f).stats_buf_size,
                    (*f).stats_count,
                    (*f).future_stats_count,
                ) = (b, n, k, k);
            }
            O::InfoAcc(i) => av1_accumulate_stats(&raw mut (*f).total_stats, p.x.offset(i)),
            O::InfoRead => {
                out = R::Info(
                    (*f).start_index,
                    (*f).cur_index,
                    (*f).stats_count,
                    (*f).past_stats_count,
                    (*f).future_stats_count,
                    (*f).stats_buf_size,
                    !(*f).stats_buf.is_null(),
                )
            }
            O::InfoCur(a, b, d) => {
                (
                    (*f).cur_index,
                    (*f).future_stats_count,
                    (*f).past_stats_count,
                ) = (a, b, d)
            }
            O::InfoStart(a, b, d) => {
                ((*f).start_index, (*f).stats_count, (*f).past_stats_count) = (a, b, d)
            }
            O::InfoPush(i) => {
                let v = *p.i;
                (*f).stats_buf.offset(i).write(v);
                ((*f).stats_count, (*f).future_stats_count) =
                    ((*f).stats_count + 1, (*f).future_stats_count + 1);
                av1_accumulate_stats(&raw mut (*f).total_stats, &raw const v);
            }
        }
    }
    out
}

// SAFETY: caller guarantees `firstpass_data` is valid and its pointers were
// allocated by `setup_firstpass_data` or are null.
pub unsafe extern "C-unwind" fn av1_free_firstpass_data(fd: *mut FirstPassData) {
    aom_free((*fd).raw_motion_err_list.cast::<c_void>());
    aom_free((*fd).mb_stats.cast::<c_void>());
    ((*fd).raw_motion_err_list, (*fd).mb_stats) = (ptr::null_mut(), ptr::null_mut());
}

// SAFETY: caller guarantees `tile` points to an initialized `TileInfo`.
pub unsafe extern "C-unwind" fn av1_get_unit_rows_in_tile(
    tile: *const TileInfo,
    fp_block_size: BLOCK_SIZE,
) -> i32 {
    core::get_unit_rows_in_tile((*tile).mi_row_start, (*tile).mi_row_end, fp_block_size)
}

// SAFETY: caller guarantees `tile` points to an initialized `TileInfo`.
pub unsafe extern "C-unwind" fn av1_get_unit_cols_in_tile(
    tile: *const TileInfo,
    fp_block_size: BLOCK_SIZE,
) -> i32 {
    core::get_unit_cols_in_tile((*tile).mi_col_start, (*tile).mi_col_end, fp_block_size)
}

// SAFETY: may run concurrently across tile rows under row-MT. Uses only raw
// field projections into shared `cpi`, `cm`, `tile_data`, `mb_stats`, and
// `raw_motion_err_list`, mutating strictly the block entries owned by
// `(unit_row, unit_col_start..unit_col_start + unit_cols_in_tile)` and the
// thread-local `td`.
pub unsafe extern "C-unwind" fn av1_first_pass_row(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    unit_row: i32,
    fp_block_size: BLOCK_SIZE,
) {
    env::FpEnv::new(env::RawFp::Row(cpi, td, tile_data, unit_row, fp_block_size)).run_row();
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with an active
// `cm->error->setjmp` handler and initialized two-pass stats buffers.
pub unsafe extern "C-unwind" fn av1_noop_first_pass_frame(cpi: *mut AV1_COMP, ts_duration: i64) {
    env::FpEnv::new(env::RawFp::Cpi(cpi)).run_noop(ts_duration);
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with an active
// `cm->error->setjmp` handler, valid source frame, and initialized encoder state.
pub unsafe extern "C-unwind" fn av1_first_pass(cpi: *mut AV1_COMP, ts_duration: i64) {
    env::FpEnv::new(env::RawFp::Cpi(cpi)).run_first_pass(ts_duration);
}

// SAFETY: caller guarantees `firstpass_info` is valid for writes and, when
// `ext_stats_buf` is non-null, it points to `ext_stats_buf_size` initialized
// `FIRSTPASS_STATS`. Uses raw field projections exclusively so the internal
// `stats_buf -> static_stats_buf` self-pointer retains valid provenance.
pub unsafe extern "C-unwind" fn av1_firstpass_info_init(
    fi: *mut FIRSTPASS_INFO,
    ext: *mut FIRSTPASS_STATS,
    ext_sz: i32,
) -> aom_codec_err_t {
    env::FpEnv::new(env::RawFp::InfoInit(fi, ext, ext_sz)).run_info_init()
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`. Accesses fields via raw pointers to preserve the
// `stats_buf` self-pointer provenance.
pub unsafe extern "C-unwind" fn av1_firstpass_info_move_cur_index(
    fi: *mut FIRSTPASS_INFO,
) -> aom_codec_err_t {
    env::FpEnv::new(env::RawFp::Info(fi)).run_info_move_cur()
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`. Accesses fields via raw pointers to preserve the
// `stats_buf` self-pointer provenance.
pub unsafe extern "C-unwind" fn av1_firstpass_info_pop(fi: *mut FIRSTPASS_INFO) -> aom_codec_err_t {
    env::FpEnv::new(env::RawFp::Info(fi)).run_info_pop()
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`.
pub unsafe extern "C-unwind" fn av1_firstpass_info_move_cur_index_and_pop(
    fi: *mut FIRSTPASS_INFO,
) -> aom_codec_err_t {
    match av1_firstpass_info_move_cur_index(fi) {
        AOM_CODEC_OK => av1_firstpass_info_pop(fi),
        err => err,
    }
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init` and `input_stats` is readable. Uses raw field
// accesses to preserve the `stats_buf -> static_stats_buf` self-pointer.
pub unsafe extern "C-unwind" fn av1_firstpass_info_push(
    fi: *mut FIRSTPASS_INFO,
    input_stats: *const FIRSTPASS_STATS,
) -> aom_codec_err_t {
    env::FpEnv::new(env::RawFp::InfoPush(fi, input_stats)).run_info_push()
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`. Accesses fields via raw pointers to preserve the
// `stats_buf` self-pointer provenance.
pub unsafe extern "C-unwind" fn av1_firstpass_info_peek(
    fi: *const FIRSTPASS_INFO,
    off: i32,
) -> *const FIRSTPASS_STATS {
    let f = core::firstpass_info_peek_index;
    let (a, b, c, d) = (
        (*fi).cur_index,
        (*fi).past_stats_count,
        (*fi).future_stats_count,
        (*fi).stats_buf_size,
    );
    f(a, b, c, d, off).map_or(ptr::null(), |i| (*fi).stats_buf.offset(i as _))
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`.
pub unsafe extern "C-unwind" fn av1_firstpass_info_future_count(
    fi: *const FIRSTPASS_INFO,
    offset_from_cur: i32,
) -> i32 {
    core::firstpass_info_future_count((*fi).future_stats_count, offset_from_cur)
}

// SAFETY: caller guarantees `fp_stats` points to an initialized `FIRSTPASS_STATS`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_fp_wavelet_energy_invalid(
    fp_stats: *const FIRSTPASS_STATS,
) -> i32 {
    core::assert_fp_stats_non_null(!fp_stats.is_null());
    i32::from((*fp_stats).frame_avg_wavelet_energy < 0.0)
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;

    use super::*;

    #[test]
    fn firstpass_info_self_pointer_ring_roundtrip_miri_safe() {
        let mut info: Box<FIRSTPASS_INFO> =
            unsafe { Box::from_raw(Box::into_raw(Box::new(::core::mem::zeroed()))) };
        let info_ptr = &raw mut *info;
        unsafe {
            assert_eq!(
                av1_firstpass_info_init(info_ptr, ptr::null_mut(), 0),
                AOM_CODEC_OK
            );
            assert_eq!(av1_firstpass_info_future_count(info_ptr, 0), 0);
            assert!(av1_firstpass_info_peek(info_ptr, 0).is_null());

            for i in 0..5 {
                let mut s = core::zero_firstpass_stats();
                s.frame = i as f64;
                s.intra_error = 100.0 * (i as f64 + 1.0);
                s.coded_error = 50.0 * (i as f64 + 1.0);
                assert_eq!(
                    av1_firstpass_info_push(info_ptr, &raw const s),
                    AOM_CODEC_OK
                );
            }
            assert_eq!(av1_firstpass_info_future_count(info_ptr, 0), 5);
            assert_eq!((*av1_firstpass_info_peek(info_ptr, 0)).frame, 0.0);
            assert_eq!((*av1_firstpass_info_peek(info_ptr, 4)).frame, 4.0);
            assert!(av1_firstpass_info_peek(info_ptr, 5).is_null());

            assert_eq!(av1_firstpass_info_move_cur_index(info_ptr), AOM_CODEC_OK);
            assert_eq!((*av1_firstpass_info_peek(info_ptr, -1)).frame, 0.0);
            assert_eq!((*av1_firstpass_info_peek(info_ptr, 0)).frame, 1.0);
            assert_eq!(
                av1_firstpass_info_move_cur_index_and_pop(info_ptr),
                AOM_CODEC_OK
            );
            assert_eq!((*av1_firstpass_info_peek(info_ptr, 0)).frame, 2.0);
            assert_eq!(av1_firstpass_info_future_count(info_ptr, 0), 3);
        }
    }

    #[test]
    fn twopass_zero_stats_writes_uninit_and_accumulates() {
        let mut a = MaybeUninit::<FIRSTPASS_STATS>::uninit();
        let mut b = MaybeUninit::<FIRSTPASS_STATS>::uninit();
        unsafe {
            av1_twopass_zero_stats(a.as_mut_ptr());
            av1_twopass_zero_stats(b.as_mut_ptr());
        }
        let mut a = unsafe { a.assume_init() };
        let mut b = unsafe { b.assume_init() };
        assert_eq!(a.duration, 1.0);
        assert_eq!(a.cor_coeff, 1.0);
        b.intra_error = 10.0;
        b.coded_error = 5.0;
        unsafe { av1_accumulate_stats(&raw mut a, &raw const b) };
        assert_eq!(a.intra_error, 10.0);
        assert!((a.log_intra_error - 10.0_f64.ln_1p()).abs() < 1e-12);
        assert_eq!(a.duration, 2.0);
    }

    #[test]
    fn raw_motion_error_stdev_and_bsize_helpers() {
        assert_eq!(core::raw_motion_error_stdev(&[]), 0.0);
        assert_eq!(core::raw_motion_error_stdev(&[10, 10, 10]), 0.0);
        assert!((core::raw_motion_error_stdev(&[0, 10]) - 5.0).abs() < 1e-12);

        assert_eq!(core::get_bsize(16, 16, BLOCK_16X16, 0, 0), BLOCK_16X16);
        assert_eq!(core::get_bsize(6, 16, BLOCK_16X16, 1, 0), BLOCK_16X8);
        assert_eq!(core::get_bsize(16, 6, BLOCK_16X16, 0, 1), BLOCK_8X16);
        assert_eq!(core::get_bsize(6, 6, BLOCK_16X16, 1, 1), BLOCK_8X8);
    }

    #[test]
    #[should_panic(expected = "expected non-null Cpi")]
    fn fp_env_rejects_variant_mismatch() {
        let mut e = unsafe { env::FpEnv::new(env::RawFp::Info(ptr::null_mut())) };
        e.run_end_first_pass();
    }

    #[test]
    #[should_panic(expected = "expected non-null Row")]
    fn fp_env_rejects_null_row() {
        let mut e = unsafe {
            env::FpEnv::new(env::RawFp::Row(
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                0,
                BLOCK_16X16,
            ))
        };
        e.run_row();
    }

    #[test]
    fn fp_env_info_overflow_and_zero_buf_size_are_safe() {
        let mut info: Box<FIRSTPASS_INFO> =
            unsafe { Box::from_raw(Box::into_raw(Box::new(::core::mem::zeroed()))) };
        let ip = &raw mut *info;
        let s = core::zero_firstpass_stats();
        // Zero buf_size / null stats_buf must return AOM_CODEC_ERROR cleanly without UB.
        let mut e = unsafe { env::FpEnv::new(env::RawFp::InfoPush(ip, &raw const s)) };
        assert_eq!(e.run_info_push(), AOM_CODEC_ERROR);
        let mut e2 = unsafe { env::FpEnv::new(env::RawFp::Info(ip)) };
        assert_eq!(e2.run_info_pop(), AOM_CODEC_ERROR);
        // Overflow-safe index helpers under extreme i32 values:
        assert_eq!(
            core::firstpass_info_push_index(i32::MAX, 1, i32::MAX),
            Some(1)
        );
        assert_eq!(core::firstpass_info_push_index(0, 0, 0), None);
        assert_eq!(
            core::firstpass_info_move_cur(i32::MAX, 2, i32::MAX, 49),
            None
        );
        assert_eq!(core::firstpass_info_peek_index(0, 0, 1, 0, 0), None);
    }
}
