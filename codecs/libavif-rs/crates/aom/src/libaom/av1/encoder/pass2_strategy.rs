/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

/*!\defgroup gf_group_algo Golden Frame Group
 * \ingroup high_level_algo
 * Algorithms regarding determining the length of GF groups and defining GF
 * group structures.
 * @{
 */
/*! @} - end defgroup gf_group_algo */

// Ported from upstream/aom/av1/encoder/pass2_strategy.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use ::core::slice;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::av1::encoder::encode_strategy::is_forced_keyframe_pending;
use crate::av1::encoder::encoder::{
    av1_new_framerate, frame_is_kf_gf_arf, has_no_stats_stage, is_lossless_requested,
    is_one_pass_rt_lag_params, is_stat_consumption_stage, is_stat_consumption_stage_twopass,
};
use crate::av1::encoder::firstpass::{
    av1_accumulate_stats, av1_firstpass_info_future_count, av1_firstpass_info_peek,
    is_fp_wavelet_energy_invalid,
};
use crate::av1::encoder::gop_structure::av1_gop_setup_structure;
use crate::av1::encoder::lookahead::{
    av1_lookahead_depth, av1_lookahead_peek, av1_lookahead_pop_sz,
};
use crate::av1::encoder::ratectrl::{
    av1_calc_iframe_target_size_one_pass_cbr, av1_calc_iframe_target_size_one_pass_vbr,
    av1_calc_pframe_target_size_one_pass_cbr, av1_calc_pframe_target_size_one_pass_vbr,
    av1_rc_scene_detection_onepass_rt, av1_rc_set_frame_target,
};
use crate::av1::encoder::temporal_filter::{av1_tf_info_filtering, av1_tf_info_reset};
use crate::av1::encoder::tpl_model::{av1_tpl_preload_rc_estimate, av1_tpl_setup_stats};
use crate::av1::encoder::types::*;
use crate::types::*;

pub const DEFAULT_KF_BOOST: i32 = 2300;
pub const DEFAULT_GF_BOOST: i32 = 2000;
pub const MIN_ACTIVE_AREA: f64 = 0.5;
pub const MAX_ACTIVE_AREA: f64 = 1.0;
pub const ACT_AREA_CORRECTION: f64 = 0.5;
pub const ERR_DIVISOR: f64 = 96.0;
pub const INTRA_PART: f64 = 0.005;
pub const LOW_SR_DIFF_TRHESH: f64 = 0.01;
pub const NCOUNT_FRAME_II_THRESH: f64 = 5.0;
pub const LOW_CODED_ERR_PER_MB: f64 = 0.01;
pub const DEFAULT_ZM_FACTOR: f64 = 0.5;
pub const BOOST_FACTOR: f64 = 12.5;
pub const GF_MAX_BOOST: f64 = 90.0;
pub const GF_MIN_BOOST: i32 = 50;
pub const MIN_DECAY_FACTOR: f64 = 0.01;
pub const ARF_ABS_ZOOM_THRESH: f64 = 4.4;
pub const SMOOTH_FILT_LEN: i32 = 7;
pub const HALF_FILT_LEN: i32 = SMOOTH_FILT_LEN / 2;
pub const WINDOW_SIZE: i32 = 7;
pub const HALF_WIN: i32 = WINDOW_SIZE / 2;
pub const REDUCE_GF_LENGTH_THRESH: i32 = 4;
pub const REDUCE_GF_LENGTH_TO_KEY_THRESH: i32 = 9;
pub const REDUCE_GF_LENGTH_BY: i32 = 1;
pub const LAST_ALR_BOOST_FACTOR: f32 = 0.2;
pub const MIN_INTRA_LEVEL: f64 = 0.25;
pub const INTRA_VS_INTER_THRESH: f64 = 2.0;
pub const VERY_LOW_INTER_THRESH: f64 = 0.05;
pub const KF_II_ERR_THRESHOLD: f64 = 1.9;
pub const ERR_CHANGE_THRESHOLD: f64 = 0.4;
pub const II_IMPROVEMENT_THRESHOLD: f64 = 3.5;
pub const KF_II_MAX: f64 = 128.0;
pub const VERY_LOW_II: f64 = 1.5;
pub const ERROR_SPIKE: f64 = 5.0;
pub const FRAMES_TO_CHECK_DECAY: i32 = 8;
pub const KF_MIN_FRAME_BOOST: f64 = 80.0;
pub const KF_MAX_FRAME_BOOST: f64 = 128.0;
pub const MAX_KF_BITS_INTERVAL_SINGLE_PASS: i32 = 5;
pub const MINQ_ADJ_LIMIT: i32 = 48;
pub const MINQ_ADJ_LIMIT_CQ: i32 = 20;
pub const HIGH_UNDERSHOOT_RATIO: i32 = 2;

#[forbid(unsafe_code)]
mod core {
    #[cfg(test)]
    use ::core::mem::MaybeUninit;

    use super::{
        ACT_AREA_CORRECTION, ARF_ABS_ZOOM_THRESH, BOOST_FACTOR, DEFAULT_GF_BOOST, DEFAULT_KF_BOOST,
        DEFAULT_ZM_FACTOR, ERROR_SPIKE, ERR_CHANGE_THRESHOLD, ERR_DIVISOR, FRAMES_TO_CHECK_DECAY,
        GF_MAX_BOOST, GF_MIN_BOOST, HALF_FILT_LEN, HALF_WIN, HIGH_UNDERSHOOT_RATIO,
        II_IMPROVEMENT_THRESHOLD, INTRA_PART, INTRA_VS_INTER_THRESH, KF_II_ERR_THRESHOLD,
        KF_II_MAX, KF_MAX_FRAME_BOOST, KF_MIN_FRAME_BOOST, LAST_ALR_BOOST_FACTOR,
        LOW_CODED_ERR_PER_MB, LOW_SR_DIFF_TRHESH, MAX_ACTIVE_AREA,
        MAX_KF_BITS_INTERVAL_SINGLE_PASS, MINQ_ADJ_LIMIT, MINQ_ADJ_LIMIT_CQ, MIN_ACTIVE_AREA,
        MIN_DECAY_FACTOR, MIN_INTRA_LEVEL, NCOUNT_FRAME_II_THRESH, REDUCE_GF_LENGTH_BY,
        REDUCE_GF_LENGTH_THRESH, REDUCE_GF_LENGTH_TO_KEY_THRESH, VERY_LOW_II,
        VERY_LOW_INTER_THRESH, WINDOW_SIZE,
    };
    use crate::aom_dsp::aom_dsp_common::{clamp, fclamp};
    use crate::av1::common::av1_common_int::is_valid_seq_level_idx;
    use crate::av1::encoder::encoder::is_altref_enabled;
    use crate::av1::encoder::level::{av1_get_max_bitrate_for_level, is_in_operating_point};
    use crate::av1::encoder::ratectrl::av1_convert_qindex_to_q;
    use crate::av1::encoder::rc_utils::av1_get_gfu_boost_projection_factor;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    pub const ZERO_FP_STATS: FIRSTPASS_STATS = FIRSTPASS_STATS {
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
    };

    const Q_POW_TERM: [f64; 9] = [0.65, 0.70, 0.75, 0.80, 0.85, 0.90, 0.95, 0.95, 0.95];

    const LAYER_FRACTION: [f64; 7] = [1.0, 0.70, 0.55, 0.60, 0.60, 1.0, 1.0];

    const SMOOTH_FILT: [f64; 7] = [0.006, 0.061, 0.242, 0.383, 0.242, 0.061, 0.006];

    #[inline(always)]
    fn nonzero_denom(val: f64) -> f64 {
        if val < 0.0 {
            val - 0.000001
        } else {
            val + 0.000001
        }
    }

    #[inline]
    pub fn kf_boost_projection_factor(frame_count: i32) -> f64 {
        let mut factor = (frame_count as f64).sqrt();
        if factor >= 10.0 {
            factor = 10.0;
        }
        if factor <= 4.0 {
            factor = 4.0;
        }
        75.0 + 14.0 * factor
    }

    #[inline]
    pub fn calculate_active_area(mb_rows: i32, this_frame: &FIRSTPASS_STATS) -> f64 {
        let active_pct = 1.0
            - (this_frame.intra_skip_pct / 2.0
                + this_frame.inactive_zone_rows * 2.0 / mb_rows as f64);
        fclamp(active_pct, MIN_ACTIVE_AREA, MAX_ACTIVE_AREA)
    }

    pub fn calculate_modified_err_new(
        mb_rows: i32,
        total_stats: Option<&FIRSTPASS_STATS>,
        this_stats: &FIRSTPASS_STATS,
        vbrbias: i32,
        modified_error_min: f64,
        modified_error_max: f64,
    ) -> f64 {
        let Some(total_stats) = total_stats else {
            return 0.0;
        };
        let av_weight = total_stats.weight / total_stats.count;
        let av_err = total_stats.coded_error * av_weight / total_stats.count;
        let mut modified_error = av_err
            * (this_stats.coded_error * this_stats.weight / nonzero_denom(av_err))
                .powf(vbrbias as f64 / 100.0);
        modified_error *= calculate_active_area(mb_rows, this_stats).powf(ACT_AREA_CORRECTION);
        fclamp(modified_error, modified_error_min, modified_error_max)
    }

    pub fn frame_max_bits(
        avg_frame_bandwidth: i32,
        max_frame_bandwidth: i32,
        vbrmax_section: i32,
    ) -> i32 {
        let mut max_bits = avg_frame_bandwidth as i64 * vbrmax_section as i64 / 100;
        if max_bits < 0 {
            max_bits = 0;
        } else if max_bits > max_frame_bandwidth as i64 {
            max_bits = max_frame_bandwidth as i64;
        }
        max_bits as i32
    }

