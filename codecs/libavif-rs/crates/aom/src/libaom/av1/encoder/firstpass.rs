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
use crate::aom_dsp::aom_dsp_rtcd::{
    aom_highbd_10_mse16x16, aom_mse16x16, aom_mse16x8, aom_mse8x16, aom_mse8x8,
};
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
use crate::av1::common::blockd::{av1_setup_block_planes, get_plane_block_size, is_cur_buf_hbd};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high, mi_size_high_log2, mi_size_wide,
    mi_size_wide_log2,
};
use crate::av1::common::entropy::av1_default_coef_probs;
use crate::av1::common::entropymode::av1_init_mode_probs;
use crate::av1::common::entropymv::av1_init_mv_probs;
use crate::av1::common::mv::{get_fullmv_from_mv, get_mv_from_fullmv, kZeroFullMv, kZeroMv};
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
use crate::av1::encoder::encoder_utils::{
    av1_scale_references, release_scaled_references, size_in_mi,
};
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
use crate::platform::c_assert;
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
    use crate::av1::encoder::types::*;
    use crate::types::*;

    use super::{
        DARK_THRESH, INTRA_MODE_PENALTY, INVALID_ROW, NCOUNT_INTRA_FACTOR, NCOUNT_INTRA_THRESH,
        UL_INTRA_THRESH,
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
}

#[inline]
pub(crate) extern "C-unwind" fn get_fp_block_size(is_screen_content_type: i32) -> BLOCK_SIZE {
    core::get_fp_block_size(is_screen_content_type)
}

