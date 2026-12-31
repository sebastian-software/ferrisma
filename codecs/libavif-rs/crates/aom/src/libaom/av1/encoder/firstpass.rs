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

use crate::aom::aom_codec::aom_internal_error;
use crate::aom::aom_encoder::aom_codec_pkt_list_add;
use crate::aom_dsp::aom_convolve::{aom_convolve_copy_c, aom_highbd_convolve_copy_c};
use crate::aom_dsp::aom_dsp_rtcd::aom_highbd_10_mse16x16;
#[cfg(target_arch = "aarch64")]
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_highbd_10_mse16x8, aom_highbd_10_mse8x16, aom_highbd_10_mse8x8, aom_highbd_12_mse16x16,
    aom_highbd_12_mse16x8, aom_highbd_12_mse8x16, aom_highbd_12_mse8x8, aom_highbd_8_mse16x16,
    aom_highbd_8_mse16x8, aom_highbd_8_mse8x16, aom_highbd_8_mse8x8,
};
use crate::aom_dsp::variance::aom_get_mb_ss_c;
#[cfg(target_arch = "x86_64")]
use crate::aom_dsp::variance::{
    aom_highbd_10_mse16x8_c, aom_highbd_10_mse8x16_c, aom_highbd_10_mse8x8_c,
    aom_highbd_12_mse16x16_c, aom_highbd_12_mse16x8_c, aom_highbd_12_mse8x16_c,
    aom_highbd_12_mse8x8_c, aom_highbd_8_mse16x16_c, aom_highbd_8_mse16x8_c,
    aom_highbd_8_mse8x16_c, aom_highbd_8_mse8x8_c,
};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::aom_scale::generic::yv12extend::aom_extend_frame_borders_c;
use crate::av1::common::av1_common_int::{
    assign_frame_buffer_p, av1_num_planes, frame_is_intra_only, get_ref_frame_map_idx,
    get_ref_scale_factors_const, set_mi_offsets, set_mi_row_col, set_plane_n4,
};
use crate::av1::common::blockd::{av1_setup_block_planes, is_cur_buf_hbd};
use crate::av1::common::entropy::av1_default_coef_probs;
use crate::av1::common::entropymode::av1_init_mode_probs;
use crate::av1::common::entropymv::av1_init_mv_probs;
use crate::av1::common::mv::{get_fullmv_from_mv, kZeroFullMv, kZeroMv};
use crate::av1::common::reconinter::{av1_setup_dst_planes, av1_setup_pre_planes};
use crate::av1::common::reconintra::av1_predict_intra_block;
use crate::av1::common::scale::av1_is_scaled;
use crate::av1::encoder::av1_quantize::{av1_frame_init_quantizer, av1_set_quantizer};
use crate::av1::encoder::dwt::av1_haar_ac_sad_mxn_uint8_input;
use crate::av1::encoder::encodeframe::{
    av1_alloc_tile_data, av1_init_tile_data, av1_setup_src_planes,
};
use crate::av1::encoder::encodeframe_utils::{av1_alloc_src_diff_buf, av1_dealloc_src_diff_buf};
use crate::av1::encoder::encodemb::{
    av1_encode_intra_block_plane, av1_encode_sby_pass1, av1_foreach_transformed_block_in_plane,
    av1_subtract_txb,
};
use crate::av1::encoder::encoder::{
    av1_ref_frame_flag_list, av1_set_mv_search_params, av1_set_screen_content_options,
    get_ref_frame_yv12_buf, set_pixels_to_frame_edge,
};
use crate::av1::encoder::encoder_utils::{av1_scale_references, release_scaled_references};
use crate::av1::encoder::ethread::{
    av1_fp_encode_tiles_row_mt, av1_row_mt_sync_read, av1_row_mt_sync_read_dummy,
    av1_row_mt_sync_write, av1_row_mt_sync_write_dummy,
};
use crate::av1::encoder::mcomp::{
    av1_full_pixel_search, av1_get_mvpred_sse, av1_make_default_fullpel_ms_params,
    av1_refresh_search_site_config, av1_set_mv_col_limits, av1_set_mv_row_limits,
    search_method_lookup,
};
use crate::av1::encoder::ratectrl::av1_find_qindex;
use crate::av1::encoder::rd::{av1_get_scaled_ref_frame, av1_initialize_rd_consts};
use crate::av1::encoder::reconinter_enc::av1_enc_build_inter_predictor;
use crate::av1::encoder::speed_features::av1_set_speed_features_framesize_independent;
use crate::av1::encoder::superres_scale::av1_setup_frame_size;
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
        if future_count > 1 {
            Some(((cur_index + 1) % buf_size, future_count - 1, past_count + 1))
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
        if stats_count > 0 && past_count > 0 {
            Some((
                (start_index + 1) % buf_size,
                stats_count - 1,
                past_count - 1,
            ))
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
        if stats_count < buf_size {
            Some((start_index + stats_count) % buf_size)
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
        if offset_from_cur >= -past_count && offset_from_cur < future_count {
            Some((cur_index + offset_from_cur) % buf_size)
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
        xd: &mut MACROBLOCKD,
        mbmi: &mut MB_MODE_INFO,
        bsize: BLOCK_SIZE,
        ucol: i32,
        qindex: i32,
    ) -> (i32, i32, i32, i32, BLOCK_SIZE) {
        xd.left_available = ucol != 0;
        xd.lossless[0] = i32::from(qindex == 0);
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
        let pbs = crate::av1::common::blockd::get_plane_block_size(
            bsize,
            xd.plane[0].subsampling_x,
            xd.plane[0].subsampling_y,
        );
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
    pub(super) fn make_y_buf_2d(buf: *mut u8, stride: i32) -> buf_2d {
        buf_2d {
            buf,
            buf0: core::ptr::null_mut(),
            width: 0,
            height: 0,
            stride,
        }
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
    pub(super) fn run_tile_rows(
        tile_rows: i32,
        tile_cols: i32,
        fp_bs: BLOCK_SIZE,
        mut row_range: impl FnMut(isize) -> (i32, i32),
        mut run_row: impl FnMut(isize, i32),
    ) {
        let uh = i32::from(mi_size_high[fp_bs as usize]);
        let uhl2 = i32::from(mi_size_high_log2[fp_bs as usize]);
        for tr in 0..tile_rows {
            for tc in 0..tile_cols {
                let idx = (tr * tile_cols + tc) as isize;
                let (mut r, end) = row_range(idx);
                while r < end {
                    run_row(idx, r >> uhl2);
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

// SAFETY: caller guarantees `stats` is valid for reads and `pktlist`, if
// non-null, is a valid `aom_codec_pkt_list`.
#[inline]
unsafe fn output_stats(stats: *mut FIRSTPASS_STATS, pktlist: *mut aom_codec_pkt_list) {
    if !pktlist.is_null() {
        let mut pkt = core::make_stats_pkt(stats);
        aom_codec_pkt_list_add(pktlist, &raw mut pkt);
    }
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
    let frame_val = *frame;
    core::accumulate_stats(&mut *section, &frame_val);
}

// SAFETY: caller guarantees `cpi` points to an initialized `AV1_COMP` with
// valid `ppi` and `ppi->twopass.stats_buf_ctx`.
pub unsafe extern "C-unwind" fn av1_end_first_pass(cpi: *mut AV1_COMP) {
    let ppi = (*cpi).ppi;
    let total_stats = (*(*ppi).twopass.stats_buf_ctx).total_stats;
    if !total_stats.is_null() && (*ppi).lap_enabled == 0 {
        output_stats(total_stats, (*ppi).output_pkt_list);
    }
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
    plane: i32,
    _block: i32,
    blk_row: i32,
    blk_col: i32,
    plane_bsize: BLOCK_SIZE,
    tx_size: TX_SIZE,
    arg: *mut c_void,
) {
    let args = &*arg.cast::<intra_pred_block_pass1_args>();
    let (x, xd, sp) = (args.x, &raw mut (*args.x).e_mbd, &*args.seq_params);
    let (pd, p) = (&(*xd).plane[plane as usize], &(*x).plane[plane as usize]);
    let (doff, soff) = core::intra_pred_offsets(blk_row, blk_col, pd.dst.stride, p.src.stride);
    av1_predict_intra_block(
        xd,
        sp.sb_size,
        i32::from(sp.enable_intra_edge_filter),
        i32::from(pd.width),
        i32::from(pd.height),
        tx_size,
        (**(*xd).mi).mode,
        0,
        0,
        FILTER_INTRA_MODES as FILTER_INTRA_MODE,
        p.src.buf.offset(soff),
        p.src.stride,
        pd.dst.buf.offset(doff),
        pd.dst.stride,
        blk_col,
        blk_row,
        plane,
    );
    av1_subtract_txb(
        x,
        plane,
        plane_bsize,
        blk_col,
        blk_row,
        tx_size,
        DCT_DCT as _,
        args.do_border_pad,
    );
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with initialized
// `ppi->twopass.stats_buf_ctx` and `stats` is initialized.
unsafe fn update_firstpass_stats(
    cpi: *mut AV1_COMP,
    stats: &FRAME_STATS,
    raw_err_stdev: f64,
    frame_number: i32,
    ts_duration: i64,
    fp_block_size: BLOCK_SIZE,
) -> FIRSTPASS_STATS {
    let (ppi, cm) = ((*cpi).ppi, &raw const (*cpi).common);
    let (twopass, sc) = (&raw mut (*ppi).twopass, (*ppi).twopass.stats_buf_ctx);
    let nmbs = core::effective_num_mbs(
        (*cpi).oxcf.resize_cfg.resize_mode,
        (*cpi).initial_mbs,
        (*cm).mi_params.MBs,
    );
    let fps = core::build_firstpass_stats(
        stats,
        raw_err_stdev,
        frame_number,
        ts_duration,
        nmbs,
        fp_block_size,
        (*cm).width,
        (*cm).height,
    );
    let cur = (*sc).stats_in_end;
    cur.write(fps);
    if (*ppi).lap_enabled == 0 {
        output_stats(cur, (*ppi).output_pkt_list);
    } else {
        av1_firstpass_info_push(&raw mut (*twopass).firstpass_info, cur);
    }
    if !(*sc).total_stats.is_null() {
        av1_accumulate_stats((*sc).total_stats, &raw const fps);
    }
    (*sc).stats_in_end = cur.offset(1);
    if (*cpi).use_ducky_encode == 0 && (*sc).stats_in_end >= (*sc).stats_in_buf_end {
        if (*cpi).oxcf.pass == AOM_RC_FIRST_PASS {
            (*sc).stats_in_end = (*sc).stats_in_start;
        } else if (*ppi).lap_enabled != 0 {
            let n = (*sc)
                .stats_in_end
                .offset_from((*cpi).twopass_frame.stats_in) as i32;
            if n > 0 {
                ptr::copy(
                    (*cpi).twopass_frame.stats_in,
                    (*sc).stats_in_start,
                    n as usize,
                );
            }
            ((*cpi).twopass_frame.stats_in, (*sc).stats_in_end) = (
                (*sc).stats_in_start,
                (*sc).stats_in_start.offset(n as isize),
            );
        }
    }
    fps
}

// SAFETY: caller guarantees `cm` has an active `error->setjmp` handler and
// `firstpass_data` is writable with non-negative `unit_rows`, `unit_cols`.
unsafe fn setup_firstpass_data(
    cm: *mut AV1_COMMON,
    fd: *mut FirstPassData,
    unit_rows: i32,
    unit_cols: i32,
) {
    ((*fd).raw_motion_err_list, (*fd).mb_stats) = (ptr::null_mut(), ptr::null_mut());
    let count = (unit_rows * unit_cols) as usize;
    let alloc = |sz: usize, line: u32, msg: &'static [u8]| -> *mut c_void {
        core::assert_setjmp_firstpass_data((*(*cm).error).setjmp != 0, line);
        let p = aom_calloc(count, sz);
        if p.is_null() {
            aom_internal_error((*cm).error, AOM_CODEC_MEM_ERROR, msg.as_ptr().cast());
        }
        p
    };
    (*fd).raw_motion_err_list = alloc(
        ::core::mem::size_of::<i32>(),
        1102,
        b"Failed to allocate firstpass_data->raw_motion_err_list\0",
    ) as *mut i32;
    (*fd).mb_stats = alloc(
        ::core::mem::size_of::<FRAME_STATS>(),
        1105,
        b"Failed to allocate firstpass_data->mb_stats\0",
    ) as *mut FRAME_STATS;
    if count > 0 {
        for slot in ::core::slice::from_raw_parts_mut((*fd).mb_stats, count) {
            slot.image_data_start_row = INVALID_ROW;
        }
    }
}

// SAFETY: caller guarantees `firstpass_data` is valid and its pointers were
// allocated by `setup_firstpass_data` or are null.
pub unsafe extern "C-unwind" fn av1_free_firstpass_data(firstpass_data: *mut FirstPassData) {
    aom_free((*firstpass_data).raw_motion_err_list.cast::<c_void>());
    (*firstpass_data).raw_motion_err_list = ptr::null_mut();
    aom_free((*firstpass_data).mb_stats.cast::<c_void>());
    (*firstpass_data).mb_stats = ptr::null_mut();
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
// thread-local `td`. Synchronization of `firstpass_top_mv` and
// `firstpass_mt_exit` follows `sync_read_ptr`/`sync_write_ptr` and `mutex_`.
pub unsafe extern "C-unwind" fn av1_first_pass_row(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    tile_data: *mut TileDataEnc,
    unit_row: i32,
    fp_block_size: BLOCK_SIZE,
) {
    let (x, cm, tile) = (
        &raw mut (*td).mb,
        &raw mut (*cpi).common,
        &raw const (*tile_data).tile_info,
    );
    let (mi_params, seq_params, xd) = (
        &raw const (*cm).mi_params,
        (*cm).seq_params,
        &raw mut (*x).e_mbd,
    );
    let (num_planes, this_f) = (av1_num_planes(cm), &raw mut (*(*cm).cur_frame).buf);
    let get_ref = |rf: i32| -> *const YV12_BUFFER_CONFIG {
        let s = av1_get_scaled_ref_frame(cpi, rf) as *const YV12_BUFFER_CONFIG;
        if s.is_null() {
            get_ref_frame_yv12_buf(cm, rf as _)
        } else {
            s
        }
    };
    let (last_f, gold_f, last2_f) = (
        get_ref(LAST_FRAME),
        get_ref(GOLDEN_FRAME),
        get_ref(LAST2_FRAME),
    );
    let params = core::RowParams::extract(
        &*mi_params,
        &*tile,
        &*seq_params,
        &*(&raw const (*cpi).oxcf),
        &*(&raw const (*cpi).sf.fp_sf),
        (
            (*this_f).c2rust_unnamed.c2rust_unnamed.y_width,
            (*this_f).c2rust_unnamed.c2rust_unnamed.uv_width,
            (*this_f).c2rust_unnamed_0.c2rust_unnamed.y_height,
            (*this_f).c2rust_unnamed_0.c2rust_unnamed.uv_height,
            (*this_f).c2rust_unnamed_3.c2rust_unnamed.y_stride,
            (*this_f).c2rust_unnamed_3.c2rust_unnamed.uv_stride,
        ),
        (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride,
        fp_block_size,
        unit_row,
        (*cm).current_frame.frame_number,
        (
            frame_is_intra_only(cm) != 0,
            !last2_f.is_null(),
            !gold_f.is_null(),
        ),
    );
    let qindex = av1_find_qindex(FIRST_PASS_Q, params.bit_depth, 0, QINDEX_RANGE - 1);
    let (enc_row_mt, row_mt_sync) = (
        &raw mut (*cpi).mt_info.enc_row_mt,
        &raw mut (*tile_data).row_mt_sync,
    );
    let mb_stats = (*cpi).firstpass_data.mb_stats.offset(params.row_off);
    let raw_err_list = (*cpi)
        .firstpass_data
        .raw_motion_err_list
        .offset(params.row_off);
    let first_top_mv = &raw mut (*tile_data).firstpass_top_mv;
    core::prepare_row_mb(
        &mut *x,
        &*(*td).firstpass_ctx,
        num_planes,
        params.unit_row_in_tile,
    );
    av1_set_mv_row_limits(
        mi_params,
        &raw mut (*x).mv_limits,
        unit_row << params.unit_h_l2,
        params.fp_h >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    av1_setup_src_planes(
        x,
        (*cpi).source,
        unit_row << params.unit_h_l2,
        (*tile).mi_col_start,
        num_planes,
        fp_block_size,
    );
    (*x).plane[0].src_diff.write_bytes(0, 256);
    let (sync_r, sync_w) = (
        (*enc_row_mt).sync_read_ptr.unwrap(),
        (*enc_row_mt).sync_write_ptr.unwrap(),
    );
    let (has_workers, hbd, xd_bd) = (
        (*(*cpi).ppi).p_mt_info.num_workers > 1,
        is_cur_buf_hbd(xd),
        (*xd).bd,
    );
    let pred_err = |bsize: BLOCK_SIZE, ref_b: *const buf_2d| -> i32 {
        let mut sse = 0u32;
        let src = &raw const (*x).plane[0].src;
        core::mse_fn_for_bsize(hbd, bsize, xd_bd).unwrap()(
            (*src).buf,
            (*src).stride,
            (*ref_b).buf,
            (*ref_b).stride,
            &raw mut sse,
        );
        sse as i32
    };
    let (ty, tu, tv) = (
        (*this_f).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
        (*this_f).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
        (*this_f).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
    );
    let (ly, lu, lv) = if last_f.is_null() {
        (ptr::null_mut(), ptr::null_mut(), ptr::null_mut())
    } else {
        (
            (*last_f).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
            (*last_f).c2rust_unnamed_4.c2rust_unnamed.u_buffer,
            (*last_f).c2rust_unnamed_4.c2rust_unnamed.v_buffer,
        )
    };
    let (ms_step, ms_fine) = (
        (*cpi).sf.fp_sf.reduce_mv_step_param + core::get_search_range((*cm).width, (*cm).height),
        i32::from((*cpi).is_screen_content_type != 0 && (*cm).features.allow_intrabc),
    );
    let run_ms = |bsize: BLOCK_SIZE, ref_mv: MV| -> (i32, FULLPEL_MV) {
        let start_mv = get_fullmv_from_mv(&raw const ref_mv);
        let ref_s = (*xd).plane[0].pre[0].stride;
        let sc = (&raw const (*cpi).mv_search_params.search_site_cfg[SS_CFG_FPF as usize])
            .cast::<search_site_config>();
        let sites = if ref_s == (*sc).stride {
            sc
        } else {
            let sm = search_method_lookup[NSTEP as usize];
            core::assert_search_method_idempotent(search_method_lookup[sm as usize] == sm);
            let cb = (&raw mut (*x).search_site_cfg_buf).cast::<search_site_config>();
            if ref_s != (*cb.offset(sm as isize)).stride {
                av1_refresh_search_site_config(cb, sm, ref_s);
            }
            cb.cast_const()
        };
        let (mut mp, mut bm, mut st) = (
            ::core::mem::zeroed(),
            kZeroFullMv,
            FULLPEL_MV_STATS {
                err_cost: 0,
                distortion: 0,
                sse: 0,
            },
        );
        av1_make_default_fullpel_ms_params(
            &raw mut mp,
            cpi,
            x,
            bsize,
            &raw const ref_mv,
            start_mv,
            sites,
            NSTEP as _,
            ms_fine,
        );
        let mut err = av1_full_pixel_search(
            start_mv,
            &raw mut mp,
            ms_step,
            ptr::null_mut(),
            &raw mut bm,
            &raw mut st,
            ptr::null_mut(),
        );
        if err < i32::MAX {
            let mut vf = (*(*cpi).ppi).fn_ptr[bsize as usize];
            err = av1_get_mvpred_sse(
                &raw mut mp.mv_cost_params,
                bm,
                &raw mut vf,
                mp.ms_buffers.src,
                mp.ms_buffers.ref_0,
            ) + NEW_MV_MODE_PENALTY;
        }
        (err, bm)
    };
    core::first_pass_row_core(&params, |op| {
        use core::{RowOp, RowRes};
        match op {
            RowOp::SyncRead(c) => {
                sync_r(row_mt_sync, params.unit_row_in_tile, c);
                let mut exit = false;
                if has_workers {
                    crate::platform::sync_op(crate::platform::SyncOp::MutexLock(
                        (*enc_row_mt).mutex_,
                    ));
                    exit = (*enc_row_mt).firstpass_mt_exit;
                    crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock(
                        (*enc_row_mt).mutex_,
                    ));
                }
                RowRes::Bool(exit)
            }
            RowOp::SyncWrite(c) => {
                sync_w(
                    row_mt_sync,
                    params.unit_row_in_tile,
                    c,
                    params.unit_cols_in_tile,
                );
                RowRes::Unit
            }
            RowOp::ReadTopMv => RowRes::Mv(*first_top_mv),
            RowOp::WriteTopMv(m) => {
                *first_top_mv = m;
                RowRes::Unit
            }
            RowOp::ReadStat(c) => RowRes::Stat(*mb_stats.offset(c as isize)),
            RowOp::WriteStat(c, s) => {
                *mb_stats.offset(c as isize) = s;
                RowRes::Unit
            }
            RowOp::IntraBlock(ucol, bsize, y_off, uv_off) => {
                set_mi_offsets(
                    mi_params,
                    xd,
                    unit_row * params.unit_w,
                    ucol * params.unit_w,
                );
                (*xd).plane[0].dst.buf = ty.offset(y_off as isize);
                if num_planes > 1 {
                    ((*xd).plane[1].dst.buf, (*xd).plane[2].dst.buf) =
                        (tu.offset(uv_off as isize), tv.offset(uv_off as isize));
                }
                let mbmi = *(*xd).mi;
                let (bw, bh, pw, ph, pbs) =
                    core::setup_intra_block_fields(&mut *xd, &mut *mbmi, bsize, ucol, qindex);
                set_mi_row_col(
                    xd,
                    tile,
                    unit_row * params.unit_w,
                    bh,
                    ucol * params.unit_w,
                    bw,
                    params.mi_rows,
                    params.mi_cols,
                );
                set_pixels_to_frame_edge(
                    x,
                    bw,
                    bh,
                    ucol * params.unit_w,
                    unit_row * params.unit_w,
                    params.mi_cols,
                    params.mi_rows,
                    (*cm).width,
                    (*cm).height,
                    (*cpi).do_border_pad,
                );
                set_plane_n4(xd, bw, bh, num_planes);
                if (*cpi).sf.fp_sf.disable_recon != 0 {
                    core::assert_bsize_valid(bsize);
                    let mut args = intra_pred_block_pass1_args {
                        seq_params,
                        x,
                        do_border_pad: (*cpi).do_border_pad,
                    };
                    av1_foreach_transformed_block_in_plane(
                        xd,
                        pbs,
                        AOM_PLANE_Y,
                        Some(first_pass_intra_pred_and_calc_diff),
                        (&raw mut args).cast(),
                    );
                    let (src, ss, dst, ds) = (
                        (*x).plane[0].src.buf,
                        (*x).plane[0].src.stride,
                        (*xd).plane[0].dst.buf,
                        (*xd).plane[0].dst.stride,
                    );
                    if params.use_hbd {
                        aom_highbd_convolve_copy_c(
                            CONVERT_TO_SHORTPTR(src) as *const u16,
                            ss as isize,
                            CONVERT_TO_SHORTPTR(dst),
                            ds as isize,
                            pw,
                            ph,
                        );
                    } else {
                        aom_convolve_copy_c(src, ss as isize, dst, ds as isize, pw, ph);
                    }
                } else {
                    av1_encode_intra_block_plane(cpi, x, bsize, 0, DRY_RUN_NORMAL as _, 0 as _);
                }
                let raw_err = aom_get_mb_ss_c((*x).plane[0].src_diff) as i32;
                let lvl = if params.use_hbd {
                    i32::from(*CONVERT_TO_SHORTPTR((*x).plane[0].src.buf))
                } else {
                    i32::from(*(*x).plane[0].src.buf)
                };
                let wav = if params.deltaq_perceptual {
                    av1_haar_ac_sad_mxn_uint8_input(
                        (*x).plane[0].src.buf,
                        (*x).plane[0].src.stride,
                        hbd,
                        params.fp_h / 8,
                        params.fp_w / 8,
                    )
                } else {
                    0
                };
                RowRes::Intra(raw_err, lvl, wav)
            }
            RowOp::InterInit(ucol, bsize, ry, sy, cnt) => {
                (*xd).plane[0].pre[0].buf = ly.offset(ry as isize);
                av1_set_mv_col_limits(
                    mi_params,
                    &raw mut (*x).mv_limits,
                    ucol * params.unit_w,
                    params.fp_w >> MI_SIZE_LOG2,
                    (*cpi).oxcf.border_in_pixels,
                );
                let me = pred_err(bsize, &raw const (*xd).plane[0].pre[0]);
                let uls = (*cpi).unscaled_last_source;
                let b2d = core::make_y_buf_2d(
                    (*uls)
                        .c2rust_unnamed_4
                        .c2rust_unnamed
                        .y_buffer
                        .offset(sy as isize),
                    (*uls).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                );
                let rme = pred_err(bsize, &raw const b2d);
                *raw_err_list.offset(cnt as isize) = rme;
                RowRes::InterInit(me, rme)
            }
            RowOp::MotionSearch(bsize, ref_mv) => {
                let (e, m) = run_ms(bsize, ref_mv);
                RowRes::Search(e, m)
            }
            RowOp::RefSearch(is_l2, bsize, ry) => {
                av1_setup_pre_planes(
                    xd,
                    0,
                    if is_l2 { last2_f } else { gold_f },
                    0,
                    0,
                    ptr::null(),
                    1,
                );
                (*xd).plane[0].pre[0].buf = (*xd).plane[0].pre[0].buf.offset(ry as isize);
                RowRes::I32(
                    pred_err(bsize, &raw const (*xd).plane[0].pre[0]).min(run_ms(bsize, kZeroMv).0),
                )
            }
            RowOp::InterFinalize(ucol, bsize, ry, ruv, mv_opt) => {
                (*xd).plane[0].pre[0].buf = ly.offset(ry as isize);
                if num_planes > 1 {
                    ((*xd).plane[1].pre[0].buf, (*xd).plane[2].pre[0].buf) =
                        (lu.offset(ruv as isize), lv.offset(ruv as isize));
                }
                if let Some(bmv) = mv_opt {
                    core::setup_inter_mbmi(&mut **(*xd).mi, bmv);
                    if (*cpi).sf.fp_sf.disable_recon == 0 {
                        av1_enc_build_inter_predictor(
                            cm,
                            xd,
                            unit_row * params.unit_w,
                            ucol * params.unit_w,
                            ptr::null(),
                            bsize,
                            AOM_PLANE_Y,
                            AOM_PLANE_Y,
                        );
                        av1_encode_sby_pass1(cpi, x, bsize);
                    }
                }
                RowRes::Unit
            }
            RowOp::AdvanceSrc => {
                (*x).plane[0].src.buf = (*x).plane[0].src.buf.offset(params.fp_w as isize);
                if num_planes > 1 {
                    (*x).plane[1].src.buf = (*x).plane[1].src.buf.offset(params.uv_w as isize);
                    (*x).plane[2].src.buf = (*x).plane[2].src.buf.offset(params.uv_w as isize);
                }
                RowRes::Unit
            }
        }
    });
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with an active
// `cm->error->setjmp` handler and initialized two-pass stats buffers.
pub unsafe extern "C-unwind" fn av1_noop_first_pass_frame(cpi: *mut AV1_COMP, ts_duration: i64) {
    let cm = &raw mut (*cpi).common;
    let (ur, uc) = core::compute_unit_grid(
        (*cm).mi_params.mb_rows,
        (*cm).mi_params.mb_cols,
        (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width,
        (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height,
        BLOCK_16X16,
    );
    setup_firstpass_data(cm, &raw mut (*cpi).firstpass_data, ur, uc);
    let cnt = (ur * uc) as usize;
    let stats = core::accumulate_frame_stats(if cnt > 0 {
        ::core::slice::from_raw_parts((*cpi).firstpass_data.mb_stats, cnt)
    } else {
        &[]
    });
    av1_free_firstpass_data(&raw mut (*cpi).firstpass_data);
    update_firstpass_stats(
        cpi,
        &stats,
        1.0,
        (*cm).current_frame.frame_number as i32,
        ts_duration,
        BLOCK_16X16,
    );
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with an active
// `cm->error->setjmp` handler, valid source frame, and initialized encoder state.
pub unsafe extern "C-unwind" fn av1_first_pass(cpi: *mut AV1_COMP, ts_duration: i64) {
    let (x, cm) = (&raw mut (*cpi).td.mb, &raw mut (*cpi).common);
    let (mi_params, seq_params, xd) = (
        &raw const (*cm).mi_params,
        (*cm).seq_params,
        &raw mut (*x).e_mbd,
    );
    let (num_planes, intra_only) = (av1_num_planes(cm), frame_is_intra_only(cm) != 0);
    let qindex = av1_find_qindex(FIRST_PASS_Q, (*seq_params).bit_depth, 0, QINDEX_RANGE - 1);
    let ref_flags_bak = (*cpi).ref_frame_flags;
    (*cpi).ref_frame_flags = core::first_pass_ref_flags();
    if intra_only {
        core::assert_first_pass_source(!(*cpi).source.is_null());
        (*xd).cur_buf = (*cpi).source;
        av1_set_screen_content_options(cpi, &raw mut (*cm).features);
    }
    av1_set_speed_features_framesize_independent(cpi, (*cpi).oxcf.speed);
    let fp_bs = core::get_fp_block_size((*cpi).is_screen_content_type);
    let (ur, uc) = core::compute_unit_grid(
        (*mi_params).mb_rows,
        (*mi_params).mb_cols,
        (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width,
        (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height,
        fp_bs,
    );
    (*cpi).fp_block_size = fp_bs;
    setup_firstpass_data(cm, &raw mut (*cpi).firstpass_data, ur, uc);
    let (tile_cols, tile_rows) = ((*cm).tiles.cols, (*cm).tiles.rows);
    if (*cpi).allocated_tiles != tile_cols * tile_rows {
        av1_alloc_tile_data(cpi);
    }
    av1_init_tile_data(cpi);
    let (mut last_f, mut gold_f, mut last2_f) = (ptr::null(), ptr::null(), ptr::null());
    if !intra_only {
        av1_scale_references(cpi, EIGHTTAP_REGULAR, 0, 0);
        let sel = |rf: i32| -> *const YV12_BUFFER_CONFIG {
            if av1_is_scaled(get_ref_scale_factors_const(cm, rf as _)) != 0 {
                av1_get_scaled_ref_frame(cpi, rf) as *const _
            } else {
                get_ref_frame_yv12_buf(cm, rf as _)
            }
        };
        (last_f, gold_f, last2_f) = (sel(LAST_FRAME), sel(GOLDEN_FRAME), sel(LAST2_FRAME));
    }
    let this_f = &raw mut (*(*cm).cur_frame).buf;
    core::assert_first_pass_frames(!this_f.is_null(), intra_only || !last_f.is_null());
    av1_setup_frame_size(cpi);
    av1_set_mv_search_params(cpi);
    set_mi_offsets(mi_params, xd, 0, 0);
    (**(*xd).mi).bsize = fp_bs;
    (*cpi).rc.frames_to_key = i32::MAX;
    let qc = &raw const (*cpi).oxcf.q_cfg;
    av1_set_quantizer(
        cm,
        (*qc).qm_minlevel,
        (*qc).qm_maxlevel,
        qindex,
        i32::from((*qc).enable_chroma_deltaq),
        i32::from((*qc).enable_hdr_deltaq),
        u32::from((*cpi).oxcf.mode) == ALLINTRA,
        (*cpi).oxcf.tune_cfg.tuning,
    );
    av1_setup_block_planes(
        xd,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        num_planes,
    );
    av1_setup_src_planes(x, (*cpi).source, 0, 0, num_planes, fp_bs);
    av1_setup_dst_planes(
        (&raw mut (*xd).plane).cast(),
        (*seq_params).sb_size,
        this_f,
        0,
        0,
        0,
        num_planes,
    );
    if !intra_only {
        av1_setup_pre_planes(xd, 0, last_f, 0, 0, ptr::null(), num_planes);
    }
    set_mi_offsets(mi_params, xd, 0, 0);
    (*xd).cfl.store_y = 0;
    av1_frame_init_quantizer(cpi);
    av1_default_coef_probs(&mut *(*cm).fc, (*cm).quant_params.base_qindex);
    av1_init_mode_probs(&mut *(*cm).fc);
    av1_init_mv_probs(&mut *(*cm).fc);
    av1_initialize_rd_consts(cpi);
    let erm = &raw mut (*cpi).mt_info.enc_row_mt;
    if (*cpi).mt_info.num_workers > 1 {
        (*erm).sync_read_ptr = Some(av1_row_mt_sync_read);
        (*erm).sync_write_ptr = Some(av1_row_mt_sync_write);
        av1_fp_encode_tiles_row_mt(cpi);
    } else {
        (*erm).sync_read_ptr = Some(av1_row_mt_sync_read_dummy);
        (*erm).sync_write_ptr = Some(av1_row_mt_sync_write_dummy);
        av1_alloc_src_diff_buf(cm, x);
        core::run_tile_rows(
            tile_rows,
            tile_cols,
            fp_bs,
            |idx| {
                let ti = &(*(*cpi).tile_data.offset(idx)).tile_info;
                (ti.mi_row_start, ti.mi_row_end)
            },
            |idx, urow| {
                av1_first_pass_row(
                    cpi,
                    &raw mut (*cpi).td,
                    (*cpi).tile_data.offset(idx),
                    urow,
                    fp_bs,
                )
            },
        );
    }
    let cnt = (ur * uc) as usize;
    let mut stats = core::accumulate_frame_stats(if cnt > 0 {
        ::core::slice::from_raw_parts((*cpi).firstpass_data.mb_stats, cnt)
    } else {
        &[]
    });
    let stdev = if intra_only || cnt == 0 {
        0.0
    } else {
        core::raw_motion_error_stdev(::core::slice::from_raw_parts(
            (*cpi).firstpass_data.raw_motion_err_list,
            cnt,
        ))
    };
    av1_free_firstpass_data(&raw mut (*cpi).firstpass_data);
    av1_dealloc_src_diff_buf(x, num_planes);
    let nmbs16 = core::effective_num_mbs(
        (*cpi).oxcf.resize_cfg.resize_mode,
        (*cpi).initial_mbs,
        (*mi_params).MBs,
    );
    core::finalize_frame_stats(&mut stats, ur, uc, core::get_num_mbs(fp_bs, nmbs16));
    let frame_number = (*cm).current_frame.frame_number;
    let fps = update_firstpass_stats(cpi, &stats, stdev, frame_number as i32, ts_duration, fp_bs);
    let (twopass, rmap) = (
        &raw mut (*(*cpi).ppi).twopass,
        (&raw mut (*cm).ref_frame_map).cast::<*mut RefCntBuffer>(),
    );
    let copy_ref = |dst_rf: i32, src_idx: i32| {
        let di = get_ref_frame_map_idx(cm, dst_rf as _);
        if di != INVALID_IDX {
            assign_frame_buffer_p(rmap.offset(di as isize), *rmap.offset(src_idx as isize));
        }
    };
    if fps.pcnt_inter < 0.2 && !last2_f.is_null() {
        copy_ref(LAST2_FRAME, get_ref_frame_map_idx(cm, GOLDEN_FRAME as _));
    }
    if core::should_update_sr_ref(
        (*twopass).sr_update_lag,
        frame_number,
        fps.pcnt_inter,
        fps.intra_error,
        fps.coded_error,
    ) {
        if !gold_f.is_null() {
            copy_ref(GOLDEN_FRAME, get_ref_frame_map_idx(cm, LAST_FRAME as _));
        }
        (*twopass).sr_update_lag = 1;
    } else {
        (*twopass).sr_update_lag += 1;
    }
    aom_extend_frame_borders_c(this_f, num_planes);
    let last_idx = get_ref_frame_map_idx(cm, LAST_FRAME as _);
    assign_frame_buffer_p(rmap.offset(last_idx as isize), (*cm).cur_frame);
    if frame_number == 0 {
        copy_ref(GOLDEN_FRAME, last_idx);
        copy_ref(LAST2_FRAME, last_idx);
    }
    ((*cm).current_frame.frame_number, (*cpi).ref_frame_flags) =
        (frame_number.wrapping_add(1), ref_flags_bak);
    if !intra_only {
        release_scaled_references(cpi);
    }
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
    core::assert_info_init(!ext.is_null() || ext_sz == 0);
    (&raw mut (*fi).total_stats).write(core::all_zero_firstpass_stats());
    ((*fi).start_index, (*fi).cur_index, (*fi).past_stats_count) = (0, 0, 0);
    if ext.is_null() {
        (*fi).stats_buf = (&raw mut (*fi).static_stats_buf).cast();
        (
            (*fi).stats_buf_size,
            (*fi).stats_count,
            (*fi).future_stats_count,
        ) = (49, 0, 0);
        if ext_sz == 0 {
            AOM_CODEC_OK
        } else {
            AOM_CODEC_ERROR
        }
    } else {
        (
            (*fi).stats_buf,
            (*fi).stats_buf_size,
            (*fi).stats_count,
            (*fi).future_stats_count,
        ) = (ext, ext_sz, ext_sz, ext_sz);
        for i in 0..ext_sz as isize {
            av1_accumulate_stats(&raw mut (*fi).total_stats, ext.offset(i));
        }
        AOM_CODEC_OK
    }
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`. Accesses fields via raw pointers to preserve the
// `stats_buf` self-pointer provenance.
pub unsafe extern "C-unwind" fn av1_firstpass_info_move_cur_index(
    fi: *mut FIRSTPASS_INFO,
) -> aom_codec_err_t {
    core::assert_info_counts(
        (*fi).future_stats_count,
        (*fi).past_stats_count,
        (*fi).stats_count,
    );
    let Some((c, f, p)) = core::firstpass_info_move_cur(
        (*fi).cur_index,
        (*fi).future_stats_count,
        (*fi).past_stats_count,
        (*fi).stats_buf_size,
    ) else {
        return AOM_CODEC_ERROR;
    };
    (
        (*fi).cur_index,
        (*fi).future_stats_count,
        (*fi).past_stats_count,
    ) = (c, f, p);
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`. Accesses fields via raw pointers to preserve the
// `stats_buf` self-pointer provenance.
pub unsafe extern "C-unwind" fn av1_firstpass_info_pop(fi: *mut FIRSTPASS_INFO) -> aom_codec_err_t {
    let Some((s, c, p)) = core::firstpass_info_pop_indices(
        (*fi).start_index,
        (*fi).stats_count,
        (*fi).past_stats_count,
        (*fi).stats_buf_size,
    ) else {
        return AOM_CODEC_ERROR;
    };
    ((*fi).start_index, (*fi).stats_count, (*fi).past_stats_count) = (s, c, p);
    AOM_CODEC_OK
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
    let Some(idx) =
        core::firstpass_info_push_index((*fi).start_index, (*fi).stats_count, (*fi).stats_buf_size)
    else {
        return AOM_CODEC_ERROR;
    };
    let val = *input_stats;
    (*fi).stats_buf.offset(idx as isize).write(val);
    ((*fi).stats_count, (*fi).future_stats_count) =
        ((*fi).stats_count + 1, (*fi).future_stats_count + 1);
    av1_accumulate_stats(&raw mut (*fi).total_stats, &raw const val);
    AOM_CODEC_OK
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`. Accesses fields via raw pointers to preserve the
// `stats_buf` self-pointer provenance.
pub unsafe extern "C-unwind" fn av1_firstpass_info_peek(
    fi: *const FIRSTPASS_INFO,
    offset_from_cur: i32,
) -> *const FIRSTPASS_STATS {
    core::firstpass_info_peek_index(
        (*fi).cur_index,
        (*fi).past_stats_count,
        (*fi).future_stats_count,
        (*fi).stats_buf_size,
        offset_from_cur,
    )
    .map_or(ptr::null(), |i| {
        (*fi).stats_buf.offset(i as isize).cast_const()
    })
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
}