    pub fn calc_correction_factor(
        err_per_mb: f64,
        q: i32,
        inactive_zone: f64,
        lower_qindex_on_static_frame: bool,
    ) -> f64 {
        let mut error_term = err_per_mb / ERR_DIVISOR;
        if lower_qindex_on_static_frame {
            error_term *= 1.0
                - if 0.6 < inactive_zone {
                    0.6
                } else {
                    inactive_zone
                };
        }
        let index = (q >> 5) as usize;
        let power_term = Q_POW_TERM[index]
            + (Q_POW_TERM[index + 1] - Q_POW_TERM[index]) * (q % 32) as f64 / 32.0;
        c_assert!(
            error_term >= 0.0,
            c"error_term >= 0.0",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            183,
            c"calc_correction_factor"
        );
        fclamp(error_term.powf(power_term), 0.05, 5.0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_bpm_factor(
        bpm_factor: &mut f64,
        rate_err_tol: i32,
        err_estimate: i32,
        bits_left: i64,
        total_actual_bits: i64,
        vbr_bits_off_target: i64,
        bits_off_target: i64,
        rolling_arf_group_actual_bits: i32,
        rolling_arf_group_target_bits: i32,
        lap_enabled: bool,
    ) {
        let damp_fac = if 5.0 > rate_err_tol as f64 / 10.0 {
            5.0
        } else {
            rate_err_tol as f64 / 10.0
        };
        let mut rate_err_factor = 1.0;
        let denom_bits = if total_actual_bits > bits_left {
            total_actual_bits
        } else {
            bits_left
        };
        let adj_limit_cap = if rate_err_tol != 0 {
            let initial_adj_limit = 0.0626;
            let abs_err_tol = 0.6 * rate_err_tol as f64;
            let step_size = (0.2 - initial_adj_limit) / (rate_err_tol as f64 - abs_err_tol);
            let abs_err_till_now = 100.0 * (vbr_bits_off_target as f64 / denom_bits as f64).abs();
            if abs_err_till_now >= abs_err_tol {
                let candidate = initial_adj_limit + (abs_err_till_now - abs_err_tol) * step_size;
                if 0.2 < candidate {
                    0.2
                } else {
                    candidate
                }
            } else {
                initial_adj_limit
            }
        } else {
            0.2
        };
        let tol_limit = (100 - rate_err_tol) as f64 / 200.0;
        let adj_limit = if adj_limit_cap > tol_limit {
            adj_limit_cap
        } else {
            tol_limit
        };
        let min_fac = 1.0 - adj_limit;
        let max_fac = 1.0 + adj_limit;
        if bits_off_target != 0 && total_actual_bits > 0 {
            if lap_enabled {
                let target_f = rolling_arf_group_target_bits as f64;
                rate_err_factor = rolling_arf_group_actual_bits as f64 / nonzero_denom(target_f);
            } else {
                rate_err_factor = 1.0 - vbr_bits_off_target as f64 / denom_bits as f64;
            }
            if *bpm_factor != 1.0 || lap_enabled {
                rate_err_factor = 1.0 + (rate_err_factor - 1.0) / damp_fac;
            }
            let capped = if max_fac < rate_err_factor {
                max_fac
            } else {
                rate_err_factor
            };
            rate_err_factor = if min_fac > capped { min_fac } else { capped };
        }
        if (rate_err_factor < 1.0 && err_estimate >= 0)
            || (rate_err_factor > 1.0 && err_estimate <= 0)
        {
            *bpm_factor *= rate_err_factor;
            if rate_err_tol >= 100 {
                let capped = if max_fac < *bpm_factor {
                    max_fac
                } else {
                    *bpm_factor
                };
                *bpm_factor = if min_fac > capped { min_fac } else { capped };
            } else {
                let capped = if 10.0 < *bpm_factor {
                    10.0
                } else {
                    *bpm_factor
                };
                *bpm_factor = if 0.1 > capped { 0.1 } else { capped };
            }
        }
    }

    pub fn qbpm_enumerator(rate_err_tol: i32, use_smaller_enumerator: bool) -> i32 {
        let base = if use_smaller_enumerator {
            1_050_000
        } else {
            1_125_750
        };
        let excess = if rate_err_tol - 25 > 0 {
            rate_err_tol - 25
        } else {
            0
        };
        let clamped_excess = if 75 < excess { 75 } else { excess };
        base + 300_000 * clamped_excess / 75
    }

    #[allow(clippy::too_many_arguments)]
    pub fn find_qindex_by_rate_with_correction(
        desired_bits_per_mb: u64,
        error_per_mb: f64,
        lower_qindex_on_static_frame: bool,
        group_weight_factor: f64,
        rate_err_tol: i32,
        best_qindex: i32,
        worst_qindex: i32,
        use_smaller_enumerator: bool,
        inactive_zone: f64,
        q_from_qindex: impl Fn(i32) -> f64,
    ) -> i32 {
        c_assert!(
            best_qindex <= worst_qindex,
            c"best_qindex <= worst_qindex",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            330,
            c"find_qindex_by_rate_with_correction"
        );
        let mut low = best_qindex;
        let mut high = worst_qindex;
        while low < high {
            let mid = (low + high) >> 1;
            let mid_factor = calc_correction_factor(
                error_per_mb,
                mid,
                inactive_zone,
                lower_qindex_on_static_frame,
            );
            let q = q_from_qindex(mid);
            let enumerator = qbpm_enumerator(rate_err_tol, use_smaller_enumerator);
            let mid_bits_per_mb = (enumerator as f64 * mid_factor * group_weight_factor / q) as u64;
            if mid_bits_per_mb > desired_bits_per_mb {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        low
    }

    pub fn get_sr_decay_rate(frame: &FIRSTPASS_STATS) -> f64 {
        let sr_diff = frame.sr_coded_error - frame.coded_error;
        let mut sr_decay = 1.0;
        let mut modified_pct_inter = frame.pcnt_inter;
        if frame.coded_error > LOW_CODED_ERR_PER_MB
            && frame.intra_error / nonzero_denom(frame.coded_error) < NCOUNT_FRAME_II_THRESH
        {
            modified_pct_inter = frame.pcnt_inter - frame.pcnt_neutral;
        }
        let modified_pcnt_intra = 100.0 * (1.0 - modified_pct_inter);
        if sr_diff > LOW_SR_DIFF_TRHESH {
            let sr_diff_part = sr_diff * 0.25 / frame.intra_error;
            sr_decay = 1.0 - sr_diff_part - INTRA_PART * modified_pcnt_intra;
        }
        if sr_decay > 0.75 {
            sr_decay
        } else {
            0.75
        }
    }

    pub fn get_zero_motion_factor(frame: &FIRSTPASS_STATS) -> f64 {
        let zero_motion_pct = frame.pcnt_inter - frame.pcnt_motion;
        let sr_decay = get_sr_decay_rate(frame);
        if sr_decay < zero_motion_pct {
            sr_decay
        } else {
            zero_motion_pct
        }
    }

    pub fn get_prediction_decay_rate(frame_stats: &FIRSTPASS_STATS) -> f64 {
        let sr_decay_rate = get_sr_decay_rate(frame_stats);
        let mut zero_motion_factor =
            DEFAULT_ZM_FACTOR * (frame_stats.pcnt_inter - frame_stats.pcnt_motion);
        if zero_motion_factor > 1.0 {
            zero_motion_factor = 1.0;
        } else if zero_motion_factor < 0.0 {
            zero_motion_factor = 0.0;
        }
        let blended = sr_decay_rate + (1.0 - sr_decay_rate) * zero_motion_factor;
        if zero_motion_factor > blended {
            zero_motion_factor
        } else {
            blended
        }
    }

    pub fn accumulate_frame_motion_stats(
        stats: &FIRSTPASS_STATS,
        gf_stats: &mut GF_GROUP_STATS,
        f_w: f64,
        f_h: f64,
    ) {
        let pct = stats.pcnt_motion;
        gf_stats.this_frame_mv_in_out = stats.mv_in_out_count * pct;
        gf_stats.mv_in_out_accumulator += gf_stats.this_frame_mv_in_out;
        gf_stats.abs_mv_in_out_accumulator += gf_stats.this_frame_mv_in_out.abs();
        if pct > 0.05 {
            let mvr_ratio = stats.mvr_abs.abs() / nonzero_denom(stats.MVr.abs());
            let mvc_ratio = stats.mvc_abs.abs() / nonzero_denom(stats.MVc.abs());
            gf_stats.mv_ratio_accumulator += pct
                * if mvr_ratio < stats.mvr_abs * f_h {
                    mvr_ratio
                } else {
                    stats.mvr_abs * f_h
                };
            gf_stats.mv_ratio_accumulator += pct
                * if mvc_ratio < stats.mvc_abs * f_w {
                    mvc_ratio
                } else {
                    stats.mvc_abs * f_w
                };
        }
    }

    pub fn accumulate_this_frame_stats(
        stats: &FIRSTPASS_STATS,
        mod_frame_err: f64,
        gf_stats: &mut GF_GROUP_STATS,
    ) {
        gf_stats.gf_group_err += mod_frame_err;
        gf_stats.gf_group_raw_error += stats.coded_error;
        gf_stats.gf_group_skip_pct += stats.intra_skip_pct;
        gf_stats.gf_group_inactive_zone_rows += stats.inactive_zone_rows;
    }

    pub fn accumulate_next_frame_stats(
        stats: &FIRSTPASS_STATS,
        flash_detected: bool,
        frames_since_key: i32,
        cur_idx: i32,
        gf_stats: &mut GF_GROUP_STATS,
        f_w: i32,
        f_h: i32,
    ) {
        accumulate_frame_motion_stats(stats, gf_stats, f_w as f64, f_h as f64);
        gf_stats.avg_sr_coded_error += stats.sr_coded_error;
        gf_stats.avg_pcnt_second_ref += stats.pcnt_second_ref;
        gf_stats.avg_new_mv_count += stats.new_mv_count;
        gf_stats.avg_wavelet_energy += stats.frame_avg_wavelet_energy;
        if stats.raw_error_stdev.abs() > 0.000001 {
            gf_stats.non_zero_stdev_count += 1;
            gf_stats.avg_raw_err_stdev += stats.raw_error_stdev;
        }
        if !flash_detected {
            gf_stats.last_loop_decay_rate = gf_stats.loop_decay_rate;
            gf_stats.loop_decay_rate = get_prediction_decay_rate(stats);
            gf_stats.decay_accumulator *= gf_stats.loop_decay_rate;
            if frames_since_key + cur_idx - 1 > 1 {
                let zmf = get_zero_motion_factor(stats);
                if zmf < gf_stats.zero_motion_accumulator {
                    gf_stats.zero_motion_accumulator = zmf;
                }
            }
        }
    }

    pub fn average_gf_stats(total_frame: i32, gf_stats: &mut GF_GROUP_STATS) {
        if total_frame != 0 {
            gf_stats.avg_sr_coded_error /= total_frame as f64;
            gf_stats.avg_pcnt_second_ref /= total_frame as f64;
            gf_stats.avg_new_mv_count /= total_frame as f64;
            gf_stats.avg_wavelet_energy /= total_frame as f64;
        }
        if gf_stats.non_zero_stdev_count != 0 {
            gf_stats.avg_raw_err_stdev /= gf_stats.non_zero_stdev_count as f64;
        }
    }

    #[inline]
    pub fn baseline_err_per_mb(frame_width: i32, frame_height: i32) -> f64 {
        let screen_area = (frame_height * frame_width) as u32;
        if screen_area <= 640 * 360 {
            500.0
        } else {
            1000.0
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn calc_frame_boost(
        lq: f64,
        frame_width: i32,
        frame_height: i32,
        mb_rows: i32,
        this_frame: &FIRSTPASS_STATS,
        this_frame_mv_in_out: f64,
        mut max_boost: f64,
        scale_max_boost: bool,
    ) -> f64 {
        let boost_q_correction = if 0.5 + lq * 0.015 < 1.5 {
            0.5 + lq * 0.015
        } else {
            1.5
        };
        let active_area = calculate_active_area(mb_rows, this_frame);
        let base_err = baseline_err_per_mb(frame_width, frame_height) * active_area;
        let intra_err = this_frame.intra_error * active_area;
        let num = if base_err > intra_err {
            base_err
        } else {
            intra_err
        };
        let mut frame_boost = num / nonzero_denom(this_frame.coded_error);
        frame_boost = frame_boost * BOOST_FACTOR * boost_q_correction;
        if this_frame_mv_in_out > 0.0 {
            frame_boost += frame_boost * (this_frame_mv_in_out * 2.0);
            if scale_max_boost {
                max_boost += max_boost * (this_frame_mv_in_out * 2.0);
            }
        } else {
            frame_boost += frame_boost * (this_frame_mv_in_out / 2.0);
        }
        let max_scaled = max_boost * boost_q_correction;
        if frame_boost < max_scaled {
            frame_boost
        } else {
            max_scaled
        }
    }

    pub fn calc_kf_frame_boost(
        lq: f64,
        frame_width: i32,
        frame_height: i32,
        mb_rows: i32,
        this_frame: &FIRSTPASS_STATS,
        sr_accumulator: &mut f64,
        max_boost: f64,
    ) -> f64 {
        let boost_q_correction = if 0.50 + lq * 0.015 < 2.00 {
            0.50 + lq * 0.015
        } else {
            2.00
        };
        let active_area = calculate_active_area(mb_rows, this_frame);
        let base_err = baseline_err_per_mb(frame_width, frame_height) * active_area;
        let intra_err = this_frame.intra_error * active_area;
        let num = if base_err > intra_err {
            base_err
        } else {
            intra_err
        };
        let denom = (this_frame.coded_error + *sr_accumulator) * active_area;
        let mut frame_boost = num / nonzero_denom(denom);
        *sr_accumulator += this_frame.sr_coded_error - this_frame.coded_error;
        if *sr_accumulator < 0.0 {
            *sr_accumulator = 0.0;
        }
        frame_boost = (frame_boost + 40.0) * boost_q_correction;
        let max_scaled = max_boost * boost_q_correction;
        if frame_boost < max_scaled {
            frame_boost
        } else {
            max_scaled
        }
    }

    #[inline]
    pub fn read_stats_at(
        stats: &[FIRSTPASS_STATS],
        base_idx: isize,
        offset: i32,
    ) -> Option<&FIRSTPASS_STATS> {
        let idx = base_idx + offset as isize;
        if idx >= 0 && (idx as usize) < stats.len() {
            Some(&stats[idx as usize])
        } else {
            None
        }
    }

    #[inline]
    pub fn detect_flash_at(stats: &[FIRSTPASS_STATS], base_idx: isize, offset: i32) -> bool {
        matches!(
            read_stats_at(stats, base_idx, offset),
            Some(f) if f.pcnt_second_ref > f.pcnt_inter && f.pcnt_second_ref >= 0.5
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn calc_arf_boost_core(
        stats: &[FIRSTPASS_STATS],
        cur_idx: isize,
        lq: f64,
        frame_width: i32,
        frame_height: i32,
        mb_rows: i32,
        baseline_gf_interval: i32,
        offset: i32,
        f_frames: i32,
        b_frames: i32,
        project_gfu_boost: bool,
        scale_max_boost: bool,
        gfu_projection_factor: impl Fn(f64, f64, i32) -> f64,
    ) -> (i32, i32, i32) {
        let mut gf_stats = init_gf_stats();
        let mut boost_score = NORMAL_BOOST as f64;
        let mut used = 0i32;

        for i in 0..f_frames {
            let Some(this_frame) = read_stats_at(stats, cur_idx, i + offset) else {
                break;
            };
            accumulate_frame_motion_stats(
                this_frame,
                &mut gf_stats,
                frame_width as f64,
                frame_height as f64,
            );
            let flash_detected = detect_flash_at(stats, cur_idx, i + offset)
                || detect_flash_at(stats, cur_idx, i + offset + 1);
            if !flash_detected {
                gf_stats.decay_accumulator *= get_prediction_decay_rate(this_frame);
                if gf_stats.decay_accumulator < MIN_DECAY_FACTOR {
                    gf_stats.decay_accumulator = MIN_DECAY_FACTOR;
                }
            }
            boost_score += gf_stats.decay_accumulator
                * calc_frame_boost(
                    lq,
                    frame_width,
                    frame_height,
                    mb_rows,
                    this_frame,
                    gf_stats.this_frame_mv_in_out,
                    GF_MAX_BOOST,
                    scale_max_boost,
                );
            used += 1;
        }

        let mut arf_boost = boost_score as i32;
        boost_score = 0.0;
        gf_stats = init_gf_stats();

        let mut i = -1;
        while i >= -b_frames {
            let Some(this_frame) = read_stats_at(stats, cur_idx, i + offset) else {
                break;
            };
            accumulate_frame_motion_stats(
                this_frame,
                &mut gf_stats,
                frame_width as f64,
                frame_height as f64,
            );
            let flash_detected = detect_flash_at(stats, cur_idx, i + offset)
                || detect_flash_at(stats, cur_idx, i + offset + 1);
            if !flash_detected {
                gf_stats.decay_accumulator *= get_prediction_decay_rate(this_frame);
                if gf_stats.decay_accumulator < MIN_DECAY_FACTOR {
                    gf_stats.decay_accumulator = MIN_DECAY_FACTOR;
                }
            }
            boost_score += gf_stats.decay_accumulator
                * calc_frame_boost(
                    lq,
                    frame_width,
                    frame_height,
                    mb_rows,
                    this_frame,
                    gf_stats.this_frame_mv_in_out,
                    GF_MAX_BOOST,
                    scale_max_boost,
                );
            used += 1;
            i -= 1;
        }

        arf_boost += boost_score as i32;
        let required = f_frames + b_frames;
        if project_gfu_boost && used < required {
            let min_boost_factor = (baseline_gf_interval as f64).sqrt();
            let tpl_factor = gfu_projection_factor(min_boost_factor, MAX_GFUBOOST_FACTOR, required);
            let tpl_factor_num_stats =
                gfu_projection_factor(min_boost_factor, MAX_GFUBOOST_FACTOR, used);
            arf_boost =
                (tpl_factor * arf_boost as f64 / tpl_factor_num_stats).round_ties_even() as i32;
        }
        if arf_boost < (b_frames + f_frames) * GF_MIN_BOOST {
            arf_boost = (b_frames + f_frames) * GF_MIN_BOOST;
        }
        (arf_boost, used, required)
    }

    pub fn calculate_section_intra_ratio(stats: &[FIRSTPASS_STATS], section_length: i32) -> i32 {
        let mut intra_error = 0.0;
        let mut coded_error = 0.0;
        let limit = if section_length > 0 {
            (section_length as usize).min(stats.len())
        } else {
            0
        };
        for s in &stats[..limit] {
            intra_error += s.intra_error;
            coded_error += s.coded_error;
        }
        (intra_error / nonzero_denom(coded_error)) as i32
    }

    pub fn calculate_total_gf_group_bits(
        max_bits: i32,
        baseline_gf_interval: i32,
        kf_group_bits: i64,
        kf_group_error_left: f64,
        gf_group_err: f64,
    ) -> i64 {
        let mut total_group_bits = if kf_group_bits > 0 && kf_group_error_left > 0.0 {
            (kf_group_bits as f64 * (gf_group_err / kf_group_error_left)) as i64
        } else {
            0
        };
        if total_group_bits < 0 {
            total_group_bits = 0;
        } else if total_group_bits > kf_group_bits {
            total_group_bits = kf_group_bits;
        }
        let cap = max_bits as i64 * baseline_gf_interval as i64;
        if total_group_bits > cap {
            total_group_bits = cap;
        }
        total_group_bits
    }

    pub fn calculate_boost_bits(frame_count: i32, mut boost: i32, total_group_bits: i64) -> i32 {
        if boost == 0 || total_group_bits <= 0 {
            return 0;
        }
        if frame_count <= 0 {
            return if total_group_bits < i32::MAX as i64 {
                total_group_bits as i32
            } else {
                i32::MAX
            };
        }
        let mut allocation_chunks = frame_count * 100 + boost;
        if boost > 1023 {
            let divisor = boost >> 10;
            boost /= divisor;
            allocation_chunks /= divisor;
        }
        let bits = (boost as i64 * total_group_bits / allocation_chunks as i64) as i32;
        if bits > 0 {
            bits
        } else {
            0
        }
    }

    pub fn calculate_boost_factor(frame_count: i32, bits: i32, total_group_bits: i64) -> i32 {
        (100.0 * frame_count as f64 * bits as f64 / (total_group_bits - bits as i64) as f64) as i32
    }

    #[allow(clippy::too_many_arguments)]
    pub fn adjust_boost_bits_for_target_level_core(
        operating_points_cnt_minus_1: i32,
        operating_point_idc: &[i32; 32],
        target_seq_level_idx: &[AV1_LEVEL; 32],
        tier0: i32,
        profile: BITSTREAM_PROFILE,
        temporal_layer_id: i32,
        spatial_layer_id: i32,
        framerate: f64,
        frames_to_key: i32,
        baseline_gf_interval: i32,
        kf_boost: &mut i32,
        gfu_boost: &mut i32,
        mut bits_assigned: i32,
        group_bits: i64,
        frame_type: i32,
    ) -> i32 {
        for index in 0..(operating_points_cnt_minus_1 + 1) as usize {
            if is_in_operating_point(
                operating_point_idc[index],
                temporal_layer_id,
                spatial_layer_id,
            ) == 0
            {
                continue;
            }
            let target_level = target_seq_level_idx[index];
            if target_level as i32 >= SEQ_LEVELS as i32 {
                continue;
            }
            c_assert!(
                is_valid_seq_level_idx(target_level) != 0,
                c"is_valid_seq_level_idx(target_level)",
                c"upstream/aom/av1/encoder/pass2_strategy.c",
                944,
                c"adjust_boost_bits_for_target_level"
            );
            let level_bitrate_limit =
                av1_get_max_bitrate_for_level(target_level, tier0, profile) as f64;
            let target_bits_per_frame = (level_bitrate_limit / framerate) as i32;
            if frame_type == 0 {
                let level_enforced_max_kf_bits = target_bits_per_frame * 8;
                if bits_assigned > level_enforced_max_kf_bits {
                    let frames = frames_to_key - 1;
                    *kf_boost =
                        calculate_boost_factor(frames, level_enforced_max_kf_bits, group_bits);
                    bits_assigned = calculate_boost_bits(frames, *kf_boost, group_bits);
                }
            } else if frame_type == 1 {
                let level_enforced_max_arf_bits = target_bits_per_frame * 4;
                if bits_assigned > level_enforced_max_arf_bits {
                    *gfu_boost = calculate_boost_factor(
                        baseline_gf_interval,
                        level_enforced_max_arf_bits,
                        group_bits,
                    );
                    bits_assigned =
                        calculate_boost_bits(baseline_gf_interval, *gfu_boost, group_bits);
                }
            } else {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/pass2_strategy.c",
                    971,
                    c"adjust_boost_bits_for_target_level"
                );
            }
        }
        bits_assigned
    }

    pub fn allocate_gf_group_bits(
        gf_group: &mut GF_GROUP,
        baseline_gf_interval: i32,
        frames_since_key: i32,
        gf_group_bits: i64,
        mut gf_arf_bits: i32,
        key_frame: bool,
        use_arf: bool,
    ) {
        let mut total_group_bits = gf_group_bits;
        let gf_group_size = gf_group.size;
        let mut layer_frames = [0i32; 7];
        let frame_index = usize::from(key_frame);
        if use_arf {
            total_group_bits -= gf_arf_bits as i64;
        }
        let num_frames = (baseline_gf_interval - i32::from(frames_since_key == 0)).max(1);
        let base_frame_bits = (total_group_bits / num_frames as i64) as i32;
        let max_arf_layer = gf_group.max_layer_depth - 1;

        for idx in frame_index..gf_group_size as usize {
            let ut = u32::from(gf_group.update_type[idx]);
            if ut == ARF_UPDATE || ut == INTNL_ARF_UPDATE {
                layer_frames[gf_group.layer_depth[idx] as usize] += 1;
            }
        }

        let mut layer_extra_bits = [0i32; 7];
        c_assert!(
            max_arf_layer <= 6,
            c"max_arf_layer <= MAX_ARF_LAYERS",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            1017,
            c"allocate_gf_group_bits"
        );
        let mut i = 1;
        while i <= max_arf_layer {
            let idx = i as usize;
            let fraction = if i == max_arf_layer {
                1.0
            } else {
                LAYER_FRACTION[idx]
            };
            let denom = layer_frames[idx].max(1) as f64;
            layer_extra_bits[idx] = (gf_arf_bits as f64 * fraction / denom) as i32;
            gf_arf_bits -= (gf_arf_bits as f64 * fraction) as i32;
            i += 1;
        }

        for idx in frame_index..gf_group_size as usize {
            match u32::from(gf_group.update_type[idx]) {
                ARF_UPDATE | INTNL_ARF_UPDATE => {
                    let arf_extra_bits = layer_extra_bits[gf_group.layer_depth[idx] as usize];
                    gf_group.bit_allocation[idx] = if base_frame_bits > i32::MAX - arf_extra_bits {
                        i32::MAX
                    } else {
                        base_frame_bits + arf_extra_bits
                    };
                }
                INTNL_OVERLAY_UPDATE | OVERLAY_UPDATE => {
                    gf_group.bit_allocation[idx] = 0;
                }
                _ => {
                    gf_group.bit_allocation[idx] = base_frame_bits;
                }
            }
        }
        if gf_group_size < MAX_STATIC_GF_GROUP_LENGTH {
            gf_group.bit_allocation[gf_group_size as usize] = 0;
        }
    }

    #[inline]
    pub fn is_almost_static(
        gf_zero_motion: f64,
        kf_zero_motion: i32,
        is_lap_enabled: bool,
    ) -> bool {
        if is_lap_enabled {
            gf_zero_motion >= 0.999
        } else {
            gf_zero_motion >= 0.995 && kf_zero_motion >= STATIC_KF_GROUP_THRESH
        }
    }

    pub fn init_gf_stats() -> GF_GROUP_STATS {
        GF_GROUP_STATS {
            gf_group_err: 0.0,
            gf_group_raw_error: 0.0,
            gf_group_skip_pct: 0.0,
            gf_group_inactive_zone_rows: 0.0,
            mv_ratio_accumulator: 0.0,
            decay_accumulator: 1.0,
            zero_motion_accumulator: 1.0,
            loop_decay_rate: 1.0,
            last_loop_decay_rate: 1.0,
            this_frame_mv_in_out: 0.0,
            mv_in_out_accumulator: 0.0,
            abs_mv_in_out_accumulator: 0.0,
            avg_sr_coded_error: 0.0,
            avg_pcnt_second_ref: 0.0,
            avg_new_mv_count: 0.0,
            avg_wavelet_energy: 0.0,
            avg_raw_err_stdev: 0.0,
            non_zero_stdev_count: 0,
        }
    }

    pub fn smooth_filter_stats(
        stats: &[FIRSTPASS_STATS],
        start_idx: i32,
        last_idx: i32,
        filt_intra_err: &mut [f64],
        filt_coded_err: &mut [f64],
    ) {
        let mut i = start_idx;
        while i <= last_idx {
            let mut sum = 0.0;
            let mut total_wt = 0.0;
            let mut j = -HALF_FILT_LEN;
            while j <= HALF_FILT_LEN {
                let idx = clamp(i + j, start_idx, last_idx) as usize;
                if stats[idx].is_flash == 0 {
                    let w = SMOOTH_FILT[(j + HALF_FILT_LEN) as usize];
                    sum += w * stats[idx].intra_error;
                    total_wt += w;
                }
                j += 1;
            }
            filt_intra_err[i as usize] = if total_wt > 0.01 {
                sum / total_wt
            } else {
                stats[i as usize].intra_error
            };
            i += 1;
        }

        i = start_idx;
        while i <= last_idx {
            let mut sum = 0.0;
            let mut total_wt = 0.0;
            let mut j = -HALF_FILT_LEN;
            while j <= HALF_FILT_LEN {
                let idx = clamp(i + j, start_idx, last_idx);
                if !(stats[idx as usize].is_flash != 0
                    || (idx > 0 && stats[(idx - 1) as usize].is_flash != 0))
                {
                    let w = SMOOTH_FILT[(j + HALF_FILT_LEN) as usize];
                    sum += w * stats[idx as usize].coded_error;
                    total_wt += w;
                }
                j += 1;
            }
            filt_coded_err[i as usize] = if total_wt > 0.01 {
                sum / total_wt
            } else {
                stats[i as usize].coded_error
            };
            i += 1;
        }
    }

    pub fn get_gradient(values: &[f64], start: i32, last: i32, grad: &mut [f64]) {
        if start == last {
            grad[start as usize] = 0.0;
            return;
        }
        let mut i = start;
        while i <= last {
            let prev = if i - 1 > start { i - 1 } else { start };
            let next = if i + 1 < last { i + 1 } else { last };
            grad[i as usize] =
                (values[next as usize] - values[prev as usize]) / (next - prev) as f64;
            i += 1;
        }
    }

    pub fn find_next_scenecut(stats: &[FIRSTPASS_STATS], first: i32, last: i32) -> i32 {
        if last - first == 0 {
            return -1;
        }
        let mut i = first;
        while i <= last {
            let iu = i as usize;
            if stats[iu].is_flash == 0 && !(i > 0 && stats[iu - 1].is_flash != 0) {
                let temp_intra = if stats[iu].intra_error > 0.01 {
                    stats[iu].intra_error
                } else {
                    0.01
                };
                let this_ratio = stats[iu].coded_error / temp_intra;
                let mut max_prev_ratio = 0.0;
                let mut max_prev_coded = 0.0;
                let mut j = if first > i - HALF_WIN {
                    first
                } else {
                    i - HALF_WIN
                };
                while j < i {
                    let ju = j as usize;
                    if stats[ju].is_flash == 0 && !(j > 0 && stats[ju - 1].is_flash != 0) {
                        let j_intra = if stats[ju].intra_error > 0.01 {
                            stats[ju].intra_error
                        } else {
                            0.01
                        };
                        let temp_ratio = stats[ju].coded_error / j_intra;
                        if temp_ratio > max_prev_ratio {
                            max_prev_ratio = temp_ratio;
                        }
                        if stats[ju].coded_error > max_prev_coded {
                            max_prev_coded = stats[ju].coded_error;
                        }
                    }
                    j += 1;
                }
                let mut max_next_ratio = 0.0;
                let mut max_next_coded = 0.0;
                let next_end = if i + HALF_WIN < last {
                    i + HALF_WIN
                } else {
                    last
                };
                let mut j_0 = i + 1;
                while j_0 <= next_end {
                    // Preserves exact upstream guard (checks `i`, not `j_0`, matching C).
                    if stats[iu].is_flash == 0 && !(i > 0 && stats[iu - 1].is_flash != 0) {
                        let ju = j_0 as usize;
                        let j_intra = if stats[ju].intra_error > 0.01 {
                            stats[ju].intra_error
                        } else {
                            0.01
                        };
                        let temp_ratio = stats[ju].coded_error / j_intra;
                        if temp_ratio > max_next_ratio {
                            max_next_ratio = temp_ratio;
                        }
                        if stats[ju].coded_error > max_next_coded {
                            max_next_coded = stats[ju].coded_error;
                        }
                    }
                    j_0 += 1;
                }
                let is_scenecut = if max_prev_ratio < 0.001 && max_next_ratio < 0.001 {
                    this_ratio >= 0.02
                } else {
                    let mut max_sr = stats[iu].sr_coded_error;
                    if i < last && stats[iu + 1].sr_coded_error > max_sr {
                        max_sr = stats[iu + 1].sr_coded_error;
                    }
                    let denom = if stats[iu].coded_error > 0.01 {
                        stats[iu].coded_error
                    } else {
                        0.01
                    };
                    let max_sr_fr_ratio = max_sr / denom;
                    let max_ratio = if max_prev_ratio > max_next_ratio {
                        max_prev_ratio
                    } else {
                        max_next_ratio
                    };
                    let max_coded = if max_prev_coded > max_next_coded {
                        max_prev_coded
                    } else {
                        max_next_coded
                    };
                    max_sr_fr_ratio <= 1.2
                        && !(this_ratio < 2.0 * max_ratio
                            && stats[iu].coded_error < 2.0 * max_coded)
                };
                if is_scenecut {
                    return i;
                }
            }
            i += 1;
        }
        -1
    }

    pub fn remove_region(
        mut merge: i32,
        regions: &mut [REGIONS],
        num_regions: &mut i32,
        next_region: &mut i32,
    ) {
        let mut k = *next_region;
        c_assert!(
            k < *num_regions,
            c"k < *num_regions",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            1312,
            c"remove_region"
        );
        if *num_regions == 1 {
            *num_regions = 0;
            return;
        }
        if k == 0 {
            merge = 1;
        } else if k == *num_regions - 1 {
            merge = 0;
        }
        let num_merge = if merge == 2 { 2 } else { 1 };
        match merge {
            0 => {
                regions[(k - 1) as usize].last = regions[k as usize].last;
                *next_region = k;
            }
            1 => {
                regions[(k + 1) as usize].start = regions[k as usize].start;
                *next_region = k + 1;
            }
            2 => {
                regions[(k - 1) as usize].last = regions[(k + 1) as usize].last;
                *next_region = k;
            }
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/pass2_strategy.c",
                    1336,
                    c"remove_region"
                );
            }
        }
        *num_regions -= num_merge;
        k = *next_region - i32::from(merge == 1);
        while k < *num_regions {
            regions[k as usize] = regions[(k + num_merge) as usize];
            k += 1;
        }
    }

    pub fn insert_region(
        start: i32,
        last: i32,
        type_0: REGION_TYPES,
        regions: &mut [REGIONS],
        num_regions: &mut i32,
        cur_region_idx: &mut i32,
    ) {
        let mut k = *cur_region_idx;
        let this_region_type = regions[k as usize].type_0;
        let this_region_last = regions[k as usize].last;
        let num_add = i32::from(start != regions[k as usize].start)
            + i32::from(last != regions[k as usize].last);
        let mut r = *num_regions - 1;
        while r > k {
            regions[(r + num_add) as usize] = regions[r as usize];
            r -= 1;
        }
        *num_regions += num_add;
        if start > regions[k as usize].start {
            regions[k as usize].last = start - 1;
            k += 1;
            regions[k as usize].start = start;
        }
        regions[k as usize].type_0 = type_0;
        if last < this_region_last {
            regions[k as usize].last = last;
            k += 1;
            regions[k as usize].start = last + 1;
            regions[k as usize].last = this_region_last;
            regions[k as usize].type_0 = this_region_type;
        } else {
            regions[k as usize].last = this_region_last;
        }
        *cur_region_idx = k;
    }

    pub fn analyze_region(stats: &[FIRSTPASS_STATS], k: i32, regions: &mut [REGIONS]) {
        let reg = &mut regions[k as usize];
        reg.avg_cor_coeff = 0.0;
        reg.avg_sr_fr_ratio = 0.0;
        reg.avg_intra_err = 0.0;
        reg.avg_coded_err = 0.0;
        let check_first_sr = i32::from(k != 0);
        let reg_start = reg.start;
        let reg_last = reg.last;
        let reg_len = (reg_last - reg_start + 1) as f64;
        let sr_num_frames = (reg_last - reg_start + check_first_sr) as f64;
        let mut i = reg_start;
        while i <= reg_last {
            let iu = i as usize;
            if i > reg_start || check_first_sr != 0 {
                let max_coded_error = if stats[iu].coded_error > stats[iu - 1].coded_error {
                    stats[iu].coded_error
                } else {
                    stats[iu - 1].coded_error
                };
                let denom = if max_coded_error > 0.001 {
                    max_coded_error
                } else {
                    0.001
                };
                let this_ratio = stats[iu].sr_coded_error / denom;
                reg.avg_sr_fr_ratio += this_ratio / sr_num_frames;
            }
            reg.avg_intra_err += stats[iu].intra_error / reg_len;
            reg.avg_coded_err += stats[iu].coded_error / reg_len;
            let cor = if stats[iu].cor_coeff > 0.001 {
                stats[iu].cor_coeff
            } else {
                0.001
            };
            reg.avg_cor_coeff += cor / reg_len;
            let nvar = if stats[iu].noise_var > 0.001 {
                stats[iu].noise_var
            } else {
                0.001
            };
            reg.avg_noise_var += nvar / reg_len;
            i += 1;
        }
    }

    pub fn get_region_stats(stats: &[FIRSTPASS_STATS], regions: &mut [REGIONS], num_regions: i32) {
        for k in 0..num_regions {
            analyze_region(stats, k, regions);
        }
    }

    pub fn find_stable_regions(
        stats: &[FIRSTPASS_STATS],
        grad_coded: &[f64],
        this_start: i32,
        this_last: i32,
        regions: &mut [REGIONS],
    ) -> i32 {
        let mut k = 0i32;
        regions[0].start = this_start;
        let mut i = this_start;
        while i <= this_last {
            let mut mean_intra = 0.001;
            let mut var_intra = 0.001;
            let mut mean_coded = 0.001;
            let mut var_coded = 0.001;
            let mut count = 0i32;
            let mut j = -HALF_WIN;
            while j <= HALF_WIN {
                let idx = clamp(i + j, this_start, this_last);
                let iu = idx as usize;
                if stats[iu].is_flash == 0 && !(idx > 0 && stats[iu - 1].is_flash != 0) {
                    mean_intra += stats[iu].intra_error;
                    var_intra += stats[iu].intra_error * stats[iu].intra_error;
                    mean_coded += stats[iu].coded_error;
                    var_coded += stats[iu].coded_error * stats[iu].coded_error;
                    count += 1;
                }
                j += 1;
            }
            let cur_type = if count > 0 {
                mean_intra /= count as f64;
                var_intra /= count as f64;
                mean_coded /= count as f64;
                var_coded /= count as f64;
                let is_intra_stable = var_intra / (mean_intra * mean_intra) < 1.03;
                let is_coded_stable = (var_coded / (mean_coded * mean_coded) < 1.04
                    && grad_coded[i as usize].abs() / mean_coded < 0.05)
                    || mean_coded / mean_intra < 0.05;
                let is_coded_small = mean_coded < 0.5 * mean_intra;
                if is_intra_stable && is_coded_stable && is_coded_small {
                    STABLE_REGION
                } else {
                    HIGH_VAR_REGION
                }
            } else {
                HIGH_VAR_REGION
            };
            if i == regions[k as usize].start {
                regions[k as usize].type_0 = cur_type;
            } else if cur_type != regions[k as usize].type_0 {
                regions[k as usize].last = i - 1;
                regions[(k + 1) as usize].start = i;
                regions[(k + 1) as usize].type_0 = cur_type;
                k += 1;
            }
            i += 1;
        }
        regions[k as usize].last = this_last;
        k + 1
    }

    pub fn cleanup_regions(regions: &mut [REGIONS], num_regions: &mut i32) {
        let mut k = 0;
        while k < *num_regions {
            let ku = k as usize;
            if (k > 0
                && regions[ku - 1].type_0 == regions[ku].type_0
                && regions[ku].type_0 != SCENECUT_REGION)
                || regions[ku].last < regions[ku].start
            {
                remove_region(0, regions, num_regions, &mut k);
            } else {
                k += 1;
            }
        }
    }

    pub fn remove_short_regions(
        regions: &mut [REGIONS],
        num_regions: &mut i32,
        type_0: REGION_TYPES,
        length: i32,
    ) {
        let mut k = 0;
        while k < *num_regions && *num_regions > 1 {
            let reg = &regions[k as usize];
            if (reg.last - reg.start + 1) < length && reg.type_0 == type_0 {
                remove_region(2, regions, num_regions, &mut k);
            } else {
                k += 1;
            }
        }
        cleanup_regions(regions, num_regions);
    }

    pub fn adjust_unstable_region_bounds(
        stats: &[FIRSTPASS_STATS],
        regions: &mut [REGIONS],
        num_regions: &mut i32,
    ) {
        remove_short_regions(regions, num_regions, STABLE_REGION, HALF_WIN);
        remove_short_regions(regions, num_regions, HIGH_VAR_REGION, HALF_WIN);
        get_region_stats(stats, regions, *num_regions);

        let mut k = 0;
        while k < *num_regions {
            let ku = k as usize;
            if regions[ku].type_0 != STABLE_REGION {
                if k > 0 {
                    let prev_start = regions[ku - 1].start;
                    let lasti = regions[ku - 1].last;
                    let starti = (lasti - 7 + 1).max(prev_start + 1);
                    let mut avg_intra_err = 0.0;
                    let mut counti = 0;
                    let mut i = starti;
                    while i <= lasti {
                        avg_intra_err += stats[i as usize].intra_error;
                        counti += 1;
                        i += 1;
                    }
                    if counti > 0 {
                        avg_intra_err = (avg_intra_err / counti as f64).max(0.001);
                        let mut count_coded = 0;
                        let mut j = lasti + 1;
                        while j <= regions[ku].last {
                            let s = &stats[j as usize];
                            let intra_close =
                                (s.intra_error - avg_intra_err).abs() / avg_intra_err < 0.1;
                            let coded_small = s.coded_error / avg_intra_err < 0.1;
                            let coeff_close = s.cor_coeff > 0.995;
                            if !coeff_close || !coded_small {
                                count_coded -= 1;
                            }
                            if !(intra_close && count_coded >= 0) {
                                break;
                            }
                            regions[ku - 1].last = j;
                            regions[ku].start = j + 1;
                            j += 1;
                        }
                    }
                }
                if k < *num_regions - 1 {
                    let starti = regions[ku + 1].start;
                    let lasti = (regions[ku + 1].last - 1).min(starti + 7 - 1);
                    let mut avg_intra_err = 0.0;
                    let mut counti = 0;
                    let mut i = starti;
                    while i <= lasti {
                        avg_intra_err += stats[i as usize].intra_error;
                        counti += 1;
                        i += 1;
                    }
                    if counti > 0 {
                        avg_intra_err = (avg_intra_err / counti as f64).max(0.001);
                        let mut count_coded = 1;
                        let mut j = starti - 1;
                        while j >= regions[ku].start {
                            let ju = j as usize;
                            let intra_close =
                                (stats[ju].intra_error - avg_intra_err).abs() / avg_intra_err < 0.1;
                            let coded_small = stats[ju + 1].coded_error / avg_intra_err < 0.1;
                            let coeff_close = stats[ju].cor_coeff > 0.995;
                            if !coeff_close || !coded_small {
                                count_coded -= 1;
                            }
                            if !(intra_close && count_coded >= 0) {
                                break;
                            }
                            regions[ku + 1].start = j;
                            regions[ku].last = j - 1;
                            j -= 1;
                        }
                    }
                }
            }
            k += 1;
        }

        cleanup_regions(regions, num_regions);
        remove_short_regions(regions, num_regions, HIGH_VAR_REGION, HALF_WIN);
        get_region_stats(stats, regions, *num_regions);

        k = 0;
        while k < *num_regions && *num_regions > 1 {
            let ku = k as usize;
            let len = regions[ku].last - regions[ku].start + 1;
            if regions[ku].type_0 == STABLE_REGION
                && len < 2 * WINDOW_SIZE
                && k > 0
                && (regions[ku].avg_coded_err > regions[ku - 1].avg_coded_err * 1.01
                    || regions[ku].avg_cor_coeff < regions[ku - 1].avg_cor_coeff * 0.999)
                && k < *num_regions - 1
                && (regions[ku].avg_coded_err > regions[ku + 1].avg_coded_err * 1.01
                    || regions[ku].avg_cor_coeff < regions[ku + 1].avg_cor_coeff * 0.999)
            {
                remove_region(2, regions, num_regions, &mut k);
                analyze_region(stats, k - 1, regions);
            } else if regions[ku].type_0 == HIGH_VAR_REGION
                && len < 2 * WINDOW_SIZE
                && k > 0
                && (regions[ku].avg_coded_err < regions[ku - 1].avg_coded_err * 0.99
                    || regions[ku].avg_cor_coeff > regions[ku - 1].avg_cor_coeff * 1.001)
                && k < *num_regions - 1
                && (regions[ku].avg_coded_err < regions[ku + 1].avg_coded_err * 0.99
                    || regions[ku].avg_cor_coeff > regions[ku + 1].avg_cor_coeff * 1.001)
            {
                remove_region(2, regions, num_regions, &mut k);
                analyze_region(stats, k - 1, regions);
            } else {
                k += 1;
            }
        }
        remove_short_regions(regions, num_regions, STABLE_REGION, WINDOW_SIZE);
        remove_short_regions(regions, num_regions, HIGH_VAR_REGION, HALF_WIN);
    }

    pub fn find_blending_regions(
        stats: &[FIRSTPASS_STATS],
        regions: &mut [REGIONS],
        num_regions: &mut i32,
    ) {
        let mut k = 0;
        let mut count_stable = 0;
        while k < *num_regions {
            if regions[k as usize].type_0 == STABLE_REGION {
                k += 1;
                count_stable += 1;
            } else {
                let mut dir = 0i32;
                let mut start = 0i32;
                let mut i = regions[k as usize].start;
                while i <= regions[k as usize].last {
                    if !(k == 0 && i == regions[k as usize].start) {
                        let iu = i as usize;
                        if stats[iu].is_flash == 0 && !(i > 0 && stats[iu - 1].is_flash != 0) {
                            let grad = stats[iu].intra_error - stats[iu - 1].intra_error;
                            let denom = if stats[iu].intra_error > 0.01 {
                                stats[iu].intra_error
                            } else {
                                0.01
                            };
                            let this_dir = if grad.abs() / denom > 0.05 {
                                if grad > 0.0 {
                                    1
                                } else {
                                    -1
                                }
                            } else {
                                0
                            };
                            if dir != this_dir {
                                if dir != 0 {
                                    insert_region(
                                        start,
                                        i - 1,
                                        BLENDING_REGION,
                                        regions,
                                        num_regions,
                                        &mut k,
                                    );
                                }
                                dir = this_dir;
                                start = if k == 0 && i == regions[k as usize].start + 1 {
                                    i - 1
                                } else {
                                    i
                                };
                            }
                        }
                    }
                    i += 1;
                }
                if dir != 0 {
                    let last = regions[k as usize].last;
                    insert_region(start, last, BLENDING_REGION, regions, num_regions, &mut k);
                }
                k += 1;
            }
        }

        get_region_stats(stats, regions, *num_regions);
        for reg in &mut regions[..*num_regions as usize] {
            if reg.type_0 == BLENDING_REGION
                && (reg.last == reg.start || reg.avg_cor_coeff < 0.6 || count_stable == 0)
            {
                reg.type_0 = HIGH_VAR_REGION;
            }
        }

        get_region_stats(stats, regions, *num_regions);
        k = 1;
        while k < *num_regions {
            let ku = k as usize;
            if k < *num_regions - 1
                && regions[ku].type_0 == HIGH_VAR_REGION
                && regions[ku - 1].type_0 == BLENDING_REGION
                && regions[ku + 1].type_0 == BLENDING_REGION
                && regions[ku].last - regions[ku].start < 3
            {
                let prev_last = regions[ku - 1].last as usize;
                let next_last = regions[ku + 1].last as usize;
                let prev_dir =
                    if stats[prev_last].intra_error - stats[prev_last - 1].intra_error > 0.0 {
                        1
                    } else {
                        -1
                    };
                let next_dir =
                    if stats[next_last].intra_error - stats[next_last - 1].intra_error > 0.0 {
                        1
                    } else {
                        -1
                    };
                if prev_dir < 0 && next_dir > 0 {
                    let min_ratio =
                        if regions[ku - 1].avg_sr_fr_ratio < regions[ku + 1].avg_sr_fr_ratio {
                            regions[ku - 1].avg_sr_fr_ratio
                        } else {
                            regions[ku + 1].avg_sr_fr_ratio
                        };
                    if regions[ku].avg_sr_fr_ratio > min_ratio * 0.95 {
                        regions[ku].type_0 = BLENDING_REGION;
                        remove_region(2, regions, num_regions, &mut k);
                        analyze_region(stats, k - 1, regions);
                        continue;
                    }
                }
            }

            if regions[ku - 1].type_0 == BLENDING_REGION && regions[ku].type_0 == BLENDING_REGION {
                let prev_last = regions[ku - 1].last as usize;
                let cur_last = regions[ku].last as usize;
                let prev_dir =
                    if stats[prev_last].intra_error - stats[prev_last - 1].intra_error > 0.0 {
                        1
                    } else {
                        -1
                    };
                let next_dir =
                    if stats[cur_last].intra_error - stats[cur_last - 1].intra_error > 0.0 {
                        1
                    } else {
                        -1
                    };
                let total_length = regions[ku].last - regions[ku - 1].start + 1;
                if total_length < 4 {
                    regions[ku - 1].type_0 = HIGH_VAR_REGION;
                    k += 1;
                    continue;
                }
                let mut to_merge = false;
                if prev_dir < 0 && next_dir > 0 {
                    let prev_length = (regions[ku - 1].last - regions[ku - 1].start + 1) as f64;
                    let max_coded_error =
                        if stats[prev_last].coded_error > stats[prev_last - 1].coded_error {
                            stats[prev_last].coded_error
                        } else {
                            stats[prev_last - 1].coded_error
                        };
                    let denom = if max_coded_error > 0.001 {
                        max_coded_error
                    } else {
                        0.001
                    };
                    let last_ratio = stats[prev_last].sr_coded_error / denom;
                    let ratio_thres = if prev_length < 2.01 {
                        regions[ku].avg_sr_fr_ratio * 0.95
                    } else {
                        let prev_ratio = (regions[ku - 1].avg_sr_fr_ratio * prev_length
                            - last_ratio)
                            / (prev_length - 1.0);
                        let min_r = if prev_ratio < regions[ku].avg_sr_fr_ratio {
                            prev_ratio
                        } else {
                            regions[ku].avg_sr_fr_ratio
                        };
                        min_r * 0.95
                    };
                    if last_ratio > ratio_thres {
                        to_merge = true;
                    }
                }
                if to_merge {
                    remove_region(0, regions, num_regions, &mut k);
                    analyze_region(stats, k - 1, regions);
                    continue;
                } else {
                    let mut prev_k = k - 1;
                    let split_pt = regions[prev_k as usize].last;
                    insert_region(
                        split_pt,
                        split_pt,
                        HIGH_VAR_REGION,
                        regions,
                        num_regions,
                        &mut prev_k,
                    );
                    analyze_region(stats, prev_k, regions);
                    k = prev_k + 1;
                    analyze_region(stats, k, regions);
                }
            }
            k += 1;
        }
        cleanup_regions(regions, num_regions);
    }

    pub fn cleanup_blendings(regions: &mut [REGIONS], num_regions: &mut i32) {
        let mut k = 0;
        while k < *num_regions && *num_regions > 1 {
            let ku = k as usize;
            let len = regions[ku].last - regions[ku].start + 1;
            let is_short_blending = regions[ku].type_0 == BLENDING_REGION && len < 5;
            let is_short_hv = regions[ku].type_0 == HIGH_VAR_REGION && len < 5;
            let has_stable_neighbor = (k > 0 && regions[ku - 1].type_0 == STABLE_REGION)
                || (k < *num_regions - 1 && regions[ku + 1].type_0 == STABLE_REGION);
            let has_blend_neighbor = (k > 0 && regions[ku - 1].type_0 == BLENDING_REGION)
                || (k < *num_regions - 1 && regions[ku + 1].type_0 == BLENDING_REGION);
            let total_neighbors = i32::from(k > 0) + i32::from(k < *num_regions - 1);
            if is_short_blending
                || (is_short_hv
                    && i32::from(has_stable_neighbor) + i32::from(has_blend_neighbor)
                        >= total_neighbors)
            {
                let prev_diff = if k > 0 {
                    (regions[ku].avg_cor_coeff - regions[ku - 1].avg_cor_coeff).abs()
                } else {
                    1.0
                };
                let next_diff = if k < *num_regions - 1 {
                    (regions[ku].avg_cor_coeff - regions[ku + 1].avg_cor_coeff).abs()
                } else {
                    1.0
                };
                let merge = i32::from(prev_diff > next_diff);
                remove_region(merge, regions, num_regions, &mut k);
            } else {
                k += 1;
            }
        }
        cleanup_regions(regions, num_regions);
    }

    pub fn identify_regions_core(
        stats: &[FIRSTPASS_STATS],
        offset: i32,
        regions: &mut [REGIONS],
        temp_regions: &mut [REGIONS],
        filt_intra_err: &mut [f64],
        filt_coded_err: &mut [f64],
        grad_coded: &mut [f64],
    ) -> i32 {
        let total_frames = stats.len() as i32;
        let mut cur_region = 0i32;
        let mut this_start = 0i32;

        loop {
            let next_scenecut = find_next_scenecut(stats, this_start, total_frames - 1);
            let this_last = if next_scenecut >= 0 {
                next_scenecut - 1
            } else {
                total_frames - 1
            };
            smooth_filter_stats(stats, this_start, this_last, filt_intra_err, filt_coded_err);
            get_gradient(filt_coded_err, this_start, this_last, grad_coded);
            let mut num_regions =
                find_stable_regions(stats, grad_coded, this_start, this_last, temp_regions);
            adjust_unstable_region_bounds(stats, temp_regions, &mut num_regions);
            get_region_stats(stats, temp_regions, num_regions);
            find_blending_regions(stats, temp_regions, &mut num_regions);
            cleanup_blendings(temp_regions, &mut num_regions);

            let mut k = 0;
            while k < num_regions {
                if temp_regions[k as usize].type_0 == STABLE_REGION {
                    let start = temp_regions[k as usize].start;
                    let last = temp_regions[k as usize].last;
                    let mut i = start;
                    while i <= last {
                        if stats[i as usize].is_flash != 0 {
                            insert_region(
                                i,
                                i,
                                HIGH_VAR_REGION,
                                temp_regions,
                                &mut num_regions,
                                &mut k,
                            );
                        }
                        i += 1;
                    }
                }
                k += 1;
            }
            cleanup_regions(temp_regions, &mut num_regions);

            k = 0;
            while k < num_regions {
                let reg = temp_regions[k as usize];
                if reg.last < reg.start && k == num_regions - 1 {
                    num_regions -= 1;
                    break;
                }
                regions[(k + cur_region) as usize] = reg;
                k += 1;
            }
            cur_region += num_regions;
            if next_scenecut > -1 {
                regions[cur_region as usize].type_0 = SCENECUT_REGION;
                regions[cur_region as usize].start = next_scenecut;
                regions[cur_region as usize].last = next_scenecut;
                cur_region += 1;
                this_start = next_scenecut + 1;
            }
            if next_scenecut < 0 {
                break;
            }
        }

        let mut total_regions = cur_region;
        get_region_stats(stats, regions, total_regions);
        for reg in &mut regions[..total_regions as usize] {
            if reg.type_0 == SCENECUT_REGION
                && reg.avg_cor_coeff
                    * (1.0 - stats[reg.start as usize].noise_var / reg.avg_intra_err)
                    >= 0.8
            {
                reg.type_0 = HIGH_VAR_REGION;
            }
        }
        cleanup_regions(regions, &mut total_regions);
        get_region_stats(stats, regions, total_regions);
        for reg in &mut regions[..total_regions as usize] {
            reg.start += offset;
            reg.last += offset;
        }
        total_regions
    }

    pub fn find_regions_index(regions: &[REGIONS], frame_idx: i32) -> i32 {
        for (k, reg) in regions.iter().enumerate() {
            if reg.start <= frame_idx && reg.last >= frame_idx {
                return k as i32;
            }
        }
        -1
    }

    #[allow(clippy::too_many_arguments)]
    pub fn refine_gf_cut_with_regions(
        regions: &[REGIONS],
        all_stats: &[FIRSTPASS_STATS],
        stats_base_idx: isize,
        offset: i32,
        cur_start: i32,
        mut cur_last: i32,
        active_min_gf_interval: i32,
        active_max_gf_interval: i32,
        min_shrink_int: i32,
    ) -> i32 {
        let num_regions = regions.len() as i32;
        if num_regions <= 0
            || cur_last - cur_start > active_max_gf_interval
            || cur_last <= cur_start
        {
            return cur_last;
        }

        let mut k_start = find_regions_index(regions, cur_start + offset);
        let k_last = find_regions_index(regions, cur_last + offset);
        if cur_start + offset == 0 {
            k_start = 0;
        }

        let mut scenecut_idx = -1;
        let mut r = k_start + 1;
        while r <= k_last {
            if regions[r as usize].type_0 == SCENECUT_REGION
                && regions[r as usize].last - offset - cur_start > active_min_gf_interval
            {
                scenecut_idx = r;
                break;
            }
            r += 1;
        }

        // Guard against upstream OOB read of `regions[-1]` when `scenecut_idx == -1`.
        if scenecut_idx != -1
            && regions[(num_regions - 1) as usize].last - regions[scenecut_idx as usize].last < 4
        {
            scenecut_idx = -1;
        }

        if scenecut_idx != -1 {
            let sc = &regions[scenecut_idx as usize];
            let noise_var = read_stats_at(all_stats, stats_base_idx, sc.start - offset)
                .map_or(0.0, |s| s.noise_var);
            let is_minor_sc = sc.avg_cor_coeff * (1.0 - noise_var / sc.avg_intra_err) > 0.6;
            cur_last = sc.last - offset - i32::from(!is_minor_sc);
        } else {
            let is_last_analysed =
                k_last == num_regions - 1 && cur_last + offset == regions[k_last as usize].last;
            let not_enough_regions = k_last - k_start
                <= 1 + i32::from(
                    k_start >= 0 && regions[k_start as usize].type_0 == SCENECUT_REGION,
                );
            if !(is_last_analysed && not_enough_regions) {
                let arf_length_factor = 0.1;
                let mut best_score = 0.0;
                let mut best_j = -1;
                let first_frame = regions[0].start - offset;
                let last_frame = regions[(num_regions - 1) as usize].last - offset;
                let mut base_score = 0.0;
                let mut count_base = 0;
                let mut static_frames = false;
                let mut j = cur_start + 1;
                while j < cur_start + min_shrink_int {
                    let Some(sj) = read_stats_at(all_stats, stats_base_idx, j) else {
                        break;
                    };
                    base_score = (base_score + 1.0) * sj.cor_coeff;
                    count_base += 1;
                    j += 1;
                }
                if count_base != 0 && base_score / count_base as f64 > 0.992 {
                    static_frames = true;
                }
                let mut met_blending = false;
                let mut last_blending = false;
                let mut j_0 = cur_start + min_shrink_int;
                while j_0 <= cur_last {
                    let Some(sj) = read_stats_at(all_stats, stats_base_idx, j_0) else {
                        break;
                    };
                    base_score = (base_score + 1.0) * sj.cor_coeff;
                    let this_reg = find_regions_index(regions, j_0 + offset);
                    if this_reg >= 0 {
                        if regions[this_reg as usize].type_0 == BLENDING_REGION {
                            last_blending = true;
                            if met_blending {
                                break;
                            }
                            base_score = 0.0;
                        } else {
                            if last_blending {
                                met_blending = true;
                            }
                            last_blending = false;
                            let mut this_score = arf_length_factor * base_score;
                            let mut temp_accu_coeff = 1.0;
                            let mut count_f = 0;
                            let mut n = j_0 + 1;
                            while n <= j_0 + 3 && n <= last_frame {
                                let Some(sn) = read_stats_at(all_stats, stats_base_idx, n) else {
                                    break;
                                };
                                temp_accu_coeff *= sn.cor_coeff;
                                let intra_denom = if sn.intra_error > 0.001 {
                                    sn.intra_error
                                } else {
                                    0.001
                                };
                                let ratio = (1.0 - sn.noise_var / intra_denom).max(0.5);
                                this_score += temp_accu_coeff * ratio.sqrt();
                                count_f += 1;
                                n += 1;
                            }
                            temp_accu_coeff = 1.0;
                            let mut n_0 = j_0;
                            while n_0 > j_0 - 6 + count_f && n_0 > first_frame {
                                let Some(sn) = read_stats_at(all_stats, stats_base_idx, n_0) else {
                                    break;
                                };
                                temp_accu_coeff *= sn.cor_coeff;
                                let intra_denom = if sn.intra_error > 0.001 {
                                    sn.intra_error
                                } else {
                                    0.001
                                };
                                let ratio = (1.0 - sn.noise_var / intra_denom).max(0.5);
                                this_score += temp_accu_coeff * ratio.sqrt();
                                n_0 -= 1;
                            }
                            let static_bonus = if static_frames { 0.5 } else { 0.0 };
                            if this_score + static_bonus > best_score {
                                best_score = this_score;
                                best_j = j_0;
                            }
                        }
                    }
                    j_0 += 1;
                }
                let best_reg = find_regions_index(regions, best_j + offset);
                if best_reg < num_regions - 1 && best_reg > 0 {
                    let bu = best_reg as usize;
                    if regions[bu - 1].type_0 == BLENDING_REGION
                        && regions[bu + 1].type_0 == BLENDING_REGION
                    {
                        if best_j + offset == regions[bu].start
                            && best_j + offset < regions[bu].last
                        {
                            best_j += 1;
                        } else if best_j + offset == regions[bu].last
                            && best_j + offset > regions[bu].start
                        {
                            best_j -= 1;
                        }
                    }
                }
                if cur_last - best_j < 2 {
                    best_j = cur_last;
                }
                if best_j > 0 && best_score > 0.1 {
                    cur_last = best_j;
                }
            }
        }
        cur_last
    }

    #[inline]
    pub fn slide_transition(
        this_frame: &FIRSTPASS_STATS,
        last_frame: &FIRSTPASS_STATS,
        next_frame: &FIRSTPASS_STATS,
    ) -> bool {
        this_frame.intra_error < this_frame.coded_error * VERY_LOW_II
            && this_frame.coded_error > last_frame.coded_error * ERROR_SPIKE
            && this_frame.coded_error > next_frame.coded_error * ERROR_SPIKE
    }

    pub fn get_second_ref_usage_thresh(frame_count_so_far: i32) -> f64 {
        let adapt_upto = 32;
        let min_second_ref_usage_thresh = 0.085;
        let second_ref_usage_thresh_max_delta = 0.035;
        if frame_count_so_far >= adapt_upto {
            return min_second_ref_usage_thresh + second_ref_usage_thresh_max_delta;
        }
        min_second_ref_usage_thresh
            + frame_count_so_far as f64 / (adapt_upto - 1) as f64
                * second_ref_usage_thresh_max_delta
    }

    #[allow(clippy::too_many_arguments)]
    pub fn test_candidate_kf_core(
        last_stats: &FIRSTPASS_STATS,
        this_stats: &FIRSTPASS_STATS,
        next_stats: &FIRSTPASS_STATS,
        stats_after_this_stats: i32,
        frame_count_so_far: i32,
        rc_mode: aom_rc_mode,
        scenecut_mode: i32,
        num_mbs: i32,
        mut peek_future: impl FnMut(i32) -> Option<FIRSTPASS_STATS>,
    ) -> i32 {
        let pcnt_intra = 1.0 - this_stats.pcnt_inter;
        let modified_pcnt_inter = this_stats.pcnt_inter - this_stats.pcnt_neutral;
        let second_ref_usage_thresh = get_second_ref_usage_thresh(frame_count_so_far);
        let mut frames_to_test_after_candidate_key = SCENE_CUT_KEY_TEST_INTERVAL;
        let mut count_for_tolerable_prediction = 3;
        if scenecut_mode == ENABLE_SCENECUT_MODE_1 as i32 {
            if stats_after_this_stats < 3 {
                return 0;
            }
            frames_to_test_after_candidate_key = 3;
            count_for_tolerable_prediction = 1;
        }
        if stats_after_this_stats < frames_to_test_after_candidate_key {
            frames_to_test_after_candidate_key = stats_after_this_stats;
        }

        let candidate_passes = (rc_mode != AOM_Q || frame_count_so_far >= 3)
            && this_stats.pcnt_second_ref < second_ref_usage_thresh
            && next_stats.pcnt_second_ref < second_ref_usage_thresh
            && (this_stats.pcnt_inter < VERY_LOW_INTER_THRESH
                || slide_transition(this_stats, last_stats, next_stats)
                || (pcnt_intra > MIN_INTRA_LEVEL
                    && pcnt_intra > INTRA_VS_INTER_THRESH * modified_pcnt_inter
                    && this_stats.intra_error / nonzero_denom(this_stats.coded_error)
                        < KF_II_ERR_THRESHOLD
                    && ((last_stats.coded_error - this_stats.coded_error).abs()
                        / nonzero_denom(this_stats.coded_error)
                        > ERR_CHANGE_THRESHOLD
                        || (last_stats.intra_error - this_stats.intra_error).abs()
                            / nonzero_denom(this_stats.intra_error)
                            > ERR_CHANGE_THRESHOLD
                        || next_stats.intra_error / nonzero_denom(next_stats.coded_error)
                            > II_IMPROVEMENT_THRESHOLD)));

        if !candidate_passes {
            return 0;
        }

        let mut boost_score = 0.0;
        let mut old_boost_score = 0.0;
        let mut decay_accumulator = 1.0;
        let mut i = 1;
        while i <= frames_to_test_after_candidate_key {
            let Some(local_next_frame) = peek_future(i) else {
                break;
            };
            if (local_next_frame.intra_error - this_stats.intra_error)
                / nonzero_denom(this_stats.intra_error)
                > 0.1
                && this_stats.coded_error > local_next_frame.coded_error * 6.0
            {
                break;
            }
            let mut next_iiratio = BOOST_FACTOR * local_next_frame.intra_error
                / nonzero_denom(local_next_frame.coded_error);
            if next_iiratio > KF_II_MAX {
                next_iiratio = KF_II_MAX;
            }
            if local_next_frame.pcnt_inter > 0.85 {
                decay_accumulator *= local_next_frame.pcnt_inter;
            } else {
                decay_accumulator *= (0.85 + local_next_frame.pcnt_inter) / 2.0;
            }
            boost_score += decay_accumulator * next_iiratio;
            if local_next_frame.pcnt_inter < 0.05
                || next_iiratio < 1.5
                || (local_next_frame.pcnt_inter - local_next_frame.pcnt_neutral < 0.20
                    && next_iiratio < 3.0)
                || boost_score - old_boost_score < 3.0
                || local_next_frame.intra_error < 200.0 / num_mbs as f64
            {
                break;
            }
            old_boost_score = boost_score;
            i += 1;
        }
        i32::from(boost_score > 30.0 && i > count_for_tolerable_prediction)
    }

    pub fn average_accumulated_stats(avg_frame_stat: &mut FIRSTPASS_STATS, num_frames: i32) {
        if num_frames < 2 {
            return;
        }
        let n = num_frames as f64;
        avg_frame_stat.weight /= n;
        avg_frame_stat.intra_error /= n;
        avg_frame_stat.frame_avg_wavelet_energy /= n;
        avg_frame_stat.coded_error /= n;
        avg_frame_stat.sr_coded_error /= n;
        avg_frame_stat.pcnt_inter /= n;
        avg_frame_stat.pcnt_motion /= n;
        avg_frame_stat.pcnt_second_ref /= n;
        avg_frame_stat.pcnt_neutral /= n;
        avg_frame_stat.intra_skip_pct /= n;
        avg_frame_stat.inactive_zone_rows /= n;
        avg_frame_stat.inactive_zone_cols /= n;
        avg_frame_stat.MVr /= n;
        avg_frame_stat.mvr_abs /= n;
        avg_frame_stat.MVc /= n;
        avg_frame_stat.mvc_abs /= n;
        avg_frame_stat.MVrv /= n;
        avg_frame_stat.MVcv /= n;
        avg_frame_stat.mv_in_out_count /= n;
        avg_frame_stat.new_mv_count /= n;
        avg_frame_stat.count /= n;
        avg_frame_stat.duration /= n;
    }

    pub fn mark_flashes(stats: &mut [FIRSTPASS_STATS]) {
        if stats.is_empty() {
            return;
        }
        for i in 0..stats.len() - 1 {
            let next = &stats[i + 1];
            stats[i].is_flash =
                i64::from(next.pcnt_second_ref > next.pcnt_inter && next.pcnt_second_ref >= 0.5);
        }
        stats[stats.len() - 1].is_flash = 0;
    }

    #[cfg(test)]
    pub fn smooth_filter_noise_fill(
        stats: &[FIRSTPASS_STATS],
        smooth_noise: &mut [MaybeUninit<f64>],
    ) {
        let len = stats.len() as i32;
        for i in 0..len {
            let mut total_noise = 0.0;
            let mut total_wt = 0.0;
            let mut j = -HALF_FILT_LEN;
            while j <= HALF_FILT_LEN {
                let idx = clamp(i + j, 0, len - 1) as usize;
                if stats[idx].is_flash == 0 {
                    total_noise += stats[idx].noise_var;
                    total_wt += 1.0;
                }
                j += 1;
            }
            let smoothed = if total_wt > 0.01 {
                total_noise / total_wt
            } else {
                stats[i as usize].noise_var
            };
            smooth_noise[i as usize].write(smoothed);
        }
    }

    pub fn estimate_noise_core(stats: &mut [FIRSTPASS_STATS]) {
        let len = stats.len();
        for i in 2..len {
            stats[i].noise_var = 0.0;
            if stats[i].is_flash == 0 && stats[i - 1].is_flash == 0 && stats[i - 2].is_flash == 0 {
                let c1 = stats[i - 1].intra_error * (stats[i].intra_error - stats[i].coded_error);
                let c2 = stats[i - 2].intra_error
                    * (stats[i - 1].intra_error - stats[i - 1].coded_error);
                let c3 =
                    stats[i - 2].intra_error * (stats[i].intra_error - stats[i].sr_coded_error);
                if c1 > 0.0 && c2 > 0.0 && c3 > 0.0 {
                    let noise = stats[i - 1].intra_error - c1.sqrt() * c2.sqrt() / c3.sqrt();
                    stats[i].noise_var = if noise > 0.01 { noise } else { 0.01 };
                }
            }
        }

        for i in 2..len {
            if stats[i].is_flash == 0
                && stats[i - 1].is_flash == 0
                && stats[i - 2].is_flash == 0
                && stats[i].noise_var < 1.0
            {
                let mut found = false;
                for j in (i + 1)..len {
                    if stats[j].is_flash == 0
                        && stats[j - 1].is_flash == 0
                        && stats[j - 2].is_flash == 0
                        && stats[j].noise_var >= 1.0
                    {
                        stats[i].noise_var = stats[j].noise_var;
                        found = true;
                        break;
                    }
                }
                if !found {
                    for j in (2..i).rev() {
                        if stats[j].is_flash == 0
                            && stats[j - 1].is_flash == 0
                            && stats[j - 2].is_flash == 0
                            && stats[j].noise_var >= 1.0
                        {
                            stats[i].noise_var = stats[j].noise_var;
                            break;
                        }
                    }
                }
            }
        }

        for i in 2..len {
            if stats[i].is_flash != 0 || stats[i - 1].is_flash != 0 || stats[i - 2].is_flash != 0 {
                let mut found = false;
                for j in (i + 1)..len {
                    if stats[j].is_flash == 0
                        && stats[j - 1].is_flash == 0
                        && stats[j - 2].is_flash == 0
                    {
                        stats[i].noise_var = stats[j].noise_var;
                        found = true;
                        break;
                    }
                }
                if !found {
                    for j in (2..i).rev() {
                        if stats[j].is_flash == 0
                            && stats[j - 1].is_flash == 0
                            && stats[j - 2].is_flash == 0
                        {
                            stats[i].noise_var = stats[j].noise_var;
                            break;
                        }
                    }
                }
            }
        }

        if len > 2 {
            let n2 = stats[2].noise_var;
            stats[0].noise_var = n2;
            stats[1].noise_var = n2;
        }
    }

    pub fn estimate_coeff(stats: &mut [FIRSTPASS_STATS]) {
        if stats.is_empty() {
            return;
        }
        for i in 1..stats.len() {
            let prev_intra = stats[i - 1].intra_error;
            let cur_intra = stats[i].intra_error;
            let cur_coded = stats[i].coded_error;
            let cur_noise = stats[i].noise_var;
            let prod = prev_intra * (cur_intra - cur_coded);
            let c = (if prod > 0.001 { prod } else { 0.001 }).sqrt();
            let prev_clean = if prev_intra - cur_noise > 0.001 {
                prev_intra - cur_noise
            } else {
                0.001
            };
            let cur_clean = if cur_intra - cur_noise > 0.001 {
                cur_intra - cur_noise
            } else {
                0.001
            };
            let cor_coeff = (c / prev_clean) * (prev_clean / cur_clean).sqrt();
            stats[i].cor_coeff = fclamp(cor_coeff, 0.0, 1.0);
        }
        stats[0].cor_coeff = 1.0;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn postencode_rc_update(
        rc_cfg: &RateControlCfg,
        rc: &mut RATE_CONTROL,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        bits_left: &mut i64,
        rolling_arf_group_target_bits: &mut i32,
        rolling_arf_group_actual_bits: &mut i32,
        kf_group_bits: &mut i64,
        kf_zeromotion_pct: i32,
        last_kfgroup_zeromotion_pct: &mut i32,
        extend_minq: &mut i32,
        extend_maxq: &mut i32,
        do_update_vbr_bits_off_target_fast: bool,
        pyramid_level: i32,
        base_qindex: i32,
        frame_type: FRAME_TYPE,
        is_kf_gf_arf: bool,
    ) {
        p_rc.vbr_bits_off_target += (rc.base_frame_target - rc.projected_frame_size) as i64;
        *bits_left = (*bits_left - rc.base_frame_target as i64).max(0);
        if do_update_vbr_bits_off_target_fast {
            p_rc.vbr_bits_off_target_fast -= rc.frame_level_fast_extra_bits as i64;
            rc.frame_level_fast_extra_bits = 0;
        }
        if *rolling_arf_group_target_bits > i32::MAX - rc.base_frame_target {
            *rolling_arf_group_target_bits = i32::MAX;
        } else {
            *rolling_arf_group_target_bits += rc.base_frame_target;
        }
        *rolling_arf_group_actual_bits += rc.projected_frame_size;
        if p_rc.total_actual_bits != 0 {
            let est = (p_rc.vbr_bits_off_target * 100 / p_rc.total_actual_bits) as i32;
            p_rc.rate_error_estimate = clamp(est, -100, 100);
        } else {
            p_rc.rate_error_estimate = 0;
        }
        if rc.is_src_frame_alt_ref == 0 {
            let mut i = pyramid_level;
            while i <= MAX_ARF_LAYERS {
                p_rc.active_best_quality[i as usize] = base_qindex;
                i += 1;
            }
        }
        if u32::from(frame_type) != KEY_FRAME {
            *kf_group_bits -= rc.base_frame_target as i64;
            *last_kfgroup_zeromotion_pct = kf_zeromotion_pct;
        }
        if *kf_group_bits < 0 {
            *kf_group_bits = 0;
        }
        if rc_cfg.mode != AOM_Q && rc.is_src_frame_alt_ref == 0 && p_rc.rolling_target_bits > 0 {
            let minq_adj_limit = if rc_cfg.mode == AOM_CQ {
                MINQ_ADJ_LIMIT_CQ
            } else {
                MINQ_ADJ_LIMIT
            };
            let maxq_adj_limit = rc.worst_quality - rc.active_worst_quality;
            if rc_cfg.under_shoot_pct < 100 && p_rc.rolling_actual_bits < p_rc.rolling_target_bits {
                let pct_error = (p_rc.rolling_target_bits - p_rc.rolling_actual_bits) * 100
                    / p_rc.rolling_target_bits;
                if pct_error >= rc_cfg.under_shoot_pct && p_rc.rate_error_estimate > 0 {
                    *extend_minq += 1;
                }
                *extend_maxq -= 1;
            } else if rc_cfg.over_shoot_pct < 100
                && p_rc.rolling_actual_bits > p_rc.rolling_target_bits
            {
                let mut pct_error = (p_rc.rolling_actual_bits - p_rc.rolling_target_bits) * 100
                    / p_rc.rolling_target_bits;
                pct_error = clamp(pct_error, 0, 100);
                if pct_error >= rc_cfg.over_shoot_pct && p_rc.rate_error_estimate < 0 {
                    *extend_maxq += 1;
                }
                *extend_minq -= 1;
            } else if rc.projected_frame_size > 2 * rc.base_frame_target
                && rc.projected_frame_size > 2 * rc.avg_frame_bandwidth
            {
                *extend_maxq += 1;
            } else if p_rc.rolling_target_bits > p_rc.rolling_actual_bits {
                *extend_maxq -= 1;
            }
            *extend_minq = clamp(*extend_minq, -minq_adj_limit, minq_adj_limit);
            *extend_maxq = clamp(*extend_maxq, 0, maxq_adj_limit);
            if !is_kf_gf_arf && rc.is_src_frame_alt_ref == 0 {
                let fast_extra_thresh = rc.base_frame_target / HIGH_UNDERSHOOT_RATIO;
                if rc.projected_frame_size < fast_extra_thresh {
                    p_rc.vbr_bits_off_target_fast +=
                        (fast_extra_thresh - rc.projected_frame_size) as i64;
                    let cap = 4 * rc.avg_frame_bandwidth as i64;
                    if p_rc.vbr_bits_off_target_fast > cap {
                        p_rc.vbr_bits_off_target_fast = cap;
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn postencode_update_frame_probs(
        frame_probs: &mut FrameProbInfo,
        frame_new_probs: &[FrameProbInfo],
        do_update_txtype: &[i32],
        do_update_obmc: &[i32],
        do_update_warp: &[i32],
        do_update_interpfilter: &[i32],
        num_frame_recode: i32,
        frame_parallel_level: i32,
        update_type: FRAME_UPDATE_TYPE,
    ) {
        if frame_parallel_level <= 0 {
            return;
        }
        let ut = update_type as usize;
        let mut loop_0 = 0;
        while loop_0 <= num_frame_recode {
            let lu = loop_0 as usize;
            if do_update_txtype[lu] != 0 {
                for i in 0..TX_SIZES_ALL as usize {
                    let mut left = 1024;
                    let mut j = TX_TYPES as i32 - 1;
                    while j >= 0 {
                        let ju = j as usize;
                        let new_prob = frame_new_probs[lu].tx_type_probs[ut][i][ju];
                        let mut prob = (frame_probs.tx_type_probs[ut][i][ju] + new_prob) >> 1;
                        left -= prob;
                        if j == 0 {
                            prob += left;
                        }
                        frame_probs.tx_type_probs[ut][i][ju] = prob;
                        j -= 1;
                    }
                }
            }
            if do_update_obmc[lu] != 0 {
                for i in 0..BLOCK_SIZES_ALL as usize {
                    let new_prob = frame_new_probs[lu].obmc_probs[ut][i];
                    frame_probs.obmc_probs[ut][i] = (frame_probs.obmc_probs[ut][i] + new_prob) >> 1;
                }
            }
            if do_update_warp[lu] != 0 {
                let new_prob = frame_new_probs[lu].warped_probs[ut];
                frame_probs.warped_probs[ut] = (frame_probs.warped_probs[ut] + new_prob) >> 1;
            }
            if do_update_interpfilter[lu] != 0 {
                for i in 0..((SWITCHABLE_FILTERS as usize + 1) * 4) {
                    let mut left = 1536;
                    let mut j = SWITCHABLE_FILTERS as i32 - 1;
                    while j >= 0 {
                        let ju = j as usize;
                        let new_prob = frame_new_probs[lu].switchable_interp_probs[ut][i][ju];
                        let mut prob =
                            (frame_probs.switchable_interp_probs[ut][i][ju] + new_prob) >> 1;
                        left -= prob;
                        if j == 0 {
                            prob += left;
                        }
                        frame_probs.switchable_interp_probs[ut][i][ju] = prob;
                        j -= 1;
                    }
                }
            }
            loop_0 += 1;
        }
    }

    #[derive(Clone, Copy)]
    pub(super) struct CpiCfg {
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) mb_rows: i32,
        pub(super) num_mbs: i32,
        pub(super) frame_number: u32,
        pub(super) show_frame: i32,
        pub(super) base_qindex: i32,
        pub(super) frame_type: FRAME_TYPE,
        pub(super) bit_depth: aom_bit_depth_t,
        pub(super) frame_info: FRAME_INFO,
        pub(super) mode: u32,
        pub(super) pass: aom_enc_pass,
        pub(super) rc_cfg: RateControlCfg,
        pub(super) gf_cfg: GFConfig,
        pub(super) kf_cfg: KeyFrameCfg,
        pub(super) arnr_max_frames: i32,
        pub(super) enable_tpl_model: bool,
        pub(super) gop_length_decision_method: i32,
        pub(super) lap_enabled: i32,
        pub(super) frames_left: i32,
        pub(super) framerate: f64,
        pub(super) new_framerate: f64,
        pub(super) use_ducky_encode: i32,
        pub(super) ducky_gop_mode: u32,
        pub(super) do_update_vbr_bits_off_target_fast: bool,
        pub(super) has_no_stats_stage: bool,
        pub(super) is_stat_consumption_stage: bool,
        pub(super) is_stat_consumption_stage_twopass: bool,
        pub(super) is_one_pass_rt_lag_params: bool,
        pub(super) is_lossless: bool,
        pub(super) is_kf_gf_arf: bool,
    }

    #[derive(Clone, Copy)]
    pub(super) struct TwoPassScalars {
        pub(super) gf_frame_index: u8,
        pub(super) arf_gf_boost_lst: i32,
        pub(super) internal_altref_allowed: i32,
        pub(super) skip_tpl_setup_stats: i32,
        pub(super) prev_gop_arf_disp_order: i64,
        pub(super) framerate: f64,
        pub(super) sr_update_lag: i32,
        pub(super) bits_left: i64,
        pub(super) modified_error_min: f64,
        pub(super) modified_error_max: f64,
        pub(super) modified_error_left: f64,
        pub(super) kf_group_bits: i64,
        pub(super) kf_group_error_left: f64,
        pub(super) section_intra_rating: u32,
        pub(super) kf_zeromotion_pct: i32,
        pub(super) last_kfgroup_zeromotion_pct: i32,
        pub(super) bpm_factor: f64,
        pub(super) rolling_arf_group_target_bits: i32,
        pub(super) rolling_arf_group_actual_bits: i32,
        pub(super) extend_minq: i32,
        pub(super) extend_maxq: i32,
    }

    #[derive(Clone, Copy)]
    pub(super) struct LevelCtx {
        pub(super) operating_points_cnt_minus_1: i32,
        pub(super) operating_point_idc: [i32; 32],
        pub(super) target_seq_level_idx: [AV1_LEVEL; 32],
        pub(super) tier0: i32,
        pub(super) profile: BITSTREAM_PROFILE,
        pub(super) temporal_layer_id: i32,
        pub(super) spatial_layer_id: i32,
    }

    #[derive(Clone, Copy)]
    pub(super) enum StatsOp {
        SavePos,
        ResetPos(usize),
        SetPosFromMarkOffset {
            mark: usize,
            offset: isize,
        },
        AdvanceClamped(i32),
        StepBackOne,
        SetToStart,
        InputStats {
            lap: bool,
        },
        ReadOffset(i32),
        StatsInIsNull,
        StatsInAtEnd,
        StatsInGtStart,
        StatsInOffsetFromStart,
        AvailableFramesFromCur,
        TotalStats,
        TotalLeftStats,
        CopyTotalToLeft,
        StatsInEndIsNull,
        InitSecondPassSummary,
        IsWaveletEnergyInvalid,
        WriteTwopassFrameParams {
            mb_av_energy: f64,
            haar_energy: Option<f64>,
            fr_content_type: FRAME_CONTENT_TYPE,
        },
        SetThisFrameFromMark(Option<usize>),
        FpFutureCount(i32),
        FpPeek(i32),
        FpTotalStats,
    }

    pub(super) enum StatsOpOut {
        Unit,
        Mark(usize),
        Bool(bool),
        I32(i32),
        Isize(isize),
        Stat(Option<FIRSTPASS_STATS>),
    }

    #[derive(Clone, Copy)]
    pub(super) enum StatsSliceOrigin {
        All,
        CurOffset(isize),
        AllWithMarkOffset { mark: usize, offset: isize },
        FromMark(usize),
    }

    pub(super) enum ExtCall<'a> {
        DetectAppForcedKey,
        LookaheadDepth,
        LookaheadPopSz,
        ZeroGfGroup,
        GopSetupStructure {
            is_final_pass: i32,
        },
        CalcTargetOnePass {
            is_cbr: bool,
            update_type: FRAME_UPDATE_TYPE,
        },
        RcSetFrameTarget {
            target: i32,
            width: i32,
            height: i32,
        },
        TfInfoReset,
        TfInfoFiltering,
        TplPreloadRcEstimate(&'a EncodeFrameParams),
        TplSetupStats {
            gop_eval: i32,
            frame_params: &'a EncodeFrameParams,
        },
        SceneDetectLagPair(i32),
        NewFramerate(f64),
        AccumulateStats {
            avg: &'a mut FIRSTPASS_STATS,
            cur: &'a FIRSTPASS_STATS,
        },
        UpdateFrameProbs {
            frame_parallel_level: i32,
        },
        InternalMemError(&'static ::core::ffi::CStr),
    }

    pub(super) enum ExtCallOut {
        Unit,
        I32(i32),
        Bool(bool),
    }

    pub(super) trait Pass2Host {
        fn read_cfg(&self) -> CpiCfg;
        fn read_level_ctx(&self) -> LevelCtx;
        fn with_state<R>(
            &mut self,
            f: impl FnOnce(
                &mut RATE_CONTROL,
                &mut PRIMARY_RATE_CONTROL,
                &mut GF_GROUP,
                &mut TwoPassScalars,
            ) -> R,
        ) -> R;
        fn stats_op(&mut self, op: StatsOp) -> StatsOpOut;
        fn with_stats_slice<R>(
            &self,
            origin: StatsSliceOrigin,
            f: impl FnOnce(&[FIRSTPASS_STATS], isize) -> R,
        ) -> R;
        fn with_all_stats_and_smooth_buf(
            &mut self,
            f: impl FnOnce(&mut [FIRSTPASS_STATS], Option<&mut [f64]>),
        );
        fn with_aom_scratch_regions(
            &self,
            len: usize,
            f: impl FnOnce(&mut [REGIONS], &mut [f64], &mut [f64], &mut [f64]),
        ) -> bool;
        fn call_ext(&mut self, call: ExtCall<'_>) -> ExtCallOut;
    }

    fn identify_regions_safe(
        host: &impl Pass2Host,
        stats: &[FIRSTPASS_STATS],
        total_frames: i32,
        offset: i32,
        regions: &mut [REGIONS],
    ) -> Result<Option<i32>, ()> {
        if total_frames <= 1 {
            return Ok(None);
        }
        let n = total_frames as usize;
        let mut num = 0i32;
        if !host.with_aom_scratch_regions(n, |temp_regions, filt_intra, filt_coded, grad_coded| {
            num = identify_regions_core(
                &stats[..n],
                offset,
                &mut regions[..n],
                temp_regions,
                filt_intra,
                filt_coded,
                grad_coded,
            );
        }) {
            return Err(());
        }
        Ok(Some(num))
    }

    fn preprocess_stats_range_safe(host: &mut impl Pass2Host) {
        let mut ok = true;
        host.with_all_stats_and_smooth_buf(|stats, smooth_opt| {
            mark_flashes(stats);
            estimate_noise_core(stats);
            let Some(smooth_noise) = smooth_opt else {
                ok = false;
                return;
            };
            let len_i32 = stats.len() as i32;
            for i in 0..len_i32 {
                let mut total_noise = 0.0;
                let mut total_wt = 0.0;
                let mut j = -HALF_FILT_LEN;
                while j <= HALF_FILT_LEN {
                    let idx = clamp(i + j, 0, len_i32 - 1) as usize;
                    if stats[idx].is_flash == 0 {
                        total_noise += stats[idx].noise_var;
                        total_wt += 1.0;
                    }
                    j += 1;
                }
                smooth_noise[i as usize] = if total_wt > 0.01 {
                    total_noise / total_wt
                } else {
                    stats[i as usize].noise_var
                };
            }
            for (s, &n) in stats.iter_mut().zip(smooth_noise.iter()) {
                s.noise_var = n;
            }
            estimate_coeff(stats);
        });
        if !ok {
            host.call_ext(ExtCall::InternalMemError(
                c"Error allocating buffers in smooth_filter_noise()",
            ));
        }
    }

    #[inline]
    fn stats_save_pos(host: &mut impl Pass2Host) -> usize {
        match host.stats_op(StatsOp::SavePos) {
            StatsOpOut::Mark(m) => m,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn stats_input(host: &mut impl Pass2Host, lap: bool) -> Option<FIRSTPASS_STATS> {
        match host.stats_op(StatsOp::InputStats { lap }) {
            StatsOpOut::Stat(s) => s,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn stats_read_offset(host: &mut impl Pass2Host, offset: i32) -> Option<FIRSTPASS_STATS> {
        match host.stats_op(StatsOp::ReadOffset(offset)) {
            StatsOpOut::Stat(s) => s,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn stats_bool(host: &mut impl Pass2Host, op: StatsOp) -> bool {
        match host.stats_op(op) {
            StatsOpOut::Bool(b) => b,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn stats_i32(host: &mut impl Pass2Host, op: StatsOp) -> i32 {
        match host.stats_op(op) {
            StatsOpOut::I32(v) => v,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn stats_stat(host: &mut impl Pass2Host, op: StatsOp) -> Option<FIRSTPASS_STATS> {
        match host.stats_op(op) {
            StatsOpOut::Stat(s) => s,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn ext_i32(host: &mut impl Pass2Host, call: ExtCall<'_>) -> i32 {
        match host.call_ext(call) {
            ExtCallOut::I32(v) => v,
            _ => unreachable!(),
        }
    }

    #[inline]
    fn detect_flash_safe(host: &mut impl Pass2Host, offset: i32) -> bool {
        if let Some(next_frame) = stats_read_offset(host, offset) {
            next_frame.pcnt_second_ref > next_frame.pcnt_inter && next_frame.pcnt_second_ref >= 0.5
        } else {
            false
        }
    }

    fn detect_transition_to_still_safe(
        host: &mut impl Pass2Host,
        next_stats_index: i32,
        min_gf_interval: i32,
        frame_interval: i32,
        still_interval: i32,
        loop_decay_rate: f64,
        last_decay_rate: f64,
    ) -> bool {
        if frame_interval > min_gf_interval && loop_decay_rate >= 0.999 && last_decay_rate < 0.9 {
            let stats_left = stats_i32(host, StatsOp::FpFutureCount(next_stats_index));
            if stats_left >= still_interval {
                let mut j = 0;
                while j < still_interval {
                    if let Some(stats) = stats_stat(host, StatsOp::FpPeek(next_stats_index + j)) {
                        if stats.pcnt_inter - stats.pcnt_motion < 0.999 {
                            break;
                        }
                    } else {
                        break;
                    }
                    j += 1;
                }
                return j == still_interval;
            }
        }
        false
    }

    fn get_twopass_worst_quality_safe(
        host: &mut impl Pass2Host,
        av_frame_err: f64,
        mut inactive_zone: f64,
        av_target_bandwidth: i32,
    ) -> i32 {
        let cfg = host.read_cfg();
        inactive_zone = fclamp(inactive_zone, 0.0, 0.9999);
        let (use_smaller_enumerator, best_quality, worst_quality, bpm_factor, baseline_gf_interval) =
            host.with_state(|rc, p_rc, _gf, tp| {
                let use_smaller = p_rc.total_actual_bits == 0;
                if av_target_bandwidth <= 0 {
                    return (
                        use_smaller,
                        rc.best_quality,
                        rc.worst_quality,
                        tp.bpm_factor,
                        0,
                    );
                }
                let rate_err_tol = cfg.rc_cfg.under_shoot_pct.min(cfg.rc_cfg.over_shoot_pct);
                update_bpm_factor(
                    &mut tp.bpm_factor,
                    rate_err_tol,
                    p_rc.rate_error_estimate,
                    tp.bits_left,
                    p_rc.total_actual_bits,
                    p_rc.vbr_bits_off_target,
                    p_rc.bits_off_target,
                    tp.rolling_arf_group_actual_bits,
                    tp.rolling_arf_group_target_bits,
                    cfg.lap_enabled != 0,
                );
                (
                    use_smaller,
                    rc.best_quality,
                    rc.worst_quality,
                    tp.bpm_factor,
                    p_rc.baseline_gf_interval - 1,
                )
            });
        if av_target_bandwidth <= 0 {
            return worst_quality;
        }
        let active_mbs = (cfg.num_mbs - (cfg.num_mbs as f64 * inactive_zone) as i32).max(1);
        let av_err_per_mb = av_frame_err / (1.0 - inactive_zone);
        let target_norm_bits_per_mb =
            ((av_target_bandwidth as u64) << BPER_MB_NORMBITS).wrapping_div(active_mbs as u64);
        let rate_err_tol = cfg.rc_cfg.under_shoot_pct.min(cfg.rc_cfg.over_shoot_pct);
        let cur_arf_stats = stats_stat(host, StatsOp::FpPeek(baseline_gf_interval));
        let lower_qindex_on_static_frame = cur_arf_stats
            .map(|s| s.coded_error < 2.0 * av_err_per_mb)
            .unwrap_or(false);
        let bit_depth = cfg.bit_depth;
        let mut q = find_qindex_by_rate_with_correction(
            target_norm_bits_per_mb,
            av_err_per_mb,
            lower_qindex_on_static_frame,
            bpm_factor,
            rate_err_tol,
            best_quality,
            worst_quality,
            use_smaller_enumerator,
            inactive_zone,
            |mid| av1_convert_qindex_to_q(mid, bit_depth),
        );
        if cfg.rc_cfg.mode == AOM_CQ {
            q = q.max(cfg.rc_cfg.cq_level);
        }
        q
    }

    fn adjust_boost_bits_for_target_level_safe(
        host: &mut impl Pass2Host,
        bits_assigned: i32,
        group_bits: i64,
        frame_type: i32,
    ) -> i32 {
        let cfg = host.read_cfg();
        let lvl = host.read_level_ctx();
        host.with_state(|rc, p_rc, _gf, _tp| {
            adjust_boost_bits_for_target_level_core(
                lvl.operating_points_cnt_minus_1,
                &lvl.operating_point_idc,
                &lvl.target_seq_level_idx,
                lvl.tier0,
                lvl.profile,
                lvl.temporal_layer_id,
                lvl.spatial_layer_id,
                cfg.framerate,
                rc.frames_to_key,
                p_rc.baseline_gf_interval,
                &mut p_rc.kf_boost,
                &mut p_rc.gfu_boost,
                bits_assigned,
                group_bits,
                frame_type,
            )
        })
    }

    pub(super) fn gop_bit_allocation_safe(
        lvl: &LevelCtx,
        framerate: f64,
        rc: &RATE_CONTROL,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        gf_group: &mut GF_GROUP,
        is_key_frame: bool,
        use_arf: bool,
        gf_group_bits: i64,
    ) {
        let mut gf_arf_bits = calculate_boost_bits(
            p_rc.baseline_gf_interval - i32::from(rc.frames_since_key == 0),
            p_rc.gfu_boost,
            gf_group_bits,
        );
        gf_arf_bits = adjust_boost_bits_for_target_level_core(
            lvl.operating_points_cnt_minus_1,
            &lvl.operating_point_idc,
            &lvl.target_seq_level_idx,
            lvl.tier0,
            lvl.profile,
            lvl.temporal_layer_id,
            lvl.spatial_layer_id,
            framerate,
            rc.frames_to_key,
            p_rc.baseline_gf_interval,
            &mut p_rc.kf_boost,
            &mut p_rc.gfu_boost,
            gf_arf_bits,
            gf_group_bits,
            1,
        );
        allocate_gf_group_bits(
            gf_group,
            p_rc.baseline_gf_interval,
            rc.frames_since_key,
            gf_group_bits,
            gf_arf_bits,
            is_key_frame,
            use_arf,
        );
    }

    fn detect_gf_cut_safe(
        host: &mut impl Pass2Host,
        frame_index: i32,
        cur_start: i32,
        flash_detected: bool,
        active_max_gf_interval: i32,
        active_min_gf_interval: i32,
        gf_stats: &GF_GROUP_STATS,
    ) -> bool {
        let cfg = host.read_cfg();
        let (min_gf_interval, frames_to_key, kf_zeromotion_pct) =
            host.with_state(|rc, _p_rc, _gf, tp| {
                (rc.min_gf_interval, rc.frames_to_key, tp.kf_zeromotion_pct)
            });
        let mv_ratio_accumulator_thresh = (cfg.height + cfg.width) as f64 / 4.0;
        if !flash_detected {
            let index = match host.stats_op(StatsOp::StatsInOffsetFromStart) {
                StatsOpOut::Isize(v) => v as i32,
                _ => unreachable!(),
            };
            if detect_transition_to_still_safe(
                host,
                index,
                min_gf_interval,
                frame_index - cur_start,
                5,
                gf_stats.loop_decay_rate,
                gf_stats.last_loop_decay_rate,
            ) {
                return true;
            }
        }
        if frame_index - cur_start >= active_min_gf_interval
            && frames_to_key - frame_index >= min_gf_interval
            && ((frame_index - cur_start) & 0x1) != 0
            && !flash_detected
            && (gf_stats.mv_ratio_accumulator > mv_ratio_accumulator_thresh
                || gf_stats.abs_mv_in_out_accumulator > ARF_ABS_ZOOM_THRESH)
        {
            return true;
        }
        if frame_index - cur_start >= active_max_gf_interval + 1
            && (cfg.mode != REALTIME
                || !is_almost_static(
                    gf_stats.zero_motion_accumulator,
                    kf_zeromotion_pct,
                    cfg.lap_enabled != 0,
                ))
        {
            return true;
        }
        false
    }

    fn is_shorter_gf_interval_better_safe(
        host: &mut impl Pass2Host,
        frame_params: &EncodeFrameParams,
    ) -> bool {
        let cfg = host.read_cfg();
        let gop_length_decision_method = cfg.gop_length_decision_method;
        let mut shorten_gf_interval = false;
        host.call_ext(ExtCall::TplPreloadRcEstimate(frame_params));
        if gop_length_decision_method == 2 {
            let (gfu_boost, num_used) = host.with_state(|_rc, p_rc, _gf, _tp| {
                (p_rc.gfu_boost, p_rc.num_stats_used_for_gfu_boost)
            });
            shorten_gf_interval = (gfu_boost as f64) < (num_used * GF_MIN_BOOST) as f64 * 1.4
                && ext_i32(
                    host,
                    ExtCall::TplSetupStats {
                        gop_eval: 3,
                        frame_params,
                    },
                ) == 0;
        } else {
            let mut do_complete_tpl = true;
            let is_temporal_filter_enabled = host.with_state(|rc, _p_rc, gf_group, _tp| {
                rc.frames_since_key > 0 && gf_group.arf_index > -1
            });
            if gop_length_decision_method == 1 {
                let gop_length_eval = ext_i32(
                    host,
                    ExtCall::TplSetupStats {
                        gop_eval: 2,
                        frame_params,
                    },
                );
                if gop_length_eval != 2 {
                    do_complete_tpl = false;
                    shorten_gf_interval = gop_length_eval == 0;
                }
            }
            if do_complete_tpl {
                shorten_gf_interval = ext_i32(
                    host,
                    ExtCall::TplSetupStats {
                        gop_eval: 1,
                        frame_params,
                    },
                ) == 0;
                if is_temporal_filter_enabled && !shorten_gf_interval {
                    host.with_state(|_rc, _p_rc, _gf, tp| {
                        tp.skip_tpl_setup_stats = 1;
                    });
                }
            }
        }
        shorten_gf_interval
    }

    fn calculate_gf_length_safe(
        host: &mut impl Pass2Host,
        max_gop_length: i32,
        mut max_intervals: i32,
    ) {
        let cfg = host.read_cfg();
        let start_mark = stats_save_pos(host);
        let f_w = cfg.width;
        let f_h = cfg.height;

        if cfg.has_no_stats_stage {
            host.with_state(|rc, p_rc, _gf, _tp| {
                let interval = rc.max_gf_interval.min(max_gop_length);
                for slot in &mut p_rc.gf_intervals[..MAX_NUM_GF_INTERVALS as usize] {
                    *slot = interval;
                }
                p_rc.cur_gf_index = 0;
                rc.intervals_till_gf_calculate_due = MAX_NUM_GF_INTERVALS;
            });
            return;
        }

        let (
            active_min_gf_interval,
            active_max_gf_interval,
            frames_since_key,
            frames_to_key,
            static_scene_max_gf_interval,
            arf_gf_boost_lst,
            regions_offset,
            num_regions,
            regions_copy,
        ) = host.with_state(|rc, p_rc, _gf, tp| {
            (
                rc.min_gf_interval,
                rc.max_gf_interval.min(max_gop_length),
                rc.frames_since_key,
                rc.frames_to_key,
                rc.static_scene_max_gf_interval,
                tp.arf_gf_boost_lst,
                p_rc.regions_offset,
                p_rc.num_regions,
                p_rc.regions,
            )
        });
        let regions_slice = if num_regions > 0 {
            &regions_copy[..num_regions as usize]
        } else {
            &[]
        };
        let stats_neg_offset = -(i32::from(frames_since_key == 0) as isize);
        let min_shrink_int = active_min_gf_interval.max(6);
        let mut i = i32::from(frames_since_key == 0);
        if cfg.lap_enabled != 0 {
            max_intervals = 1;
        }
        let mut count_cuts = 1i32;
        let mut cur_start = -1 + i32::from(arf_gf_boost_lst == 0);
        let mut cut_pos = [0i32; 16];
        cut_pos[0] = -1;
        let mut gf_stats = init_gf_stats();

        while count_cuts < max_intervals + 1 {
            let cut_here: i32 = if i >= frames_to_key {
                2
            } else if i - cur_start >= static_scene_max_gf_interval {
                1
            } else if let Some(next_frame) = stats_input(host, false) {
                let flash_detected = detect_flash_safe(host, 0);
                accumulate_next_frame_stats(
                    &next_frame,
                    flash_detected,
                    frames_since_key,
                    i,
                    &mut gf_stats,
                    f_w,
                    f_h,
                );
                i32::from(detect_gf_cut_safe(
                    host,
                    i,
                    cur_start,
                    flash_detected,
                    active_max_gf_interval,
                    active_min_gf_interval,
                    &gf_stats,
                ))
            } else {
                2
            };

            if cut_here != 0 {
                let ori_last = i - 1;
                let offset = frames_since_key - regions_offset;
                let cur_last = host.with_stats_slice(
                    StatsSliceOrigin::AllWithMarkOffset {
                        mark: start_mark,
                        offset: stats_neg_offset,
                    },
                    |all_stats, stats_base_idx| {
                        refine_gf_cut_with_regions(
                            regions_slice,
                            all_stats,
                            stats_base_idx,
                            offset,
                            cur_start,
                            ori_last,
                            active_min_gf_interval,
                            active_max_gf_interval,
                            min_shrink_int,
                        )
                    },
                );
                cut_pos[count_cuts as usize] = cur_last;
                count_cuts += 1;
                host.stats_op(StatsOp::SetPosFromMarkOffset {
                    mark: start_mark,
                    offset: cur_last as isize,
                });
                cur_start = cur_last;
                let cur_region_idx = find_regions_index(regions_slice, cur_start + 1 + offset);
                if cur_region_idx >= 0
                    && regions_slice[cur_region_idx as usize].type_0 == SCENECUT_REGION
                {
                    cur_start += 1;
                }
                i = cur_last;
                if cut_here > 1 && cur_last == ori_last {
                    break;
                }
                gf_stats = init_gf_stats();
            }
            i += 1;
        }

        host.with_state(|rc, p_rc, _gf, _tp| {
            rc.intervals_till_gf_calculate_due = count_cuts - 1;
            for n in 1..count_cuts as usize {
                p_rc.gf_intervals[n - 1] = cut_pos[n] - cut_pos[n - 1];
            }
            p_rc.cur_gf_index = 0;
        });
        host.stats_op(StatsOp::ResetPos(start_mark));
    }

    fn correct_frames_to_key_safe(host: &mut impl Pass2Host) {
        let cfg = host.read_cfg();
        let lookahead_size = ext_i32(host, ExtCall::LookaheadDepth);
        let pop_sz = ext_i32(host, ExtCall::LookaheadPopSz);
        if lookahead_size < pop_sz {
            c_assert!(
                !(cfg.pass != AOM_RC_ONE_PASS && cfg.frames_left > 0)
                    || lookahead_size == cfg.frames_left,
                c"IMPLIES(cpi->oxcf.pass != AOM_RC_ONE_PASS && cpi->ppi->frames_left > 0, lookahead_size == cpi->ppi->frames_left)",
                c"upstream/aom/av1/encoder/pass2_strategy.c",
                2242,
                c"correct_frames_to_key"
            );
            host.with_state(|rc, _p_rc, _gf, _tp| {
                rc.frames_to_key = rc.frames_to_key.min(lookahead_size);
            });
        } else if cfg.frames_left > 0 {
            host.with_state(|rc, _p_rc, _gf, _tp| {
                rc.frames_to_key = rc.frames_to_key.min(cfg.frames_left);
            });
        }
    }

    fn define_gf_group_pass0_safe(host: &mut impl Pass2Host, is_final_pass: i32) {
        let cfg = host.read_cfg();
        host.with_state(|rc, p_rc, _gf, _tp| {
            p_rc.baseline_gf_interval = p_rc.gf_intervals[p_rc.cur_gf_index as usize];
            rc.intervals_till_gf_calculate_due -= 1;
            p_rc.cur_gf_index += 1;
        });
        correct_frames_to_key_safe(host);
        host.with_state(|rc, p_rc, gf_group, _tp| {
            if p_rc.baseline_gf_interval > rc.frames_to_key {
                p_rc.baseline_gf_interval = rc.frames_to_key;
            }
            p_rc.gfu_boost = DEFAULT_GF_BOOST;
            p_rc.constrained_gf_group = i32::from(p_rc.baseline_gf_interval >= rc.frames_to_key);
            gf_group.max_layer_depth_allowed =
                if cfg.gf_cfg.gf_max_pyr_height == 0 || cfg.gf_cfg.gf_min_pyr_height == 0 {
                    1
                } else {
                    cfg.gf_cfg.gf_max_pyr_height
                };
            let thresh_sad = (8 * 64 * 64) as u64;
            if p_rc.baseline_gf_interval > cfg.gf_cfg.lag_in_frames
                || is_altref_enabled(cfg.gf_cfg.lag_in_frames, cfg.gf_cfg.enable_auto_arf) == 0
                || p_rc.baseline_gf_interval < rc.min_gf_interval
                || rc.frame_source_sad_lag[0] > thresh_sad
            {
                gf_group.max_layer_depth_allowed = 0;
            }
        });
        host.call_ext(ExtCall::GopSetupStructure { is_final_pass });
        let (gf_size, update_types) =
            host.with_state(|_rc, _p_rc, gf_group, _tp| (gf_group.size, gf_group.update_type));
        let is_cbr = cfg.rc_cfg.mode == AOM_CBR;
        for cur_index in 0..gf_size as usize {
            let cur_update_type = update_types[cur_index];
            let target = ext_i32(
                host,
                ExtCall::CalcTargetOnePass {
                    is_cbr,
                    update_type: cur_update_type,
                },
            );
            host.with_state(|_rc, _p_rc, gf_group, _tp| {
                gf_group.bit_allocation[cur_index] = target;
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn accumulate_gop_stats_safe(
        host: &mut impl Pass2Host,
        is_intra_only: i32,
        f_w: i32,
        f_h: i32,
        next_frame: &mut FIRSTPASS_STATS,
        start_mark: usize,
        gf_stats: &mut GF_GROUP_STATS,
        idx: &mut i32,
    ) {
        let cfg = host.read_cfg();
        let total_stats = stats_stat(host, StatsOp::TotalStats);
        let (gop_len, frames_since_key, mod_err_min, mod_err_max) =
            host.with_state(|rc, p_rc, _gf, tp| {
                (
                    p_rc.gf_intervals[p_rc.cur_gf_index as usize],
                    rc.frames_since_key,
                    tp.modified_error_min,
                    tp.modified_error_max,
                )
            });
        *gf_stats = init_gf_stats();
        *next_frame = ZERO_FP_STATS;

        let mut i = is_intra_only;
        while i < gop_len {
            let Some(stat) = stats_input(host, false) else {
                break;
            };
            *next_frame = stat;
            let mod_frame_err = calculate_modified_err_new(
                cfg.frame_info.mb_rows,
                total_stats.as_ref(),
                next_frame,
                cfg.rc_cfg.vbrbias,
                mod_err_min,
                mod_err_max,
            );
            accumulate_this_frame_stats(next_frame, mod_frame_err, gf_stats);
            i += 1;
        }
        host.stats_op(StatsOp::ResetPos(start_mark));
        i = is_intra_only;
        if let Some(stat) = stats_input(host, false) {
            *next_frame = stat;
        }
        while i < gop_len {
            let Some(stat) = stats_input(host, false) else {
                break;
            };
            *next_frame = stat;
            let flash_detected = detect_flash_safe(host, 0);
            accumulate_next_frame_stats(
                next_frame,
                flash_detected,
                frames_since_key,
                i,
                gf_stats,
                f_w,
                f_h,
            );
            i += 1;
        }
        average_gf_stats(gop_len, gf_stats);
        *idx = gop_len;
    }

    #[allow(clippy::too_many_arguments)]
    fn calc_arf_boost_from_host(
        host: &mut impl Pass2Host,
        frame_info: &FRAME_INFO,
        offset: i32,
        f_frames: i32,
        b_frames: i32,
        project_gfu_boost: bool,
        scale_max_boost: bool,
    ) -> i32 {
        let (avg_q_inter, baseline_gf_interval) = host.with_state(|_rc, p_rc, _gf, _tp| {
            p_rc.num_stats_used_for_gfu_boost = 0;
            (
                p_rc.avg_frame_qindex[INTER_FRAME as usize],
                p_rc.baseline_gf_interval,
            )
        });
        let lq = av1_convert_qindex_to_q(avg_q_inter, frame_info.bit_depth);
        let (arf_boost, used, required) =
            host.with_stats_slice(StatsSliceOrigin::All, |stats, cur_idx| {
                calc_arf_boost_core(
                    stats,
                    cur_idx,
                    lq,
                    frame_info.frame_width,
                    frame_info.frame_height,
                    frame_info.mb_rows,
                    baseline_gf_interval,
                    offset,
                    f_frames,
                    b_frames,
                    project_gfu_boost,
                    scale_max_boost,
                    |min_f, max_f, frames| {
                        av1_get_gfu_boost_projection_factor(min_f, max_f, frames)
                    },
                )
            });
        host.with_state(|_rc, p_rc, _gf, _tp| {
            p_rc.num_stats_used_for_gfu_boost = used;
            if project_gfu_boost {
                p_rc.num_stats_required_for_gfu_boost = required;
            }
        });
        arf_boost
    }

    #[allow(clippy::too_many_arguments)]
    fn set_gop_bits_boost_safe(
        host: &mut impl Pass2Host,
        i: i32,
        is_intra_only: i32,
        is_final_pass: i32,
        use_alt_ref: i32,
        alt_offset: i32,
        start_mark: usize,
        gf_stats: &mut GF_GROUP_STATS,
    ) {
        let cfg = host.read_cfg();
        let (frames_since_key, frames_to_key, gf_intervals) =
            host.with_state(|rc, p_rc, _gf, _tp| {
                (rc.frames_since_key, rc.frames_to_key, p_rc.gf_intervals)
            });

        if cfg.mode != REALTIME {
            let backup_mark = stats_save_pos(host);
            let mut gfu_boost_sum = 0;
            let mut gfu_count = 0;
            let mut accumulate_i = 0;
            if frames_since_key == 0 {
                for &new_i in &gf_intervals[..MAX_NUM_GF_INTERVALS as usize] {
                    let k = gfu_count;
                    if new_i == 0 {
                        break;
                    }
                    let ext_len_new = new_i - if k == 0 { is_intra_only } else { 0 };
                    if use_alt_ref != 0 {
                        if accumulate_i >= frames_to_key {
                            break;
                        }
                        let rem = frames_to_key - accumulate_i - new_i;
                        let forward_frames = rem.clamp(0, ext_len_new.max(0));
                        if k != 0 {
                            host.stats_op(StatsOp::AdvanceClamped(new_i));
                        }
                        let gfu_boost_tmp = calc_arf_boost_from_host(
                            host,
                            &cfg.frame_info,
                            alt_offset,
                            forward_frames,
                            ext_len_new,
                            cfg.lap_enabled != 0,
                            false,
                        );
                        gfu_boost_sum += gfu_boost_tmp;
                    }
                    gfu_count += 1;
                    accumulate_i += new_i;
                }
                c_assert!(
                    gfu_count > 0,
                    c"gfu_count > 0",
                    c"upstream/aom/av1/encoder/pass2_strategy.c",
                    2534,
                    c"set_gop_bits_boost"
                );
                host.with_state(|_rc, p_rc, _gf, _tp| {
                    p_rc.gfu_boost_average = gfu_boost_sum / gfu_count;
                });
            }
            host.stats_op(StatsOp::ResetPos(backup_mark));
        }

        let ext_len = i - is_intra_only;
        let scale_max_boost = cfg.mode != REALTIME;
        if use_alt_ref != 0 {
            let rem = frames_to_key - i;
            let forward_frames = if rem >= ext_len {
                ext_len
            } else if rem > 0 {
                rem
            } else {
                0
            };
            let boost = calc_arf_boost_from_host(
                host,
                &cfg.frame_info,
                alt_offset,
                forward_frames,
                ext_len,
                cfg.lap_enabled != 0,
                scale_max_boost,
            );
            host.with_state(|_rc, p_rc, _gf, _tp| {
                p_rc.gfu_boost = boost;
            });
        } else {
            host.stats_op(StatsOp::ResetPos(start_mark));
            let boost = calc_arf_boost_from_host(
                host,
                &cfg.frame_info,
                alt_offset,
                ext_len,
                0,
                cfg.lap_enabled != 0,
                scale_max_boost,
            );
            host.with_state(|_rc, p_rc, _gf, _tp| {
                p_rc.gfu_boost = boost.min(5400);
            });
        }

        host.with_state(|rc, p_rc, _gf, _tp| {
            p_rc.arf_boost_factor = 1.0;
            if use_alt_ref != 0
                && !cfg.is_lossless
                && (rc.frames_to_key - ext_len == REDUCE_GF_LENGTH_BY
                    || rc.frames_to_key - ext_len == 0)
            {
                p_rc.arf_boost_factor = LAST_ALR_BOOST_FACTOR;
            }
        });

        host.stats_op(StatsOp::ResetPos(start_mark));
        let (baseline_gf_interval, gf_group_bits) = host.with_state(|rc, p_rc, _gf, tp| {
            if cfg.lap_enabled != 0 {
                gf_stats.gf_group_err = p_rc.baseline_gf_interval as f64;
            }
            let max_bits = frame_max_bits(
                rc.avg_frame_bandwidth,
                rc.max_frame_bandwidth,
                cfg.rc_cfg.vbrmax_section,
            );
            p_rc.gf_group_bits = calculate_total_gf_group_bits(
                max_bits,
                p_rc.baseline_gf_interval,
                tp.kf_group_bits,
                tp.kf_group_error_left,
                gf_stats.gf_group_err,
            );
            (p_rc.baseline_gf_interval, p_rc.gf_group_bits)
        });

        if cfg.rc_cfg.mode != AOM_Q && baseline_gf_interval > 1 && is_final_pass != 0 {
            let vbr_group_bits_per_frame = (gf_group_bits / baseline_gf_interval as i64) as i32;
            let group_av_err = gf_stats.gf_group_raw_error / baseline_gf_interval as f64;
            let group_av_skip_pct = gf_stats.gf_group_skip_pct / baseline_gf_interval as f64;
            let group_av_inactive_zone = gf_stats.gf_group_inactive_zone_rows * 2.0
                / (baseline_gf_interval as f64 * cfg.mb_rows as f64);
            let tmp_q = get_twopass_worst_quality_safe(
                host,
                group_av_err,
                group_av_skip_pct + group_av_inactive_zone,
                vbr_group_bits_per_frame,
            );
            host.with_state(|rc, _p_rc, _gf, _tp| {
                rc.active_worst_quality = tmp_q.max(rc.active_worst_quality >> 1);
            });
        }

        if is_final_pass != 0 {
            host.with_state(|_rc, _p_rc, _gf, tp| {
                tp.kf_group_error_left -= gf_stats.gf_group_err;
            });
        }
        host.stats_op(StatsOp::ResetPos(start_mark));
        if frames_since_key != 0 {
            let ratio = host.with_stats_slice(
                StatsSliceOrigin::FromMark(start_mark),
                |section_slice, _| {
                    calculate_section_intra_ratio(section_slice, baseline_gf_interval) as u32
                },
            );
            host.with_state(|_rc, _p_rc, _gf, tp| {
                tp.section_intra_rating = ratio;
            });
        }
        let lvl = host.read_level_ctx();
        host.with_state(|rc, p_rc, gf_group, tp| {
            gop_bit_allocation_safe(
                &lvl,
                cfg.framerate,
                rc,
                p_rc,
                gf_group,
                rc.frames_since_key == 0,
                use_alt_ref != 0,
                p_rc.gf_group_bits,
            );
            if is_final_pass != 0 {
                tp.arf_gf_boost_lst = use_alt_ref;
                tp.rolling_arf_group_target_bits = 1;
                tp.rolling_arf_group_actual_bits = 1;
            }
        });
    }

    fn define_gf_group_safe(
        host: &mut impl Pass2Host,
        frame_params: &mut EncodeFrameParams,
        is_final_pass: i32,
    ) {
        let cfg = host.read_cfg();
        let start_mark = stats_save_pos(host);
        let f_w = cfg.width;
        let f_h = cfg.height;
        let is_intra_only = host.with_state(|rc, _p_rc, _gf, tp| {
            tp.internal_altref_allowed = i32::from(cfg.gf_cfg.gf_max_pyr_height > 1);
            let intra = i32::from(rc.frames_since_key == 0);
            if intra == 0 {
                tp.gf_frame_index = 0;
            }
            intra
        });
        if is_intra_only == 0 {
            host.call_ext(ExtCall::ZeroGfGroup);
        }
        if cfg.has_no_stats_stage {
            define_gf_group_pass0_safe(host, is_final_pass);
            return;
        }
        if cfg.lap_enabled != 0 {
            correct_frames_to_key_safe(host);
        }

        let mut next_frame = ZERO_FP_STATS;
        let mut gf_stats = init_gf_stats();
        let mut i = 0;
        accumulate_gop_stats_safe(
            host,
            is_intra_only,
            f_w,
            f_h,
            &mut next_frame,
            start_mark,
            &mut gf_stats,
            &mut i,
        );

        let can_disable_arf = cfg.gf_cfg.gf_min_pyr_height == 0;
        let can_disable_internal_arfs = cfg.gf_cfg.gf_min_pyr_height <= 1;
        let (use_alt_ref, allow_gf_length_reduction, active_min_gf_interval, frames_to_key) = host
            .with_state(|rc, p_rc, gf_group, tp| {
                if can_disable_internal_arfs
                    && gf_stats.zero_motion_accumulator > MIN_ZERO_MOTION
                    && gf_stats.avg_sr_coded_error < MAX_SR_CODED_ERROR as f64
                    && gf_stats.avg_raw_err_stdev < MAX_RAW_ERR_VAR as f64
                {
                    tp.internal_altref_allowed = 0;
                }
                let use_arf = if can_disable_arf {
                    i32::from(
                        p_rc.use_arf_in_this_kf_group != 0
                            && i < cfg.gf_cfg.lag_in_frames
                            && i >= MIN_GF_INTERVAL
                            && (cfg.mode != REALTIME
                                || !is_almost_static(
                                    gf_stats.zero_motion_accumulator,
                                    tp.kf_zeromotion_pct,
                                    cfg.lap_enabled != 0,
                                )),
                    )
                } else {
                    i32::from(
                        p_rc.use_arf_in_this_kf_group != 0 && i < cfg.gf_cfg.lag_in_frames && i > 2,
                    )
                };
                gf_group.max_layer_depth_allowed = if use_arf != 0 {
                    cfg.gf_cfg.gf_max_pyr_height
                } else {
                    0
                };
                let allow_red = ((cfg.rc_cfg.mode == AOM_Q && cfg.rc_cfg.cq_level <= 128)
                    || tp.internal_altref_allowed == 0)
                    && !cfg.is_lossless;
                (use_arf, allow_red, rc.min_gf_interval, rc.frames_to_key)
            });

        let mut alt_offset = 0;
        if allow_gf_length_reduction && use_alt_ref != 0 {
            let next_gf_len = frames_to_key - i;
            let single_overlay_left = next_gf_len == 0 && i > REDUCE_GF_LENGTH_THRESH;
            let unbalanced_gf = i > REDUCE_GF_LENGTH_TO_KEY_THRESH
                && (next_gf_len + 1) < REDUCE_GF_LENGTH_TO_KEY_THRESH
                && next_gf_len + 1 >= active_min_gf_interval;
            if single_overlay_left || unbalanced_gf {
                let roll_back = REDUCE_GF_LENGTH_BY;
                if i - roll_back >= active_min_gf_interval + 1 {
                    alt_offset = -roll_back;
                    i -= roll_back;
                    host.with_state(|rc, p_rc, _gf, _tp| {
                        if is_final_pass != 0 {
                            rc.intervals_till_gf_calculate_due = 0;
                        }
                        p_rc.gf_intervals[p_rc.cur_gf_index as usize] -= roll_back;
                    });
                    host.stats_op(StatsOp::ResetPos(start_mark));
                    accumulate_gop_stats_safe(
                        host,
                        is_intra_only,
                        f_w,
                        f_h,
                        &mut next_frame,
                        start_mark,
                        &mut gf_stats,
                        &mut i,
                    );
                }
            }
        }

        host.with_state(|rc, p_rc, _gf, _tp| {
            if is_final_pass != 0 {
                rc.intervals_till_gf_calculate_due -= 1;
                p_rc.cur_gf_index += 1;
            }
            p_rc.constrained_gf_group = i32::from(i >= rc.frames_to_key);
            p_rc.baseline_gf_interval = i;
            rc.frames_till_gf_update_due = i;
        });

        host.call_ext(ExtCall::GopSetupStructure { is_final_pass });
        set_gop_bits_boost_safe(
            host,
            i,
            is_intra_only,
            is_final_pass,
            use_alt_ref,
            alt_offset,
            start_mark,
            &mut gf_stats,
        );
        host.with_state(|rc, _p_rc, gf_group, tp| {
            frame_params.frame_type = if rc.frames_since_key == 0 {
                KEY_FRAME as FRAME_TYPE
            } else {
                INTER_FRAME as FRAME_TYPE
            };
            let ut = u32::from(gf_group.update_type[tp.gf_frame_index as usize]);
            frame_params.show_frame = i32::from(!(ut == ARF_UPDATE || ut == INTNL_ARF_UPDATE));
        });
    }

    fn test_candidate_kf_safe(
        host: &mut impl Pass2Host,
        this_stats_index: i32,
        frame_count_so_far: i32,
        rc_mode: aom_rc_mode,
        scenecut_mode: i32,
        num_mbs: i32,
    ) -> i32 {
        let Some(last_stats) = stats_stat(host, StatsOp::FpPeek(this_stats_index - 1)) else {
            return 0;
        };
        let Some(this_stats) = stats_stat(host, StatsOp::FpPeek(this_stats_index)) else {
            return 0;
        };
        let Some(next_stats) = stats_stat(host, StatsOp::FpPeek(this_stats_index + 1)) else {
            return 0;
        };
        let stats_after = stats_i32(host, StatsOp::FpFutureCount(this_stats_index)) - 1;
        test_candidate_kf_core(
            &last_stats,
            &this_stats,
            &next_stats,
            stats_after,
            frame_count_so_far,
            rc_mode,
            scenecut_mode,
            num_mbs,
            |offset| stats_stat(host, StatsOp::FpPeek(this_stats_index + offset)),
        )
    }

    fn define_kf_interval_safe(
        host: &mut impl Pass2Host,
        mut num_frames_to_detect_scenecut: i32,
        search_start_idx: i32,
    ) -> i32 {
        let cfg = host.read_cfg();
        let (rc_frames_since_key, rc_frames_to_key, min_gf_interval, enable_scenecut_detection) =
            host.with_state(|rc, p_rc, _gf, _tp| {
                (
                    rc.frames_since_key,
                    rc.frames_to_key,
                    rc.min_gf_interval,
                    p_rc.enable_scenecut_detection,
                )
            });
        let mut recent_loop_decay = [1.0f64; 8];
        let mut frames_to_key = search_start_idx;
        let mut frames_since_key = rc_frames_since_key + 1;
        let mut scenecut_detected = false;

        let num_frames_to_next_key = ext_i32(host, ExtCall::DetectAppForcedKey);
        if num_frames_to_detect_scenecut == 0 {
            return if num_frames_to_next_key != -1 {
                num_frames_to_next_key
            } else {
                rc_frames_to_key
            };
        }
        if num_frames_to_next_key != -1 {
            num_frames_to_detect_scenecut =
                num_frames_to_detect_scenecut.min(num_frames_to_next_key);
        }

        let future_stats_count = stats_i32(host, StatsOp::FpFutureCount(0));
        let mut i = 0i32;

        while frames_to_key < future_stats_count && frames_to_key < num_frames_to_detect_scenecut {
            if enable_scenecut_detection > 0
                && cfg.kf_cfg.auto_key
                && (frames_to_key + 1) < future_stats_count
            {
                if frames_since_key >= cfg.kf_cfg.key_freq_min {
                    scenecut_detected = test_candidate_kf_safe(
                        host,
                        frames_to_key,
                        frames_since_key,
                        cfg.rc_cfg.mode,
                        enable_scenecut_detection,
                        cfg.num_mbs,
                    ) != 0;
                    if scenecut_detected {
                        let mut test_next_gop = false;
                        for idx in 0..32 {
                            if let Some(next_stats) =
                                stats_stat(host, StatsOp::FpPeek(frames_to_key + idx))
                            {
                                if cfg
                                    .frame_number
                                    .wrapping_add(frames_to_key as u32)
                                    .wrapping_add(idx as u32)
                                    > 2
                                    && next_stats.lt_coded_error * 2.5 < next_stats.coded_error
                                {
                                    test_next_gop = true;
                                }
                            }
                        }
                        if !test_next_gop {
                            break;
                        }
                    }
                }
                let next_stats = stats_stat(host, StatsOp::FpPeek(frames_to_key + 1))
                    .expect("frames_to_key + 1 < future_stats_count");
                let loop_decay_rate = get_prediction_decay_rate(&next_stats);
                recent_loop_decay[(i % FRAMES_TO_CHECK_DECAY) as usize] = loop_decay_rate;
                let mut decay_accumulator = 1.0;
                for &d in &recent_loop_decay {
                    decay_accumulator *= d;
                }
                if frames_since_key >= cfg.kf_cfg.key_freq_min {
                    scenecut_detected = detect_transition_to_still_safe(
                        host,
                        frames_to_key + 1,
                        min_gf_interval,
                        i,
                        cfg.kf_cfg.key_freq_max - i,
                        loop_decay_rate,
                        decay_accumulator,
                    );
                    if scenecut_detected {
                        host.with_state(|_rc, p_rc, _gf, _tp| {
                            p_rc.use_arf_in_this_kf_group = 0;
                        });
                        break;
                    }
                }
                frames_to_key += 1;
                frames_since_key += 1;
                if frames_to_key >= 2 * cfg.kf_cfg.key_freq_max {
                    break;
                }
            } else {
                frames_to_key += 1;
                frames_since_key += 1;
            }
            i += 1;
        }

        if cfg.lap_enabled != 0 && !scenecut_detected {
            frames_to_key = num_frames_to_next_key;
        }
        frames_to_key
    }

    fn get_kf_group_avg_error_safe(
        host: &mut impl Pass2Host,
        first_frame: &FIRSTPASS_STATS,
        start_mark: usize,
        frames_to_key: i32,
    ) -> f64 {
        let mut cur_frame = *first_frame;
        let mut kf_group_avg_error = 0.0;
        host.stats_op(StatsOp::ResetPos(start_mark));
        let mut i = 0;
        while i < frames_to_key {
            kf_group_avg_error += cur_frame.coded_error;
            let Some(next) = stats_input(host, false) else {
                break;
            };
            cur_frame = next;
            i += 1;
        }
        let num_frames = (i + 1).min(frames_to_key);
        kf_group_avg_error / num_frames as f64
    }

    fn calc_avg_stats_safe(host: &mut impl Pass2Host, avg_frame_stat: &mut FIRSTPASS_STATS) -> i32 {
        let frames_to_key = host.with_state(|rc, _p_rc, _gf, _tp| rc.frames_to_key);
        let mut num_frames = 0;
        while num_frames < frames_to_key - 1 {
            let Some(cur_frame) = stats_input(host, false) else {
                break;
            };
            host.call_ext(ExtCall::AccumulateStats {
                avg: avg_frame_stat,
                cur: &cur_frame,
            });
            num_frames += 1;
        }
        average_accumulated_stats(avg_frame_stat, num_frames);
        num_frames
    }

    fn get_kf_boost_score_safe(
        host: &mut impl Pass2Host,
        kf_raw_err: f64,
        zero_motion_accumulator: &mut f64,
        sr_accumulator: &mut f64,
        use_avg_stat: bool,
    ) -> f64 {
        let cfg = host.read_cfg();
        let (frames_to_key, max_gf_interval, avg_q_inter) =
            host.with_state(|rc, p_rc, _gf, _tp| {
                (
                    rc.frames_to_key,
                    rc.max_gf_interval,
                    p_rc.avg_frame_qindex[INTER_FRAME as usize],
                )
            });
        let mut frame_stat = ZERO_FP_STATS;
        let kf_max_boost = if cfg.rc_cfg.mode == AOM_Q {
            fclamp(
                frames_to_key as f64 * 2.0,
                KF_MIN_FRAME_BOOST,
                KF_MAX_FRAME_BOOST,
            )
        } else {
            KF_MAX_FRAME_BOOST
        };
        let num_stat_used = if use_avg_stat {
            calc_avg_stats_safe(host, &mut frame_stat)
        } else {
            0
        };
        let lq = av1_convert_qindex_to_q(avg_q_inter, cfg.frame_info.bit_depth);
        let mut boost_score = 0.0;
        let mut i = num_stat_used;
        while i < frames_to_key - 1 {
            if !use_avg_stat {
                let Some(next) = stats_input(host, false) else {
                    break;
                };
                frame_stat = next;
            }
            if i > 0 {
                let zmf = get_zero_motion_factor(&frame_stat);
                if zmf < *zero_motion_accumulator {
                    *zero_motion_accumulator = zmf;
                }
            } else {
                *zero_motion_accumulator = frame_stat.pcnt_inter - frame_stat.pcnt_motion;
            }
            if *sr_accumulator < kf_raw_err * 1.50 && i <= max_gf_interval * 2 {
                let zm_factor = 0.75 + *zero_motion_accumulator / 2.0;
                if i < 2 {
                    *sr_accumulator = 0.0;
                }
                let frame_boost = calc_kf_frame_boost(
                    lq,
                    cfg.frame_info.frame_width,
                    cfg.frame_info.frame_height,
                    cfg.frame_info.mb_rows,
                    &frame_stat,
                    sr_accumulator,
                    kf_max_boost,
                );
                boost_score += frame_boost * zm_factor;
            }
            i += 1;
        }
        boost_score
    }

    fn find_next_key_frame_safe(host: &mut impl Pass2Host, this_frame: &FIRSTPASS_STATS) {
        let cfg = host.read_cfg();
        let first_frame = *this_frame;
        host.call_ext(ExtCall::ZeroGfGroup);
        host.with_state(|rc, p_rc, _gf, tp| {
            rc.frames_since_key = 0;
            p_rc.use_arf_in_this_kf_group =
                is_altref_enabled(cfg.gf_cfg.lag_in_frames, cfg.gf_cfg.enable_auto_arf);
            tp.gf_frame_index = 0;
            rc.frames_till_gf_update_due = 0;
        });

        if cfg.has_no_stats_stage {
            let num_frames_to_app_forced_key = ext_i32(host, ExtCall::DetectAppForcedKey);
            host.with_state(|rc, p_rc, _gf, _tp| {
                p_rc.this_key_frame_forced =
                    i32::from(cfg.frame_number != 0 && rc.frames_to_key == 0);
                rc.frames_to_key = if num_frames_to_app_forced_key != -1 {
                    num_frames_to_app_forced_key
                } else {
                    cfg.kf_cfg.key_freq_max.max(1)
                };
            });
            correct_frames_to_key_safe(host);
            host.with_state(|_rc, p_rc, gf_group, _tp| {
                p_rc.kf_boost = DEFAULT_KF_BOOST;
                gf_group.update_type[0] = KF_UPDATE as FRAME_UPDATE_TYPE;
            });
            return;
        }

        let start_mark = stats_save_pos(host);
        let mut zero_motion_accumulator = 1.0;
        let mut sr_accumulator = 0.0;
        let mut kf_group_avg_error = 0.0;
        let mut frames_to_key_clipped = i32::MAX;
        let mut kf_group_bits_clipped = i64::MAX;

        let total_stats = stats_stat(host, StatsOp::TotalStats);
        let (mod_err_min, mod_err_max) = host.with_state(|_rc, p_rc, _gf, tp| {
            p_rc.this_key_frame_forced = p_rc.next_key_frame_forced;
            tp.kf_group_bits = 0;
            tp.kf_group_error_left = 0.0;
            (tp.modified_error_min, tp.modified_error_max)
        });
        let kf_raw_err = this_frame.intra_error;
        let kf_mod_err = calculate_modified_err_new(
            cfg.frame_info.mb_rows,
            total_stats.as_ref(),
            this_frame,
            cfg.rc_cfg.vbrbias,
            mod_err_min,
            mod_err_max,
        );

        let frames_to_key_def = define_kf_interval_safe(host, cfg.kf_cfg.key_freq_max, 1);
        host.with_state(|rc, _p_rc, _gf, _tp| {
            rc.frames_to_key = if frames_to_key_def != -1 {
                cfg.kf_cfg.key_freq_max.min(frames_to_key_def)
            } else {
                cfg.kf_cfg.key_freq_max
            };
        });
        if cfg.lap_enabled != 0 {
            correct_frames_to_key_safe(host);
        }

        let mut frames_to_key = host.with_state(|rc, _p_rc, _gf, _tp| rc.frames_to_key);
        if cfg.kf_cfg.auto_key && frames_to_key > cfg.kf_cfg.key_freq_max {
            frames_to_key /= 2;
            host.with_state(|rc, _p_rc, _gf, _tp| {
                rc.frames_to_key = frames_to_key;
            });
            host.stats_op(StatsOp::ResetPos(start_mark));
            for _ in 0..frames_to_key {
                if stats_input(host, false).is_none() {
                    break;
                }
            }
            host.with_state(|_rc, p_rc, _gf, _tp| {
                p_rc.next_key_frame_forced = 1;
            });
        } else {
            let at_end = stats_bool(host, StatsOp::StatsInAtEnd);
            let forced = i32::from(
                (at_end && cfg.is_stat_consumption_stage_twopass)
                    || frames_to_key >= cfg.kf_cfg.key_freq_max,
            );
            host.with_state(|_rc, p_rc, _gf, _tp| {
                p_rc.next_key_frame_forced = forced;
            });
        }

        let total_stats_copy = stats_stat(host, StatsOp::FpTotalStats).unwrap_or(ZERO_FP_STATS);
        let mut kf_group_err = 0.0;
        let mut used_kf_stats = 0;
        for i in 0..frames_to_key {
            if let Some(this_stats) = stats_stat(host, StatsOp::FpPeek(i)) {
                kf_group_err += calculate_modified_err_new(
                    cfg.frame_info.mb_rows,
                    Some(&total_stats_copy),
                    &this_stats,
                    cfg.rc_cfg.vbrbias,
                    mod_err_min,
                    mod_err_max,
                );
                used_kf_stats += 1;
            }
        }
        let (bits_left, mod_err_left, avg_bw, max_bw) = host.with_state(|rc, p_rc, _gf, tp| {
            p_rc.num_stats_used_for_kf_boost += used_kf_stats;
            (
                tp.bits_left,
                tp.modified_error_left,
                rc.avg_frame_bandwidth,
                rc.max_frame_bandwidth,
            )
        });

        if (bits_left > 0 && mod_err_left > 0.0)
            || (cfg.lap_enabled != 0 && cfg.rc_cfg.mode != AOM_Q)
        {
            let max_bits = frame_max_bits(avg_bw, max_bw, cfg.rc_cfg.vbrmax_section);
            if cfg.rc_cfg.vbr_corpus_complexity_lap != 0 {
                kf_group_avg_error =
                    get_kf_group_avg_error_safe(host, &first_frame, start_mark, frames_to_key);
            }
            let mut kf_group_bits = if cfg.lap_enabled != 0 {
                let mut bits = frames_to_key as i64 * avg_bw as i64;
                if cfg.rc_cfg.vbr_corpus_complexity_lap != 0 {
                    let comp = cfg.rc_cfg.vbr_corpus_complexity_lap as f64 / 10.0;
                    bits = (bits as f64 * (kf_group_avg_error / comp)) as i64;
                }
                bits
            } else {
                (bits_left as f64 * (kf_group_err / mod_err_left)) as i64
            };
            let max_grp_bits = max_bits as i64 * frames_to_key as i64;
            if kf_group_bits > max_grp_bits {
                kf_group_bits = max_grp_bits;
            }
            host.with_state(|_rc, _p_rc, _gf, tp| {
                tp.kf_group_bits = kf_group_bits.max(0);
            });
        } else {
            host.with_state(|_rc, _p_rc, _gf, tp| {
                tp.kf_group_bits = 0;
            });
        }

        let kf_group_bits = host.with_state(|_rc, _p_rc, _gf, tp| tp.kf_group_bits);
        if cfg.lap_enabled != 0 {
            frames_to_key_clipped =
                (MAX_KF_BITS_INTERVAL_SINGLE_PASS as f64 * cfg.framerate) as i32;
            if frames_to_key > frames_to_key_clipped {
                kf_group_bits_clipped = (kf_group_bits as f64 * frames_to_key_clipped as f64
                    / frames_to_key as f64) as i64;
            }
        }

        host.stats_op(StatsOp::ResetPos(start_mark));
        let boost_score = get_kf_boost_score_safe(
            host,
            kf_raw_err,
            &mut zero_motion_accumulator,
            &mut sr_accumulator,
            false,
        );
        host.stats_op(StatsOp::ResetPos(start_mark));
        let section_intra = host.with_stats_slice(
            StatsSliceOrigin::FromMark(start_mark),
            |section_slice, _| calculate_section_intra_ratio(section_slice, frames_to_key) as u32,
        );
        host.with_state(|_rc, p_rc, _gf, tp| {
            tp.kf_zeromotion_pct = (zero_motion_accumulator * 100.0) as i32;
            tp.section_intra_rating = section_intra;
            p_rc.kf_boost = boost_score as i32;
        });

        if cfg.lap_enabled != 0 {
            if cfg.rc_cfg.mode == AOM_Q {
                host.with_state(|rc, p_rc, _gf, _tp| {
                    if p_rc.num_stats_used_for_kf_boost < rc.frames_to_key {
                        let tpl_factor = kf_boost_projection_factor(rc.frames_to_key);
                        let tpl_factor_num_stats =
                            kf_boost_projection_factor(p_rc.num_stats_used_for_kf_boost);
                        p_rc.kf_boost = (tpl_factor * p_rc.kf_boost as f64 / tpl_factor_num_stats)
                            .round_ties_even() as i32;
                    }
                });
            } else {
                let extra_boost = get_kf_boost_score_safe(
                    host,
                    kf_raw_err,
                    &mut zero_motion_accumulator,
                    &mut sr_accumulator,
                    true,
                );
                host.stats_op(StatsOp::ResetPos(start_mark));
                host.with_state(|_rc, p_rc, _gf, _tp| {
                    p_rc.kf_boost += extra_boost as i32;
                });
            }
        }

        let kf_bits_raw = host.with_state(|rc, p_rc, _gf, tp| {
            if zero_motion_accumulator > STATIC_KF_GROUP_FLOAT_THRESH && rc.frames_to_key > 8 {
                p_rc.kf_boost = p_rc.kf_boost.max(5400);
            } else {
                p_rc.kf_boost = p_rc.kf_boost.max(rc.frames_to_key * 3).max(600);
            }
            calculate_boost_bits(
                rc.frames_to_key.min(frames_to_key_clipped) - 1,
                p_rc.kf_boost,
                tp.kf_group_bits.min(kf_group_bits_clipped),
            )
        });
        let kf_bits = adjust_boost_bits_for_target_level_safe(host, kf_bits_raw, kf_group_bits, 0);
        host.with_state(|rc, _p_rc, gf_group, tp| {
            tp.kf_group_bits -= kf_bits as i64;
            gf_group.bit_allocation[0] = kf_bits;
            gf_group.update_type[0] = KF_UPDATE as FRAME_UPDATE_TYPE;
            tp.kf_group_error_left = if cfg.lap_enabled != 0 {
                (rc.frames_to_key - 1) as f64
            } else {
                kf_group_err - kf_mod_err
            };
            tp.modified_error_left -= kf_group_err;
        });
    }

    fn set_twopass_params_based_on_fp_stats_safe(
        host: &mut impl Pass2Host,
        this_frame: Option<FIRSTPASS_STATS>,
    ) {
        let Some(tf) = this_frame else {
            return;
        };
        let mb_av_energy = tf.intra_error.ln_1p();
        let haar_energy = if !stats_bool(host, StatsOp::IsWaveletEnergyInvalid) {
            Some(tf.frame_avg_wavelet_energy.ln_1p())
        } else {
            None
        };
        let fr_content_type = if tf.intra_skip_pct >= FC_ANIMATION_THRESH {
            FC_GRAPHICS_ANIMATION as FRAME_CONTENT_TYPE
        } else {
            FC_NORMAL as FRAME_CONTENT_TYPE
        };
        host.stats_op(StatsOp::WriteTwopassFrameParams {
            mb_av_energy,
            haar_energy,
            fr_content_type,
        });
    }

    fn process_first_pass_stats_safe(host: &mut impl Pass2Host, this_frame: &mut FIRSTPASS_STATS) {
        let cfg = host.read_cfg();
        let gf_frame_index = host.with_state(|_rc, _p_rc, _gf, tp| tp.gf_frame_index);
        if cfg.rc_cfg.mode != AOM_Q && cfg.frame_number == 0 && gf_frame_index == 0 {
            if let (Some(total_stats), Some(mut left)) = (
                stats_stat(host, StatsOp::TotalStats),
                stats_stat(host, StatsOp::TotalLeftStats),
            ) {
                if cfg.lap_enabled != 0 {
                    host.stats_op(StatsOp::CopyTotalToLeft);
                    left = total_stats;
                }
                let frames_left = (total_stats.count - cfg.frame_number as f64) as i32;
                let section_target_bandwidth = host.with_state(|rc, _p_rc, _gf, tp| {
                    if cfg.lap_enabled != 0 {
                        rc.avg_frame_bandwidth
                    } else {
                        (tp.bits_left / frames_left as i64).min(i32::MAX as i64) as i32
                    }
                });
                let section_length = left.count;
                let section_error = left.coded_error / section_length;
                let section_intra_skip = left.intra_skip_pct / section_length;
                let section_inactive_zone =
                    left.inactive_zone_rows * 2.0 / (cfg.mb_rows as f64 * section_length);
                let tmp_q = get_twopass_worst_quality_safe(
                    host,
                    section_error,
                    section_intra_skip + section_inactive_zone,
                    section_target_bandwidth,
                );
                let avg_q = av1_convert_qindex_to_q(tmp_q, cfg.bit_depth);
                host.with_state(|rc, p_rc, _gf, _tp| {
                    rc.active_worst_quality = tmp_q;
                    rc.ni_av_qi = tmp_q;
                    p_rc.last_q[INTER_FRAME as usize] = tmp_q;
                    p_rc.avg_q = avg_q;
                    p_rc.avg_frame_qindex[INTER_FRAME as usize] = tmp_q;
                    p_rc.last_q[KEY_FRAME as usize] = (tmp_q + cfg.rc_cfg.best_allowed_q) / 2;
                    p_rc.avg_frame_qindex[KEY_FRAME as usize] = p_rc.last_q[KEY_FRAME as usize];
                });
            }
        }

        if let Some(stat) = stats_input(host, false) {
            *this_frame = stat;
        }
        set_twopass_params_based_on_fp_stats_safe(host, Some(*this_frame));
    }

    pub(super) fn setup_target_rate_safe(host: &mut impl Pass2Host) {
        let cfg = host.read_cfg();
        let target_rate = host.with_state(|_rc, _p_rc, gf_group, tp| {
            gf_group.bit_allocation[tp.gf_frame_index as usize]
        });
        if cfg.has_no_stats_stage {
            host.call_ext(ExtCall::RcSetFrameTarget {
                target: target_rate,
                width: cfg.width,
                height: cfg.height,
            });
        }
        host.with_state(|rc, _p_rc, _gf, _tp| {
            rc.base_frame_target = target_rate;
        });
    }

    fn get_one_pass_rt_lag_params_safe(
        host: &mut impl Pass2Host,
        mut frame_flags: u32,
        frame_params: &mut EncodeFrameParams,
    ) {
        let cfg = host.read_cfg();
        let frames_to_next_forced_key = ext_i32(host, ExtCall::DetectAppForcedKey);
        if frames_to_next_forced_key == 0 {
            host.with_state(|rc, _p_rc, _gf, _tp| {
                rc.frames_to_key = 0;
            });
            frame_flags &= FRAMEFLAGS_KEY;
        } else if frames_to_next_forced_key > 0 {
            host.with_state(|rc, _p_rc, _gf, _tp| {
                if frames_to_next_forced_key < rc.frames_to_key {
                    rc.frames_to_key = frames_to_next_forced_key;
                }
            });
        }

        let (need_setup_rate, frames_to_key) = host.with_state(|rc, _p_rc, gf_group, tp| {
            frame_params.frame_type = gf_group.frame_type[tp.gf_frame_index as usize];
            (
                (tp.gf_frame_index as i32) < gf_group.size && (frame_flags & FRAMEFLAGS_KEY) == 0,
                rc.frames_to_key,
            )
        });
        if need_setup_rate {
            setup_target_rate_safe(host);
        }

        if frames_to_key <= 0 {
            c_assert!(
                frames_to_key == 0,
                c"rc->frames_to_key == 0",
                c"upstream/aom/av1/encoder/pass2_strategy.c",
                3926,
                c"get_one_pass_rt_lag_params"
            );
            frame_params.frame_type = KEY_FRAME as FRAME_TYPE;
            host.call_ext(ExtCall::ZeroGfGroup);
            host.with_state(|rc, p_rc, _gf, tp| {
                rc.frames_since_key = 0;
                p_rc.use_arf_in_this_kf_group =
                    is_altref_enabled(cfg.gf_cfg.lag_in_frames, cfg.gf_cfg.enable_auto_arf);
                tp.gf_frame_index = 0;
                rc.frames_till_gf_update_due = 0;
            });
            let num_frames_to_app_forced_key = ext_i32(host, ExtCall::DetectAppForcedKey);
            host.with_state(|rc, p_rc, _gf, _tp| {
                p_rc.this_key_frame_forced =
                    i32::from(cfg.frame_number != 0 && rc.frames_to_key == 0);
                rc.frames_to_key = if num_frames_to_app_forced_key != -1 {
                    num_frames_to_app_forced_key
                } else {
                    cfg.kf_cfg.key_freq_max.max(1)
                };
            });
            correct_frames_to_key_safe(host);
            host.with_state(|_rc, p_rc, gf_group, _tp| {
                p_rc.kf_boost = DEFAULT_KF_BOOST;
                gf_group.update_type[0] = KF_UPDATE as FRAME_UPDATE_TYPE;
            });
        }

        let at_gf_end =
            host.with_state(|_rc, _p_rc, gf_group, tp| tp.gf_frame_index as i32 == gf_group.size);
        if at_gf_end {
            let mut max_gop_length = if cfg.gf_cfg.lag_in_frames >= 32 {
                32.min(cfg.gf_cfg.lag_in_frames - cfg.arnr_max_frames / 2)
            } else {
                MAX_GF_LENGTH_LAP
            };
            max_gop_length = host.with_state(|rc, _p_rc, _gf, _tp| {
                rc.frame_source_sad_lag[0] = 0;
                rc.avg_source_sad = 0;
                max_gop_length.min(rc.frames_to_key)
            });
            let mut num_frames = 1i32;
            let mut scene_change_gop_frame_index = 0i32;
            for i in 1..max_gop_length {
                let ran = match host.call_ext(ExtCall::SceneDetectLagPair(i)) {
                    ExtCallOut::Bool(b) => b,
                    _ => unreachable!(),
                };
                if ran {
                    let broke = host.with_state(|rc, _p_rc, _gf, _tp| {
                        rc.high_source_sad_lag[i as usize] = rc.high_source_sad;
                        rc.frame_source_sad_lag[i as usize] = rc.frame_source_sad;
                        if rc.high_source_sad_lag[i as usize] == 1 && i > 1 {
                            true
                        } else {
                            rc.frame_source_sad_lag[0] = rc.frame_source_sad_lag[0]
                                .wrapping_add(rc.frame_source_sad_lag[i as usize]);
                            false
                        }
                    });
                    if broke {
                        scene_change_gop_frame_index = i;
                        break;
                    }
                    num_frames += 1;
                }
            }
            if scene_change_gop_frame_index > 0 {
                max_gop_length = max_gop_length.min(scene_change_gop_frame_index);
            }
            host.with_state(|rc, _p_rc, _gf, _tp| {
                rc.frame_source_sad_lag[0] =
                    rc.frame_source_sad_lag[0].wrapping_div(num_frames as u64);
            });
            calculate_gf_length_safe(host, max_gop_length, MAX_NUM_GF_INTERVALS);
            define_gf_group_safe(host, frame_params, 0);
            host.with_state(|rc, p_rc, gf_group, tp| {
                rc.frames_till_gf_update_due = p_rc.baseline_gf_interval;
                frame_params.frame_type = gf_group.frame_type[tp.gf_frame_index as usize];
            });
            setup_target_rate_safe(host);
            host.with_state(|rc, _p_rc, _gf, _tp| {
                rc.high_source_sad = 0;
                rc.frame_source_sad = u64::MAX;
                rc.avg_source_sad = 0;
            });
        }
    }

    pub(super) fn get_second_pass_params_safe(
        host: &mut impl Pass2Host,
        frame_params: &mut EncodeFrameParams,
        mut frame_flags: u32,
    ) {
        let cfg = host.read_cfg();
        if cfg.is_one_pass_rt_lag_params {
            get_one_pass_rt_lag_params_safe(host, frame_flags, frame_params);
            return;
        }

        if cfg.use_ducky_encode != 0 && cfg.ducky_gop_mode == DUCKY_ENCODE_GOP_MODE_RCL {
            let gf_idx = host.with_state(|_rc, _p_rc, gf_group, tp| {
                let idx = tp.gf_frame_index as usize;
                frame_params.frame_type = gf_group.frame_type[idx];
                let ut = u32::from(gf_group.update_type[idx]);
                frame_params.show_frame = i32::from(!(ut == ARF_UPDATE || ut == INTNL_ARF_UPDATE));
                tp.gf_frame_index
            });
            if gf_idx == 0 {
                host.call_ext(ExtCall::TfInfoReset);
                host.call_ext(ExtCall::TfInfoFiltering);
            }
            return;
        }

        let start_mark = stats_save_pos(host);
        let mut update_total_stats = false;
        let stats_in_is_null = stats_bool(host, StatsOp::StatsInIsNull);
        if cfg.is_stat_consumption_stage && stats_in_is_null {
            return;
        }

        let frames_to_next_forced_key = ext_i32(host, ExtCall::DetectAppForcedKey);
        if frames_to_next_forced_key == 0 {
            host.with_state(|rc, _p_rc, _gf, _tp| {
                rc.frames_to_key = 0;
            });
            frame_flags &= FRAMEFLAGS_KEY;
        } else if frames_to_next_forced_key > 0 {
            host.with_state(|rc, _p_rc, _gf, _tp| {
                if frames_to_next_forced_key < rc.frames_to_key {
                    rc.frames_to_key = frames_to_next_forced_key;
                }
            });
        }

        c_assert!(
            !stats_bool(host, StatsOp::StatsInIsNull),
            c"cpi->twopass_frame.stats_in != NULL",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            4063,
            c"av1_get_second_pass_params"
        );
        let (update_type, gf_idx, gf_size, arf_src_offset) =
            host.with_state(|_rc, _p_rc, gf_group, tp| {
                let idx = tp.gf_frame_index as usize;
                frame_params.frame_type = gf_group.frame_type[idx];
                (
                    gf_group.update_type[idx],
                    tp.gf_frame_index as i32,
                    gf_group.size,
                    gf_group.arf_src_offset[idx] as i32,
                )
            });

        if gf_idx < gf_size && (frame_flags & FRAMEFLAGS_KEY) == 0 {
            c_assert!(
                gf_idx < gf_size,
                c"cpi->gf_frame_index < gf_group->size",
                c"upstream/aom/av1/encoder/pass2_strategy.c",
                4068,
                c"av1_get_second_pass_params"
            );
            setup_target_rate_safe(host);
            if u32::from(update_type) == ARF_UPDATE || u32::from(update_type) == INTNL_ARF_UPDATE {
                let this_frame_opt = stats_read_offset(host, arf_src_offset);
                set_twopass_params_based_on_fp_stats_safe(host, this_frame_opt);
                return;
            }
        }

        if cfg.rc_cfg.mode == AOM_Q {
            host.with_state(|rc, _p_rc, _gf, _tp| {
                rc.active_worst_quality = cfg.rc_cfg.cq_level;
            });
        }

        let check_lap_scenecut = host.with_state(|_rc, p_rc, gf_group, tp| {
            tp.gf_frame_index as i32 == gf_group.size
                && cfg.lap_enabled != 0
                && p_rc.enable_scenecut_detection != 0
        });
        if check_lap_scenecut {
            let frames_to_key = define_kf_interval_safe(host, MAX_GF_LENGTH_LAP + 1, 0);
            if frames_to_key != -1 {
                host.with_state(|rc, _p_rc, _gf, _tp| {
                    rc.frames_to_key = rc.frames_to_key.min(frames_to_key);
                });
            }
        }

        let mut this_frame = ZERO_FP_STATS;
        if cfg.is_stat_consumption_stage {
            let should_process = host.with_state(|rc, _p_rc, gf_group, tp| {
                (tp.gf_frame_index as i32) < gf_group.size || rc.frames_to_key == 0
            });
            if should_process {
                process_first_pass_stats_safe(host, &mut this_frame);
                update_total_stats = true;
            }
        } else {
            host.with_state(|rc, _p_rc, _gf, _tp| {
                rc.active_worst_quality = cfg.rc_cfg.cq_level;
            });
        }
        let this_frame_copy = this_frame;

        let frames_to_key = host.with_state(|rc, _p_rc, _gf, _tp| rc.frames_to_key);
        if frames_to_key <= 0 {
            c_assert!(
                frames_to_key == 0,
                c"rc->frames_to_key == 0",
                c"upstream/aom/av1/encoder/pass2_strategy.c",
                4113,
                c"av1_get_second_pass_params"
            );
            frame_params.frame_type = KEY_FRAME as FRAME_TYPE;
            find_next_key_frame_safe(host, &this_frame);
            this_frame = this_frame_copy;
            host.with_state(|_rc, _p_rc, _gf, tp| {
                tp.prev_gop_arf_disp_order = -1;
            });
        }

        let at_gf_end = host.with_state(|rc, _p_rc, gf_group, tp| {
            if rc.frames_to_fwd_kf <= 0 {
                rc.frames_to_fwd_kf = cfg.kf_cfg.fwd_kf_dist;
            }
            tp.gf_frame_index as i32 == gf_group.size
        });

        if at_gf_end {
            host.call_ext(ExtCall::TfInfoReset);
            let (mut max_gop_length, need_regions_update, frames_since_key, frames_to_key) = host
                .with_state(|rc, p_rc, _gf, _tp| {
                    let mut max_len = if cfg.gf_cfg.lag_in_frames >= 32 {
                        32.min(cfg.gf_cfg.lag_in_frames - cfg.arnr_max_frames / 2)
                    } else {
                        MAX_GF_LENGTH_LAP
                    };
                    if cfg.kf_cfg.fwd_kf_dist > 0 {
                        max_len = max_len.min(rc.frames_to_fwd_kf + 1);
                    }
                    if cfg.gf_cfg.lag_in_frames == 0 {
                        max_len = rc.max_gf_interval;
                    }
                    max_len = max_len.min(rc.frames_to_key);
                    let need_upd = rc.frames_since_key == 0
                        || rc.frames_since_key == 1
                        || (p_rc.frames_till_regions_update - rc.frames_since_key
                            < rc.frames_to_key
                            && p_rc.frames_till_regions_update - rc.frames_since_key < max_len + 1);
                    (max_len, need_upd, rc.frames_since_key, rc.frames_to_key)
                });

            if need_regions_update {
                let mut rest_frames = frames_to_key.min(150);
                let mut available_frames = stats_i32(host, StatsOp::AvailableFramesFromCur);
                if cfg.lap_enabled == 0 {
                    available_frames += i32::from(frames_since_key == 0);
                }
                rest_frames = rest_frames.min(available_frames);
                host.with_state(|_rc, p_rc, _gf, _tp| {
                    p_rc.frames_till_regions_update = rest_frames;
                });
                let origin = if cfg.lap_enabled != 0 {
                    preprocess_stats_range_safe(host);
                    StatsSliceOrigin::CurOffset(0)
                } else {
                    StatsSliceOrigin::CurOffset(-(i32::from(frames_since_key == 0) as isize))
                };
                let mut regions_buf = host.with_state(|_rc, p_rc, _gf, _tp| p_rc.regions);
                let res = host.with_stats_slice(origin, |stats_slice, _| {
                    identify_regions_safe(host, stats_slice, rest_frames, 0, &mut regions_buf)
                });
                match res {
                    Ok(Some(num_regions)) => {
                        host.with_state(|_rc, p_rc, _gf, _tp| {
                            p_rc.regions = regions_buf;
                            p_rc.num_regions = num_regions;
                        });
                    }
                    Ok(None) => {}
                    Err(()) => {
                        host.call_ext(ExtCall::InternalMemError(
                            c"Error allocating buffers in identify_regions",
                        ));
                    }
                }
            }

            let (regions_copy, num_regions, regions_offset) =
                host.with_state(|rc, p_rc, _gf, tp| {
                    let regions_slice = if p_rc.num_regions > 0 {
                        &p_rc.regions[..p_rc.num_regions as usize]
                    } else {
                        &[]
                    };
                    let cur_region_idx = find_regions_index(
                        regions_slice,
                        rc.frames_since_key - p_rc.regions_offset,
                    );
                    if (cur_region_idx >= 0
                        && regions_slice[cur_region_idx as usize].type_0 == SCENECUT_REGION)
                        || rc.frames_since_key == 0
                    {
                        tp.arf_gf_boost_lst = 0;
                    }
                    (p_rc.regions, p_rc.num_regions, p_rc.regions_offset)
                });
            let regions_slice = if num_regions > 0 {
                &regions_copy[..num_regions as usize]
            } else {
                &[]
            };

            calculate_gf_length_safe(host, max_gop_length, MAX_NUM_GF_INTERVALS);

            if max_gop_length > 16
                && cfg.enable_tpl_model
                && cfg.gf_cfg.lag_in_frames >= 32
                && cfg.gop_length_decision_method != 3
            {
                let (ori_gf_int, f_since_key, f_to_key, min_gf_interval) =
                    host.with_state(|rc, p_rc, _gf, _tp| {
                        (
                            p_rc.gf_intervals[p_rc.cur_gf_index as usize],
                            rc.frames_since_key,
                            rc.frames_to_key,
                            rc.min_gf_interval,
                        )
                    });
                let this_idx = f_since_key + ori_gf_int - regions_offset - 1;
                let this_region = find_regions_index(regions_slice, this_idx);
                let next_region = find_regions_index(regions_slice, this_idx + 1);
                let is_last_scenecut = ori_gf_int >= f_to_key
                    || (this_region != -1
                        && regions_slice[this_region as usize].type_0 == SCENECUT_REGION)
                    || (next_region != -1
                        && regions_slice[next_region as usize].type_0 == SCENECUT_REGION);
                if ori_gf_int > 16 && min_gf_interval <= 16 {
                    define_gf_group_safe(host, frame_params, 0);
                    host.call_ext(ExtCall::TfInfoFiltering);
                    this_frame = this_frame_copy;
                    if is_shorter_gf_interval_better_safe(host, frame_params) {
                        max_gop_length = 16;
                        calculate_gf_length_safe(host, max_gop_length, 1);
                        if is_last_scenecut {
                            host.with_state(|_rc, p_rc, _gf, _tp| {
                                let ci = p_rc.cur_gf_index as usize;
                                if ori_gf_int - p_rc.gf_intervals[ci] < 4 {
                                    p_rc.gf_intervals[ci] = ori_gf_int;
                                }
                            });
                        }
                    }
                }
            }

            define_gf_group_safe(host, frame_params, 0);
            let need_proc = host.with_state(|rc, _p_rc, gf_group, tp| {
                u32::from(gf_group.update_type[tp.gf_frame_index as usize]) != ARF_UPDATE
                    && rc.frames_since_key > 0
            });
            if need_proc {
                process_first_pass_stats_safe(host, &mut this_frame);
            }
            define_gf_group_safe(host, frame_params, 1);
            host.call_ext(ExtCall::TfInfoFiltering);
            let gf_idx_after = host.with_state(|rc, p_rc, _gf, tp| {
                rc.frames_till_gf_update_due = p_rc.baseline_gf_interval;
                tp.gf_frame_index
            });
            c_assert!(
                gf_idx_after == 0,
                c"cpi->gf_frame_index == 0",
                c"upstream/aom/av1/encoder/pass2_strategy.c",
                4300,
                c"av1_get_second_pass_params"
            );
        }

        let (gf_idx_final, gf_size_final, ut_final, arf_offset_final, ft_final) =
            host.with_state(|_rc, _p_rc, gf_group, tp| {
                let idx = tp.gf_frame_index as usize;
                (
                    tp.gf_frame_index as i32,
                    gf_group.size,
                    u32::from(gf_group.update_type[idx]),
                    gf_group.arf_src_offset[idx] as i32,
                    gf_group.frame_type[idx],
                )
            });
        c_assert!(
            gf_idx_final < gf_size_final,
            c"cpi->gf_frame_index < gf_group->size",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            4315,
            c"av1_get_second_pass_params"
        );
        if ut_final == ARF_UPDATE || ut_final == INTNL_ARF_UPDATE {
            host.stats_op(StatsOp::ResetPos(start_mark));
            let this_frame_opt = stats_read_offset(host, arf_offset_final);
            set_twopass_params_based_on_fp_stats_safe(host, this_frame_opt);
        } else {
            host.stats_op(StatsOp::SetThisFrameFromMark(
                update_total_stats.then_some(start_mark),
            ));
        }
        frame_params.frame_type = ft_final;
        setup_target_rate_safe(host);
    }

    pub(super) fn init_second_pass_safe(host: &mut impl Pass2Host) {
        if stats_bool(host, StatsOp::StatsInEndIsNull) {
            return;
        }
        let cfg = host.read_cfg();
        preprocess_stats_range_safe(host);
        let Some(stats) = stats_stat(host, StatsOp::InitSecondPassSummary) else {
            return;
        };
        let frame_rate = 10_000_000.0 * stats.count / stats.duration;
        host.call_ext(ExtCall::NewFramerate(frame_rate));
        let denom = if stats.count < 0.0 {
            stats.count - 0.000001
        } else {
            stats.count + 0.000001
        };
        let avg_error = stats.coded_error / denom;
        let mod_err_min = avg_error * cfg.rc_cfg.vbrmin_section as f64 / 100.0;
        let mod_err_max = avg_error * cfg.rc_cfg.vbrmax_section as f64 / 100.0;
        let modified_error_total =
            host.with_stats_slice(StatsSliceOrigin::CurOffset(0), |rem_slice, _| {
                let mut total = 0.0;
                for s in rem_slice {
                    total += calculate_modified_err_new(
                        cfg.frame_info.mb_rows,
                        Some(&stats),
                        s,
                        cfg.rc_cfg.vbrbias,
                        mod_err_min,
                        mod_err_max,
                    );
                }
                total
            });
        host.with_state(|_rc, p_rc, _gf, tp| {
            tp.bits_left =
                (stats.duration * cfg.rc_cfg.target_bandwidth as f64 / 10_000_000.0) as i64;
            tp.sr_update_lag = 1;
            tp.modified_error_min = mod_err_min;
            tp.modified_error_max = mod_err_max;
            tp.modified_error_left = modified_error_total;
            p_rc.vbr_bits_off_target = 0;
            p_rc.vbr_bits_off_target_fast = 0;
            p_rc.rate_error_estimate = 0;
            tp.kf_zeromotion_pct = 100;
            tp.last_kfgroup_zeromotion_pct = 100;
            tp.bpm_factor = 1.0;
            tp.rolling_arf_group_target_bits = 1;
            tp.rolling_arf_group_actual_bits = 1;
        });
    }

    pub(super) fn init_single_pass_lap_safe(host: &mut impl Pass2Host) {
        host.with_state(|_rc, p_rc, _gf, tp| {
            tp.sr_update_lag = 1;
            tp.bits_left = 0;
            tp.modified_error_min = 0.0;
            tp.modified_error_max = 0.0;
            tp.modified_error_left = 0.0;
            p_rc.vbr_bits_off_target = 0;
            p_rc.vbr_bits_off_target_fast = 0;
            p_rc.rate_error_estimate = 0;
            tp.kf_zeromotion_pct = 100;
            tp.last_kfgroup_zeromotion_pct = 100;
            tp.bpm_factor = 1.0;
            tp.rolling_arf_group_target_bits = 1;
            tp.rolling_arf_group_actual_bits = 1;
        });
    }

    pub(super) fn build_cpi_cfg(
        cpi: &AV1_COMP,
        seq: &SequenceHeader,
        lap_enabled: i32,
        frames_left: i32,
        flags: [bool; 6],
    ) -> CpiCfg {
        let cm = &cpi.common;
        let oxcf = &cpi.oxcf;
        let num_mbs = if u32::from(oxcf.resize_cfg.resize_mode) != RESIZE_NONE {
            cpi.initial_mbs
        } else {
            cm.mi_params.MBs
        };
        CpiCfg {
            width: cm.width,
            height: cm.height,
            mb_rows: cm.mi_params.mb_rows,
            num_mbs,
            frame_number: cm.current_frame.frame_number,
            show_frame: cm.show_frame,
            base_qindex: cm.quant_params.base_qindex,
            frame_type: cm.current_frame.frame_type,
            bit_depth: seq.bit_depth,
            frame_info: cpi.frame_info,
            mode: u32::from(oxcf.mode),
            pass: oxcf.pass,
            rc_cfg: oxcf.rc_cfg,
            gf_cfg: oxcf.gf_cfg,
            kf_cfg: oxcf.kf_cfg,
            arnr_max_frames: oxcf.algo_cfg.arnr_max_frames,
            enable_tpl_model: oxcf.algo_cfg.enable_tpl_model,
            gop_length_decision_method: cpi.sf.tpl_sf.gop_length_decision_method,
            lap_enabled,
            frames_left,
            framerate: cpi.framerate,
            new_framerate: cpi.new_framerate,
            use_ducky_encode: cpi.use_ducky_encode,
            ducky_gop_mode: u32::from(cpi.ducky_encode_info.frame_info.gop_mode),
            do_update_vbr_bits_off_target_fast: cpi.do_update_vbr_bits_off_target_fast != 0,
            has_no_stats_stage: flags[0],
            is_stat_consumption_stage: flags[1],
            is_stat_consumption_stage_twopass: flags[2],
            is_one_pass_rt_lag_params: flags[3],
            is_lossless: flags[4],
            is_kf_gf_arf: flags[5],
        }
    }

    pub(super) fn build_level_ctx(
        cm: &AV1_COMMON,
        seq: &SequenceHeader,
        level_params: &AV1LevelParams,
    ) -> LevelCtx {
        LevelCtx {
            operating_points_cnt_minus_1: seq.operating_points_cnt_minus_1,
            operating_point_idc: seq.operating_point_idc,
            target_seq_level_idx: level_params.target_seq_level_idx,
            tier0: seq.tier[0] as i32,
            profile: seq.profile,
            temporal_layer_id: cm.temporal_layer_id,
            spatial_layer_id: cm.spatial_layer_id,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn calc_arf_boost_shim(
        stats: &[FIRSTPASS_STATS],
        cur_idx: isize,
        p_rc: &PRIMARY_RATE_CONTROL,
        frame_info: &FRAME_INFO,
        args: (i32, i32, i32, i32, bool),
        mut num_fpstats_used: Option<&mut i32>,
        has_required: bool,
        num_fpstats_required: Option<&mut i32>,
    ) -> i32 {
        if let Some(u) = num_fpstats_used.as_deref_mut() {
            *u = 0;
        }
        let (offset, f_frames, b_frames, project_gfu_boost, scale_max_boost) = args;
        let (arf_boost, used, req) = calc_arf_boost_entry(
            stats,
            cur_idx,
            p_rc,
            frame_info,
            offset,
            f_frames,
            b_frames,
            num_fpstats_used.is_some(),
            has_required,
            project_gfu_boost,
            scale_max_boost,
        );
        if let Some(u) = num_fpstats_used {
            *u = used;
        }
        if let Some(r) = num_fpstats_required {
            *r = req;
        }
        arf_boost
    }

    pub(super) fn gop_bit_allocation_shim(
        cpi: &AV1_COMP,
        seq: &SequenceHeader,
        lp: &AV1LevelParams,
        rc: &RATE_CONTROL,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        gf: &mut GF_GROUP,
        args: (i32, i32, i64),
    ) {
        gop_bit_allocation_entry(
            &cpi.common,
            seq,
            lp,
            cpi.framerate,
            rc,
            p_rc,
            gf,
            args.0,
            args.1,
            args.2,
        );
    }

    pub(super) fn calc_arf_boost_entry(
        stats: &[FIRSTPASS_STATS],
        cur_idx: isize,
        p_rc: &PRIMARY_RATE_CONTROL,
        frame_info: &FRAME_INFO,
        offset: i32,
        f_frames: i32,
        b_frames: i32,
        has_used: bool,
        has_required: bool,
        project_gfu_boost: i32,
        scale_max_boost: bool,
    ) -> (i32, i32, i32) {
        if project_gfu_boost != 0 {
            c_assert!(
                has_required,
                c"num_fpstats_required != NULL",
                c"upstream/aom/av1/encoder/pass2_strategy.c",
                816,
                c"av1_calc_arf_boost"
            );
            c_assert!(
                has_used,
                c"num_fpstats_used != NULL",
                c"upstream/aom/av1/encoder/pass2_strategy.c",
                817,
                c"av1_calc_arf_boost"
            );
        }
        let lq = av1_convert_qindex_to_q(
            p_rc.avg_frame_qindex[INTER_FRAME as usize],
            frame_info.bit_depth,
        );
        calc_arf_boost_core(
            stats,
            cur_idx,
            lq,
            frame_info.frame_width,
            frame_info.frame_height,
            frame_info.mb_rows,
            p_rc.baseline_gf_interval,
            offset,
            f_frames,
            b_frames,
            project_gfu_boost != 0,
            scale_max_boost,
            |min_f, max_f, frames| av1_get_gfu_boost_projection_factor(min_f, max_f, frames),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn gop_bit_allocation_entry(
        cm: &AV1_COMMON,
        seq: &SequenceHeader,
        level_params: &AV1LevelParams,
        framerate: f64,
        rc: &RATE_CONTROL,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        gf_group: &mut GF_GROUP,
        is_key_frame: i32,
        use_arf: i32,
        gf_group_bits: i64,
    ) {
        let lvl = build_level_ctx(cm, seq, level_params);
        gop_bit_allocation_safe(
            &lvl,
            framerate,
            rc,
            p_rc,
            gf_group,
            is_key_frame != 0,
            use_arf != 0,
            gf_group_bits,
        );
    }

    pub(super) fn twopass_postencode_update_safe(host: &mut impl Pass2Host) {
        let cfg = host.read_cfg();
        let consume_check = host.with_state(|rc, _p_rc, gf_group, tp| {
            let active = cfg.is_stat_consumption_stage
                && !(cfg.use_ducky_encode != 0 && cfg.ducky_gop_mode == DUCKY_ENCODE_GOP_MODE_RCL)
                && ((tp.gf_frame_index as i32) < gf_group.size || rc.frames_to_key == 0);
            let ut = u32::from(gf_group.update_type[tp.gf_frame_index as usize]);
            (active, ut)
        });
        if consume_check.0 {
            let update_type = consume_check.1;
            if update_type != ARF_UPDATE && update_type != INTNL_ARF_UPDATE {
                c_assert!(
                    stats_bool(host, StatsOp::StatsInGtStart),
                    c"cpi->twopass_frame.stats_in > twopass->stats_buf_ctx->stats_in_start",
                    c"upstream/aom/av1/encoder/pass2_strategy.c",
                    4464,
                    c"av1_twopass_postencode_update"
                );
                host.stats_op(StatsOp::StepBackOne);
                let _ = stats_input(host, cfg.lap_enabled != 0);
            } else if cfg.lap_enabled != 0 {
                host.stats_op(StatsOp::SetToStart);
            }
        }

        let frame_parallel_level = host.with_state(|rc, p_rc, gf_group, tp| {
            let idx = tp.gf_frame_index as usize;
            let pyramid_level = gf_group.layer_depth[idx];
            postencode_rc_update(
                &cfg.rc_cfg,
                rc,
                p_rc,
                &mut tp.bits_left,
                &mut tp.rolling_arf_group_target_bits,
                &mut tp.rolling_arf_group_actual_bits,
                &mut tp.kf_group_bits,
                tp.kf_zeromotion_pct,
                &mut tp.last_kfgroup_zeromotion_pct,
                &mut tp.extend_minq,
                &mut tp.extend_maxq,
                cfg.do_update_vbr_bits_off_target_fast,
                pyramid_level,
                cfg.base_qindex,
                cfg.frame_type,
                cfg.is_kf_gf_arf,
            );
            let fpl = gf_group.frame_parallel_level[idx];
            if cfg.show_frame != 0 && fpl > 0 {
                tp.framerate = cfg.new_framerate;
            }
            fpl
        });

        if frame_parallel_level > 0 {
            host.call_ext(ExtCall::UpdateFrameProbs {
                frame_parallel_level,
            });
        }
    }
}

// =============================================================================
// Narrow unsafe FFI shims and libaom encoder boundary host
// =============================================================================

mod raw_host {
    use ::core::marker::PhantomData;
    use ::core::mem;
    use ::core::ptr;
    use ::core::slice;

    use super::*;

    struct AomCallocBuf<T> {
        ptr: *mut T,
        len: usize,
    }

    impl<T> AomCallocBuf<T> {
        fn new(len: usize) -> Option<Self> {
            if len == 0 {
                return Some(Self {
                    ptr: ptr::null_mut(),
                    len: 0,
                });
            }
            let ptr = aom_calloc(len, mem::size_of::<T>()).cast::<T>();
            (!ptr.is_null()).then_some(Self { ptr, len })
        }

        fn as_mut_slice(&mut self) -> &mut [T] {
            if self.len == 0 {
                &mut []
            } else {
                // SAFETY: `self.ptr` is non-null and owns `self.len` zero-initialized `T` elements.
                unsafe { slice::from_raw_parts_mut(self.ptr, self.len) }
            }
        }
    }

    impl<T> Drop for AomCallocBuf<T> {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                // SAFETY: `self.ptr` was allocated by `aom_calloc` and is exclusively owned here.
                unsafe { aom_free(self.ptr.cast()) };
                self.ptr = ptr::null_mut();
            }
        }
    }

    struct TwoPassScalarMut<'a> {
        gf_frame_index: &'a mut u8,
        arf_gf_boost_lst: &'a mut i32,
        internal_altref_allowed: &'a mut i32,
        skip_tpl_setup_stats: &'a mut i32,
        prev_gop_arf_disp_order: &'a mut i64,
        framerate: &'a mut f64,
        sr_update_lag: &'a mut i32,
        bits_left: &'a mut i64,
        modified_error_min: &'a mut f64,
        modified_error_max: &'a mut f64,
        modified_error_left: &'a mut f64,
        kf_group_bits: &'a mut i64,
        kf_group_error_left: &'a mut f64,
        section_intra_rating: &'a mut u32,
        kf_zeromotion_pct: &'a mut i32,
        last_kfgroup_zeromotion_pct: &'a mut i32,
        bpm_factor: &'a mut f64,
        rolling_arf_group_target_bits: &'a mut i32,
        rolling_arf_group_actual_bits: &'a mut i32,
        extend_minq: &'a mut i32,
        extend_maxq: &'a mut i32,
    }

    impl TwoPassScalarMut<'_> {
        fn read(&self) -> core::TwoPassScalars {
            core::TwoPassScalars {
                gf_frame_index: *self.gf_frame_index,
                arf_gf_boost_lst: *self.arf_gf_boost_lst,
                internal_altref_allowed: *self.internal_altref_allowed,
                skip_tpl_setup_stats: *self.skip_tpl_setup_stats,
                prev_gop_arf_disp_order: *self.prev_gop_arf_disp_order,
                framerate: *self.framerate,
                sr_update_lag: *self.sr_update_lag,
                bits_left: *self.bits_left,
                modified_error_min: *self.modified_error_min,
                modified_error_max: *self.modified_error_max,
                modified_error_left: *self.modified_error_left,
                kf_group_bits: *self.kf_group_bits,
                kf_group_error_left: *self.kf_group_error_left,
                section_intra_rating: *self.section_intra_rating,
                kf_zeromotion_pct: *self.kf_zeromotion_pct,
                last_kfgroup_zeromotion_pct: *self.last_kfgroup_zeromotion_pct,
                bpm_factor: *self.bpm_factor,
                rolling_arf_group_target_bits: *self.rolling_arf_group_target_bits,
                rolling_arf_group_actual_bits: *self.rolling_arf_group_actual_bits,
                extend_minq: *self.extend_minq,
                extend_maxq: *self.extend_maxq,
            }
        }

        fn write(&mut self, sc: &core::TwoPassScalars) {
            *self.gf_frame_index = sc.gf_frame_index;
            *self.arf_gf_boost_lst = sc.arf_gf_boost_lst;
            *self.internal_altref_allowed = sc.internal_altref_allowed;
            *self.skip_tpl_setup_stats = sc.skip_tpl_setup_stats;
            *self.prev_gop_arf_disp_order = sc.prev_gop_arf_disp_order;
            *self.framerate = sc.framerate;
            *self.sr_update_lag = sc.sr_update_lag;
            *self.bits_left = sc.bits_left;
            *self.modified_error_min = sc.modified_error_min;
            *self.modified_error_max = sc.modified_error_max;
            *self.modified_error_left = sc.modified_error_left;
            *self.kf_group_bits = sc.kf_group_bits;
            *self.kf_group_error_left = sc.kf_group_error_left;
            *self.section_intra_rating = sc.section_intra_rating;
            *self.kf_zeromotion_pct = sc.kf_zeromotion_pct;
            *self.last_kfgroup_zeromotion_pct = sc.last_kfgroup_zeromotion_pct;
            *self.bpm_factor = sc.bpm_factor;
            *self.rolling_arf_group_target_bits = sc.rolling_arf_group_target_bits;
            *self.rolling_arf_group_actual_bits = sc.rolling_arf_group_actual_bits;
            *self.extend_minq = sc.extend_minq;
            *self.extend_maxq = sc.extend_maxq;
        }
    }

    enum RawVoid<'a> {
        SetStatsIn(usize),
        SetStatsInStart,
        SetStatsInOffset(usize),
        StepBackOne,
        SetThisFrame(Option<usize>),
        WriteTwopassFrame(f64, Option<f64>, FRAME_CONTENT_TYPE),
        CopyTotalToLeft,
        ZeroGfGroup,
        GopSetupStructure(i32),
        RcSetFrameTarget(i32, i32, i32),
        TfInfoReset,
        TfInfoFiltering,
        TplPreloadRcEstimate(&'a EncodeFrameParams),
        NewFramerate(f64),
        AccumulateStats(&'a mut FIRSTPASS_STATS, &'a FIRSTPASS_STATS),
        InternalMemError(&'static ::core::ffi::CStr),
    }

    enum RawI32<'a> {
        FpFutureCount(i32),
        DetectAppForcedKey,
        LookaheadDepth,
        LookaheadPopSz,
        CalcTargetOnePass(bool, bool, FRAME_UPDATE_TYPE),
        TplSetupStats(i32, &'a EncodeFrameParams),
        IsWaveletEnergyInvalid,
        SceneDetectLagPair(i32),
    }

    enum RawStat {
        InputStatsNonLap,
        InputStatsLap(usize),
        TotalStats,
        TotalLeftStats,
        InitSecondPassSummary,
        FpPeek(i32),
        FpTotalStats,
    }

    /// Private boundary host for `mod core`.
    ///
    /// Safety invariant (established exclusively by `pub(super) unsafe fn new`):
    /// `cpi` and `(*cpi).ppi` are valid and exclusively accessible on the main
    /// thread for `'a`. `FIRSTPASS_INFO` and `TWO_PASS` are never reborrowed as
    /// whole references so `firstpass_info.stats_buf` retains valid provenance.
    pub(super) struct RawPass2Host<'a> {
        cpi: *mut AV1_COMP,
        saved_marks: [*const FIRSTPASS_STATS; 32],
        saved_len: usize,
        _marker: PhantomData<&'a mut ()>,
    }

    fn run_raw_void(h: &RawPass2Host<'_>, op: RawVoid<'_>) {
        use RawVoid::*;
        // SAFETY: `h.cpi` and `(*h.cpi).ppi` satisfy the `RawPass2Host` invariant, and callers
        // pre-validate indices, nullability, and capacities before calling.
        unsafe {
            let (c, p) = (h.cpi, (*h.cpi).ppi);
            let (f, ctx) = (&raw mut (*c).twopass_frame, (*p).twopass.stats_buf_ctx);
            match op {
                SetStatsIn(m) => (*f).stats_in = h.saved_marks[m],
                SetStatsInStart => {
                    (*f).stats_in = if ctx.is_null() {
                        ptr::null()
                    } else {
                        (*ctx).stats_in_start
                    }
                }
                SetStatsInOffset(o) => (*f).stats_in = (*ctx).stats_in_start.add(o),
                StepBackOne => (*f).stats_in = (*f).stats_in.offset(-1),
                SetThisFrame(m) => (*f).this_frame = m.map_or(ptr::null(), |i| h.saved_marks[i]),
                WriteTwopassFrame(e, haar, ft) => {
                    ((*f).mb_av_energy, (*f).fr_content_type) = (e, ft);
                    if let Some(v) = haar {
                        (*f).frame_avg_haar_energy = v;
                    }
                }
                CopyTotalToLeft => *(*ctx).total_left_stats = *(*ctx).total_stats,
                ZeroGfGroup => ptr::write_bytes(&raw mut (*p).gf_group, 0, 1),
                GopSetupStructure(v) => av1_gop_setup_structure(c, v),
                RcSetFrameTarget(t, w, ht) => av1_rc_set_frame_target(c, t, w, ht),
                TfInfoReset => av1_tf_info_reset(&raw mut (*p).tf_info),
                TfInfoFiltering => {
                    av1_tf_info_filtering(&raw mut (*p).tf_info, c, &raw mut (*p).gf_group)
                }
                TplPreloadRcEstimate(fp) => av1_tpl_preload_rc_estimate(c, fp),
                NewFramerate(fr) => av1_new_framerate(c, fr),
                AccumulateStats(a, b) => av1_accumulate_stats(a, b),
                InternalMemError(m) => {
                    aom_internal_error((*c).common.error, AOM_CODEC_MEM_ERROR, m.as_ptr())
                }
            }
        }
    }

    fn run_raw_i32(h: &RawPass2Host<'_>, op: RawI32<'_>) -> i32 {
        use RawI32::*;
        // SAFETY: `h.cpi` and `(*h.cpi).ppi` satisfy the `RawPass2Host` invariant, and callers
        // pre-validate lookahead/ctx nullability and bounds before calling.
        unsafe {
            let (c, p) = (h.cpi, (*h.cpi).ppi);
            let (la, st) = ((*p).lookahead, (*c).compressor_stage);
            match op {
                FpFutureCount(i) => {
                    av1_firstpass_info_future_count(&raw const (*p).twopass.firstpass_info, i)
                }
                DetectAppForcedKey => is_forced_keyframe_pending(la, (*la).max_sz, st),
                LookaheadDepth => av1_lookahead_depth(la, st),
                LookaheadPopSz => av1_lookahead_pop_sz(la, st),
                CalcTargetOnePass(true, true, _) => av1_calc_iframe_target_size_one_pass_cbr(c),
                CalcTargetOnePass(true, false, u) => av1_calc_pframe_target_size_one_pass_cbr(c, u),
                CalcTargetOnePass(false, true, _) => av1_calc_iframe_target_size_one_pass_vbr(c),
                CalcTargetOnePass(false, false, u) => {
                    av1_calc_pframe_target_size_one_pass_vbr(c, u)
                }
                TplSetupStats(g, fp) => av1_tpl_setup_stats(c, g, fp),
                IsWaveletEnergyInvalid => {
                    is_fp_wavelet_energy_invalid((*(*p).twopass.stats_buf_ctx).total_stats)
                }
                SceneDetectLagPair(i) => {
                    let (e, ep) = (
                        av1_lookahead_peek(la, i, st),
                        av1_lookahead_peek(la, i - 1, st),
                    );
                    if e.is_null() || ep.is_null() {
                        return 0;
                    }
                    let mut fi = EncodeFrameInput {
                        source: &raw mut (*e).img,
                        last_source: &raw mut (*ep).img,
                        ts_duration: 0,
                    };
                    av1_rc_scene_detection_onepass_rt(c, &raw mut fi);
                    1
                }
            }
        }
    }

    fn run_raw_stat(h: &RawPass2Host<'_>, op: RawStat) -> Option<FIRSTPASS_STATS> {
        use RawStat::*;
        // SAFETY: `h.cpi` and `(*h.cpi).ppi` satisfy the `RawPass2Host` invariant, and callers
        // pre-validate stats buffer pointers and `rem` bounds.
        unsafe {
            let (c, tp) = (h.cpi, &raw mut (*(*h.cpi).ppi).twopass);
            let ctx = (*tp).stats_buf_ctx;
            match op {
                InputStatsNonLap => {
                    let p = (*c).twopass_frame.stats_in;
                    (*c).twopass_frame.stats_in = p.add(1);
                    Some(*p)
                }
                InputStatsLap(rem) => {
                    let v = *(*c).twopass_frame.stats_in;
                    if rem > 0 {
                        ptr::copy((*tp).frame_stats_arr[1], (*tp).frame_stats_arr[0], rem);
                    }
                    (*ctx).stats_in_end = (*ctx).stats_in_end.offset(-1);
                    Some(v)
                }
                TotalStats => Some(*(*ctx).total_stats),
                TotalLeftStats => Some(*(*ctx).total_left_stats),
                InitSecondPassSummary => {
                    let s = *(*ctx).stats_in_end;
                    (*(*ctx).total_stats, *(*ctx).total_left_stats) = (s, s);
                    Some(s)
                }
                FpPeek(i) => av1_firstpass_info_peek(&raw const (*tp).firstpass_info, i)
                    .as_ref()
                    .copied(),
                FpTotalStats => Some((*tp).firstpass_info.total_stats),
            }
        }
    }

    impl<'a> RawPass2Host<'a> {
        // SAFETY: caller guarantees `cpi` and `(*cpi).ppi` are valid and exclusively
        // accessible on the main thread for the lifetime `'a`.
        pub(super) unsafe fn new(cpi: *mut AV1_COMP) -> Self {
            assert!(
                !cpi.is_null() && !(*cpi).ppi.is_null(),
                "RawPass2Host::new null cpi or ppi"
            );
            Self::from_validated(cpi)
        }

        fn from_validated(cpi: *mut AV1_COMP) -> Self {
            Self {
                cpi,
                saved_marks: [ptr::null(); 32],
                saved_len: 0,
                _marker: PhantomData,
            }
        }

        #[inline]
        fn mark_ptr(&self, mark: usize) -> *const FIRSTPASS_STATS {
            assert!(mark < self.saved_len, "saved stats mark out of bounds");
            self.saved_marks[mark]
        }

        fn stats_meta(
            &self,
        ) -> (
            *mut FIRSTPASS_STATS,
            *mut FIRSTPASS_STATS,
            *const FIRSTPASS_STATS,
            [bool; 6],
        ) {
            // SAFETY: `self.cpi` and `(*self.cpi).ppi` satisfy the `RawPass2Host` invariant.
            let (cur, lap0, lap1, has_la, has_err, cp) = unsafe {
                let (c, p) = (self.cpi, (*self.cpi).ppi);
                let tp = &raw const (*p).twopass;
                let ctx = (*tp).stats_buf_ctx;
                let cp = (!ctx.is_null()).then(|| {
                    (
                        (*ctx).stats_in_start,
                        (*ctx).stats_in_end,
                        (*ctx).total_stats,
                        (*ctx).total_left_stats,
                    )
                });
                (
                    (*c).twopass_frame.stats_in,
                    (*tp).frame_stats_arr[0],
                    (*tp).frame_stats_arr[1],
                    !(*p).lookahead.is_null(),
                    !(*c).common.error.is_null(),
                    cp,
                )
            };
            match cp {
                None => (
                    ptr::null_mut(),
                    ptr::null_mut(),
                    cur,
                    [false, false, false, false, has_la, has_err],
                ),
                Some((s, e, t, l)) => (
                    s,
                    e,
                    cur,
                    [
                        true,
                        !t.is_null(),
                        !l.is_null(),
                        !lap0.is_null() && !lap1.is_null(),
                        has_la,
                        has_err,
                    ],
                ),
            }
        }

        fn stats_len_and_cur(&self) -> (usize, Option<usize>) {
            let (start, end, cur, ..) = self.stats_meta();
            if start.is_null() || end.is_null() || end < start {
                return (0, None);
            }
            let len = (end.addr() - start.addr()) / mem::size_of::<FIRSTPASS_STATS>();
            let cur_off = (!cur.is_null() && cur >= start.cast_const() && cur <= end.cast_const())
                .then(|| (cur.addr() - start.addr()) / mem::size_of::<FIRSTPASS_STATS>());
            (len, cur_off)
        }

        fn ptr_to_idx(
            start: *const FIRSTPASS_STATS,
            end: *const FIRSTPASS_STATS,
            p: *const FIRSTPASS_STATS,
        ) -> Option<usize> {
            (!start.is_null() && !end.is_null() && !p.is_null() && p >= start && p <= end)
                .then(|| (p.addr() - start.addr()) / mem::size_of::<FIRSTPASS_STATS>())
        }

        fn all_stats(&self) -> &[FIRSTPASS_STATS] {
            let (start, end, ..) = self.stats_meta();
            if start.is_null() || end.is_null() || end <= start {
                &[]
            } else {
                let len = (end.addr() - start.addr()) / mem::size_of::<FIRSTPASS_STATS>();
                // SAFETY: `[start, end)` is an initialized `FIRSTPASS_STATS` buffer of `len` items.
                unsafe { slice::from_raw_parts(start, len) }
            }
        }

        fn raw_void(&self, op: RawVoid<'_>) {
            run_raw_void(self, op);
        }

        fn raw_i32(&self, op: RawI32<'_>) -> i32 {
            run_raw_i32(self, op)
        }

        fn raw_stat(&self, op: RawStat) -> Option<FIRSTPASS_STATS> {
            run_raw_stat(self, op)
        }
    }

    impl core::Pass2Host for RawPass2Host<'_> {
        fn read_cfg(&self) -> core::CpiCfg {
            // SAFETY: `self.cpi` and `(*self.cpi).ppi` satisfy the `RawPass2Host` invariant.
            let (cpi, seq, lap, fl, flags) = unsafe {
                let (c, p) = (self.cpi, (*self.cpi).ppi);
                let f = [
                    has_no_stats_stage(c) != 0,
                    is_stat_consumption_stage(c) != 0,
                    is_stat_consumption_stage_twopass(c) != 0,
                    is_one_pass_rt_lag_params(c) != 0,
                    is_lossless_requested(&raw const (*c).oxcf.rc_cfg) != 0,
                    frame_is_kf_gf_arf(c) != 0,
                ];
                (
                    &*c,
                    (*c).common.seq_params.as_ref(),
                    (*p).lap_enabled,
                    (*p).frames_left,
                    f,
                )
            };
            core::build_cpi_cfg(
                cpi,
                seq.expect("RawPass2Host::read_cfg null seq_params"),
                lap,
                fl,
                flags,
            )
        }

        fn read_level_ctx(&self) -> core::LevelCtx {
            // SAFETY: `self.cpi`, `(*self.cpi).common.seq_params`, and `(*self.cpi).ppi` are valid.
            let (cm, seq, lp) = unsafe {
                (
                    &(*self.cpi).common,
                    (*self.cpi).common.seq_params.as_ref(),
                    &(*(*self.cpi).ppi).level_params,
                )
            };
            core::build_level_ctx(
                cm,
                seq.expect("RawPass2Host::read_level_ctx null seq_params"),
                lp,
            )
        }

        fn with_state<R>(
            &mut self,
            f: impl FnOnce(
                &mut RATE_CONTROL,
                &mut PRIMARY_RATE_CONTROL,
                &mut GF_GROUP,
                &mut core::TwoPassScalars,
            ) -> R,
        ) -> R {
            // SAFETY: `cpi.rc`, `ppi.p_rc`, `ppi.gf_group`, and the 21 scalar fields are disjoint
            // initialized fields; `twopass` / `firstpass_info` are never reborrowed as whole structs.
            let (rc, p_rc, gf, mut refs) = unsafe {
                let (c, p) = (self.cpi, (*self.cpi).ppi);
                let tp = &raw mut (*p).twopass;
                (
                    &mut (*c).rc,
                    &mut (*p).p_rc,
                    &mut (*p).gf_group,
                    TwoPassScalarMut {
                        gf_frame_index: &mut (*c).gf_frame_index,
                        arf_gf_boost_lst: &mut (*p).gf_state.arf_gf_boost_lst,
                        internal_altref_allowed: &mut (*p).internal_altref_allowed,
                        skip_tpl_setup_stats: &mut (*c).skip_tpl_setup_stats,
                        prev_gop_arf_disp_order: &mut (*p).tpl_data.prev_gop_arf_disp_order,
                        framerate: &mut (*c).framerate,
                        sr_update_lag: &mut (*tp).sr_update_lag,
                        bits_left: &mut (*tp).bits_left,
                        modified_error_min: &mut (*tp).modified_error_min,
                        modified_error_max: &mut (*tp).modified_error_max,
                        modified_error_left: &mut (*tp).modified_error_left,
                        kf_group_bits: &mut (*tp).kf_group_bits,
                        kf_group_error_left: &mut (*tp).kf_group_error_left,
                        section_intra_rating: &mut (*tp).section_intra_rating,
                        kf_zeromotion_pct: &mut (*tp).kf_zeromotion_pct,
                        last_kfgroup_zeromotion_pct: &mut (*tp).last_kfgroup_zeromotion_pct,
                        bpm_factor: &mut (*tp).bpm_factor,
                        rolling_arf_group_target_bits: &mut (*tp).rolling_arf_group_target_bits,
                        rolling_arf_group_actual_bits: &mut (*tp).rolling_arf_group_actual_bits,
                        extend_minq: &mut (*tp).extend_minq,
                        extend_maxq: &mut (*tp).extend_maxq,
                    },
                )
            };
            let mut sc = refs.read();
            let ret = f(rc, p_rc, gf, &mut sc);
            refs.write(&sc);
            ret
        }

        fn stats_op(&mut self, op: core::StatsOp) -> core::StatsOpOut {
            let (start, end, cur, [has_ctx, has_tot, has_left, has_lap_arr, ..]) =
                self.stats_meta();
            match op {
                core::StatsOp::SavePos => {
                    assert!(
                        self.saved_len < self.saved_marks.len(),
                        "saved_marks overflow"
                    );
                    let idx = self.saved_len;
                    self.saved_marks[idx] = cur;
                    self.saved_len += 1;
                    core::StatsOpOut::Mark(idx)
                }
                core::StatsOp::ResetPos(m) => {
                    let _ = self.mark_ptr(m);
                    self.raw_void(RawVoid::SetStatsIn(m));
                    core::StatsOpOut::Unit
                }
                core::StatsOp::SetPosFromMarkOffset { mark, offset } => {
                    let p = self.mark_ptr(mark);
                    let (len, _) = self.stats_len_and_cur();
                    let base = Self::ptr_to_idx(start, end, p)
                        .expect("SetPosFromMarkOffset invalid stats mark");
                    let new_off = (base as isize)
                        .checked_add(offset)
                        .expect("SetPosFromMarkOffset overflow");
                    assert!(
                        new_off >= 0 && (new_off as usize) <= len,
                        "SetPosFromMarkOffset out of bounds"
                    );
                    self.raw_void(RawVoid::SetStatsInOffset(new_off as usize));
                    core::StatsOpOut::Unit
                }
                core::StatsOp::SetThisFrameFromMark(mark) => {
                    if let Some(m) = mark {
                        let _ = self.mark_ptr(m);
                    }
                    self.raw_void(RawVoid::SetThisFrame(mark));
                    core::StatsOpOut::Unit
                }
                core::StatsOp::StatsInIsNull => core::StatsOpOut::Bool(cur.is_null()),
                core::StatsOp::StatsInAtEnd => core::StatsOpOut::Bool(cur == end.cast_const()),
                core::StatsOp::StatsInGtStart => core::StatsOpOut::Bool(cur > start.cast_const()),
                core::StatsOp::StatsInEndIsNull => core::StatsOpOut::Bool(end.is_null()),
                core::StatsOp::StatsInOffsetFromStart => {
                    if start.is_null() || cur.is_null() {
                        return core::StatsOpOut::Isize(0);
                    }
                    let idx = Self::ptr_to_idx(start, end, cur)
                        .expect("StatsInOffsetFromStart out of bounds");
                    core::StatsOpOut::Isize(idx as isize)
                }
                core::StatsOp::AvailableFramesFromCur => {
                    if cur.is_null() || end.is_null() || end.cast_const() <= cur {
                        return core::StatsOpOut::I32(0);
                    }
                    let (len, cur_idx) = self.stats_len_and_cur();
                    let idx = cur_idx.expect("AvailableFramesFromCur out of bounds");
                    core::StatsOpOut::I32((len - idx) as i32)
                }
                core::StatsOp::AdvanceClamped(d) => {
                    let (len, cur_idx) = self.stats_len_and_cur();
                    let cur_off = cur_idx.expect("AdvanceClamped invalid stats ptr") as isize;
                    let new_off = cur_off.saturating_add(d as isize).clamp(0, len as isize);
                    self.raw_void(RawVoid::SetStatsInOffset(new_off as usize));
                    core::StatsOpOut::Unit
                }
                core::StatsOp::StepBackOne => {
                    let cur_idx = Self::ptr_to_idx(start, end, cur);
                    assert!(
                        cur_idx.is_some_and(|i| i > 0),
                        "StepBackOne at or before start"
                    );
                    self.raw_void(RawVoid::StepBackOne);
                    core::StatsOpOut::Unit
                }
                core::StatsOp::SetToStart => {
                    self.raw_void(RawVoid::SetStatsInStart);
                    core::StatsOpOut::Unit
                }
                core::StatsOp::ReadOffset(off) => {
                    let s = self.all_stats();
                    let Some(cur_idx) = Self::ptr_to_idx(start, end, cur) else {
                        return core::StatsOpOut::Stat(None);
                    };
                    let idx = (cur_idx as isize).checked_add(off as isize);
                    core::StatsOpOut::Stat(
                        idx.and_then(|v| usize::try_from(v).ok())
                            .and_then(|u| s.get(u).copied()),
                    )
                }
                core::StatsOp::InputStats { lap } => {
                    let (len, cur_idx) = self.stats_len_and_cur();
                    let Some(idx) = cur_idx.filter(|&i| i < len) else {
                        return core::StatsOpOut::Stat(None);
                    };
                    assert!(has_ctx, "InputStats null stats_buf_ctx");
                    let stat = if lap {
                        assert!(has_lap_arr, "InputStats LAP null frame_stats_arr");
                        self.raw_stat(RawStat::InputStatsLap(len - idx - 1))
                    } else {
                        self.raw_stat(RawStat::InputStatsNonLap)
                    };
                    core::StatsOpOut::Stat(stat)
                }
                core::StatsOp::WriteTwopassFrameParams {
                    mb_av_energy,
                    haar_energy,
                    fr_content_type,
                } => {
                    self.raw_void(RawVoid::WriteTwopassFrame(
                        mb_av_energy,
                        haar_energy,
                        fr_content_type,
                    ));
                    core::StatsOpOut::Unit
                }
                core::StatsOp::TotalStats => {
                    if !has_ctx || !has_tot {
                        return core::StatsOpOut::Stat(None);
                    }
                    core::StatsOpOut::Stat(self.raw_stat(RawStat::TotalStats))
                }
                core::StatsOp::TotalLeftStats => {
                    if !has_ctx || !has_left {
                        return core::StatsOpOut::Stat(None);
                    }
                    core::StatsOpOut::Stat(self.raw_stat(RawStat::TotalLeftStats))
                }
                core::StatsOp::CopyTotalToLeft => {
                    assert!(
                        has_ctx && has_tot && has_left,
                        "CopyTotalToLeft null stats_buf_ctx"
                    );
                    self.raw_void(RawVoid::CopyTotalToLeft);
                    core::StatsOpOut::Unit
                }
                core::StatsOp::InitSecondPassSummary => {
                    if !has_ctx || end.is_null() {
                        return core::StatsOpOut::Stat(None);
                    }
                    assert!(
                        has_tot && has_left,
                        "InitSecondPassSummary null total_stats"
                    );
                    core::StatsOpOut::Stat(self.raw_stat(RawStat::InitSecondPassSummary))
                }
                core::StatsOp::IsWaveletEnergyInvalid => {
                    if !has_ctx {
                        return core::StatsOpOut::Bool(true);
                    }
                    core::StatsOpOut::Bool(self.raw_i32(RawI32::IsWaveletEnergyInvalid) != 0)
                }
                core::StatsOp::FpFutureCount(i) => {
                    core::StatsOpOut::I32(self.raw_i32(RawI32::FpFutureCount(i)))
                }
                core::StatsOp::FpPeek(i) => {
                    core::StatsOpOut::Stat(self.raw_stat(RawStat::FpPeek(i)))
                }
                core::StatsOp::FpTotalStats => {
                    core::StatsOpOut::Stat(self.raw_stat(RawStat::FpTotalStats))
                }
            }
        }

        fn with_stats_slice<R>(
            &self,
            origin: core::StatsSliceOrigin,
            f: impl FnOnce(&[FIRSTPASS_STATS], isize) -> R,
        ) -> R {
            let (start, _end, cur, ..) = self.stats_meta();
            let all = self.all_stats();
            if all.is_empty() {
                return f(&[], 0);
            }
            let elem = mem::size_of::<FIRSTPASS_STATS>() as isize;
            let ptr_off = |p: *const FIRSTPASS_STATS| -> isize {
                if p.is_null() {
                    0
                } else {
                    (p.addr() as isize).wrapping_sub(start.addr() as isize) / elem
                }
            };
            let (slice_ref, idx) = match origin {
                core::StatsSliceOrigin::All => (all, ptr_off(cur)),
                core::StatsSliceOrigin::CurOffset(off) => {
                    let i = ptr_off(cur) + off;
                    usize::try_from(i)
                        .ok()
                        .and_then(|u| all.get(u..).map(|s| (s, i)))
                        .unwrap_or((&[], 0))
                }
                core::StatsSliceOrigin::AllWithMarkOffset { mark, offset } => {
                    let m = self.mark_ptr(mark);
                    (all, if m.is_null() { 0 } else { ptr_off(m) + offset })
                }
                core::StatsSliceOrigin::FromMark(mark) => {
                    let m = self.mark_ptr(mark);
                    if m.is_null() {
                        (&[][..], 0)
                    } else {
                        usize::try_from(ptr_off(m))
                            .ok()
                            .and_then(|u| all.get(u..).map(|s| (s, 0)))
                            .unwrap_or((&[], 0))
                    }
                }
            };
            f(slice_ref, idx)
        }

        fn with_all_stats_and_smooth_buf(
            &mut self,
            f: impl FnOnce(&mut [FIRSTPASS_STATS], Option<&mut [f64]>),
        ) {
            let (first, last, ..) = self.stats_meta();
            let stats = if !first.is_null() && !last.is_null() && last > first {
                let len = (last.addr() - first.addr()) / mem::size_of::<FIRSTPASS_STATS>();
                // SAFETY: `[first, last)` is exclusively writable during preprocessing.
                unsafe { slice::from_raw_parts_mut(first, len) }
            } else {
                &mut []
            };
            let mut smooth = AomCallocBuf::<f64>::new(stats.len());
            f(stats, smooth.as_mut().map(AomCallocBuf::as_mut_slice));
        }

        fn with_aom_scratch_regions(
            &self,
            len: usize,
            f: impl FnOnce(&mut [REGIONS], &mut [f64], &mut [f64], &mut [f64]),
        ) -> bool {
            let (Some(mut r), Some(mut fi), Some(mut fc), Some(mut gc)) = (
                AomCallocBuf::<REGIONS>::new(len),
                AomCallocBuf::<f64>::new(len),
                AomCallocBuf::<f64>::new(len),
                AomCallocBuf::<f64>::new(len),
            ) else {
                return false;
            };
            f(
                r.as_mut_slice(),
                fi.as_mut_slice(),
                fc.as_mut_slice(),
                gc.as_mut_slice(),
            );
            true
        }

        fn call_ext(&mut self, call: core::ExtCall<'_>) -> core::ExtCallOut {
            let (_, _, _, [_, _, _, _, has_la, has_err]) = self.stats_meta();
            match call {
                core::ExtCall::UpdateFrameProbs {
                    frame_parallel_level,
                } => {
                    // SAFETY: disjoint borrows of `cpi`, `ppi.frame_probs`, and `ppi.gf_group`.
                    let (c, fp, gf) = unsafe {
                        (
                            &*self.cpi,
                            &mut (*(*self.cpi).ppi).frame_probs,
                            &(*(*self.cpi).ppi).gf_group,
                        )
                    };
                    let idx = c.gf_frame_index as usize;
                    assert!(
                        idx < MAX_STATIC_GF_GROUP_LENGTH as usize,
                        "UpdateFrameProbs gf_frame_index OOB"
                    );
                    core::postencode_update_frame_probs(
                        fp,
                        &c.frame_new_probs,
                        &c.do_update_frame_probs_txtype,
                        &c.do_update_frame_probs_obmc,
                        &c.do_update_frame_probs_warp,
                        &c.do_update_frame_probs_interpfilter,
                        c.num_frame_recode,
                        frame_parallel_level,
                        gf.update_type[idx],
                    );
                    core::ExtCallOut::Unit
                }
                core::ExtCall::AccumulateStats { avg, cur } => {
                    self.raw_void(RawVoid::AccumulateStats(avg, cur));
                    core::ExtCallOut::Unit
                }
                core::ExtCall::CalcTargetOnePass {
                    is_cbr,
                    update_type,
                } => {
                    let kf = u32::from(update_type) == KF_UPDATE;
                    core::ExtCallOut::I32(self.raw_i32(RawI32::CalcTargetOnePass(
                        is_cbr,
                        kf,
                        update_type,
                    )))
                }
                core::ExtCall::DetectAppForcedKey => {
                    assert!(has_la, "DetectAppForcedKey null lookahead");
                    core::ExtCallOut::I32(self.raw_i32(RawI32::DetectAppForcedKey))
                }
                core::ExtCall::LookaheadDepth => {
                    assert!(has_la, "LookaheadDepth null lookahead");
                    core::ExtCallOut::I32(self.raw_i32(RawI32::LookaheadDepth))
                }
                core::ExtCall::LookaheadPopSz => {
                    assert!(has_la, "LookaheadPopSz null lookahead");
                    core::ExtCallOut::I32(self.raw_i32(RawI32::LookaheadPopSz))
                }
                core::ExtCall::ZeroGfGroup => {
                    self.raw_void(RawVoid::ZeroGfGroup);
                    core::ExtCallOut::Unit
                }
                core::ExtCall::GopSetupStructure { is_final_pass } => {
                    self.raw_void(RawVoid::GopSetupStructure(is_final_pass));
                    core::ExtCallOut::Unit
                }
                core::ExtCall::RcSetFrameTarget {
                    target,
                    width,
                    height,
                } => {
                    self.raw_void(RawVoid::RcSetFrameTarget(target, width, height));
                    core::ExtCallOut::Unit
                }
                core::ExtCall::TfInfoReset => {
                    self.raw_void(RawVoid::TfInfoReset);
                    core::ExtCallOut::Unit
                }
                core::ExtCall::TfInfoFiltering => {
                    self.raw_void(RawVoid::TfInfoFiltering);
                    core::ExtCallOut::Unit
                }
                core::ExtCall::TplPreloadRcEstimate(fp) => {
                    self.raw_void(RawVoid::TplPreloadRcEstimate(fp));
                    core::ExtCallOut::Unit
                }
                core::ExtCall::TplSetupStats {
                    gop_eval,
                    frame_params,
                } => core::ExtCallOut::I32(
                    self.raw_i32(RawI32::TplSetupStats(gop_eval, frame_params)),
                ),
                core::ExtCall::SceneDetectLagPair(i) => {
                    assert!(
                        has_la && i >= 0 && (i as usize) < 32,
                        "SceneDetectLagPair null lookahead or OOB"
                    );
                    let idx = i as usize;
                    let (old_h, old_s) = self.with_state(|rc, _, _, _| {
                        let old = (rc.high_source_sad_lag[idx], rc.frame_source_sad_lag[idx]);
                        (rc.high_source_sad_lag[idx], rc.frame_source_sad_lag[idx]) = (-1, 0);
                        old
                    });
                    let ok = self.raw_i32(RawI32::SceneDetectLagPair(i)) != 0;
                    if !ok {
                        self.with_state(|rc, _, _, _| {
                            (rc.high_source_sad_lag[idx], rc.frame_source_sad_lag[idx]) =
                                (old_h, old_s);
                        });
                    }
                    core::ExtCallOut::Bool(ok)
                }
                core::ExtCall::NewFramerate(fr) => {
                    self.raw_void(RawVoid::NewFramerate(fr));
                    core::ExtCallOut::Unit
                }
                core::ExtCall::InternalMemError(msg) => {
                    assert!(has_err, "InternalMemError null error");
                    self.raw_void(RawVoid::InternalMemError(msg));
                    core::ExtCallOut::Unit
                }
            }
        }
    }
    pub(super) fn stats_len_and_off(
        start: *const FIRSTPASS_STATS,
        end: *const FIRSTPASS_STATS,
        cur: *const FIRSTPASS_STATS,
    ) -> (usize, isize) {
        if start.is_null() || end <= start {
            return (0, 0);
        }
        let sz = mem::size_of::<FIRSTPASS_STATS>();
        let len = (end.addr() - start.addr()) / sz;
        let idx = (cur.addr() as isize).wrapping_sub(start.addr() as isize) / (sz as isize);
        (len, idx)
    }

    pub(super) fn init_single_pass_lap_checked(host: &mut RawPass2Host<'_>) {
        if !matches!(
            core::Pass2Host::stats_op(host, core::StatsOp::StatsInEndIsNull),
            core::StatsOpOut::Bool(true)
        ) {
            core::init_single_pass_lap_safe(host);
        }
    }
}

// SAFETY: `twopass`, `(*twopass).stats_buf_ctx`, `twopass_frame`, `p_rc`, and `frame_info`
// are valid pointers; when `project_gfu_boost != 0`, output count pointers are non-null.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn av1_calc_arf_boost(
    tp: *const TWO_PASS,
    tf: *const TWO_PASS_FRAME,
    p_rc: *const PRIMARY_RATE_CONTROL,
    fi: *mut FRAME_INFO,
    off: i32,
    f: i32,
    b: i32,
    used: *mut i32,
    req: *mut i32,
    proj: i32,
    scale: bool,
) -> i32 {
    let ctx = (*tp).stats_buf_ctx;
    let (n, i) = if ctx.is_null() {
        (0, 0)
    } else {
        raw_host::stats_len_and_off((*ctx).stats_in_start, (*ctx).stats_in_end, (*tf).stats_in)
    };
    let s = if n == 0 {
        &[][..]
    } else {
        slice::from_raw_parts((*ctx).stats_in_start, n)
    };
    core::calc_arf_boost_shim(
        s,
        i,
        &*p_rc,
        &*fi,
        (off, f, b, proj, scale),
        used.as_mut(),
        !req.is_null(),
        (proj != 0).then(|| &mut *req),
    )
}

// SAFETY: `cpi`, `(*cpi).ppi`, `rc`, and `gf_group` are valid pointers.
pub unsafe extern "C-unwind" fn av1_gop_bit_allocation(
    c: *const AV1_COMP,
    rc: *mut RATE_CONTROL,
    gf: *mut GF_GROUP,
    kf: i32,
    arf: i32,
    bits: i64,
) {
    let p = (*c).ppi;
    let a = (kf, arf, bits);
    core::gop_bit_allocation_shim(
        &*c,
        &*(*c).common.seq_params,
        &(*p).level_params,
        &*rc,
        &mut (*p).p_rc,
        &mut *gf,
        a,
    );
}

// SAFETY: `cpi` and `(*cpi).ppi` are valid pointers.
pub unsafe extern "C-unwind" fn av1_setup_target_rate(cpi: *mut AV1_COMP) {
    core::setup_target_rate_safe(&mut raw_host::RawPass2Host::new(cpi));
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `frame_params` are valid pointers.
pub unsafe extern "C-unwind" fn av1_get_second_pass_params(
    c: *mut AV1_COMP,
    fp: *mut EncodeFrameParams,
    fl: u32,
) {
    core::get_second_pass_params_safe(&mut raw_host::RawPass2Host::new(c), &mut *fp, fl);
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `(*(*cpi).ppi).twopass.stats_buf_ctx` are valid.
pub unsafe extern "C-unwind" fn av1_init_second_pass(cpi: *mut AV1_COMP) {
    core::init_second_pass_safe(&mut raw_host::RawPass2Host::new(cpi));
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `(*(*cpi).ppi).twopass.stats_buf_ctx` are valid pointers.
pub unsafe extern "C-unwind" fn av1_init_single_pass_lap(cpi: *mut AV1_COMP) {
    raw_host::init_single_pass_lap_checked(&mut raw_host::RawPass2Host::new(cpi));
}

// SAFETY: `cpi` and `(*cpi).ppi` are valid pointers.
pub unsafe extern "C-unwind" fn av1_twopass_postencode_update(cpi: *mut AV1_COMP) {
    core::twopass_postencode_update_safe(&mut raw_host::RawPass2Host::new(cpi));
}

#[cfg(test)]
mod tests {
    use ::core::mem::MaybeUninit;
    use ::core::ptr;

    use super::core as p2core;
    use super::*;

    fn make_stat(
        intra: f64,
        coded: f64,
        sr: f64,
        pcnt_inter: f64,
        pcnt_second_ref: f64,
    ) -> FIRSTPASS_STATS {
        let mut s = p2core::ZERO_FP_STATS;
        s.weight = 1.0;
        s.count = 1.0;
        s.intra_error = intra;
        s.coded_error = coded;
        s.sr_coded_error = sr;
        s.pcnt_inter = pcnt_inter;
        s.pcnt_motion = (pcnt_inter * 0.25).min(pcnt_inter);
        s.pcnt_second_ref = pcnt_second_ref;
        s.cor_coeff = 0.99;
        s.noise_var = 2.0;
        s
    }

    #[test]
    fn pass2_boost_and_bpm_core_math() {
        assert!((p2core::kf_boost_projection_factor(1) - 131.0).abs() < 1e-9);
        assert!((p2core::kf_boost_projection_factor(25) - 145.0).abs() < 1e-9);
        assert!((p2core::kf_boost_projection_factor(400) - 215.0).abs() < 1e-9);

        assert_eq!(p2core::qbpm_enumerator(0, false), 1_125_750);
        assert_eq!(p2core::qbpm_enumerator(100, true), 1_350_000);
        let cf = p2core::calc_correction_factor(96.0, 64, 0.2, false);
        assert!((cf - 1.0).abs() < 1e-9);

        assert_eq!(p2core::calculate_boost_bits(16, 2000, 360_000), 200_000);
        assert_eq!(p2core::calculate_boost_bits(0, 100, 50_000), 50_000);
        assert_eq!(p2core::calculate_boost_factor(16, 200_000, 360_000), 2000);

        let mut bpm = 1.0;
        p2core::update_bpm_factor(
            &mut bpm, 25, 10, 100_000, 50_000, 10_000, 10_000, 1, 1, false,
        );
        assert!(bpm < 1.0 && bpm >= 0.5);
    }

    #[test]
    fn pass2_allocate_gf_group_bits_distributes_layers() {
        let mut gf: GF_GROUP = unsafe { ::core::mem::zeroed() };
        gf.size = 5;
        gf.max_layer_depth = 3;
        gf.update_type[0] = KF_UPDATE as FRAME_UPDATE_TYPE;
        gf.update_type[1] = ARF_UPDATE as FRAME_UPDATE_TYPE;
        gf.layer_depth[1] = 1;
        gf.update_type[2] = INTNL_ARF_UPDATE as FRAME_UPDATE_TYPE;
        gf.layer_depth[2] = 2;
        gf.update_type[3] = LF_UPDATE as FRAME_UPDATE_TYPE;
        gf.update_type[4] = OVERLAY_UPDATE as FRAME_UPDATE_TYPE;

        p2core::allocate_gf_group_bits(&mut gf, 4, 0, 100_000, 40_000, true, true);
        assert_eq!(gf.bit_allocation[3], 20_000);
        assert_eq!(gf.bit_allocation[4], 0);
        assert!(gf.bit_allocation[1] > gf.bit_allocation[2]);
        assert!(gf.bit_allocation[2] > gf.bit_allocation[3]);
    }

    #[test]
    fn pass2_preprocess_and_identify_regions_and_refine_cut_without_oob() {
        let mut stats = Vec::new();
        for i in 0..24 {
            let mut s = if i == 12 {
                // Strong scenecut spike
                make_stat(5000.0, 4800.0, 4900.0, 0.02, 0.01)
            } else {
                make_stat(4000.0, 120.0, 180.0, 0.95, 0.1)
            };
            s.frame = i as f64;
            stats.push(s);
        }
        // Inject one flash signature at frame 6 (flagged on frame 5)
        stats[6].pcnt_second_ref = 0.85;
        stats[6].pcnt_inter = 0.30;

        p2core::mark_flashes(&mut stats);
        assert_eq!(stats[5].is_flash, 1);
        assert_eq!(stats[23].is_flash, 0);

        p2core::estimate_noise_core(&mut stats);
        let mut smooth = vec![MaybeUninit::<f64>::uninit(); stats.len()];
        p2core::smooth_filter_noise_fill(&stats, &mut smooth);
        for (s, val) in stats.iter_mut().zip(smooth.iter()) {
            s.noise_var = unsafe { val.assume_init() };
        }
        p2core::estimate_coeff(&mut stats);
        assert!((stats[0].cor_coeff - 1.0).abs() < 1e-12);

        let mut regions = [REGIONS {
            start: 0,
            last: 0,
            avg_cor_coeff: 0.0,
            avg_sr_fr_ratio: 0.0,
            avg_intra_err: 0.0,
            avg_coded_err: 0.0,
            avg_noise_var: 0.0,
            type_0: STABLE_REGION,
        }; 32];
        let mut temp_regions = regions;
        let mut filt_intra = vec![0.0; stats.len()];
        let mut filt_coded = vec![0.0; stats.len()];
        let mut grad_coded = vec![0.0; stats.len()];

        let num_regions = p2core::identify_regions_core(
            &stats,
            0,
            &mut regions[..stats.len()],
            &mut temp_regions[..stats.len()],
            &mut filt_intra,
            &mut filt_coded,
            &mut grad_coded,
        );
        assert!(num_regions >= 1);

        // Exercise refine_gf_cut_with_regions when no SCENECUT_REGION is in window
        // (regression test for the upstream `regions[-1]` OOB bug under Miri).
        let no_sc_regions = [REGIONS {
            start: 0,
            last: 23,
            avg_cor_coeff: 0.99,
            avg_sr_fr_ratio: 1.0,
            avg_intra_err: 4000.0,
            avg_coded_err: 120.0,
            avg_noise_var: 2.0,
            type_0: STABLE_REGION,
        }];
        let cut = p2core::refine_gf_cut_with_regions(&no_sc_regions, &stats, 0, 0, 0, 16, 4, 16, 6);
        assert!((6..=16).contains(&cut));
    }

    #[test]
    fn pass2_av1_calc_arf_boost_shim_miri_safe() {
        let mut stats = [make_stat(3000.0, 200.0, 260.0, 0.92, 0.1); 12];
        let stats_len = stats.len();
        let stats_base = stats.as_mut_ptr();
        let mut ctx: STATS_BUFFER_CTX = unsafe { ::core::mem::zeroed() };
        ctx.stats_in_start = stats_base;
        ctx.stats_in_end = unsafe { stats_base.add(stats_len) };

        let mut twopass: TWO_PASS = unsafe { ::core::mem::zeroed() };
        twopass.stats_buf_ctx = &raw mut ctx;

        let tp_frame = TWO_PASS_FRAME {
            stats_in: unsafe { stats_base.add(6) },
            this_frame: ptr::null(),
            mb_av_energy: 0.0,
            frame_avg_haar_energy: 0.0,
            fr_content_type: FC_NORMAL as FRAME_CONTENT_TYPE,
        };
        let mut p_rc: PRIMARY_RATE_CONTROL = unsafe { ::core::mem::zeroed() };
        p_rc.baseline_gf_interval = 6;
        p_rc.avg_frame_qindex[INTER_FRAME as usize] = 100;

        let mut frame_info = FRAME_INFO {
            frame_width: 320,
            frame_height: 240,
            mi_cols: 80,
            mi_rows: 60,
            mb_cols: 20,
            mb_rows: 15,
            num_mbs: 300,
            bit_depth: AOM_BITS_8,
            subsampling_x: 1,
            subsampling_y: 1,
        };

        let mut used = 0;
        let mut required = 0;
        let boost = unsafe {
            av1_calc_arf_boost(
                &raw const twopass,
                &raw const tp_frame,
                &raw const p_rc,
                &raw mut frame_info,
                0,
                4,
                4,
                &raw mut used,
                &raw mut required,
                1,
                true,
            )
        };
        assert_eq!(used, 8);
        assert_eq!(required, 8);
        assert!(boost >= 8 * GF_MIN_BOOST);
    }

    #[test]
    fn pass2_postencode_rc_and_frame_probs_core() {
        let mut rc_cfg: RateControlCfg = unsafe { ::core::mem::zeroed() };
        rc_cfg.mode = AOM_VBR;
        rc_cfg.under_shoot_pct = 25;
        rc_cfg.over_shoot_pct = 25;

        let mut rc: RATE_CONTROL = unsafe { ::core::mem::zeroed() };
        rc.base_frame_target = 10_000;
        rc.projected_frame_size = 4_000;
        rc.avg_frame_bandwidth = 10_000;
        rc.worst_quality = 200;
        rc.active_worst_quality = 140;

        let mut p_rc: PRIMARY_RATE_CONTROL = unsafe { ::core::mem::zeroed() };
        p_rc.total_actual_bits = 50_000;
        p_rc.rolling_target_bits = 20_000;
        p_rc.rolling_actual_bits = 10_000;

        let mut bits_left = 100_000;
        let mut rolling_target = 1;
        let mut rolling_actual = 1;
        let mut kf_group_bits = 50_000;
        let mut last_zm = 0;
        let mut extend_minq = 0;
        let mut extend_maxq = 5;

        p2core::postencode_rc_update(
            &rc_cfg,
            &mut rc,
            &mut p_rc,
            &mut bits_left,
            &mut rolling_target,
            &mut rolling_actual,
            &mut kf_group_bits,
            80,
            &mut last_zm,
            &mut extend_minq,
            &mut extend_maxq,
            false,
            2,
            120,
            INTER_FRAME as FRAME_TYPE,
            false,
        );
        assert_eq!(bits_left, 90_000);
        assert_eq!(extend_minq, 1);
        assert_eq!(extend_maxq, 4);
        assert_eq!(p_rc.active_best_quality[2], 120);
        assert!(p_rc.vbr_bits_off_target_fast > 0);

        let mut probs: FrameProbInfo = unsafe { ::core::mem::zeroed() };
        let new_probs: [FrameProbInfo; 1] = [unsafe { ::core::mem::zeroed() }];
        let mut new_probs = new_probs;
        probs.warped_probs[LF_UPDATE as usize] = 100;
        new_probs[0].warped_probs[LF_UPDATE as usize] = 200;
        p2core::postencode_update_frame_probs(
            &mut probs,
            &new_probs,
            &[0],
            &[0],
            &[1],
            &[0],
            0,
            1,
            LF_UPDATE as FRAME_UPDATE_TYPE,
        );
        assert_eq!(probs.warped_probs[LF_UPDATE as usize], 150);
    }

    #[cfg(all(feature = "encode", not(miri)))]
    fn build_moving_i420_frame(
        width: usize,
        height: usize,
        frame_idx: usize,
    ) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let mut y = vec![0u8; width * height];
        for r in 0..height {
            for c in 0..width {
                let x = (c + frame_idx * 3) as u32;
                let yy = (r + frame_idx * 2) as u32;
                let checker = (((x >> 3) ^ (yy >> 3)) & 1) * 40;
                let grad = ((x.wrapping_mul(3) + yy.wrapping_mul(5)) % 140) + 40;
                y[r * width + c] = (grad + checker).min(235) as u8;
            }
        }
        let cw = width / 2;
        let ch = height / 2;
        let mut u = vec![128u8; cw * ch];
        let mut v = vec![128u8; cw * ch];
        for r in 0..ch {
            for c in 0..cw {
                u[r * cw + c] = (96 + ((c + frame_idx * 2) % 64)) as u8;
                v[r * cw + c] = (160 - ((r + frame_idx * 2) % 64)) as u8;
            }
        }
        (y, u, v)
    }

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn pass2_multiframe_good_quality_lagged_encode_emits_all_frames() {
        use crate::{
            EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame, Packet, PixelFormat,
            RateControlMode, Usage,
        };

        let width = 128usize;
        let height = 96usize;
        let total_frames = 14usize;

        let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).expect("default config");
        cfg.set_size(width as u32, height as u32)
            .set_bit_depth(8)
            .set_threads(2)
            .set_end_usage(RateControlMode::Vbr)
            .set_target_bitrate(250)
            .set_lag_in_frames(12)
            .set_kf_max_dist(30);

        let mut enc = Encoder::open(&cfg).expect("open encoder");
        enc.set_control(EncoderControl::CpuUsed(6))
            .expect("cpu-used");
        enc.set_control(EncoderControl::DeltaqMode(2))
            .expect("deltaq-mode");
        enc.set_option("enable-global-motion", "1").expect("gm");
        enc.set_option("enable-tpl-model", "1").expect("tpl");
        enc.set_option("arnr-maxframes", "5")
            .expect("arnr-maxframes");
        enc.set_option("arnr-strength", "4").expect("arnr-strength");

        let mut emitted = Vec::new();
        for i in 0..total_frames {
            let (y, u, v) = build_moving_i420_frame(width, height, i);
            let frame = Frame::from_u8(
                width as u32,
                height as u32,
                PixelFormat::I420,
                [&y, &u, &v],
                [width, width / 2, width / 2],
            )
            .expect("frame");
            let mut pkts = enc
                .encode(&frame, i as i64, 1, EncodeFlags::NONE)
                .expect("encode frame");
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    assert!(!fp.data.is_empty());
                    emitted.push((fp.pts, fp.flags.is_key(), fp.data.len()));
                }
            }
        }

        loop {
            let mut pkts = enc.flush(-1, 0, EncodeFlags::NONE).expect("flush");
            let mut got_any = false;
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    assert!(!fp.data.is_empty());
                    emitted.push((fp.pts, fp.flags.is_key(), fp.data.len()));
                    got_any = true;
                }
            }
            if !got_any {
                break;
            }
        }

        assert_eq!(emitted.len(), total_frames);
        assert!(emitted[0].1, "first emitted frame must be a keyframe");
    }

    #[cfg(all(feature = "encode", not(miri)))]
    #[test]
    fn pass2_allintra_deltaq_mode_2_exercises_dwt_and_noise_est() {
        use crate::{
            EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame, Packet, PixelFormat,
            RateControlMode, Usage,
        };

        let width = 128usize;
        let height = 96usize;
        let total_frames = 2usize;

        let mut cfg = EncodeConfig::default_for(Usage::AllIntra).expect("default config");
        cfg.set_size(width as u32, height as u32)
            .set_bit_depth(8)
            .set_threads(1)
            .set_end_usage(RateControlMode::Q);

        let mut enc = Encoder::open(&cfg).expect("open encoder");
        enc.set_control(EncoderControl::CpuUsed(6))
            .expect("cpu-used");
        enc.set_control(EncoderControl::CqLevel(32))
            .expect("cq-level");
        enc.set_control(EncoderControl::DeltaqMode(2))
            .expect("deltaq-mode");

        let mut emitted = 0usize;
        for i in 0..total_frames {
            let (y, u, v) = build_moving_i420_frame(width, height, i);
            let frame = Frame::from_u8(
                width as u32,
                height as u32,
                PixelFormat::I420,
                [&y, &u, &v],
                [width, width / 2, width / 2],
            )
            .expect("frame");
            let mut pkts = enc
                .encode(&frame, i as i64, 1, EncodeFlags::NONE)
                .expect("encode frame");
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    assert!(!fp.data.is_empty());
                    assert!(fp.flags.is_key());
                    emitted += 1;
                }
            }
        }

        loop {
            let mut pkts = enc.flush(-1, 0, EncodeFlags::NONE).expect("flush");
            let mut got_any = false;
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    assert!(!fp.data.is_empty());
                    emitted += 1;
                    got_any = true;
                }
            }
            if !got_any {
                break;
            }
        }

        assert_eq!(emitted, total_frames);
    }

    #[test]
    fn raw_pass2_host_bounds_and_scratch_buffers_are_sound() {
        use p2core::Pass2Host;

        let ppi =
            Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed())).cast::<AV1_PRIMARY>();
        let cpi = Box::into_raw(Box::new(MaybeUninit::<AV1_COMP>::zeroed())).cast::<AV1_COMP>();
        // SAFETY: `ppi` and `cpi` are heap-allocated zeroed structs exclusively owned here.
        unsafe {
            (*cpi).ppi = ppi;
            let mut host = raw_host::RawPass2Host::new(cpi);
            // Null `stats_buf_ctx` yields an empty slice without dereferencing null.
            let empty_len = host.with_stats_slice(p2core::StatsSliceOrigin::All, |s, idx| {
                assert_eq!(idx, 0);
                s.len()
            });
            assert_eq!(empty_len, 0);

            // `with_aom_scratch_regions` allocates via `aom_calloc` and frees on drop.
            let mut ran = false;
            assert!(host.with_aom_scratch_regions(4, |r, fi, fc, gc| {
                assert_eq!((r.len(), fi.len(), fc.len(), gc.len()), (4, 4, 4, 4));
                fi[0] = 1.5;
                ran = true;
            }));
            assert!(ran);

            // Null `stats_buf_ctx` yields `None` on `TotalStats` without null deref.
            assert!(matches!(
                host.stats_op(p2core::StatsOp::TotalStats),
                p2core::StatsOpOut::Stat(None)
            ));
            // Null `seq_params` in `read_cfg` panics cleanly.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.read_cfg();
            }))
            .is_err());

            // Save a mark and verify OOB mark panics instead of indexing unchecked.
            let m0 = match host.stats_op(p2core::StatsOp::SavePos) {
                p2core::StatsOpOut::Mark(m) => m,
                _ => panic!("expected mark"),
            };
            assert_eq!(m0, 0);
            let oob = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.stats_op(p2core::StatsOp::ResetPos(1));
            }));
            assert!(oob.is_err());

            // With a real 3-entry stats buffer: verify `StepBackOne`, `AdvanceClamped`,
            // `SetPosFromMarkOffset`, and `InputStats { lap: true }` null/bounds checks.
            let mut stats_buf = [MaybeUninit::<FIRSTPASS_STATS>::zeroed().assume_init(); 3];
            let stats_base = stats_buf.as_mut_ptr();
            let mut buf_ctx = MaybeUninit::<STATS_BUFFER_CTX>::zeroed().assume_init();
            buf_ctx.stats_in_start = stats_base;
            buf_ctx.stats_in_end = stats_base.add(3);
            (*ppi).twopass.stats_buf_ctx = &raw mut buf_ctx;
            (*cpi).twopass_frame.stats_in = stats_base;
            let mut host2 = raw_host::RawPass2Host::new(cpi);
            let m_start = match host2.stats_op(p2core::StatsOp::SavePos) {
                p2core::StatsOpOut::Mark(m) => m,
                _ => panic!("expected mark"),
            };
            // StepBackOne at start must panic.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host2.stats_op(p2core::StatsOp::StepBackOne);
            }))
            .is_err());
            // SetPosFromMarkOffset with negative or past-end offset must panic.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host2.stats_op(p2core::StatsOp::SetPosFromMarkOffset {
                    mark: m_start,
                    offset: -1,
                });
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host2.stats_op(p2core::StatsOp::SetPosFromMarkOffset {
                    mark: m_start,
                    offset: 4,
                });
            }))
            .is_err());
            // AdvanceClamped clamps cleanly within `[start, end]` without OOB pointer arithmetic.
            host2.stats_op(p2core::StatsOp::AdvanceClamped(100));
            assert_eq!((*cpi).twopass_frame.stats_in, buf_ctx.stats_in_end);
            host2.stats_op(p2core::StatsOp::AdvanceClamped(-100));
            assert_eq!((*cpi).twopass_frame.stats_in, buf_ctx.stats_in_start);
            // InputStats { lap: true } with null frame_stats_arr must panic cleanly.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host2.stats_op(p2core::StatsOp::InputStats { lap: true });
            }))
            .is_err());

            drop(Box::from_raw(cpi.cast::<MaybeUninit<AV1_COMP>>()));
            drop(Box::from_raw(ppi.cast::<MaybeUninit<AV1_PRIMARY>>()));
        }
    }

    #[test]
    fn raw_pass2_host_centralized_rule_a_guards_miri_safe() {
        use p2core::Pass2Host;

        let ppi =
            Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed())).cast::<AV1_PRIMARY>();
        let cpi = Box::into_raw(Box::new(MaybeUninit::<AV1_COMP>::zeroed())).cast::<AV1_COMP>();
        // SAFETY: `ppi` and `cpi` are exclusively owned by this test.
        unsafe {
            (*cpi).ppi = ppi;
            let mut host = raw_host::RawPass2Host::new(cpi);

            // 1. Null `stats_buf_ctx` in `with_all_stats_and_smooth_buf` yields empty slice cleanly.
            let mut called = false;
            host.with_all_stats_and_smooth_buf(|stats, smooth| {
                assert!(stats.is_empty());
                assert!(smooth.is_some_and(|s| s.is_empty()));
                called = true;
            });
            assert!(called);

            // 2. Null `lookahead` in `DetectAppForcedKey`, `LookaheadDepth`, `LookaheadPopSz`,
            //    and `SceneDetectLagPair` panics cleanly.
            for call in [
                p2core::ExtCall::DetectAppForcedKey,
                p2core::ExtCall::LookaheadDepth,
                p2core::ExtCall::LookaheadPopSz,
                p2core::ExtCall::SceneDetectLagPair(1),
                p2core::ExtCall::InternalMemError(c"oom"),
            ] {
                assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    host.call_ext(call);
                }))
                .is_err());
            }

            drop(Box::from_raw(cpi.cast::<MaybeUninit<AV1_COMP>>()));
            drop(Box::from_raw(ppi.cast::<MaybeUninit<AV1_PRIMARY>>()));
        }
    }
}