// SAFETY: caller guarantees `stats` is valid for reads and `pktlist`, if
// non-null, is a valid `aom_codec_pkt_list`.
#[inline]
unsafe fn output_stats(stats: *mut FIRSTPASS_STATS, pktlist: *mut aom_codec_pkt_list) {
    if pktlist.is_null() {
        return;
    }
    let mut pkt = aom_codec_cx_pkt {
        kind: AOM_CODEC_STATS_PKT,
        data: aom_codec_cx_pkt_data {
            twopass_stats: aom_fixed_buf_t {
                buf: stats.cast::<c_void>(),
                sz: ::core::mem::size_of::<FIRSTPASS_STATS>(),
            },
        },
    };
    aom_codec_pkt_list_add(pktlist, &raw mut pkt);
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

// SAFETY: reads RTCD highbd MSE function pointers initialized during codec startup.
#[cfg(target_arch = "aarch64")]
#[inline]
unsafe fn highbd_get_block_variance_fn(bsize: BLOCK_SIZE, bd: i32) -> aom_variance_fn_t {
    match bd {
        10 => match bsize as u32 {
            3 => aom_highbd_10_mse8x8,
            5 => aom_highbd_10_mse16x8,
            4 => aom_highbd_10_mse8x16,
            _ => aom_highbd_10_mse16x16,
        },
        12 => match bsize as u32 {
            3 => aom_highbd_12_mse8x8,
            5 => aom_highbd_12_mse16x8,
            4 => aom_highbd_12_mse8x16,
            _ => aom_highbd_12_mse16x16,
        },
        _ => match bsize as u32 {
            3 => aom_highbd_8_mse8x8,
            5 => aom_highbd_8_mse16x8,
            4 => aom_highbd_8_mse8x16,
            _ => aom_highbd_8_mse16x16,
        },
    }
}

// SAFETY: returns highbd MSE function pointers (dispatched where x86_64 SIMD exists).
#[cfg(target_arch = "x86_64")]
#[inline]
unsafe fn highbd_get_block_variance_fn(bsize: BLOCK_SIZE, bd: i32) -> aom_variance_fn_t {
    match bd {
        10 => match bsize as u32 {
            3 => Some(aom_highbd_10_mse8x8_c),
            5 => Some(aom_highbd_10_mse16x8_c),
            4 => Some(aom_highbd_10_mse8x16_c),
            _ => aom_highbd_10_mse16x16,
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

// SAFETY: reads RTCD MSE function pointer initialized during codec startup.
unsafe fn get_prediction_error_bitdepth(
    is_high_bitdepth: i32,
    bitdepth: i32,
    bsize: BLOCK_SIZE,
    src: *const buf_2d,
    ref_0: *const buf_2d,
) -> i32 {
    let mut sse = 0u32;
    let fn_0: aom_variance_fn_t = if is_high_bitdepth != 0 {
        highbd_get_block_variance_fn(bsize, bitdepth)
    } else {
        match bsize as u32 {
            3 => aom_mse8x8,
            5 => aom_mse16x8,
            4 => aom_mse8x16,
            _ => aom_mse16x16,
        }
    };
    fn_0.expect("non-null function pointer")(
        (*src).buf,
        (*src).stride,
        (*ref_0).buf,
        (*ref_0).stride,
        &raw mut sse,
    );
    sse as i32
}

// SAFETY: caller guarantees `cpi` is valid for shared reads, `x` is exclusively
// owned by the current worker thread, and `ref_mv`, `best_mv`, `best_motion_err`
// are valid pointers.
#[inline]
unsafe fn first_pass_motion_search(
    cpi: *mut AV1_COMP,
    x: *mut MACROBLOCK,
    ref_mv: *const MV,
    best_mv: *mut FULLPEL_MV,
    best_motion_err: *mut i32,
) {
    let cm = &raw const (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let start_mv = get_fullmv_from_mv(ref_mv);
    let bsize = (**(*xd).mi).bsize;
    let sr = core::get_search_range((*cm).width, (*cm).height);
    let step_param = (*cpi).sf.fp_sf.reduce_mv_step_param + sr;

    let ref_stride = (*x).e_mbd.plane[0].pre[0].stride;
    let shared_cfg = (&raw const (*cpi).mv_search_params.search_site_cfg[SS_CFG_FPF as usize])
        .cast::<search_site_config>();
    let first_pass_search_sites = if ref_stride == (*shared_cfg).stride {
        shared_cfg
    } else {
        let search_method = search_method_lookup[NSTEP as usize];
        c_assert!(
            search_method_lookup[search_method as usize] == search_method,
            c"search_method_lookup[search_method] == search_method && \"The search_method_lookup table should be idempotent.\"",
            c"upstream/aom/av1/encoder/firstpass.c",
            286,
            c"av1_get_first_pass_search_site_config"
        );
        let cfg_buf = (&raw mut (*x).search_site_cfg_buf).cast::<search_site_config>();
        if ref_stride != (*cfg_buf.offset(search_method as isize)).stride {
            av1_refresh_search_site_config(cfg_buf, search_method, ref_stride);
        }
        cfg_buf.cast_const()
    };

    let fine_search_interval =
        i32::from((*cpi).is_screen_content_type != 0 && (*cm).features.allow_intrabc);
    let mut ms_params: FULLPEL_MOTION_SEARCH_PARAMS = ::core::mem::zeroed();
    av1_make_default_fullpel_ms_params(
        &raw mut ms_params,
        cpi,
        x,
        bsize,
        ref_mv,
        start_mv,
        first_pass_search_sites,
        NSTEP as SEARCH_METHODS,
        fine_search_interval,
    );

    let mut this_best_mv = kZeroFullMv;
    let mut best_mv_stats = FULLPEL_MV_STATS {
        err_cost: 0,
        distortion: 0,
        sse: 0,
    };
    let mut tmp_err = av1_full_pixel_search(
        start_mv,
        &raw mut ms_params,
        step_param,
        ptr::null_mut(),
        &raw mut this_best_mv,
        &raw mut best_mv_stats,
        ptr::null_mut(),
    );
    if tmp_err < i32::MAX {
        let mut v_fn_ptr = (*(*cpi).ppi).fn_ptr[bsize as usize];
        tmp_err = av1_get_mvpred_sse(
            &raw mut ms_params.mv_cost_params,
            this_best_mv,
            &raw mut v_fn_ptr,
            ms_params.ms_buffers.src,
            ms_params.ms_buffers.ref_0,
        ) + NEW_MV_MODE_PENALTY;
    }
    if tmp_err < *best_motion_err {
        *best_motion_err = tmp_err;
        *best_mv = this_best_mv;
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
    let args = arg.cast::<intra_pred_block_pass1_args>();
    let x = (*args).x;
    let xd = &raw mut (*x).e_mbd;
    let pd = (&raw mut (*xd).plane)
        .cast::<MACROBLOCKD_PLANE>()
        .offset(plane as isize);
    let p = (&raw mut (*x).plane)
        .cast::<MACROBLOCK_PLANE>()
        .offset(plane as isize);
    let dst_stride = (*pd).dst.stride;
    let dst = (*pd)
        .dst
        .buf
        .offset(((blk_row * dst_stride + blk_col) << MI_SIZE_LOG2) as isize);
    let mbmi = *(*xd).mi;
    let seq_params = (*args).seq_params;
    let src_stride = (*p).src.stride;
    let src = (*p)
        .src
        .buf
        .offset(((blk_row * src_stride + blk_col) << MI_SIZE_LOG2) as isize);

    av1_predict_intra_block(
        xd,
        (*seq_params).sb_size,
        i32::from((*seq_params).enable_intra_edge_filter),
        i32::from((*pd).width),
        i32::from((*pd).height),
        tx_size,
        (*mbmi).mode,
        0,
        0,
        FILTER_INTRA_MODES as FILTER_INTRA_MODE,
        src,
        src_stride,
        dst,
        dst_stride,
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
        DCT_DCT as TX_TYPE,
        (*args).do_border_pad,
    );
}

// SAFETY: caller guarantees `cpi` is valid for shared reads, `td` and `stats`
// belong exclusively to the current worker's block, and `this_frame` covers the
// block at `y_offset`/`uv_offset`.
unsafe fn firstpass_intra_prediction(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    this_frame: *mut YV12_BUFFER_CONFIG,
    tile: *const TileInfo,
    unit_row: i32,
    unit_col: i32,
    y_offset: i32,
    uv_offset: i32,
    fp_block_size: BLOCK_SIZE,
    qindex: i32,
    stats: *mut FRAME_STATS,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let mi_params = &raw const (*cm).mi_params;
    let seq_params = (*cm).seq_params;
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let unit_scale = i32::from(mi_size_wide[fp_block_size as usize]);
    let num_planes = av1_num_planes(cm);
    let bsize = core::get_bsize(
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
        fp_block_size,
        unit_row,
        unit_col,
    );
    set_mi_offsets(mi_params, xd, unit_row * unit_scale, unit_col * unit_scale);
    (*xd).plane[0].dst.buf = (*this_frame)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer
        .offset(y_offset as isize);
    if num_planes > 1 {
        (*xd).plane[1].dst.buf = (*this_frame)
            .c2rust_unnamed_4
            .c2rust_unnamed
            .u_buffer
            .offset(uv_offset as isize);
        (*xd).plane[2].dst.buf = (*this_frame)
            .c2rust_unnamed_4
            .c2rust_unnamed
            .v_buffer
            .offset(uv_offset as isize);
    }
    (*xd).left_available = unit_col != 0;
    let mbmi = *(*xd).mi;
    (*mbmi).bsize = bsize;
    (*mbmi).ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
    set_mi_row_col(
        xd,
        tile,
        unit_row * unit_scale,
        i32::from(mi_size_high[bsize as usize]),
        unit_col * unit_scale,
        i32::from(mi_size_wide[bsize as usize]),
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
    );
    set_pixels_to_frame_edge(
        x,
        i32::from(mi_size_wide[bsize as usize]),
        i32::from(mi_size_high[bsize as usize]),
        unit_col * unit_scale,
        unit_row * unit_scale,
        (*mi_params).mi_cols,
        (*mi_params).mi_rows,
        (*cm).width,
        (*cm).height,
        (*cpi).do_border_pad,
    );
    set_plane_n4(
        xd,
        i32::from(mi_size_wide[bsize as usize]),
        i32::from(mi_size_high[bsize as usize]),
        num_planes,
    );
    (*mbmi).set_segment_id(0);
    (*xd).lossless[usize::from((*mbmi).segment_id())] = i32::from(qindex == 0);
    (*mbmi).mode = DC_PRED as PREDICTION_MODE;
    (*mbmi).tx_size = TX_4X4 as TX_SIZE;
    (*mbmi).skip_txfm = 0;

    if (*cpi).sf.fp_sf.disable_recon != 0 {
        c_assert!(
            bsize < BLOCK_SIZES_ALL,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/firstpass.c",
            449,
            c"first_pass_predict_intra_block_for_luma_plane"
        );
        let pd = &raw const (*xd).plane[AOM_PLANE_Y as usize];
        let plane_bsize = get_plane_block_size(bsize, (*pd).subsampling_x, (*pd).subsampling_y);
        let dst_stride = (*pd).dst.stride;
        let dst = (*pd).dst.buf;
        let src_stride = (*x).plane[AOM_PLANE_Y as usize].src.stride;
        let src = (*x).plane[AOM_PLANE_Y as usize].src.buf;
        let mut args = intra_pred_block_pass1_args {
            seq_params,
            x,
            do_border_pad: (*cpi).do_border_pad,
        };
        av1_foreach_transformed_block_in_plane(
            xd,
            plane_bsize,
            AOM_PLANE_Y,
            Some(first_pass_intra_pred_and_calc_diff),
            (&raw mut args).cast::<c_void>(),
        );
        let w = i32::from(block_size_wide[bsize as usize]);
        let h = i32::from(block_size_high[bsize as usize]);
        if (*seq_params).use_highbitdepth != 0 {
            aom_highbd_convolve_copy_c(
                CONVERT_TO_SHORTPTR(src) as *const u16,
                src_stride as isize,
                CONVERT_TO_SHORTPTR(dst),
                dst_stride as isize,
                w,
                h,
            );
        } else {
            aom_convolve_copy_c(src, src_stride as isize, dst, dst_stride as isize, w, h);
        }
    } else {
        av1_encode_intra_block_plane(
            cpi,
            x,
            bsize,
            0,
            DRY_RUN_NORMAL as RUN_TYPE,
            0 as TRELLIS_OPT_TYPE,
        );
    }

    let raw_intra_error = aom_get_mb_ss_c((*x).plane[0].src_diff) as i32;
    let use_hbd = (*seq_params).use_highbitdepth != 0;
    let raw_level_sample = if use_hbd {
        i32::from(*CONVERT_TO_SHORTPTR((*x).plane[0].src.buf))
    } else {
        i32::from(*(*x).plane[0].src.buf)
    };
    let Ok(this_intra_error) = core::update_intra_block_stats(
        &mut *stats,
        unit_row,
        unit_col,
        raw_intra_error,
        raw_level_sample,
        use_hbd,
        (*seq_params).bit_depth,
    ) else {
        c_assert!(
            false,
            c"0 && \"seq_params->bit_depth should be AOM_BITS_8, \" \"AOM_BITS_10 or AOM_BITS_12\"",
            c"upstream/aom/av1/encoder/firstpass.c",
            552,
            c"firstpass_intra_prediction"
        );
        return -1;
    };

    if u32::from((*cpi).oxcf.q_cfg.deltaq_mode) == DELTA_Q_PERCEPTUAL {
        let hbd = is_cur_buf_hbd(xd);
        let stride = (*x).plane[0].src.stride;
        let num_8x8_rows = i32::from(block_size_high[fp_block_size as usize]) / 8;
        let num_8x8_cols = i32::from(block_size_wide[fp_block_size as usize]) / 8;
        (*stats).frame_avg_wavelet_energy += av1_haar_ac_sad_mxn_uint8_input(
            (*x).plane[0].src.buf,
            stride,
            hbd,
            num_8x8_rows,
            num_8x8_cols,
        );
    } else {
        (*stats).frame_avg_wavelet_energy = i64::from(INVALID_FP_STATS_TO_PREDICT_FLAT_GOP);
    }
    this_intra_error
}

// SAFETY: caller guarantees `cpi` is valid for shared reads, `td`, `stats`,
// `raw_motion_err_list.offset(raw_motion_err_counts)`, `best_mv`, and
// `last_non_zero_mv` belong exclusively to this worker's block, and reference
// frames (when non-null) are valid for reads at the given offsets.
unsafe fn firstpass_inter_prediction(
    cpi: *mut AV1_COMP,
    td: *mut ThreadData,
    last_frame: *const YV12_BUFFER_CONFIG,
    golden_frame: *const YV12_BUFFER_CONFIG,
    last2_frame: *const YV12_BUFFER_CONFIG,
    unit_row: i32,
    unit_col: i32,
    recon_yoffset: i32,
    recon_uvoffset: i32,
    src_yoffset: i32,
    fp_block_size: BLOCK_SIZE,
    this_intra_error: i32,
    raw_motion_err_counts: i32,
    raw_motion_err_list: *mut i32,
    ref_mv: MV,
    best_mv: *mut MV,
    last_non_zero_mv: *mut MV,
    stats: *mut FRAME_STATS,
) -> i32 {
    let mut this_inter_error = this_intra_error;
    let cm = &raw mut (*cpi).common;
    let mi_params = &raw const (*cm).mi_params;
    let frame_number = (*cm).current_frame.frame_number;
    let x = &raw mut (*td).mb;
    let xd = &raw mut (*x).e_mbd;
    let is_high_bitdepth = is_cur_buf_hbd(xd);
    let bitdepth = (*xd).bd;
    let unit_scale = i32::from(mi_size_wide[fp_block_size as usize]);
    let bsize = core::get_bsize(
        (*mi_params).mi_rows,
        (*mi_params).mi_cols,
        fp_block_size,
        unit_row,
        unit_col,
    );
    let fp_block_size_height = i32::from(block_size_wide[fp_block_size as usize]);
    let unit_width = i32::from(mi_size_wide[fp_block_size as usize]);
    let unit_rows = core::get_unit_rows(fp_block_size, (*mi_params).mb_rows);
    let unit_cols = core::get_unit_cols(fp_block_size, (*mi_params).mb_cols);
    let mut mv = kZeroFullMv;

    (*xd).plane[0].pre[0].buf = (*last_frame)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer
        .offset(recon_yoffset as isize);
    av1_set_mv_col_limits(
        mi_params,
        &raw mut (*x).mv_limits,
        unit_col * unit_width,
        fp_block_size_height >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    let src_buf = &raw const (*x).plane[0].src;
    let pre_buf = &raw const (*xd).plane[0].pre[0];
    let mut motion_error =
        get_prediction_error_bitdepth(is_high_bitdepth, bitdepth, bsize, src_buf, pre_buf);

    let unscaled_last_src = (*cpi).unscaled_last_source;
    let unscaled_last_source_buf_2d = buf_2d {
        buf: (*unscaled_last_src)
            .c2rust_unnamed_4
            .c2rust_unnamed
            .y_buffer
            .offset(src_yoffset as isize),
        buf0: ptr::null_mut(),
        width: 0,
        height: 0,
        stride: (*unscaled_last_src)
            .c2rust_unnamed_3
            .c2rust_unnamed
            .y_stride,
    };
    let raw_motion_error = get_prediction_error_bitdepth(
        is_high_bitdepth,
        bitdepth,
        bsize,
        src_buf,
        &raw const unscaled_last_source_buf_2d,
    );
    *raw_motion_err_list.offset(raw_motion_err_counts as isize) = raw_motion_error;

    let fp_sf = &raw const (*cpi).sf.fp_sf;
    if raw_motion_error > (*fp_sf).skip_motion_search_threshold {
        first_pass_motion_search(
            cpi,
            x,
            &raw const ref_mv,
            &raw mut mv,
            &raw mut motion_error,
        );
        if (*fp_sf).skip_zeromv_motion_search == 0 && !core::is_zero_mv(ref_mv) {
            let mut tmp_mv = kZeroFullMv;
            let mut tmp_err = i32::MAX;
            first_pass_motion_search(
                cpi,
                x,
                &raw const kZeroMv,
                &raw mut tmp_mv,
                &raw mut tmp_err,
            );
            if tmp_err < motion_error {
                motion_error = tmp_err;
                mv = tmp_mv;
            }
        }
    }

    if frame_number > 2 && !last2_frame.is_null() {
        let mut tmp_mv = kZeroFullMv;
        av1_setup_pre_planes(xd, 0, last2_frame, 0, 0, ptr::null(), 1);
        (*xd).plane[0].pre[0].buf = (*xd).plane[0].pre[0].buf.offset(recon_yoffset as isize);
        let mut last2_motion_error =
            get_prediction_error_bitdepth(is_high_bitdepth, bitdepth, bsize, src_buf, pre_buf);
        first_pass_motion_search(
            cpi,
            x,
            &raw const kZeroMv,
            &raw mut tmp_mv,
            &raw mut last2_motion_error,
        );
        (*stats).lt_coded_error += i64::from(last2_motion_error.min(this_intra_error));
    }

    let mut gf_motion_error = motion_error;
    if frame_number > 1 && !golden_frame.is_null() {
        let mut tmp_mv = kZeroFullMv;
        av1_setup_pre_planes(xd, 0, golden_frame, 0, 0, ptr::null(), 1);
        (*xd).plane[0].pre[0].buf = (*xd).plane[0].pre[0].buf.offset(recon_yoffset as isize);
        gf_motion_error =
            get_prediction_error_bitdepth(is_high_bitdepth, bitdepth, bsize, src_buf, pre_buf);
        first_pass_motion_search(
            cpi,
            x,
            &raw const kZeroMv,
            &raw mut tmp_mv,
            &raw mut gf_motion_error,
        );
    }

    if gf_motion_error < motion_error && gf_motion_error < this_intra_error {
        (*stats).second_ref_count += 1;
    }
    if frame_number > 1 && !golden_frame.is_null() {
        (*stats).sr_coded_error += i64::from(gf_motion_error.min(this_intra_error));
    } else {
        (*stats).sr_coded_error += i64::from(motion_error);
    }

    (*xd).plane[0].pre[0].buf = (*last_frame)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer
        .offset(recon_yoffset as isize);
    if av1_num_planes(cm) > 1 {
        (*xd).plane[1].pre[0].buf = (*last_frame)
            .c2rust_unnamed_4
            .c2rust_unnamed
            .u_buffer
            .offset(recon_uvoffset as isize);
        (*xd).plane[2].pre[0].buf = (*last_frame)
            .c2rust_unnamed_4
            .c2rust_unnamed
            .v_buffer
            .offset(recon_uvoffset as isize);
    }

    *best_mv = kZeroMv;
    if motion_error <= this_intra_error {
        *best_mv = get_mv_from_fullmv(&raw mut mv);
        this_inter_error = motion_error;
        let mbmi = *(*xd).mi;
        (*mbmi).mode = NEWMV as PREDICTION_MODE;
        (*mbmi).mv[0].as_mv = *best_mv;
        (*mbmi).tx_size = TX_4X4 as TX_SIZE;
        (*mbmi).ref_frame[0] = LAST_FRAME as MV_REFERENCE_FRAME;
        (*mbmi).ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
        if (*fp_sf).disable_recon == 0 {
            av1_enc_build_inter_predictor(
                cm,
                xd,
                unit_row * unit_scale,
                unit_col * unit_scale,
                ptr::null(),
                bsize,
                AOM_PLANE_Y,
                AOM_PLANE_Y,
            );
            av1_encode_sby_pass1(cpi, x, bsize);
        }
        core::accumulate_inter_motion_stats(
            this_intra_error,
            motion_error,
            *best_mv,
            mv,
            unit_row,
            unit_col,
            unit_rows,
            unit_cols,
            &mut *last_non_zero_mv,
            &mut *stats,
        );
    }
    this_inter_error
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with initialized
// `ppi->twopass.stats_buf_ctx` and `stats` is initialized.
unsafe fn update_firstpass_stats(
    cpi: *mut AV1_COMP,
    stats: *const FRAME_STATS,
    raw_err_stdev: f64,
    frame_number: i32,
    ts_duration: i64,
    fp_block_size: BLOCK_SIZE,
) {
    let ppi = (*cpi).ppi;
    let twopass = &raw mut (*ppi).twopass;
    let stats_ctx = (*twopass).stats_buf_ctx;
    let cm = &raw const (*cpi).common;
    let this_frame_stats = (*stats_ctx).stats_in_end;
    let num_mbs_16x16 = if u32::from((*cpi).oxcf.resize_cfg.resize_mode) != RESIZE_NONE {
        (*cpi).initial_mbs
    } else {
        (*cm).mi_params.MBs
    };

    let fps = core::build_firstpass_stats(
        &*stats,
        raw_err_stdev,
        frame_number,
        ts_duration,
        num_mbs_16x16,
        fp_block_size,
        (*cm).width,
        (*cm).height,
    );
    this_frame_stats.write(fps);

    if (*ppi).lap_enabled == 0 {
        output_stats(this_frame_stats, (*ppi).output_pkt_list);
    } else {
        av1_firstpass_info_push(&raw mut (*twopass).firstpass_info, this_frame_stats);
    }
    if !(*stats_ctx).total_stats.is_null() {
        av1_accumulate_stats((*stats_ctx).total_stats, &raw const fps);
    }

    (*stats_ctx).stats_in_end = (*stats_ctx).stats_in_end.offset(1);
    if (*cpi).use_ducky_encode == 0 {
        if (*cpi).oxcf.pass == AOM_RC_FIRST_PASS
            && (*stats_ctx).stats_in_end >= (*stats_ctx).stats_in_buf_end
        {
            (*stats_ctx).stats_in_end = (*stats_ctx).stats_in_start;
        } else if (*ppi).lap_enabled != 0
            && (*stats_ctx).stats_in_end >= (*stats_ctx).stats_in_buf_end
        {
            let num_valid = (*stats_ctx)
                .stats_in_end
                .offset_from((*cpi).twopass_frame.stats_in) as i32;
            if num_valid > 0 {
                ptr::copy(
                    (*cpi).twopass_frame.stats_in,
                    (*stats_ctx).stats_in_start,
                    num_valid as usize,
                );
            }
            (*cpi).twopass_frame.stats_in = (*stats_ctx).stats_in_start;
            (*stats_ctx).stats_in_end = (*stats_ctx).stats_in_start.offset(num_valid as isize);
        }
    }
}

// SAFETY: caller guarantees `cm` has an active `error->setjmp` handler and
// `firstpass_data` is writable with non-negative `unit_rows`, `unit_cols`.
unsafe fn setup_firstpass_data(
    cm: *mut AV1_COMMON,
    firstpass_data: *mut FirstPassData,
    unit_rows: i32,
    unit_cols: i32,
) {
    // Clear pointers first so OOM unwind teardown cannot double-free stale handles.
    (*firstpass_data).raw_motion_err_list = ptr::null_mut();
    (*firstpass_data).mb_stats = ptr::null_mut();
    let count = (unit_rows * unit_cols) as usize;

    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/firstpass.c",
        1102,
        c"setup_firstpass_data"
    );
    (*firstpass_data).raw_motion_err_list =
        aom_calloc(count, ::core::mem::size_of::<i32>()) as *mut i32;
    if (*firstpass_data).raw_motion_err_list.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate firstpass_data->raw_motion_err_list at %s:%d\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
                b"upstream/aom/av1/encoder/firstpass.c\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
                1102,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate firstpass_data->raw_motion_err_list\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
            );
        }
    }

    c_assert!(
        (*(*cm).error).setjmp != 0,
        c"((cm)->error)->setjmp",
        c"upstream/aom/av1/encoder/firstpass.c",
        1105,
        c"setup_firstpass_data"
    );
    (*firstpass_data).mb_stats =
        aom_calloc(count, ::core::mem::size_of::<FRAME_STATS>()) as *mut FRAME_STATS;
    if (*firstpass_data).mb_stats.is_null() {
        if cfg!(debug_assertions) {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate firstpass_data->mb_stats at %s:%d\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
                b"upstream/aom/av1/encoder/firstpass.c\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
                1105,
            );
        } else {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to allocate firstpass_data->mb_stats\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
            );
        }
    }

    if count > 0 {
        let stats_slice = ::core::slice::from_raw_parts_mut((*firstpass_data).mb_stats, count);
        for slot in stats_slice {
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
// pointers into shared `cpi`, `cm`, `tile_data`, `mb_stats`, and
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
    let x = &raw mut (*td).mb;
    let cm = &raw mut (*cpi).common;
    let mi_params = &raw const (*cm).mi_params;
    let seq_params = (*cm).seq_params;
    let num_planes = av1_num_planes(cm);
    let xd = &raw mut (*x).e_mbd;
    let tile = &raw const (*tile_data).tile_info;
    let qindex = av1_find_qindex(FIRST_PASS_Q, (*seq_params).bit_depth, 0, QINDEX_RANGE - 1);
    let fp_block_size_width = i32::from(block_size_wide[fp_block_size as usize]);
    let fp_block_size_height = i32::from(block_size_high[fp_block_size as usize]);
    let unit_width = i32::from(mi_size_wide[fp_block_size as usize]);
    let unit_width_log2 = i32::from(mi_size_wide_log2[fp_block_size as usize]);
    let unit_height_log2 = i32::from(mi_size_high_log2[fp_block_size as usize]);
    let unit_cols = (*mi_params).mb_cols * 4 / unit_width;
    let mut raw_motion_err_counts = 0i32;
    let unit_row_in_tile = unit_row - ((*tile).mi_row_start >> unit_height_log2);
    let unit_col_start = (*tile).mi_col_start >> unit_width_log2;
    let unit_cols_in_tile = av1_get_unit_cols_in_tile(tile, fp_block_size);
    let enc_row_mt = &raw mut (*cpi).mt_info.enc_row_mt;
    let row_mt_sync = &raw mut (*tile_data).row_mt_sync;

    let mut last_frame = av1_get_scaled_ref_frame(cpi, LAST_FRAME) as *const YV12_BUFFER_CONFIG;
    if last_frame.is_null() {
        last_frame = get_ref_frame_yv12_buf(cm, LAST_FRAME as MV_REFERENCE_FRAME);
    }
    let mut golden_frame = av1_get_scaled_ref_frame(cpi, GOLDEN_FRAME) as *const YV12_BUFFER_CONFIG;
    if golden_frame.is_null() {
        golden_frame = get_ref_frame_yv12_buf(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME);
    }
    let mut last2_frame = av1_get_scaled_ref_frame(cpi, LAST2_FRAME) as *const YV12_BUFFER_CONFIG;
    if last2_frame.is_null() {
        last2_frame = get_ref_frame_yv12_buf(cm, LAST2_FRAME as MV_REFERENCE_FRAME);
    }

    let this_frame = &raw mut (*(*cm).cur_frame).buf;
    let ctx = (*td).firstpass_ctx;
    let row_offset = (unit_row * unit_cols + unit_col_start) as isize;
    let mut mb_stats = (*cpi).firstpass_data.mb_stats.offset(row_offset);
    let raw_motion_err_list = (*cpi).firstpass_data.raw_motion_err_list.offset(row_offset);
    let first_top_mv = &raw mut (*tile_data).firstpass_top_mv;

    for i in 0..num_planes as usize {
        (*x).plane[i].coeff = (*ctx).coeff[i];
        (*x).plane[i].qcoeff = (*ctx).qcoeff[i];
        (*x).plane[i].eobs = (*ctx).eobs[i];
        (*x).plane[i].txb_entropy_ctx = (*ctx).txb_entropy_ctx[i];
        (*x).plane[i].dqcoeff = (*ctx).dqcoeff[i];
    }

    let src_y_stride = (*(*cpi).source).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let recon_y_stride = (*this_frame).c2rust_unnamed_3.c2rust_unnamed.y_stride;
    let recon_uv_stride = (*this_frame).c2rust_unnamed_3.c2rust_unnamed.uv_stride;
    let uv_mb_width = fp_block_size_width
        >> i32::from(
            (*this_frame).c2rust_unnamed.c2rust_unnamed.y_width
                > (*this_frame).c2rust_unnamed.c2rust_unnamed.uv_width,
        );
    let uv_mb_height = fp_block_size_height
        >> i32::from(
            (*this_frame).c2rust_unnamed_0.c2rust_unnamed.y_height
                > (*this_frame).c2rust_unnamed_0.c2rust_unnamed.uv_height,
        );

    let mut best_ref_mv = kZeroMv;
    let mut last_mv = MV { row: 0, col: 0 };
    (*xd).up_available = unit_row_in_tile != 0;
    let mut recon_yoffset =
        unit_row * recon_y_stride * fp_block_size_height + unit_col_start * fp_block_size_width;
    let mut src_yoffset =
        unit_row * src_y_stride * fp_block_size_height + unit_col_start * fp_block_size_width;
    let mut recon_uvoffset =
        unit_row * recon_uv_stride * uv_mb_height + unit_col_start * uv_mb_width;

    av1_set_mv_row_limits(
        mi_params,
        &raw mut (*x).mv_limits,
        unit_row << unit_height_log2,
        fp_block_size_height >> MI_SIZE_LOG2,
        (*cpi).oxcf.border_in_pixels,
    );
    av1_setup_src_planes(
        x,
        (*cpi).source,
        unit_row << unit_height_log2,
        (*tile).mi_col_start,
        num_planes,
        fp_block_size,
    );
    (*x).plane[0].src_diff.write_bytes(0, 256);

    let sync_read = (*enc_row_mt)
        .sync_read_ptr
        .expect("non-null function pointer");
    let sync_write = (*enc_row_mt)
        .sync_write_ptr
        .expect("non-null function pointer");
    let has_workers = (*(*cpi).ppi).p_mt_info.num_workers > 1;
    let intra_only = frame_is_intra_only(cm) != 0;

    for unit_col_in_tile in 0..unit_cols_in_tile {
        let unit_col = unit_col_start + unit_col_in_tile;
        sync_read(row_mt_sync, unit_row_in_tile, unit_col_in_tile);
        if has_workers {
            crate::platform::sync_op(crate::platform::SyncOp::MutexLock((*enc_row_mt).mutex_));
            let firstpass_mt_exit = (*enc_row_mt).firstpass_mt_exit;
            crate::platform::sync_op(crate::platform::SyncOp::MutexUnlock((*enc_row_mt).mutex_));
            if firstpass_mt_exit {
                return;
            }
        }
        if unit_col_in_tile == 0 {
            last_mv = *first_top_mv;
        }
        let this_intra_error = firstpass_intra_prediction(
            cpi,
            td,
            this_frame,
            tile,
            unit_row,
            unit_col,
            recon_yoffset,
            recon_uvoffset,
            fp_block_size,
            qindex,
            mb_stats,
        );
        if !intra_only {
            let this_inter_error = firstpass_inter_prediction(
                cpi,
                td,
                last_frame,
                golden_frame,
                last2_frame,
                unit_row,
                unit_col,
                recon_yoffset,
                recon_uvoffset,
                src_yoffset,
                fp_block_size,
                this_intra_error,
                raw_motion_err_counts,
                raw_motion_err_list,
                best_ref_mv,
                &raw mut best_ref_mv,
                &raw mut last_mv,
                mb_stats,
            );
            if unit_col_in_tile == 0 {
                *first_top_mv = last_mv;
            }
            (*mb_stats).coded_error += i64::from(this_inter_error);
            raw_motion_err_counts += 1;
        } else {
            (*mb_stats).sr_coded_error += i64::from(this_intra_error);
            (*mb_stats).coded_error += i64::from(this_intra_error);
            (*mb_stats).lt_coded_error += i64::from(this_intra_error);
        }

        (*x).plane[0].src.buf = (*x).plane[0].src.buf.offset(fp_block_size_width as isize);
        if num_planes > 1 {
            (*x).plane[1].src.buf = (*x).plane[1].src.buf.offset(uv_mb_width as isize);
            (*x).plane[2].src.buf = (*x).plane[2].src.buf.offset(uv_mb_width as isize);
        }
        recon_yoffset += fp_block_size_width;
        src_yoffset += fp_block_size_width;
        recon_uvoffset += uv_mb_width;
        mb_stats = mb_stats.offset(1);
        sync_write(
            row_mt_sync,
            unit_row_in_tile,
            unit_col_in_tile,
            unit_cols_in_tile,
        );
    }
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with an active
// `cm->error->setjmp` handler and initialized two-pass stats buffers.
pub unsafe extern "C-unwind" fn av1_noop_first_pass_frame(cpi: *mut AV1_COMP, ts_duration: i64) {
    let cm = &raw mut (*cpi).common;
    let mi_params = &raw const (*cm).mi_params;
    let mut max_mb_rows = (*mi_params).mb_rows;
    let mut max_mb_cols = (*mi_params).mb_cols;
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
        let max_mi_cols = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
        max_mb_cols = (max_mi_cols + (1 << 2 >> 1)) >> 2;
    }
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
        let max_mi_rows = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_height);
        max_mb_rows = (max_mi_rows + (1 << 2 >> 1)) >> 2;
    }
    let unit_rows = core::get_unit_rows(BLOCK_16X16, max_mb_rows);
    let unit_cols = core::get_unit_cols(BLOCK_16X16, max_mb_cols);
    setup_firstpass_data(cm, &raw mut (*cpi).firstpass_data, unit_rows, unit_cols);
    let count = (unit_rows * unit_cols) as usize;
    let stats = if count > 0 {
        let mb_stats = ::core::slice::from_raw_parts((*cpi).firstpass_data.mb_stats, count);
        core::accumulate_frame_stats(mb_stats)
    } else {
        core::accumulate_frame_stats(&[])
    };
    av1_free_firstpass_data(&raw mut (*cpi).firstpass_data);
    let frame_number = (*cm).current_frame.frame_number as i32;
    update_firstpass_stats(
        cpi,
        &raw const stats,
        1.0,
        frame_number,
        ts_duration,
        BLOCK_16X16,
    );
}

// SAFETY: caller guarantees `cpi` is valid on the main thread with an active
// `cm->error->setjmp` handler, valid source frame, and initialized encoder state.
pub unsafe extern "C-unwind" fn av1_first_pass(cpi: *mut AV1_COMP, ts_duration: i64) {
    let x = &raw mut (*cpi).td.mb;
    let cm = &raw mut (*cpi).common;
    let mi_params = &raw const (*cm).mi_params;
    let current_frame = &raw mut (*cm).current_frame;
    let seq_params = (*cm).seq_params;
    let num_planes = av1_num_planes(cm);
    let xd = &raw mut (*x).e_mbd;
    let qindex = av1_find_qindex(FIRST_PASS_Q, (*seq_params).bit_depth, 0, QINDEX_RANGE - 1);
    let ref_frame_flags_backup = (*cpi).ref_frame_flags;
    (*cpi).ref_frame_flags = i32::from(av1_ref_frame_flag_list[LAST_FRAME as usize])
        | i32::from(av1_ref_frame_flag_list[GOLDEN_FRAME as usize])
        | i32::from(av1_ref_frame_flag_list[LAST2_FRAME as usize]);

    if frame_is_intra_only(cm) != 0 {
        c_assert!(
            !(*cpi).source.is_null(),
            c"cpi->source != NULL",
            c"upstream/aom/av1/encoder/firstpass.c",
            1354,
            c"av1_first_pass"
        );
        (*xd).cur_buf = (*cpi).source;
        av1_set_screen_content_options(cpi, &raw mut (*cm).features);
    }

    av1_set_speed_features_framesize_independent(cpi, (*cpi).oxcf.speed);
    let fp_block_size = core::get_fp_block_size((*cpi).is_screen_content_type);
    let mut max_mb_rows = (*mi_params).mb_rows;
    let mut max_mb_cols = (*mi_params).mb_cols;
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_width != 0 {
        let max_mi_cols = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_width);
        max_mb_cols = (max_mi_cols + (1 << 2 >> 1)) >> 2;
    }
    if (*cpi).oxcf.frm_dim_cfg.forced_max_frame_height != 0 {
        let max_mi_rows = size_in_mi((*cpi).oxcf.frm_dim_cfg.forced_max_frame_height);
        max_mb_rows = (max_mi_rows + (1 << 2 >> 1)) >> 2;
    }
    let unit_rows = core::get_unit_rows(fp_block_size, max_mb_rows);
    let unit_cols = core::get_unit_cols(fp_block_size, max_mb_cols);
    (*cpi).fp_block_size = fp_block_size;
    setup_firstpass_data(cm, &raw mut (*cpi).firstpass_data, unit_rows, unit_cols);
    let raw_motion_err_list = (*cpi).firstpass_data.raw_motion_err_list;
    let mb_stats = (*cpi).firstpass_data.mb_stats;
    let mt_info = &raw mut (*cpi).mt_info;
    let enc_row_mt = &raw mut (*mt_info).enc_row_mt;
    let tile_cols = (*cm).tiles.cols;
    let tile_rows = (*cm).tiles.rows;
    if (*cpi).allocated_tiles != tile_cols * tile_rows {
        av1_alloc_tile_data(cpi);
    }
    av1_init_tile_data(cpi);

    let mut last_frame = ptr::null::<YV12_BUFFER_CONFIG>();
    let mut golden_frame = ptr::null::<YV12_BUFFER_CONFIG>();
    let mut last2_frame = ptr::null::<YV12_BUFFER_CONFIG>();
    let intra_only = frame_is_intra_only(cm) != 0;
    if !intra_only {
        av1_scale_references(cpi, EIGHTTAP_REGULAR, 0, 0);
        let select_ref = |rf: i32| -> *const YV12_BUFFER_CONFIG {
            if av1_is_scaled(get_ref_scale_factors_const(cm, rf as MV_REFERENCE_FRAME)) != 0 {
                av1_get_scaled_ref_frame(cpi, rf) as *const YV12_BUFFER_CONFIG
            } else {
                get_ref_frame_yv12_buf(cm, rf as MV_REFERENCE_FRAME)
            }
        };
        last_frame = select_ref(LAST_FRAME);
        golden_frame = select_ref(GOLDEN_FRAME);
        last2_frame = select_ref(LAST2_FRAME);
    }

    let this_frame = &raw mut (*(*cm).cur_frame).buf;
    c_assert!(
        !this_frame.is_null(),
        c"this_frame != NULL",
        c"upstream/aom/av1/encoder/firstpass.c",
        1420,
        c"av1_first_pass"
    );
    c_assert!(
        intra_only || !last_frame.is_null(),
        c"frame_is_intra_only(cm) || (last_frame != NULL)",
        c"upstream/aom/av1/encoder/firstpass.c",
        1421,
        c"av1_first_pass"
    );

    av1_setup_frame_size(cpi);
    av1_set_mv_search_params(cpi);
    set_mi_offsets(mi_params, xd, 0, 0);
    (**(*xd).mi).bsize = fp_block_size;
    (*cpi).rc.frames_to_key = i32::MAX;
    av1_set_quantizer(
        cm,
        (*cpi).oxcf.q_cfg.qm_minlevel,
        (*cpi).oxcf.q_cfg.qm_maxlevel,
        qindex,
        i32::from((*cpi).oxcf.q_cfg.enable_chroma_deltaq),
        i32::from((*cpi).oxcf.q_cfg.enable_hdr_deltaq),
        u32::from((*cpi).oxcf.mode) == ALLINTRA,
        (*cpi).oxcf.tune_cfg.tuning,
    );
    av1_setup_block_planes(
        xd,
        (*seq_params).subsampling_x,
        (*seq_params).subsampling_y,
        num_planes,
    );
    av1_setup_src_planes(x, (*cpi).source, 0, 0, num_planes, fp_block_size);
    av1_setup_dst_planes(
        (&raw mut (*xd).plane).cast(),
        (*seq_params).sb_size,
        this_frame,
        0,
        0,
        0,
        num_planes,
    );
    if !intra_only {
        av1_setup_pre_planes(xd, 0, last_frame, 0, 0, ptr::null(), num_planes);
    }
    set_mi_offsets(mi_params, xd, 0, 0);
    (*xd).cfl.store_y = 0;
    av1_frame_init_quantizer(cpi);
    av1_default_coef_probs(&mut *(*cm).fc, (*cm).quant_params.base_qindex);
    av1_init_mode_probs(&mut *(*cm).fc);
    av1_init_mv_probs(&mut *(*cm).fc);
    av1_initialize_rd_consts(cpi);

    (*enc_row_mt).sync_read_ptr = Some(av1_row_mt_sync_read_dummy);
    (*enc_row_mt).sync_write_ptr = Some(av1_row_mt_sync_write_dummy);
    if (*mt_info).num_workers > 1 {
        (*enc_row_mt).sync_read_ptr = Some(av1_row_mt_sync_read);
        (*enc_row_mt).sync_write_ptr = Some(av1_row_mt_sync_write);
        av1_fp_encode_tiles_row_mt(cpi);
    } else {
        av1_alloc_src_diff_buf(cm, &raw mut (*cpi).td.mb);
        let unit_height = i32::from(mi_size_high[fp_block_size as usize]);
        let unit_height_log2 = i32::from(mi_size_high_log2[fp_block_size as usize]);
        for tile_row in 0..tile_rows {
            for tile_col in 0..tile_cols {
                let tile_data = (*cpi)
                    .tile_data
                    .offset((tile_row * tile_cols + tile_col) as isize);
                let mut mi_row = (*tile_data).tile_info.mi_row_start;
                while mi_row < (*tile_data).tile_info.mi_row_end {
                    av1_first_pass_row(
                        cpi,
                        &raw mut (*cpi).td,
                        tile_data,
                        mi_row >> unit_height_log2,
                        fp_block_size,
                    );
                    mi_row += unit_height;
                }
            }
        }
    }

    let unit_count = (unit_rows * unit_cols) as usize;
    let mut stats = if unit_count > 0 {
        core::accumulate_frame_stats(::core::slice::from_raw_parts(mb_stats, unit_count))
    } else {
        core::accumulate_frame_stats(&[])
    };
    let raw_err_stdev = if intra_only || unit_count == 0 {
        0.0
    } else {
        core::raw_motion_error_stdev(::core::slice::from_raw_parts(
            raw_motion_err_list,
            unit_count,
        ))
    };
    av1_free_firstpass_data(&raw mut (*cpi).firstpass_data);
    av1_dealloc_src_diff_buf(&raw mut (*cpi).td.mb, av1_num_planes(cm));

    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let num_mbs_16x16 = if u32::from((*cpi).oxcf.resize_cfg.resize_mode) != RESIZE_NONE {
        (*cpi).initial_mbs
    } else {
        (*mi_params).MBs
    };
    let num_mbs = core::get_num_mbs(fp_block_size, num_mbs_16x16);
    core::finalize_frame_stats(&mut stats, unit_rows, unit_cols, num_mbs);

    let this_frame_stats = (*(*twopass).stats_buf_ctx).stats_in_end;
    let frame_number = (*current_frame).frame_number;
    update_firstpass_stats(
        cpi,
        &raw const stats,
        raw_err_stdev,
        frame_number as i32,
        ts_duration,
        fp_block_size,
    );

    let ref_map_ptr = (&raw mut (*cm).ref_frame_map).cast::<*mut RefCntBuffer>();
    if (*this_frame_stats).pcnt_inter < 0.2 && !last2_frame.is_null() {
        let last2_idx = get_ref_frame_map_idx(cm, LAST2_FRAME as MV_REFERENCE_FRAME);
        let golden_idx = get_ref_frame_map_idx(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME);
        assign_frame_buffer_p(
            ref_map_ptr.offset(last2_idx as isize),
            *ref_map_ptr.offset(golden_idx as isize),
        );
    }
    if core::should_update_sr_ref(
        (*twopass).sr_update_lag,
        frame_number,
        (*this_frame_stats).pcnt_inter,
        (*this_frame_stats).intra_error,
        (*this_frame_stats).coded_error,
    ) {
        if !golden_frame.is_null() {
            let golden_idx = get_ref_frame_map_idx(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME);
            let last_idx = get_ref_frame_map_idx(cm, LAST_FRAME as MV_REFERENCE_FRAME);
            assign_frame_buffer_p(
                ref_map_ptr.offset(golden_idx as isize),
                *ref_map_ptr.offset(last_idx as isize),
            );
        }
        (*twopass).sr_update_lag = 1;
    } else {
        (*twopass).sr_update_lag += 1;
    }

    aom_extend_frame_borders_c(this_frame, num_planes);
    let last_idx = get_ref_frame_map_idx(cm, LAST_FRAME as MV_REFERENCE_FRAME);
    assign_frame_buffer_p(ref_map_ptr.offset(last_idx as isize), (*cm).cur_frame);

    if frame_number == 0 {
        let golden_idx = get_ref_frame_map_idx(cm, GOLDEN_FRAME as MV_REFERENCE_FRAME);
        if golden_idx != INVALID_IDX {
            assign_frame_buffer_p(
                ref_map_ptr.offset(golden_idx as isize),
                *ref_map_ptr.offset(last_idx as isize),
            );
        }
        let last2_idx = get_ref_frame_map_idx(cm, LAST2_FRAME as MV_REFERENCE_FRAME);
        if last2_idx != INVALID_IDX {
            assign_frame_buffer_p(
                ref_map_ptr.offset(last2_idx as isize),
                *ref_map_ptr.offset(last_idx as isize),
            );
        }
    }

    (*current_frame).frame_number = (*current_frame).frame_number.wrapping_add(1);
    (*cpi).ref_frame_flags = ref_frame_flags_backup;
    if !intra_only {
        release_scaled_references(cpi);
    }
}

// SAFETY: caller guarantees `firstpass_info` is valid for writes and, when
// `ext_stats_buf` is non-null, it points to `ext_stats_buf_size` initialized
// `FIRSTPASS_STATS`. Uses raw field projections exclusively so the internal
// `stats_buf -> static_stats_buf` self-pointer retains valid provenance.
pub unsafe extern "C-unwind" fn av1_firstpass_info_init(
    firstpass_info: *mut FIRSTPASS_INFO,
    ext_stats_buf: *mut FIRSTPASS_STATS,
    ext_stats_buf_size: i32,
) -> aom_codec_err_t {
    c_assert!(
        !ext_stats_buf.is_null() || ext_stats_buf_size == 0,
        c"IMPLIES(ext_stats_buf == NULL, ext_stats_buf_size == 0)",
        c"upstream/aom/av1/encoder/firstpass.c",
        1563,
        c"av1_firstpass_info_init"
    );
    (&raw mut (*firstpass_info).total_stats).write(core::all_zero_firstpass_stats());
    (*firstpass_info).start_index = 0;
    (*firstpass_info).cur_index = 0;
    (*firstpass_info).past_stats_count = 0;

    if ext_stats_buf.is_null() {
        (*firstpass_info).stats_buf =
            (&raw mut (*firstpass_info).static_stats_buf).cast::<FIRSTPASS_STATS>();
        (*firstpass_info).stats_buf_size = 49;
        (*firstpass_info).stats_count = 0;
        (*firstpass_info).future_stats_count = 0;
        if ext_stats_buf_size == 0 {
            AOM_CODEC_OK
        } else {
            AOM_CODEC_ERROR
        }
    } else {
        (*firstpass_info).stats_buf = ext_stats_buf;
        (*firstpass_info).stats_buf_size = ext_stats_buf_size;
        (*firstpass_info).stats_count = ext_stats_buf_size;
        (*firstpass_info).future_stats_count = ext_stats_buf_size;
        let total = &raw mut (*firstpass_info).total_stats;
        for i in 0..ext_stats_buf_size as isize {
            av1_accumulate_stats(total, ext_stats_buf.offset(i));
        }
        AOM_CODEC_OK
    }
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`. Accesses fields via raw pointers to preserve the
// `stats_buf` self-pointer provenance.
pub unsafe extern "C-unwind" fn av1_firstpass_info_move_cur_index(
    firstpass_info: *mut FIRSTPASS_INFO,
) -> aom_codec_err_t {
    c_assert!(
        (*firstpass_info).future_stats_count + (*firstpass_info).past_stats_count
            == (*firstpass_info).stats_count,
        c"firstpass_info->future_stats_count + firstpass_info->past_stats_count == firstpass_info->stats_count",
        c"upstream/aom/av1/encoder/firstpass.c",
        1601,
        c"av1_firstpass_info_move_cur_index"
    );
    if let Some((cur, future, past)) = core::firstpass_info_move_cur(
        (*firstpass_info).cur_index,
        (*firstpass_info).future_stats_count,
        (*firstpass_info).past_stats_count,
        (*firstpass_info).stats_buf_size,
    ) {
        (*firstpass_info).cur_index = cur;
        (*firstpass_info).future_stats_count = future;
        (*firstpass_info).past_stats_count = past;
        AOM_CODEC_OK
    } else {
        AOM_CODEC_ERROR
    }
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`. Accesses fields via raw pointers to preserve the
// `stats_buf` self-pointer provenance.
pub unsafe extern "C-unwind" fn av1_firstpass_info_pop(
    firstpass_info: *mut FIRSTPASS_INFO,
) -> aom_codec_err_t {
    if let Some((start, count, past)) = core::firstpass_info_pop_indices(
        (*firstpass_info).start_index,
        (*firstpass_info).stats_count,
        (*firstpass_info).past_stats_count,
        (*firstpass_info).stats_buf_size,
    ) {
        (*firstpass_info).start_index = start;
        (*firstpass_info).stats_count = count;
        (*firstpass_info).past_stats_count = past;
        AOM_CODEC_OK
    } else {
        AOM_CODEC_ERROR
    }
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`.
pub unsafe extern "C-unwind" fn av1_firstpass_info_move_cur_index_and_pop(
    firstpass_info: *mut FIRSTPASS_INFO,
) -> aom_codec_err_t {
    let ret = av1_firstpass_info_move_cur_index(firstpass_info);
    if ret != AOM_CODEC_OK {
        return ret;
    }
    av1_firstpass_info_pop(firstpass_info)
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init` and `input_stats` is readable. Uses raw field
// accesses to preserve the `stats_buf -> static_stats_buf` self-pointer.
pub unsafe extern "C-unwind" fn av1_firstpass_info_push(
    firstpass_info: *mut FIRSTPASS_INFO,
    input_stats: *const FIRSTPASS_STATS,
) -> aom_codec_err_t {
    if let Some(next_index) = core::firstpass_info_push_index(
        (*firstpass_info).start_index,
        (*firstpass_info).stats_count,
        (*firstpass_info).stats_buf_size,
    ) {
        let val = *input_stats;
        (*firstpass_info)
            .stats_buf
            .offset(next_index as isize)
            .write(val);
        (*firstpass_info).stats_count += 1;
        (*firstpass_info).future_stats_count += 1;
        av1_accumulate_stats(&raw mut (*firstpass_info).total_stats, &raw const val);
        AOM_CODEC_OK
    } else {
        AOM_CODEC_ERROR
    }
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`. Accesses fields via raw pointers to preserve the
// `stats_buf` self-pointer provenance.
pub unsafe extern "C-unwind" fn av1_firstpass_info_peek(
    firstpass_info: *const FIRSTPASS_INFO,
    offset_from_cur: i32,
) -> *const FIRSTPASS_STATS {
    if let Some(index) = core::firstpass_info_peek_index(
        (*firstpass_info).cur_index,
        (*firstpass_info).past_stats_count,
        (*firstpass_info).future_stats_count,
        (*firstpass_info).stats_buf_size,
        offset_from_cur,
    ) {
        (*firstpass_info)
            .stats_buf
            .offset(index as isize)
            .cast_const()
    } else {
        ptr::null()
    }
}

// SAFETY: caller guarantees `firstpass_info` was initialized by
// `av1_firstpass_info_init`.
pub unsafe extern "C-unwind" fn av1_firstpass_info_future_count(
    firstpass_info: *const FIRSTPASS_INFO,
    offset_from_cur: i32,
) -> i32 {
    core::firstpass_info_future_count((*firstpass_info).future_stats_count, offset_from_cur)
}

// SAFETY: caller guarantees `fp_stats` points to an initialized `FIRSTPASS_STATS`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_fp_wavelet_energy_invalid(
    fp_stats: *const FIRSTPASS_STATS,
) -> i32 {
    c_assert!(
        !fp_stats.is_null(),
        c"fp_stats != NULL",
        c"upstream/aom/av1/encoder/firstpass.h",
        550,
        c"is_fp_wavelet_energy_invalid"
    );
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
