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

use ::core::ffi::c_void;
use ::core::mem::{size_of, MaybeUninit};
use ::core::ptr;
use ::core::slice;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::fclamp;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::av1::encoder::encode_strategy::is_forced_keyframe_pending;
use crate::av1::encoder::encoder::{
    av1_new_framerate, frame_is_kf_gf_arf, get_frame_update_type, has_no_stats_stage,
    is_altref_enabled, is_lossless_requested, is_one_pass_rt_lag_params, is_stat_consumption_stage,
    is_stat_consumption_stage_twopass,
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
    av1_convert_qindex_to_q, av1_rc_scene_detection_onepass_rt, av1_rc_set_frame_target,
};
use crate::av1::encoder::rc_utils::av1_get_gfu_boost_projection_factor;
use crate::av1::encoder::temporal_filter::{av1_tf_info_filtering, av1_tf_info_reset};
use crate::av1::encoder::tpl_model::{av1_tpl_preload_rc_estimate, av1_tpl_setup_stats};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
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
    use ::core::mem::MaybeUninit;

    use super::{
        ACT_AREA_CORRECTION, BOOST_FACTOR, DEFAULT_ZM_FACTOR, ERROR_SPIKE, ERR_CHANGE_THRESHOLD,
        ERR_DIVISOR, GF_MAX_BOOST, GF_MIN_BOOST, HALF_FILT_LEN, HALF_WIN, HIGH_UNDERSHOOT_RATIO,
        II_IMPROVEMENT_THRESHOLD, INTRA_PART, INTRA_VS_INTER_THRESH, KF_II_ERR_THRESHOLD,
        KF_II_MAX, LOW_CODED_ERR_PER_MB, LOW_SR_DIFF_TRHESH, MAX_ACTIVE_AREA, MINQ_ADJ_LIMIT,
        MINQ_ADJ_LIMIT_CQ, MIN_ACTIVE_AREA, MIN_DECAY_FACTOR, MIN_INTRA_LEVEL,
        NCOUNT_FRAME_II_THRESH, VERY_LOW_II, VERY_LOW_INTER_THRESH, WINDOW_SIZE,
    };
    use crate::aom_dsp::aom_dsp_common::{clamp, fclamp};
    use crate::av1::common::av1_common_int::is_valid_seq_level_idx;
    use crate::av1::encoder::level::{av1_get_max_bitrate_for_level, is_in_operating_point};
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
        peek_future: impl Fn(i32) -> Option<FIRSTPASS_STATS>,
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
}

// =============================================================================
// Narrow unsafe FFI shims and libaom encoder orchestration
// =============================================================================

// SAFETY: When `ctx` is non-null and `stats_in_start < stats_in_end`, the range
// `[stats_in_start, stats_in_end)` points to initialized `FIRSTPASS_STATS` readable for `'a`.
#[inline]
unsafe fn stats_slice_from_ctx<'a>(ctx: *const STATS_BUFFER_CTX) -> &'a [FIRSTPASS_STATS] {
    if ctx.is_null() {
        return &[];
    }
    let start = (*ctx).stats_in_start;
    let end = (*ctx).stats_in_end;
    if start.is_null() || end.is_null() || end <= start {
        return &[];
    }
    // SAFETY: Caller guarantees `[start, end)` is valid and initialized for `'a`.
    slice::from_raw_parts(start, end.offset_from(start) as usize)
}

// SAFETY: `frame_info`, `twopass`, `oxcf`, `(*twopass).stats_buf_ctx`, and `this_frame`
// are valid pointers (with `total_stats` optionally null).
unsafe fn calculate_modified_err(
    frame_info: *const FRAME_INFO,
    twopass: *const TWO_PASS,
    oxcf: *const AV1EncoderConfig,
    this_frame: *const FIRSTPASS_STATS,
) -> f64 {
    let total_ptr = (*(*twopass).stats_buf_ctx).total_stats;
    // SAFETY: `total_ptr` is null-checked; `this_frame` is valid per caller contract.
    let total_ref = if total_ptr.is_null() {
        None
    } else {
        Some(&*total_ptr)
    };
    core::calculate_modified_err_new(
        (*frame_info).mb_rows,
        total_ref,
        &*this_frame,
        (*oxcf).rc_cfg.vbrbias,
        (*twopass).modified_error_min,
        (*twopass).modified_error_max,
    )
}

// SAFETY: `p_frame` is a valid writable pointer to `TWO_PASS_FRAME`.
#[inline]
unsafe fn reset_fpf_position(p_frame: *mut TWO_PASS_FRAME, position: *const FIRSTPASS_STATS) {
    (*p_frame).stats_in = position;
}

// SAFETY: `p`, `(*p).stats_buf_ctx`, `p_frame`, and `fps` are valid pointers.
#[inline]
unsafe fn input_stats(
    p: *mut TWO_PASS,
    p_frame: *mut TWO_PASS_FRAME,
    fps: *mut FIRSTPASS_STATS,
) -> bool {
    if (*p_frame).stats_in >= (*(*p).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS {
        return false;
    }
    *fps = *(*p_frame).stats_in;
    (*p_frame).stats_in = (*p_frame).stats_in.offset(1);
    true
}

// SAFETY: `p`, `(*p).stats_buf_ctx`, `p_frame`, `fps`, and `(*p).frame_stats_arr[0..=1]`
// are valid pointers for the remaining stats count.
unsafe fn input_stats_lap(
    p: *mut TWO_PASS,
    p_frame: *mut TWO_PASS_FRAME,
    fps: *mut FIRSTPASS_STATS,
) -> bool {
    let ctx = (*p).stats_buf_ctx;
    if (*p_frame).stats_in >= (*ctx).stats_in_end as *const FIRSTPASS_STATS {
        return false;
    }
    *fps = *(*p_frame).stats_in;
    let remaining_minus_1 = ((*ctx).stats_in_end.offset_from((*p_frame).stats_in) - 1) as usize;
    // SAFETY: `frame_stats_arr[0]` and `[1]` overlap within the LAP stats array;
    // `ptr::copy` handles overlapping moves safely.
    ptr::copy(
        (*p).frame_stats_arr[1],
        (*p).frame_stats_arr[0],
        remaining_minus_1,
    );
    (*ctx).stats_in_end = (*ctx).stats_in_end.offset(-1);
    true
}

// SAFETY: `p`, `(*p).stats_buf_ctx`, and `p_frame` are valid pointers.
#[inline]
unsafe fn read_frame_stats(
    p: *const TWO_PASS,
    p_frame: *const TWO_PASS_FRAME,
    offset: i32,
) -> *const FIRSTPASS_STATS {
    let ctx = (*p).stats_buf_ctx;
    let target = (*p_frame).stats_in.offset(offset as isize);
    if (offset >= 0 && target >= (*ctx).stats_in_end as *const FIRSTPASS_STATS)
        || (offset < 0 && target < (*ctx).stats_in_start as *const FIRSTPASS_STATS)
    {
        return ptr::null();
    }
    target
}

// SAFETY: `twopass`, `(*twopass).stats_buf_ctx`, and `twopass_frame` are valid pointers.
#[inline]
unsafe fn detect_flash(
    twopass: *const TWO_PASS,
    twopass_frame: *const TWO_PASS_FRAME,
    offset: i32,
) -> bool {
    let next_frame = read_frame_stats(twopass, twopass_frame, offset);
    !next_frame.is_null()
        && (*next_frame).pcnt_second_ref > (*next_frame).pcnt_inter
        && (*next_frame).pcnt_second_ref >= 0.5
}

// SAFETY: `firstpass_info` is a valid raw pointer to `FIRSTPASS_INFO` (never reborrowed
// as `&FIRSTPASS_INFO` so `stats_buf -> static_stats_buf` provenance is preserved).
unsafe fn detect_transition_to_still(
    firstpass_info: *const FIRSTPASS_INFO,
    next_stats_index: i32,
    min_gf_interval: i32,
    frame_interval: i32,
    still_interval: i32,
    loop_decay_rate: f64,
    last_decay_rate: f64,
) -> bool {
    if frame_interval > min_gf_interval && loop_decay_rate >= 0.999 && last_decay_rate < 0.9 {
        let stats_left = av1_firstpass_info_future_count(firstpass_info, next_stats_index);
        if stats_left >= still_interval {
            let mut j = 0;
            while j < still_interval {
                let stats = av1_firstpass_info_peek(firstpass_info, next_stats_index + j);
                if (*stats).pcnt_inter - (*stats).pcnt_motion < 0.999 {
                    break;
                }
                j += 1;
            }
            return j == still_interval;
        }
    }
    false
}

// SAFETY: `cpi` and its `ppi` and `common.seq_params` pointers are valid.
unsafe fn get_twopass_worst_quality(
    cpi: *mut AV1_COMP,
    av_frame_err: f64,
    mut inactive_zone: f64,
    av_target_bandwidth: i32,
) -> i32 {
    let rc = &raw const (*cpi).rc;
    let oxcf = &raw const (*cpi).oxcf;
    let rc_cfg = &raw const (*oxcf).rc_cfg;
    inactive_zone = fclamp(inactive_zone, 0.0, 0.9999);
    let use_smaller_enumerator = (*(*cpi).ppi).p_rc.total_actual_bits == 0;
    if av_target_bandwidth <= 0 {
        return (*rc).worst_quality;
    }
    let num_mbs = if u32::from((*oxcf).resize_cfg.resize_mode) != RESIZE_NONE {
        (*cpi).initial_mbs
    } else {
        (*cpi).common.mi_params.MBs
    };
    let active_mbs = (num_mbs - (num_mbs as f64 * inactive_zone) as i32).max(1);
    let av_err_per_mb = av_frame_err / (1.0 - inactive_zone);
    let target_norm_bits_per_mb =
        ((av_target_bandwidth as u64) << BPER_MB_NORMBITS).wrapping_div(active_mbs as u64);
    let rate_err_tol = (*rc_cfg).under_shoot_pct.min((*rc_cfg).over_shoot_pct);

    // SAFETY: Project individual fields of `twopass` / `p_rc` rather than taking `&mut TWO_PASS`.
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let p_rc = &raw const (*(*cpi).ppi).p_rc;
    let mut bpm_factor = (*twopass).bpm_factor;
    core::update_bpm_factor(
        &mut bpm_factor,
        rate_err_tol,
        (*p_rc).rate_error_estimate,
        (*twopass).bits_left,
        (*p_rc).total_actual_bits,
        (*p_rc).vbr_bits_off_target,
        (*p_rc).bits_off_target,
        (*twopass).rolling_arf_group_actual_bits,
        (*twopass).rolling_arf_group_target_bits,
        (*(*cpi).ppi).lap_enabled != 0,
    );
    (*twopass).bpm_factor = bpm_factor;

    let baseline_gf_interval = (*p_rc).baseline_gf_interval - 1;
    let cur_arf_stats =
        av1_firstpass_info_peek(&raw const (*twopass).firstpass_info, baseline_gf_interval);
    let lower_qindex_on_static_frame =
        !cur_arf_stats.is_null() && (*cur_arf_stats).coded_error < 2.0 * av_err_per_mb;
    let bit_depth = (*(*cpi).common.seq_params).bit_depth;
    let mut q = core::find_qindex_by_rate_with_correction(
        target_norm_bits_per_mb,
        av_err_per_mb,
        lower_qindex_on_static_frame,
        bpm_factor,
        rate_err_tol,
        (*rc).best_quality,
        (*rc).worst_quality,
        use_smaller_enumerator,
        inactive_zone,
        |mid| av1_convert_qindex_to_q(mid, bit_depth),
    );
    if (*rc_cfg).mode == AOM_CQ {
        q = q.max((*rc_cfg).cq_level);
    }
    q
}

// SAFETY: `twopass`, `(*twopass).stats_buf_ctx`, `twopass_frame`, `p_rc`, and `frame_info`
// are valid pointers; when `project_gfu_boost != 0`, output count pointers are non-null.
pub unsafe extern "C-unwind" fn av1_calc_arf_boost(
    twopass: *const TWO_PASS,
    twopass_frame: *const TWO_PASS_FRAME,
    p_rc: *const PRIMARY_RATE_CONTROL,
    frame_info: *mut FRAME_INFO,
    offset: i32,
    f_frames: i32,
    b_frames: i32,
    num_fpstats_used: *mut i32,
    num_fpstats_required: *mut i32,
    project_gfu_boost: i32,
    scale_max_boost: bool,
) -> i32 {
    if !num_fpstats_used.is_null() {
        *num_fpstats_used = 0;
    }
    if project_gfu_boost != 0 {
        c_assert!(
            !num_fpstats_required.is_null(),
            c"num_fpstats_required != NULL",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            816,
            c"av1_calc_arf_boost"
        );
        c_assert!(
            !num_fpstats_used.is_null(),
            c"num_fpstats_used != NULL",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            817,
            c"av1_calc_arf_boost"
        );
    }
    let ctx = (*twopass).stats_buf_ctx;
    // SAFETY: `ctx` holds the active stats range `[stats_in_start, stats_in_end)`.
    let stats = stats_slice_from_ctx(ctx);
    let cur_idx = if stats.is_empty() {
        0
    } else {
        (*twopass_frame).stats_in.offset_from((*ctx).stats_in_start)
    };
    let lq = av1_convert_qindex_to_q(
        (*p_rc).avg_frame_qindex[INTER_FRAME as usize],
        (*frame_info).bit_depth,
    );
    let (arf_boost, used, required) = core::calc_arf_boost_core(
        stats,
        cur_idx,
        lq,
        (*frame_info).frame_width,
        (*frame_info).frame_height,
        (*frame_info).mb_rows,
        (*p_rc).baseline_gf_interval,
        offset,
        f_frames,
        b_frames,
        project_gfu_boost != 0,
        scale_max_boost,
        |min_f, max_f, frames| av1_get_gfu_boost_projection_factor(min_f, max_f, frames),
    );
    if !num_fpstats_used.is_null() {
        *num_fpstats_used = used;
    }
    if project_gfu_boost != 0 {
        *num_fpstats_required = required;
    }
    arf_boost
}

// SAFETY: `cpi`, `(*cpi).common.seq_params`, `(*cpi).ppi`, and `rc` are valid pointers.
unsafe fn adjust_boost_bits_for_target_level(
    cpi: *const AV1_COMP,
    rc: *mut RATE_CONTROL,
    bits_assigned: i32,
    group_bits: i64,
    frame_type: i32,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let seq_params = (*cm).seq_params;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    let mut kf_boost = (*p_rc).kf_boost;
    let mut gfu_boost = (*p_rc).gfu_boost;
    // SAFETY: `operating_point_idc` and `target_seq_level_idx` are initialized `[_; 32]` arrays.
    let result = core::adjust_boost_bits_for_target_level_core(
        (*seq_params).operating_points_cnt_minus_1,
        &(*seq_params).operating_point_idc,
        &(*(*cpi).ppi).level_params.target_seq_level_idx,
        (*seq_params).tier[0] as i32,
        (*seq_params).profile,
        (*cm).temporal_layer_id,
        (*cm).spatial_layer_id,
        (*cpi).framerate,
        (*rc).frames_to_key,
        (*p_rc).baseline_gf_interval,
        &mut kf_boost,
        &mut gfu_boost,
        bits_assigned,
        group_bits,
        frame_type,
    );
    (*p_rc).kf_boost = kf_boost;
    (*p_rc).gfu_boost = gfu_boost;
    result
}

// SAFETY: `cpi`, `(*cpi).ppi`, `(*(*cpi).ppi).twopass.stats_buf_ctx`, and `gf_stats` are valid.
unsafe fn detect_gf_cut(
    cpi: *mut AV1_COMP,
    frame_index: i32,
    cur_start: i32,
    flash_detected: bool,
    active_max_gf_interval: i32,
    active_min_gf_interval: i32,
    gf_stats: &GF_GROUP_STATS,
) -> bool {
    let rc = &raw const (*cpi).rc;
    let twopass = &raw const (*(*cpi).ppi).twopass;
    let cm = &raw const (*cpi).common;
    let mv_ratio_accumulator_thresh = ((*cm).height + (*cm).width) as f64 / 4.0;
    if !flash_detected {
        let index = (*cpi)
            .twopass_frame
            .stats_in
            .offset_from((*(*twopass).stats_buf_ctx).stats_in_start) as i32;
        if detect_transition_to_still(
            &raw const (*twopass).firstpass_info,
            index,
            (*rc).min_gf_interval,
            frame_index - cur_start,
            5,
            gf_stats.loop_decay_rate,
            gf_stats.last_loop_decay_rate,
        ) {
            return true;
        }
    }
    if frame_index - cur_start >= active_min_gf_interval
        && (*rc).frames_to_key - frame_index >= (*rc).min_gf_interval
        && ((frame_index - cur_start) & 0x1) != 0
        && !flash_detected
        && (gf_stats.mv_ratio_accumulator > mv_ratio_accumulator_thresh
            || gf_stats.abs_mv_in_out_accumulator > ARF_ABS_ZOOM_THRESH)
    {
        return true;
    }
    if frame_index - cur_start >= active_max_gf_interval + 1
        && (u32::from((*cpi).oxcf.mode) != REALTIME
            || !core::is_almost_static(
                gf_stats.zero_motion_accumulator,
                (*twopass).kf_zeromotion_pct,
                (*(*cpi).ppi).lap_enabled != 0,
            ))
    {
        return true;
    }
    false
}

// SAFETY: `cpi` and `frame_params` are valid pointers.
unsafe fn is_shorter_gf_interval_better(
    cpi: *mut AV1_COMP,
    frame_params: *const EncodeFrameParams,
) -> bool {
    let rc = &raw const (*cpi).rc;
    let p_rc = &raw const (*(*cpi).ppi).p_rc;
    let gop_length_decision_method = (*cpi).sf.tpl_sf.gop_length_decision_method;
    let mut shorten_gf_interval = false;
    av1_tpl_preload_rc_estimate(cpi, frame_params);
    if gop_length_decision_method == 2 {
        shorten_gf_interval = ((*p_rc).gfu_boost as f64)
            < ((*p_rc).num_stats_used_for_gfu_boost * GF_MIN_BOOST) as f64 * 1.4
            && av1_tpl_setup_stats(cpi, 3, frame_params) == 0;
    } else {
        let mut do_complete_tpl = true;
        let gf_group = &raw const (*(*cpi).ppi).gf_group;
        let is_temporal_filter_enabled = (*rc).frames_since_key > 0 && (*gf_group).arf_index > -1;
        if gop_length_decision_method == 1 {
            let gop_length_eval = av1_tpl_setup_stats(cpi, 2, frame_params);
            if gop_length_eval != 2 {
                do_complete_tpl = false;
                shorten_gf_interval = gop_length_eval == 0;
            }
        }
        if do_complete_tpl {
            shorten_gf_interval = av1_tpl_setup_stats(cpi, 1, frame_params) == 0;
            if is_temporal_filter_enabled && !shorten_gf_interval {
                (*cpi).skip_tpl_setup_stats = 1;
            }
        }
    }
    shorten_gf_interval
}

// SAFETY: `stats_start` is valid for `total_frames` initialized entries, `regions`
// is valid for at least `total_frames` writable entries, and `total_regions` is writable.
unsafe fn identify_regions(
    stats_start: *const FIRSTPASS_STATS,
    total_frames: i32,
    offset: i32,
    regions: *mut REGIONS,
    total_regions: *mut i32,
) -> i32 {
    if total_frames <= 1 {
        return 0;
    }
    let n = total_frames as usize;
    let temp_regions = aom_malloc(n.wrapping_mul(size_of::<REGIONS>())) as *mut REGIONS;
    let filt_intra_err = aom_calloc(n, size_of::<f64>()) as *mut f64;
    let filt_coded_err = aom_calloc(n, size_of::<f64>()) as *mut f64;
    let grad_coded = aom_calloc(n, size_of::<f64>()) as *mut f64;
    if temp_regions.is_null()
        || filt_intra_err.is_null()
        || filt_coded_err.is_null()
        || grad_coded.is_null()
    {
        aom_free(temp_regions as *mut c_void);
        aom_free(filt_intra_err as *mut c_void);
        aom_free(filt_coded_err as *mut c_void);
        aom_free(grad_coded as *mut c_void);
        return -1;
    }
    // SAFETY: Zero-initialize `temp_regions` before forming `&mut [REGIONS]` so all
    // fields (including `avg_noise_var`, which `analyze_region` accumulates into) are init.
    ptr::write_bytes(temp_regions, 0, n);
    // SAFETY: All pointers are non-null, properly aligned, disjoint, and initialized for `n`.
    let stats_slice = slice::from_raw_parts(stats_start, n);
    let regions_slice = slice::from_raw_parts_mut(regions, n);
    let temp_slice = slice::from_raw_parts_mut(temp_regions, n);
    let filt_intra_slice = slice::from_raw_parts_mut(filt_intra_err, n);
    let filt_coded_slice = slice::from_raw_parts_mut(filt_coded_err, n);
    let grad_slice = slice::from_raw_parts_mut(grad_coded, n);

    *total_regions = core::identify_regions_core(
        stats_slice,
        offset,
        regions_slice,
        temp_slice,
        filt_intra_slice,
        filt_coded_slice,
        grad_slice,
    );

    aom_free(temp_regions as *mut c_void);
    aom_free(filt_intra_err as *mut c_void);
    aom_free(filt_coded_err as *mut c_void);
    aom_free(grad_coded as *mut c_void);
    0
}

// SAFETY: `cpi` and its `ppi` pointers are valid.
unsafe fn calculate_gf_length(cpi: *mut AV1_COMP, max_gop_length: i32, mut max_intervals: i32) {
    let rc = &raw mut (*cpi).rc;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let mut next_frame = core::ZERO_FP_STATS;
    let start_pos = (*cpi).twopass_frame.stats_in;
    let stats = start_pos.offset(-(i32::from((*rc).frames_since_key == 0) as isize));
    let f_w = (*cpi).common.width;
    let f_h = (*cpi).common.height;

    if has_no_stats_stage(cpi) != 0 {
        let interval = (*rc).max_gf_interval.min(max_gop_length);
        let gf_intervals = slice::from_raw_parts_mut(
            (&raw mut (*p_rc).gf_intervals).cast::<i32>(),
            MAX_NUM_GF_INTERVALS as usize,
        );
        for slot in gf_intervals {
            *slot = interval;
        }
        (*p_rc).cur_gf_index = 0;
        (*rc).intervals_till_gf_calculate_due = MAX_NUM_GF_INTERVALS;
        return;
    }

    let active_min_gf_interval = (*rc).min_gf_interval;
    let active_max_gf_interval = (*rc).max_gf_interval.min(max_gop_length);
    let min_shrink_int = active_min_gf_interval.max(6);
    let mut i = i32::from((*rc).frames_since_key == 0);
    if (*(*cpi).ppi).lap_enabled != 0 {
        max_intervals = 1;
    }
    let mut count_cuts = 1i32;
    let mut cur_start = -1 + i32::from((*(*cpi).ppi).gf_state.arf_gf_boost_lst == 0);
    let mut cut_pos = [0i32; 16];
    cut_pos[0] = -1;
    let mut gf_stats = core::init_gf_stats();

    while count_cuts < max_intervals + 1 {
        let cut_here: i32 = if i >= (*rc).frames_to_key {
            2
        } else if i - cur_start >= (*rc).static_scene_max_gf_interval {
            1
        } else if !input_stats(twopass, &raw mut (*cpi).twopass_frame, &raw mut next_frame) {
            2
        } else {
            let flash_detected = detect_flash(twopass, &raw const (*cpi).twopass_frame, 0);
            core::accumulate_next_frame_stats(
                &next_frame,
                flash_detected,
                (*rc).frames_since_key,
                i,
                &mut gf_stats,
                f_w,
                f_h,
            );
            i32::from(detect_gf_cut(
                cpi,
                i,
                cur_start,
                flash_detected,
                active_max_gf_interval,
                active_min_gf_interval,
                &gf_stats,
            ))
        };

        if cut_here != 0 {
            let ori_last = i - 1;
            let offset = (*rc).frames_since_key - (*p_rc).regions_offset;
            let num_regions = (*p_rc).num_regions;
            let regions_slice = if num_regions > 0 {
                // SAFETY: `p_rc.regions` has 150 initialized `REGIONS` elements; `num_regions <= 150`.
                slice::from_raw_parts(
                    (&raw const (*p_rc).regions).cast::<REGIONS>(),
                    num_regions as usize,
                )
            } else {
                &[]
            };
            let ctx = (*twopass).stats_buf_ctx;
            // SAFETY: `stats_in_start..stats_in_end` is valid and initialized.
            let all_stats = stats_slice_from_ctx(ctx);
            let stats_base_idx = if all_stats.is_empty() {
                0
            } else {
                stats.offset_from((*ctx).stats_in_start)
            };
            let cur_last = core::refine_gf_cut_with_regions(
                regions_slice,
                all_stats,
                stats_base_idx,
                offset,
                cur_start,
                ori_last,
                active_min_gf_interval,
                active_max_gf_interval,
                min_shrink_int,
            );
            cut_pos[count_cuts as usize] = cur_last;
            count_cuts += 1;
            (*cpi).twopass_frame.stats_in = start_pos.offset(cur_last as isize);
            cur_start = cur_last;
            let cur_region_idx = core::find_regions_index(regions_slice, cur_start + 1 + offset);
            if cur_region_idx >= 0
                && regions_slice[cur_region_idx as usize].type_0 == SCENECUT_REGION
            {
                cur_start += 1;
            }
            i = cur_last;
            if cut_here > 1 && cur_last == ori_last {
                break;
            }
            gf_stats = core::init_gf_stats();
        }
        i += 1;
    }

    (*rc).intervals_till_gf_calculate_due = count_cuts - 1;
    for n in 1..count_cuts as usize {
        (*p_rc).gf_intervals[n - 1] = cut_pos[n] - cut_pos[n - 1];
    }
    (*p_rc).cur_gf_index = 0;
    (*cpi).twopass_frame.stats_in = start_pos;
}

// SAFETY: `cpi` and `(*cpi).ppi` are valid pointers.
unsafe fn correct_frames_to_key(cpi: *mut AV1_COMP) {
    let lookahead_size = av1_lookahead_depth((*(*cpi).ppi).lookahead, (*cpi).compressor_stage);
    if lookahead_size < av1_lookahead_pop_sz((*(*cpi).ppi).lookahead, (*cpi).compressor_stage) {
        c_assert!(
            !((*cpi).oxcf.pass != AOM_RC_ONE_PASS && (*(*cpi).ppi).frames_left > 0)
                || lookahead_size == (*(*cpi).ppi).frames_left,
            c"IMPLIES(cpi->oxcf.pass != AOM_RC_ONE_PASS && cpi->ppi->frames_left > 0, lookahead_size == cpi->ppi->frames_left)",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            2242,
            c"correct_frames_to_key"
        );
        (*cpi).rc.frames_to_key = (*cpi).rc.frames_to_key.min(lookahead_size);
    } else if (*(*cpi).ppi).frames_left > 0 {
        (*cpi).rc.frames_to_key = (*cpi).rc.frames_to_key.min((*(*cpi).ppi).frames_left);
    }
}

// SAFETY: `cpi` and `(*cpi).ppi` are valid pointers.
unsafe fn define_gf_group_pass0(cpi: *mut AV1_COMP, is_final_pass: i32) {
    let rc = &raw mut (*cpi).rc;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    let gf_group = &raw mut (*(*cpi).ppi).gf_group;
    let oxcf = &raw const (*cpi).oxcf;
    let gf_cfg = &raw const (*oxcf).gf_cfg;

    (*p_rc).baseline_gf_interval = (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize];
    (*rc).intervals_till_gf_calculate_due -= 1;
    (*p_rc).cur_gf_index += 1;
    correct_frames_to_key(cpi);
    if (*p_rc).baseline_gf_interval > (*rc).frames_to_key {
        (*p_rc).baseline_gf_interval = (*rc).frames_to_key;
    }
    (*p_rc).gfu_boost = DEFAULT_GF_BOOST;
    (*p_rc).constrained_gf_group = i32::from((*p_rc).baseline_gf_interval >= (*rc).frames_to_key);
    (*gf_group).max_layer_depth_allowed =
        if (*gf_cfg).gf_max_pyr_height == 0 || (*gf_cfg).gf_min_pyr_height == 0 {
            1
        } else {
            (*gf_cfg).gf_max_pyr_height
        };
    let thresh_sad = (8 * 64 * 64) as u64;
    if (*p_rc).baseline_gf_interval > (*gf_cfg).lag_in_frames
        || is_altref_enabled((*gf_cfg).lag_in_frames, (*gf_cfg).enable_auto_arf) == 0
        || (*p_rc).baseline_gf_interval < (*rc).min_gf_interval
        || (*rc).frame_source_sad_lag[0] > thresh_sad
    {
        (*gf_group).max_layer_depth_allowed = 0;
    }
    av1_gop_setup_structure(cpi, is_final_pass);
    for cur_index in 0..(*gf_group).size as usize {
        let cur_update_type = (*gf_group).update_type[cur_index];
        let target = if (*oxcf).rc_cfg.mode == AOM_CBR {
            if u32::from(cur_update_type) == KF_UPDATE {
                av1_calc_iframe_target_size_one_pass_cbr(cpi)
            } else {
                av1_calc_pframe_target_size_one_pass_cbr(cpi, cur_update_type)
            }
        } else if u32::from(cur_update_type) == KF_UPDATE {
            av1_calc_iframe_target_size_one_pass_vbr(cpi)
        } else {
            av1_calc_pframe_target_size_one_pass_vbr(cpi, cur_update_type)
        };
        (*gf_group).bit_allocation[cur_index] = target;
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, `next_frame`, `start_pos`, `gf_stats`, and `idx` are valid.
#[allow(clippy::too_many_arguments)]
unsafe fn accumulate_gop_stats(
    cpi: *mut AV1_COMP,
    is_intra_only: i32,
    f_w: i32,
    f_h: i32,
    next_frame: &mut FIRSTPASS_STATS,
    start_pos: *const FIRSTPASS_STATS,
    gf_stats: &mut GF_GROUP_STATS,
    idx: &mut i32,
) {
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let p_rc = &raw const (*(*cpi).ppi).p_rc;
    let rc = &raw const (*cpi).rc;
    let frame_info = &raw const (*cpi).frame_info;
    let oxcf = &raw const (*cpi).oxcf;
    *gf_stats = core::init_gf_stats();
    *next_frame = core::ZERO_FP_STATS;

    let gop_len = (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize];
    let mut i = is_intra_only;
    while i < gop_len {
        if !input_stats(twopass, &raw mut (*cpi).twopass_frame, next_frame) {
            break;
        }
        let mod_frame_err = calculate_modified_err(frame_info, twopass, oxcf, next_frame);
        core::accumulate_this_frame_stats(next_frame, mod_frame_err, gf_stats);
        i += 1;
    }
    reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
    i = is_intra_only;
    let _ = input_stats(twopass, &raw mut (*cpi).twopass_frame, next_frame);
    while i < gop_len {
        if !input_stats(twopass, &raw mut (*cpi).twopass_frame, next_frame) {
            break;
        }
        let flash_detected = detect_flash(twopass, &raw const (*cpi).twopass_frame, 0);
        core::accumulate_next_frame_stats(
            next_frame,
            flash_detected,
            (*rc).frames_since_key,
            i,
            gf_stats,
            f_w,
            f_h,
        );
        i += 1;
    }
    core::average_gf_stats(gop_len, gf_stats);
    *idx = gop_len;
}

// SAFETY: `cpi`, `(*cpi).ppi`, `rc`, and `gf_group` are valid pointers.
pub unsafe extern "C-unwind" fn av1_gop_bit_allocation(
    cpi: *const AV1_COMP,
    rc: *mut RATE_CONTROL,
    gf_group: *mut GF_GROUP,
    is_key_frame: i32,
    use_arf: i32,
    gf_group_bits: i64,
) {
    let p_rc = &raw const (*(*cpi).ppi).p_rc;
    let mut gf_arf_bits = core::calculate_boost_bits(
        (*p_rc).baseline_gf_interval - i32::from((*rc).frames_since_key == 0),
        (*p_rc).gfu_boost,
        gf_group_bits,
    );
    gf_arf_bits = adjust_boost_bits_for_target_level(cpi, rc, gf_arf_bits, gf_group_bits, 1);
    // SAFETY: `gf_group` is a valid exclusive pointer to `GF_GROUP`.
    core::allocate_gf_group_bits(
        &mut *gf_group,
        (*p_rc).baseline_gf_interval,
        (*rc).frames_since_key,
        gf_group_bits,
        gf_arf_bits,
        is_key_frame != 0,
        use_arf != 0,
    );
}

// SAFETY: `cpi`, `(*cpi).ppi`, `start_pos`, and `gf_stats` are valid.
#[allow(clippy::too_many_arguments)]
unsafe fn set_gop_bits_boost(
    cpi: *mut AV1_COMP,
    i: i32,
    is_intra_only: i32,
    is_final_pass: i32,
    use_alt_ref: i32,
    alt_offset: i32,
    start_pos: *const FIRSTPASS_STATS,
    gf_stats: &mut GF_GROUP_STATS,
) {
    let cm = &raw const (*cpi).common;
    let rc = &raw mut (*cpi).rc;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let gf_group = &raw mut (*(*cpi).ppi).gf_group;
    let frame_info = &raw mut (*cpi).frame_info;
    let oxcf = &raw const (*cpi).oxcf;
    let rc_cfg = &raw const (*oxcf).rc_cfg;

    if u32::from((*oxcf).mode) != REALTIME {
        let stats_in_backup = (*cpi).twopass_frame;
        let mut gfu_boost_sum = 0;
        let mut gfu_count = 0;
        let mut accumulate_i = 0;
        if (*rc).frames_since_key == 0 {
            for k in 0..MAX_NUM_GF_INTERVALS as usize {
                let new_i = (*p_rc).gf_intervals[k];
                if new_i == 0 {
                    break;
                }
                let ext_len_new = new_i - if k == 0 { is_intra_only } else { 0 };
                if use_alt_ref != 0 {
                    if accumulate_i >= (*rc).frames_to_key {
                        break;
                    }
                    let rem = (*rc).frames_to_key - accumulate_i - new_i;
                    let forward_frames = rem.clamp(0, ext_len_new.max(0));
                    if k != 0 {
                        let end =
                            (*(*twopass).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS;
                        let advanced = (*cpi).twopass_frame.stats_in.offset(new_i as isize);
                        (*cpi).twopass_frame.stats_in =
                            if advanced >= end { end } else { advanced };
                    }
                    reset_fpf_position(
                        &raw mut (*cpi).twopass_frame,
                        (*cpi).twopass_frame.stats_in,
                    );
                    let gfu_boost_tmp = av1_calc_arf_boost(
                        twopass,
                        &raw const (*cpi).twopass_frame,
                        p_rc,
                        frame_info,
                        alt_offset,
                        forward_frames,
                        ext_len_new,
                        &raw mut (*p_rc).num_stats_used_for_gfu_boost,
                        &raw mut (*p_rc).num_stats_required_for_gfu_boost,
                        (*(*cpi).ppi).lap_enabled,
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
            (*p_rc).gfu_boost_average = gfu_boost_sum / gfu_count;
        }
        (*cpi).twopass_frame = stats_in_backup;
    }

    let ext_len = i - is_intra_only;
    let scale_max_boost = u32::from((*oxcf).mode) != REALTIME;
    if use_alt_ref != 0 {
        let rem = (*rc).frames_to_key - i;
        let forward_frames = if rem >= ext_len {
            ext_len
        } else if rem > 0 {
            rem
        } else {
            0
        };
        (*p_rc).gfu_boost = av1_calc_arf_boost(
            twopass,
            &raw const (*cpi).twopass_frame,
            p_rc,
            frame_info,
            alt_offset,
            forward_frames,
            ext_len,
            &raw mut (*p_rc).num_stats_used_for_gfu_boost,
            &raw mut (*p_rc).num_stats_required_for_gfu_boost,
            (*(*cpi).ppi).lap_enabled,
            scale_max_boost,
        );
    } else {
        reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
        let boost = av1_calc_arf_boost(
            twopass,
            &raw const (*cpi).twopass_frame,
            p_rc,
            frame_info,
            alt_offset,
            ext_len,
            0,
            &raw mut (*p_rc).num_stats_used_for_gfu_boost,
            &raw mut (*p_rc).num_stats_required_for_gfu_boost,
            (*(*cpi).ppi).lap_enabled,
            scale_max_boost,
        );
        (*p_rc).gfu_boost = boost.min(5400);
    }

    (*p_rc).arf_boost_factor = 1.0;
    if use_alt_ref != 0
        && is_lossless_requested(rc_cfg) == 0
        && ((*rc).frames_to_key - ext_len == REDUCE_GF_LENGTH_BY
            || (*rc).frames_to_key - ext_len == 0)
    {
        (*p_rc).arf_boost_factor = LAST_ALR_BOOST_FACTOR;
    }

    reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
    if (*(*cpi).ppi).lap_enabled != 0 {
        gf_stats.gf_group_err = (*p_rc).baseline_gf_interval as f64;
    }
    let max_bits = core::frame_max_bits(
        (*rc).avg_frame_bandwidth,
        (*rc).max_frame_bandwidth,
        (*oxcf).rc_cfg.vbrmax_section,
    );
    (*p_rc).gf_group_bits = core::calculate_total_gf_group_bits(
        max_bits,
        (*p_rc).baseline_gf_interval,
        (*twopass).kf_group_bits,
        (*twopass).kf_group_error_left,
        gf_stats.gf_group_err,
    );

    if (*rc_cfg).mode != AOM_Q && (*p_rc).baseline_gf_interval > 1 && is_final_pass != 0 {
        let vbr_group_bits_per_frame =
            ((*p_rc).gf_group_bits / (*p_rc).baseline_gf_interval as i64) as i32;
        let group_av_err = gf_stats.gf_group_raw_error / (*p_rc).baseline_gf_interval as f64;
        let group_av_skip_pct = gf_stats.gf_group_skip_pct / (*p_rc).baseline_gf_interval as f64;
        let group_av_inactive_zone = gf_stats.gf_group_inactive_zone_rows * 2.0
            / ((*p_rc).baseline_gf_interval as f64 * (*cm).mi_params.mb_rows as f64);
        let tmp_q = get_twopass_worst_quality(
            cpi,
            group_av_err,
            group_av_skip_pct + group_av_inactive_zone,
            vbr_group_bits_per_frame,
        );
        (*rc).active_worst_quality = tmp_q.max((*rc).active_worst_quality >> 1);
    }

    if is_final_pass != 0 {
        (*twopass).kf_group_error_left -= gf_stats.gf_group_err;
    }
    reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
    if (*rc).frames_since_key != 0 {
        let end = (*(*twopass).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS;
        let section_slice = if !start_pos.is_null() && start_pos < end {
            // SAFETY: `[start_pos, end)` is within the initialized first-pass stats buffer.
            slice::from_raw_parts(start_pos, end.offset_from(start_pos) as usize)
        } else {
            &[]
        };
        (*twopass).section_intra_rating =
            core::calculate_section_intra_ratio(section_slice, (*p_rc).baseline_gf_interval) as u32;
    }
    av1_gop_bit_allocation(
        cpi,
        rc,
        gf_group,
        i32::from((*rc).frames_since_key == 0),
        use_alt_ref,
        (*p_rc).gf_group_bits,
    );
    if is_final_pass != 0 {
        (*(*cpi).ppi).gf_state.arf_gf_boost_lst = use_alt_ref;
        (*twopass).rolling_arf_group_target_bits = 1;
        (*twopass).rolling_arf_group_actual_bits = 1;
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `frame_params` are valid pointers.
unsafe fn define_gf_group(
    cpi: *mut AV1_COMP,
    frame_params: *mut EncodeFrameParams,
    is_final_pass: i32,
) {
    let cm = &raw const (*cpi).common;
    let rc = &raw mut (*cpi).rc;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    let oxcf = &raw const (*cpi).oxcf;
    let twopass = &raw const (*(*cpi).ppi).twopass;
    let gf_group = &raw mut (*(*cpi).ppi).gf_group;
    let gf_cfg = &raw const (*oxcf).gf_cfg;
    let rc_cfg = &raw const (*oxcf).rc_cfg;
    let start_pos = (*cpi).twopass_frame.stats_in;
    let f_w = (*cm).width;
    let f_h = (*cm).height;
    let is_intra_only = i32::from((*rc).frames_since_key == 0);

    (*(*cpi).ppi).internal_altref_allowed = i32::from((*gf_cfg).gf_max_pyr_height > 1);
    if is_intra_only == 0 {
        // SAFETY: `gf_group` is a valid exclusive pointer to `GF_GROUP` (all-zeros valid).
        ptr::write_bytes(gf_group, 0, 1);
        (*cpi).gf_frame_index = 0;
    }
    if has_no_stats_stage(cpi) != 0 {
        define_gf_group_pass0(cpi, is_final_pass);
        return;
    }
    if (*(*cpi).ppi).lap_enabled != 0 {
        correct_frames_to_key(cpi);
    }

    let mut next_frame = core::ZERO_FP_STATS;
    let mut gf_stats = core::init_gf_stats();
    let mut i = 0;
    accumulate_gop_stats(
        cpi,
        is_intra_only,
        f_w,
        f_h,
        &mut next_frame,
        start_pos,
        &mut gf_stats,
        &mut i,
    );

    let can_disable_arf = (*gf_cfg).gf_min_pyr_height == 0;
    let active_min_gf_interval = (*rc).min_gf_interval;
    let can_disable_internal_arfs = (*gf_cfg).gf_min_pyr_height <= 1;
    if can_disable_internal_arfs
        && gf_stats.zero_motion_accumulator > MIN_ZERO_MOTION
        && gf_stats.avg_sr_coded_error < MAX_SR_CODED_ERROR as f64
        && gf_stats.avg_raw_err_stdev < MAX_RAW_ERR_VAR as f64
    {
        (*(*cpi).ppi).internal_altref_allowed = 0;
    }

    let use_alt_ref = if can_disable_arf {
        i32::from(
            (*p_rc).use_arf_in_this_kf_group != 0
                && i < (*gf_cfg).lag_in_frames
                && i >= MIN_GF_INTERVAL
                && (u32::from((*oxcf).mode) != REALTIME
                    || !core::is_almost_static(
                        gf_stats.zero_motion_accumulator,
                        (*twopass).kf_zeromotion_pct,
                        (*(*cpi).ppi).lap_enabled != 0,
                    )),
        )
    } else {
        i32::from((*p_rc).use_arf_in_this_kf_group != 0 && i < (*gf_cfg).lag_in_frames && i > 2)
    };
    (*gf_group).max_layer_depth_allowed = if use_alt_ref != 0 {
        (*gf_cfg).gf_max_pyr_height
    } else {
        0
    };

    let mut alt_offset = 0;
    let allow_gf_length_reduction = (((*rc_cfg).mode == AOM_Q && (*rc_cfg).cq_level <= 128)
        || (*(*cpi).ppi).internal_altref_allowed == 0)
        && is_lossless_requested(rc_cfg) == 0;
    if allow_gf_length_reduction && use_alt_ref != 0 {
        let next_gf_len = (*rc).frames_to_key - i;
        let single_overlay_left = next_gf_len == 0 && i > REDUCE_GF_LENGTH_THRESH;
        let unbalanced_gf = i > REDUCE_GF_LENGTH_TO_KEY_THRESH
            && (next_gf_len + 1) < REDUCE_GF_LENGTH_TO_KEY_THRESH
            && next_gf_len + 1 >= (*rc).min_gf_interval;
        if single_overlay_left || unbalanced_gf {
            let roll_back = REDUCE_GF_LENGTH_BY;
            if i - roll_back >= active_min_gf_interval + 1 {
                alt_offset = -roll_back;
                i -= roll_back;
                if is_final_pass != 0 {
                    (*rc).intervals_till_gf_calculate_due = 0;
                }
                (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize] -= roll_back;
                reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
                accumulate_gop_stats(
                    cpi,
                    is_intra_only,
                    f_w,
                    f_h,
                    &mut next_frame,
                    start_pos,
                    &mut gf_stats,
                    &mut i,
                );
            }
        }
    }

    if is_final_pass != 0 {
        (*rc).intervals_till_gf_calculate_due -= 1;
        (*p_rc).cur_gf_index += 1;
    }
    (*p_rc).constrained_gf_group = i32::from(i >= (*rc).frames_to_key);
    (*p_rc).baseline_gf_interval = i;
    (*rc).frames_till_gf_update_due = i;

    av1_gop_setup_structure(cpi, is_final_pass);
    set_gop_bits_boost(
        cpi,
        i,
        is_intra_only,
        is_final_pass,
        use_alt_ref,
        alt_offset,
        start_pos,
        &mut gf_stats,
    );
    (*frame_params).frame_type = if (*rc).frames_since_key == 0 {
        KEY_FRAME as FRAME_TYPE
    } else {
        INTER_FRAME as FRAME_TYPE
    };
    let ut = u32::from((*gf_group).update_type[(*cpi).gf_frame_index as usize]);
    (*frame_params).show_frame = i32::from(!(ut == ARF_UPDATE || ut == INTNL_ARF_UPDATE));
}

// SAFETY: `firstpass_info` is a valid raw pointer to `FIRSTPASS_INFO`.
unsafe fn test_candidate_kf(
    firstpass_info: *const FIRSTPASS_INFO,
    this_stats_index: i32,
    frame_count_so_far: i32,
    rc_mode: aom_rc_mode,
    scenecut_mode: i32,
    num_mbs: i32,
) -> i32 {
    let last_stats = av1_firstpass_info_peek(firstpass_info, this_stats_index - 1);
    let this_stats = av1_firstpass_info_peek(firstpass_info, this_stats_index);
    let next_stats = av1_firstpass_info_peek(firstpass_info, this_stats_index + 1);
    if last_stats.is_null() || this_stats.is_null() || next_stats.is_null() {
        return 0;
    }
    let stats_after = av1_firstpass_info_future_count(firstpass_info, this_stats_index) - 1;
    // SAFETY: `last_stats`, `this_stats`, and `next_stats` are non-null and initialized.
    core::test_candidate_kf_core(
        &*last_stats,
        &*this_stats,
        &*next_stats,
        stats_after,
        frame_count_so_far,
        rc_mode,
        scenecut_mode,
        num_mbs,
        |offset| {
            let p = av1_firstpass_info_peek(firstpass_info, this_stats_index + offset);
            if p.is_null() {
                None
            } else {
                Some(*p)
            }
        },
    )
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `(*(*cpi).ppi).lookahead` are valid pointers.
#[inline]
unsafe fn detect_app_forced_key(cpi: *mut AV1_COMP) -> i32 {
    let lookahead = (*(*cpi).ppi).lookahead;
    is_forced_keyframe_pending(lookahead, (*lookahead).max_sz, (*cpi).compressor_stage)
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `firstpass_info` are valid pointers.
unsafe fn define_kf_interval(
    cpi: *mut AV1_COMP,
    firstpass_info: *const FIRSTPASS_INFO,
    mut num_frames_to_detect_scenecut: i32,
    search_start_idx: i32,
) -> i32 {
    let twopass = &raw const (*(*cpi).ppi).twopass;
    let rc = &raw const (*cpi).rc;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    let oxcf = &raw const (*cpi).oxcf;
    let kf_cfg = &raw const (*oxcf).kf_cfg;
    let mut recent_loop_decay = [1.0f64; 8];
    let mut frames_to_key = search_start_idx;
    let mut frames_since_key = (*rc).frames_since_key + 1;
    let mut scenecut_detected = false;

    let num_frames_to_next_key = detect_app_forced_key(cpi);
    if num_frames_to_detect_scenecut == 0 {
        return if num_frames_to_next_key != -1 {
            num_frames_to_next_key
        } else {
            (*rc).frames_to_key
        };
    }
    if num_frames_to_next_key != -1 {
        num_frames_to_detect_scenecut = num_frames_to_detect_scenecut.min(num_frames_to_next_key);
    }

    let num_mbs = if u32::from((*oxcf).resize_cfg.resize_mode) != RESIZE_NONE {
        (*cpi).initial_mbs
    } else {
        (*cpi).common.mi_params.MBs
    };
    let future_stats_count = av1_firstpass_info_future_count(firstpass_info, 0);
    let mut i = 0i32;

    while frames_to_key < future_stats_count && frames_to_key < num_frames_to_detect_scenecut {
        if (*p_rc).enable_scenecut_detection > 0
            && (*kf_cfg).auto_key
            && (frames_to_key + 1) < future_stats_count
        {
            if frames_since_key >= (*kf_cfg).key_freq_min {
                scenecut_detected = test_candidate_kf(
                    &raw const (*twopass).firstpass_info,
                    frames_to_key,
                    frames_since_key,
                    (*oxcf).rc_cfg.mode,
                    (*p_rc).enable_scenecut_detection,
                    num_mbs,
                ) != 0;
                if scenecut_detected {
                    let mut test_next_gop = false;
                    for idx in 0..32 {
                        let next_stats =
                            av1_firstpass_info_peek(firstpass_info, frames_to_key + idx);
                        if !next_stats.is_null()
                            && (*cpi)
                                .common
                                .current_frame
                                .frame_number
                                .wrapping_add(frames_to_key as u32)
                                .wrapping_add(idx as u32)
                                > 2
                            && (*next_stats).lt_coded_error * 2.5 < (*next_stats).coded_error
                        {
                            test_next_gop = true;
                        }
                    }
                    if !test_next_gop {
                        break;
                    }
                }
            }
            let next_stats = av1_firstpass_info_peek(firstpass_info, frames_to_key + 1);
            // SAFETY: `frames_to_key + 1 < future_stats_count`, so `next_stats` is valid.
            let loop_decay_rate = core::get_prediction_decay_rate(&*next_stats);
            recent_loop_decay[(i % FRAMES_TO_CHECK_DECAY) as usize] = loop_decay_rate;
            let mut decay_accumulator = 1.0;
            for &d in &recent_loop_decay {
                decay_accumulator *= d;
            }
            if frames_since_key >= (*kf_cfg).key_freq_min {
                scenecut_detected = detect_transition_to_still(
                    firstpass_info,
                    frames_to_key + 1,
                    (*rc).min_gf_interval,
                    i,
                    (*kf_cfg).key_freq_max - i,
                    loop_decay_rate,
                    decay_accumulator,
                );
                if scenecut_detected {
                    (*p_rc).use_arf_in_this_kf_group = 0;
                    break;
                }
            }
            frames_to_key += 1;
            frames_since_key += 1;
            if frames_to_key >= 2 * (*kf_cfg).key_freq_max {
                break;
            }
        } else {
            frames_to_key += 1;
            frames_since_key += 1;
        }
        i += 1;
    }

    if (*(*cpi).ppi).lap_enabled != 0 && !scenecut_detected {
        frames_to_key = num_frames_to_next_key;
    }
    frames_to_key
}

// SAFETY: `twopass`, `twopass_frame`, `first_frame`, and `start_position` are valid.
unsafe fn get_kf_group_avg_error(
    twopass: *mut TWO_PASS,
    twopass_frame: *mut TWO_PASS_FRAME,
    first_frame: &FIRSTPASS_STATS,
    start_position: *const FIRSTPASS_STATS,
    frames_to_key: i32,
) -> f64 {
    let mut cur_frame = *first_frame;
    let mut kf_group_avg_error = 0.0;
    reset_fpf_position(twopass_frame, start_position);
    let mut i = 0;
    while i < frames_to_key {
        kf_group_avg_error += cur_frame.coded_error;
        if !input_stats(twopass, twopass_frame, &raw mut cur_frame) {
            break;
        }
        i += 1;
    }
    let num_frames = (i + 1).min(frames_to_key);
    kf_group_avg_error / num_frames as f64
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `avg_frame_stat` are valid pointers.
unsafe fn calc_avg_stats(cpi: *mut AV1_COMP, avg_frame_stat: &mut FIRSTPASS_STATS) -> i32 {
    let rc = &raw const (*cpi).rc;
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let mut cur_frame = core::ZERO_FP_STATS;
    let mut num_frames = 0;
    while num_frames < (*rc).frames_to_key - 1 {
        if !input_stats(twopass, &raw mut (*cpi).twopass_frame, &raw mut cur_frame) {
            break;
        }
        av1_accumulate_stats(avg_frame_stat, &raw const cur_frame);
        num_frames += 1;
    }
    core::average_accumulated_stats(avg_frame_stat, num_frames);
    num_frames
}

// SAFETY: `cpi`, `(*cpi).ppi`, `zero_motion_accumulator`, and `sr_accumulator` are valid.
unsafe fn get_kf_boost_score(
    cpi: *mut AV1_COMP,
    kf_raw_err: f64,
    zero_motion_accumulator: &mut f64,
    sr_accumulator: &mut f64,
    use_avg_stat: bool,
) -> f64 {
    let rc = &raw const (*cpi).rc;
    let p_rc = &raw const (*(*cpi).ppi).p_rc;
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let frame_info = &raw const (*cpi).frame_info;
    let mut frame_stat = core::ZERO_FP_STATS;
    let kf_max_boost = if (*cpi).oxcf.rc_cfg.mode == AOM_Q {
        fclamp(
            (*rc).frames_to_key as f64 * 2.0,
            KF_MIN_FRAME_BOOST,
            KF_MAX_FRAME_BOOST,
        )
    } else {
        KF_MAX_FRAME_BOOST
    };
    let num_stat_used = if use_avg_stat {
        calc_avg_stats(cpi, &mut frame_stat)
    } else {
        0
    };
    let lq = av1_convert_qindex_to_q(
        (*p_rc).avg_frame_qindex[INTER_FRAME as usize],
        (*frame_info).bit_depth,
    );
    let mut boost_score = 0.0;
    let mut i = num_stat_used;
    while i < (*rc).frames_to_key - 1 {
        if !use_avg_stat
            && !input_stats(twopass, &raw mut (*cpi).twopass_frame, &raw mut frame_stat)
        {
            break;
        }
        if i > 0 {
            let zmf = core::get_zero_motion_factor(&frame_stat);
            if zmf < *zero_motion_accumulator {
                *zero_motion_accumulator = zmf;
            }
        } else {
            *zero_motion_accumulator = frame_stat.pcnt_inter - frame_stat.pcnt_motion;
        }
        if *sr_accumulator < kf_raw_err * 1.50 && i <= (*rc).max_gf_interval * 2 {
            let zm_factor = 0.75 + *zero_motion_accumulator / 2.0;
            if i < 2 {
                *sr_accumulator = 0.0;
            }
            let frame_boost = core::calc_kf_frame_boost(
                lq,
                (*frame_info).frame_width,
                (*frame_info).frame_height,
                (*frame_info).mb_rows,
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

// SAFETY: `cpi`, `(*cpi).ppi`, and `this_frame` are valid pointers.
unsafe fn find_next_key_frame(cpi: *mut AV1_COMP, this_frame: *mut FIRSTPASS_STATS) {
    let rc = &raw mut (*cpi).rc;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let gf_group = &raw mut (*(*cpi).ppi).gf_group;
    let frame_info = &raw const (*cpi).frame_info;
    let current_frame = &raw const (*cpi).common.current_frame;
    let oxcf = &raw const (*cpi).oxcf;
    let kf_cfg = &raw const (*oxcf).kf_cfg;
    let first_frame = *this_frame;
    let firstpass_info = &raw const (*twopass).firstpass_info;

    (*rc).frames_since_key = 0;
    (*p_rc).use_arf_in_this_kf_group =
        is_altref_enabled((*oxcf).gf_cfg.lag_in_frames, (*oxcf).gf_cfg.enable_auto_arf);
    // SAFETY: `gf_group` is a valid exclusive pointer to `GF_GROUP`.
    ptr::write_bytes(gf_group, 0, 1);
    (*cpi).gf_frame_index = 0;
    (*rc).frames_till_gf_update_due = 0;

    if has_no_stats_stage(cpi) != 0 {
        let num_frames_to_app_forced_key = detect_app_forced_key(cpi);
        (*p_rc).this_key_frame_forced =
            i32::from((*current_frame).frame_number != 0 && (*rc).frames_to_key == 0);
        (*rc).frames_to_key = if num_frames_to_app_forced_key != -1 {
            num_frames_to_app_forced_key
        } else {
            (*kf_cfg).key_freq_max.max(1)
        };
        correct_frames_to_key(cpi);
        (*p_rc).kf_boost = DEFAULT_KF_BOOST;
        (*gf_group).update_type[0] = KF_UPDATE as FRAME_UPDATE_TYPE;
        return;
    }

    let start_position = (*cpi).twopass_frame.stats_in;
    let mut zero_motion_accumulator = 1.0;
    let mut sr_accumulator = 0.0;
    let mut kf_group_avg_error = 0.0;
    let mut frames_to_key_clipped = i32::MAX;
    let mut kf_group_bits_clipped = i64::MAX;

    (*p_rc).this_key_frame_forced = (*p_rc).next_key_frame_forced;
    (*twopass).kf_group_bits = 0;
    (*twopass).kf_group_error_left = 0.0;
    let kf_raw_err = (*this_frame).intra_error;
    let kf_mod_err = calculate_modified_err(frame_info, twopass, oxcf, this_frame);

    let frames_to_key = define_kf_interval(cpi, firstpass_info, (*kf_cfg).key_freq_max, 1);
    (*rc).frames_to_key = if frames_to_key != -1 {
        (*kf_cfg).key_freq_max.min(frames_to_key)
    } else {
        (*kf_cfg).key_freq_max
    };
    if (*(*cpi).ppi).lap_enabled != 0 {
        correct_frames_to_key(cpi);
    }

    if (*kf_cfg).auto_key && (*rc).frames_to_key > (*kf_cfg).key_freq_max {
        let mut tmp_frame = first_frame;
        (*rc).frames_to_key /= 2;
        reset_fpf_position(&raw mut (*cpi).twopass_frame, start_position);
        for _ in 0..(*rc).frames_to_key {
            if !input_stats(twopass, &raw mut (*cpi).twopass_frame, &raw mut tmp_frame) {
                break;
            }
        }
        (*p_rc).next_key_frame_forced = 1;
    } else if ((*cpi).twopass_frame.stats_in
        == (*(*twopass).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS
        && is_stat_consumption_stage_twopass(cpi) != 0)
        || (*rc).frames_to_key >= (*kf_cfg).key_freq_max
    {
        (*p_rc).next_key_frame_forced = 1;
    } else {
        (*p_rc).next_key_frame_forced = 0;
    }

    let total_stats_copy = (*firstpass_info).total_stats;
    let mut kf_group_err = 0.0;
    for i in 0..(*rc).frames_to_key {
        let this_stats = av1_firstpass_info_peek(firstpass_info, i);
        if !this_stats.is_null() {
            // SAFETY: `this_stats` is non-null and initialized.
            kf_group_err += core::calculate_modified_err_new(
                (*frame_info).mb_rows,
                Some(&total_stats_copy),
                &*this_stats,
                (*oxcf).rc_cfg.vbrbias,
                (*twopass).modified_error_min,
                (*twopass).modified_error_max,
            );
            (*p_rc).num_stats_used_for_kf_boost += 1;
        }
    }

    if ((*twopass).bits_left > 0 && (*twopass).modified_error_left > 0.0)
        || ((*(*cpi).ppi).lap_enabled != 0 && (*oxcf).rc_cfg.mode != AOM_Q)
    {
        let max_bits = core::frame_max_bits(
            (*rc).avg_frame_bandwidth,
            (*rc).max_frame_bandwidth,
            (*oxcf).rc_cfg.vbrmax_section,
        );
        if (*oxcf).rc_cfg.vbr_corpus_complexity_lap != 0 {
            kf_group_avg_error = get_kf_group_avg_error(
                twopass,
                &raw mut (*cpi).twopass_frame,
                &first_frame,
                start_position,
                (*rc).frames_to_key,
            );
        }
        let mut kf_group_bits = if (*(*cpi).ppi).lap_enabled != 0 {
            let mut bits = (*rc).frames_to_key as i64 * (*rc).avg_frame_bandwidth as i64;
            if (*oxcf).rc_cfg.vbr_corpus_complexity_lap != 0 {
                let comp = (*oxcf).rc_cfg.vbr_corpus_complexity_lap as f64 / 10.0;
                bits = (bits as f64 * (kf_group_avg_error / comp)) as i64;
            }
            bits
        } else {
            ((*twopass).bits_left as f64 * (kf_group_err / (*twopass).modified_error_left)) as i64
        };
        let max_grp_bits = max_bits as i64 * (*rc).frames_to_key as i64;
        if kf_group_bits > max_grp_bits {
            kf_group_bits = max_grp_bits;
        }
        (*twopass).kf_group_bits = kf_group_bits;
    } else {
        (*twopass).kf_group_bits = 0;
    }
    if (*twopass).kf_group_bits < 0 {
        (*twopass).kf_group_bits = 0;
    }

    if (*(*cpi).ppi).lap_enabled != 0 {
        frames_to_key_clipped = (MAX_KF_BITS_INTERVAL_SINGLE_PASS as f64 * (*cpi).framerate) as i32;
        if (*rc).frames_to_key > frames_to_key_clipped {
            kf_group_bits_clipped = ((*twopass).kf_group_bits as f64 * frames_to_key_clipped as f64
                / (*rc).frames_to_key as f64) as i64;
        }
    }

    reset_fpf_position(&raw mut (*cpi).twopass_frame, start_position);
    let boost_score = get_kf_boost_score(
        cpi,
        kf_raw_err,
        &mut zero_motion_accumulator,
        &mut sr_accumulator,
        false,
    );
    reset_fpf_position(&raw mut (*cpi).twopass_frame, start_position);
    (*twopass).kf_zeromotion_pct = (zero_motion_accumulator * 100.0) as i32;
    let end = (*(*twopass).stats_buf_ctx).stats_in_end as *const FIRSTPASS_STATS;
    let section_slice = if !start_position.is_null() && start_position < end {
        // SAFETY: `[start_position, end)` lies inside the initialized stats array.
        slice::from_raw_parts(start_position, end.offset_from(start_position) as usize)
    } else {
        &[]
    };
    (*twopass).section_intra_rating =
        core::calculate_section_intra_ratio(section_slice, (*rc).frames_to_key) as u32;
    (*p_rc).kf_boost = boost_score as i32;

    if (*(*cpi).ppi).lap_enabled != 0 {
        if (*oxcf).rc_cfg.mode == AOM_Q {
            if (*p_rc).num_stats_used_for_kf_boost < (*rc).frames_to_key {
                let tpl_factor = core::kf_boost_projection_factor((*rc).frames_to_key);
                let tpl_factor_num_stats =
                    core::kf_boost_projection_factor((*p_rc).num_stats_used_for_kf_boost);
                (*p_rc).kf_boost = (tpl_factor * (*p_rc).kf_boost as f64 / tpl_factor_num_stats)
                    .round_ties_even() as i32;
            }
        } else {
            let extra_boost = get_kf_boost_score(
                cpi,
                kf_raw_err,
                &mut zero_motion_accumulator,
                &mut sr_accumulator,
                true,
            );
            reset_fpf_position(&raw mut (*cpi).twopass_frame, start_position);
            (*p_rc).kf_boost += extra_boost as i32;
        }
    }

    if zero_motion_accumulator > STATIC_KF_GROUP_FLOAT_THRESH && (*rc).frames_to_key > 8 {
        (*p_rc).kf_boost = (*p_rc).kf_boost.max(5400);
    } else {
        (*p_rc).kf_boost = (*p_rc).kf_boost.max((*rc).frames_to_key * 3).max(600);
    }

    let mut kf_bits = core::calculate_boost_bits(
        (*rc).frames_to_key.min(frames_to_key_clipped) - 1,
        (*p_rc).kf_boost,
        (*twopass).kf_group_bits.min(kf_group_bits_clipped),
    );
    kf_bits = adjust_boost_bits_for_target_level(cpi, rc, kf_bits, (*twopass).kf_group_bits, 0);
    (*twopass).kf_group_bits -= kf_bits as i64;
    (*gf_group).bit_allocation[0] = kf_bits;
    (*gf_group).update_type[0] = KF_UPDATE as FRAME_UPDATE_TYPE;
    (*twopass).kf_group_error_left = if (*(*cpi).ppi).lap_enabled != 0 {
        ((*rc).frames_to_key - 1) as f64
    } else {
        kf_group_err - kf_mod_err
    };
    (*twopass).modified_error_left -= kf_group_err;
}

// SAFETY: `cpi` and `(*cpi).ppi` are valid; `this_frame_ptr` may be null.
#[inline]
unsafe fn set_twopass_params_based_on_fp_stats(
    cpi: *mut AV1_COMP,
    this_frame_ptr: *const FIRSTPASS_STATS,
) {
    if this_frame_ptr.is_null() {
        return;
    }
    let twopass_frame = &raw mut (*cpi).twopass_frame;
    (*twopass_frame).mb_av_energy = (*this_frame_ptr).intra_error.ln_1p();
    let total_stats = (*(*(*cpi).ppi).twopass.stats_buf_ctx).total_stats;
    if is_fp_wavelet_energy_invalid(total_stats) == 0 {
        (*twopass_frame).frame_avg_haar_energy = (*this_frame_ptr).frame_avg_wavelet_energy.ln_1p();
    }
    (*twopass_frame).fr_content_type = if (*this_frame_ptr).intra_skip_pct >= FC_ANIMATION_THRESH {
        FC_GRAPHICS_ANIMATION as FRAME_CONTENT_TYPE
    } else {
        FC_NORMAL as FRAME_CONTENT_TYPE
    };
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `this_frame` are valid pointers.
unsafe fn process_first_pass_stats(cpi: *mut AV1_COMP, this_frame: *mut FIRSTPASS_STATS) {
    let cm = &raw const (*cpi).common;
    let current_frame = &raw const (*cm).current_frame;
    let rc = &raw mut (*cpi).rc;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let ctx = (*twopass).stats_buf_ctx;
    let total_stats = (*ctx).total_stats;

    if (*cpi).oxcf.rc_cfg.mode != AOM_Q
        && (*current_frame).frame_number == 0
        && (*cpi).gf_frame_index == 0
        && !total_stats.is_null()
        && !(*ctx).total_left_stats.is_null()
    {
        if (*(*cpi).ppi).lap_enabled != 0 {
            *(*ctx).total_left_stats = *total_stats;
        }
        let frames_left = ((*total_stats).count - (*current_frame).frame_number as f64) as i32;
        let section_target_bandwidth = if (*(*cpi).ppi).lap_enabled != 0 {
            (*rc).avg_frame_bandwidth
        } else {
            ((*twopass).bits_left / frames_left as i64).min(i32::MAX as i64) as i32
        };
        let left = &*(*ctx).total_left_stats;
        let section_length = left.count;
        let section_error = left.coded_error / section_length;
        let section_intra_skip = left.intra_skip_pct / section_length;
        let section_inactive_zone =
            left.inactive_zone_rows * 2.0 / ((*cm).mi_params.mb_rows as f64 * section_length);
        let tmp_q = get_twopass_worst_quality(
            cpi,
            section_error,
            section_intra_skip + section_inactive_zone,
            section_target_bandwidth,
        );
        (*rc).active_worst_quality = tmp_q;
        (*rc).ni_av_qi = tmp_q;
        (*p_rc).last_q[INTER_FRAME as usize] = tmp_q;
        (*p_rc).avg_q = av1_convert_qindex_to_q(tmp_q, (*(*cm).seq_params).bit_depth);
        (*p_rc).avg_frame_qindex[INTER_FRAME as usize] = tmp_q;
        (*p_rc).last_q[KEY_FRAME as usize] = (tmp_q + (*cpi).oxcf.rc_cfg.best_allowed_q) / 2;
        (*p_rc).avg_frame_qindex[KEY_FRAME as usize] = (*p_rc).last_q[KEY_FRAME as usize];
    }

    if (*cpi).twopass_frame.stats_in < (*ctx).stats_in_end as *const FIRSTPASS_STATS {
        *this_frame = *(*cpi).twopass_frame.stats_in;
        (*cpi).twopass_frame.stats_in = (*cpi).twopass_frame.stats_in.offset(1);
    }
    set_twopass_params_based_on_fp_stats(cpi, this_frame);
}

// SAFETY: `cpi` and `(*cpi).ppi` are valid pointers.
pub unsafe extern "C-unwind" fn av1_setup_target_rate(cpi: *mut AV1_COMP) {
    let rc = &raw mut (*cpi).rc;
    let gf_group = &raw const (*(*cpi).ppi).gf_group;
    let target_rate = (*gf_group).bit_allocation[(*cpi).gf_frame_index as usize];
    if has_no_stats_stage(cpi) != 0 {
        av1_rc_set_frame_target(cpi, target_rate, (*cpi).common.width, (*cpi).common.height);
    }
    (*rc).base_frame_target = target_rate;
}

// SAFETY: `stats` is initialized; `aom_malloc`/`aom_free` manage temporary scratch memory.
unsafe fn smooth_filter_noise(stats: &mut [FIRSTPASS_STATS]) -> i32 {
    let len = stats.len();
    let smooth_noise = aom_malloc(len.wrapping_mul(size_of::<f64>())) as *mut f64;
    if smooth_noise.is_null() {
        return -1;
    }
    if len > 0 {
        // SAFETY: `smooth_noise` was just allocated for `len` `f64` elements.
        let uninit_buf = slice::from_raw_parts_mut(smooth_noise as *mut MaybeUninit<f64>, len);
        core::smooth_filter_noise_fill(stats, uninit_buf);
        // SAFETY: `smooth_filter_noise_fill` wrote every slot in `0..len`.
        let init_buf = slice::from_raw_parts(smooth_noise, len);
        for (s, &n) in stats.iter_mut().zip(init_buf.iter()) {
            s.noise_var = n;
        }
    }
    aom_free(smooth_noise as *mut c_void);
    0
}

// SAFETY: `[first_stats, last_stats)` is a valid initialized range of `FIRSTPASS_STATS`
// (with `first_stats <= last_stats`), and `error_info` is valid for OOM reporting.
unsafe fn preprocess_stats_range(
    first_stats: *mut FIRSTPASS_STATS,
    last_stats: *mut FIRSTPASS_STATS,
    error_info: *mut aom_internal_error_info,
) {
    let stats = if !first_stats.is_null() && !last_stats.is_null() && last_stats > first_stats {
        // SAFETY: Caller guarantees `[first_stats, last_stats)` is valid and initialized.
        slice::from_raw_parts_mut(first_stats, last_stats.offset_from(first_stats) as usize)
    } else {
        &mut []
    };
    core::mark_flashes(stats);
    core::estimate_noise_core(stats);
    if smooth_filter_noise(stats) == -1 {
        aom_internal_error(
            error_info,
            AOM_CODEC_MEM_ERROR,
            c"Error allocating buffers in smooth_filter_noise()".as_ptr(),
        );
    }
    core::estimate_coeff(stats);
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `frame_params` are valid pointers.
unsafe fn get_one_pass_rt_lag_params(
    cpi: *mut AV1_COMP,
    mut frame_flags: u32,
    frame_params: *mut EncodeFrameParams,
) {
    let rc = &raw mut (*cpi).rc;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    let gf_group = &raw mut (*(*cpi).ppi).gf_group;
    let oxcf = &raw const (*cpi).oxcf;

    let frames_to_next_forced_key = detect_app_forced_key(cpi);
    if frames_to_next_forced_key == 0 {
        (*rc).frames_to_key = 0;
        frame_flags &= FRAMEFLAGS_KEY;
    } else if frames_to_next_forced_key > 0 && frames_to_next_forced_key < (*rc).frames_to_key {
        (*rc).frames_to_key = frames_to_next_forced_key;
    }

    (*frame_params).frame_type = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];
    if ((*cpi).gf_frame_index as i32) < (*gf_group).size && (frame_flags & FRAMEFLAGS_KEY) == 0 {
        av1_setup_target_rate(cpi);
    }

    if (*rc).frames_to_key <= 0 {
        let kf_cfg = &raw const (*oxcf).kf_cfg;
        c_assert!(
            (*rc).frames_to_key == 0,
            c"rc->frames_to_key == 0",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            3926,
            c"get_one_pass_rt_lag_params"
        );
        (*frame_params).frame_type = KEY_FRAME as FRAME_TYPE;
        (*rc).frames_since_key = 0;
        (*p_rc).use_arf_in_this_kf_group =
            is_altref_enabled((*oxcf).gf_cfg.lag_in_frames, (*oxcf).gf_cfg.enable_auto_arf);
        // SAFETY: `gf_group` is a valid exclusive pointer to `GF_GROUP`.
        ptr::write_bytes(gf_group, 0, 1);
        (*cpi).gf_frame_index = 0;
        (*rc).frames_till_gf_update_due = 0;
        let num_frames_to_app_forced_key = detect_app_forced_key(cpi);
        (*p_rc).this_key_frame_forced =
            i32::from((*cpi).common.current_frame.frame_number != 0 && (*rc).frames_to_key == 0);
        (*rc).frames_to_key = if num_frames_to_app_forced_key != -1 {
            num_frames_to_app_forced_key
        } else {
            (*kf_cfg).key_freq_max.max(1)
        };
        correct_frames_to_key(cpi);
        (*p_rc).kf_boost = DEFAULT_KF_BOOST;
        (*gf_group).update_type[0] = KF_UPDATE as FRAME_UPDATE_TYPE;
    }

    if (*cpi).gf_frame_index as i32 == (*gf_group).size {
        let mut max_gop_length = if (*oxcf).gf_cfg.lag_in_frames >= 32 {
            32.min((*oxcf).gf_cfg.lag_in_frames - (*oxcf).algo_cfg.arnr_max_frames / 2)
        } else {
            MAX_GF_LENGTH_LAP
        };
        max_gop_length = max_gop_length.min((*rc).frames_to_key);
        let mut num_frames = 1i32;
        let mut scene_change_gop_frame_index = 0i32;
        (*rc).frame_source_sad_lag[0] = 0;
        (*rc).avg_source_sad = 0;
        for i in 1..max_gop_length {
            let e = av1_lookahead_peek((*(*cpi).ppi).lookahead, i, (*cpi).compressor_stage);
            let e_prev =
                av1_lookahead_peek((*(*cpi).ppi).lookahead, i - 1, (*cpi).compressor_stage);
            if !e.is_null() && !e_prev.is_null() {
                let mut frame_input = EncodeFrameInput {
                    source: &raw mut (*e).img,
                    last_source: &raw mut (*e_prev).img,
                    ts_duration: 0,
                };
                (*rc).high_source_sad_lag[i as usize] = -1;
                (*rc).frame_source_sad_lag[i as usize] = 0;
                av1_rc_scene_detection_onepass_rt(cpi, &raw mut frame_input);
                (*rc).high_source_sad_lag[i as usize] = (*rc).high_source_sad;
                (*rc).frame_source_sad_lag[i as usize] = (*rc).frame_source_sad;
                if (*rc).high_source_sad_lag[i as usize] == 1 && i > 1 {
                    scene_change_gop_frame_index = i;
                    break;
                }
                num_frames += 1;
                (*rc).frame_source_sad_lag[0] = (*rc).frame_source_sad_lag[0]
                    .wrapping_add((*rc).frame_source_sad_lag[i as usize]);
            }
        }
        if scene_change_gop_frame_index > 0 {
            max_gop_length = max_gop_length.min(scene_change_gop_frame_index);
        }
        (*rc).frame_source_sad_lag[0] =
            (*rc).frame_source_sad_lag[0].wrapping_div(num_frames as u64);
        calculate_gf_length(cpi, max_gop_length, MAX_NUM_GF_INTERVALS);
        define_gf_group(cpi, frame_params, 0);
        (*rc).frames_till_gf_update_due = (*p_rc).baseline_gf_interval;
        (*frame_params).frame_type = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];
        av1_setup_target_rate(cpi);
        (*rc).high_source_sad = 0;
        (*rc).frame_source_sad = u64::MAX;
        (*rc).avg_source_sad = 0;
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `frame_params` are valid pointers.
pub unsafe extern "C-unwind" fn av1_get_second_pass_params(
    cpi: *mut AV1_COMP,
    frame_params: *mut EncodeFrameParams,
    mut frame_flags: u32,
) {
    let rc = &raw mut (*cpi).rc;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let gf_group = &raw mut (*(*cpi).ppi).gf_group;
    let oxcf = &raw const (*cpi).oxcf;

    if is_one_pass_rt_lag_params(cpi) != 0 {
        get_one_pass_rt_lag_params(cpi, frame_flags, frame_params);
        return;
    }

    if (*cpi).use_ducky_encode != 0
        && u32::from((*cpi).ducky_encode_info.frame_info.gop_mode) == DUCKY_ENCODE_GOP_MODE_RCL
    {
        let idx = (*cpi).gf_frame_index as usize;
        (*frame_params).frame_type = (*gf_group).frame_type[idx];
        let ut = u32::from((*gf_group).update_type[idx]);
        (*frame_params).show_frame = i32::from(!(ut == ARF_UPDATE || ut == INTNL_ARF_UPDATE));
        if (*cpi).gf_frame_index == 0 {
            av1_tf_info_reset(&raw mut (*(*cpi).ppi).tf_info);
            av1_tf_info_filtering(&raw mut (*(*cpi).ppi).tf_info, cpi, gf_group);
        }
        return;
    }

    let start_pos = (*cpi).twopass_frame.stats_in;
    let mut update_total_stats = false;
    if is_stat_consumption_stage(cpi) != 0 && (*cpi).twopass_frame.stats_in.is_null() {
        return;
    }

    let frames_to_next_forced_key = detect_app_forced_key(cpi);
    if frames_to_next_forced_key == 0 {
        (*rc).frames_to_key = 0;
        frame_flags &= FRAMEFLAGS_KEY;
    } else if frames_to_next_forced_key > 0 && frames_to_next_forced_key < (*rc).frames_to_key {
        (*rc).frames_to_key = frames_to_next_forced_key;
    }

    c_assert!(
        !(*cpi).twopass_frame.stats_in.is_null(),
        c"cpi->twopass_frame.stats_in != NULL",
        c"upstream/aom/av1/encoder/pass2_strategy.c",
        4063,
        c"av1_get_second_pass_params"
    );
    let update_type = (*gf_group).update_type[(*cpi).gf_frame_index as usize];
    (*frame_params).frame_type = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];

    if ((*cpi).gf_frame_index as i32) < (*gf_group).size && (frame_flags & FRAMEFLAGS_KEY) == 0 {
        c_assert!(
            ((*cpi).gf_frame_index as i32) < (*gf_group).size,
            c"cpi->gf_frame_index < gf_group->size",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            4068,
            c"av1_get_second_pass_params"
        );
        av1_setup_target_rate(cpi);
        if u32::from(update_type) == ARF_UPDATE || u32::from(update_type) == INTNL_ARF_UPDATE {
            let this_frame_ptr = read_frame_stats(
                twopass,
                &raw const (*cpi).twopass_frame,
                (*gf_group).arf_src_offset[(*cpi).gf_frame_index as usize] as i32,
            );
            set_twopass_params_based_on_fp_stats(cpi, this_frame_ptr);
            return;
        }
    }

    if (*oxcf).rc_cfg.mode == AOM_Q {
        (*rc).active_worst_quality = (*oxcf).rc_cfg.cq_level;
    }

    if (*cpi).gf_frame_index as i32 == (*gf_group).size
        && (*(*cpi).ppi).lap_enabled != 0
        && (*p_rc).enable_scenecut_detection != 0
    {
        let frames_to_key = define_kf_interval(
            cpi,
            &raw const (*twopass).firstpass_info,
            MAX_GF_LENGTH_LAP + 1,
            0,
        );
        if frames_to_key != -1 {
            (*rc).frames_to_key = (*rc).frames_to_key.min(frames_to_key);
        }
    }

    let mut this_frame = core::ZERO_FP_STATS;
    if is_stat_consumption_stage(cpi) != 0 {
        if ((*cpi).gf_frame_index as i32) < (*gf_group).size || (*rc).frames_to_key == 0 {
            process_first_pass_stats(cpi, &raw mut this_frame);
            update_total_stats = true;
        }
    } else {
        (*rc).active_worst_quality = (*oxcf).rc_cfg.cq_level;
    }
    let this_frame_copy = this_frame;

    if (*rc).frames_to_key <= 0 {
        c_assert!(
            (*rc).frames_to_key == 0,
            c"rc->frames_to_key == 0",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            4113,
            c"av1_get_second_pass_params"
        );
        (*frame_params).frame_type = KEY_FRAME as FRAME_TYPE;
        find_next_key_frame(cpi, &raw mut this_frame);
        this_frame = this_frame_copy;
        (*(*cpi).ppi).tpl_data.prev_gop_arf_disp_order = -1;
    }

    if (*rc).frames_to_fwd_kf <= 0 {
        (*rc).frames_to_fwd_kf = (*oxcf).kf_cfg.fwd_kf_dist;
    }

    if (*cpi).gf_frame_index as i32 == (*gf_group).size {
        av1_tf_info_reset(&raw mut (*(*cpi).ppi).tf_info);
        let mut max_gop_length = if (*oxcf).gf_cfg.lag_in_frames >= 32 {
            32.min((*oxcf).gf_cfg.lag_in_frames - (*oxcf).algo_cfg.arnr_max_frames / 2)
        } else {
            MAX_GF_LENGTH_LAP
        };
        if (*oxcf).kf_cfg.fwd_kf_dist > 0 {
            max_gop_length = max_gop_length.min((*rc).frames_to_fwd_kf + 1);
        }
        if (*oxcf).gf_cfg.lag_in_frames == 0 {
            max_gop_length = (*rc).max_gf_interval;
        }
        max_gop_length = max_gop_length.min((*rc).frames_to_key);

        if (*rc).frames_since_key == 0
            || (*rc).frames_since_key == 1
            || ((*p_rc).frames_till_regions_update - (*rc).frames_since_key < (*rc).frames_to_key
                && (*p_rc).frames_till_regions_update - (*rc).frames_since_key < max_gop_length + 1)
        {
            let mut rest_frames = (*rc).frames_to_key.min(150);
            let ctx = (*twopass).stats_buf_ctx;
            let mut available_frames = (*ctx)
                .stats_in_end
                .offset_from((*cpi).twopass_frame.stats_in)
                as i32;
            if (*(*cpi).ppi).lap_enabled == 0 {
                available_frames += i32::from((*rc).frames_since_key == 0);
            }
            rest_frames = rest_frames.min(available_frames);
            (*p_rc).frames_till_regions_update = rest_frames;
            let ret = if (*(*cpi).ppi).lap_enabled != 0 {
                preprocess_stats_range(
                    (*ctx).stats_in_start,
                    (*ctx).stats_in_end,
                    (*cpi).common.error,
                );
                identify_regions(
                    (*cpi).twopass_frame.stats_in,
                    rest_frames,
                    0,
                    (*p_rc).regions.as_mut_ptr(),
                    &raw mut (*p_rc).num_regions,
                )
            } else {
                identify_regions(
                    (*cpi)
                        .twopass_frame
                        .stats_in
                        .offset(-(i32::from((*rc).frames_since_key == 0) as isize)),
                    rest_frames,
                    0,
                    (*p_rc).regions.as_mut_ptr(),
                    &raw mut (*p_rc).num_regions,
                )
            };
            if ret == -1 {
                aom_internal_error(
                    (*cpi).common.error,
                    AOM_CODEC_MEM_ERROR,
                    c"Error allocating buffers in identify_regions".as_ptr(),
                );
            }
        }

        let regions_slice = if (*p_rc).num_regions > 0 {
            slice::from_raw_parts(
                (&raw const (*p_rc).regions).cast::<REGIONS>(),
                (*p_rc).num_regions as usize,
            )
        } else {
            &[]
        };
        let cur_region_idx = core::find_regions_index(
            regions_slice,
            (*rc).frames_since_key - (*p_rc).regions_offset,
        );
        if (cur_region_idx >= 0 && regions_slice[cur_region_idx as usize].type_0 == SCENECUT_REGION)
            || (*rc).frames_since_key == 0
        {
            (*(*cpi).ppi).gf_state.arf_gf_boost_lst = 0;
        }

        calculate_gf_length(cpi, max_gop_length, MAX_NUM_GF_INTERVALS);

        if max_gop_length > 16
            && (*oxcf).algo_cfg.enable_tpl_model
            && (*oxcf).gf_cfg.lag_in_frames >= 32
            && (*cpi).sf.tpl_sf.gop_length_decision_method != 3
        {
            let ori_gf_int = (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize];
            let this_idx = (*rc).frames_since_key + ori_gf_int - (*p_rc).regions_offset - 1;
            let this_region = core::find_regions_index(regions_slice, this_idx);
            let next_region = core::find_regions_index(regions_slice, this_idx + 1);
            let is_last_scenecut = ori_gf_int >= (*rc).frames_to_key
                || (this_region != -1
                    && regions_slice[this_region as usize].type_0 == SCENECUT_REGION)
                || (next_region != -1
                    && regions_slice[next_region as usize].type_0 == SCENECUT_REGION);
            if ori_gf_int > 16 && (*rc).min_gf_interval <= 16 {
                define_gf_group(cpi, frame_params, 0);
                av1_tf_info_filtering(&raw mut (*(*cpi).ppi).tf_info, cpi, gf_group);
                this_frame = this_frame_copy;
                if is_shorter_gf_interval_better(cpi, frame_params) {
                    max_gop_length = 16;
                    calculate_gf_length(cpi, max_gop_length, 1);
                    if is_last_scenecut
                        && ori_gf_int - (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize] < 4
                    {
                        (*p_rc).gf_intervals[(*p_rc).cur_gf_index as usize] = ori_gf_int;
                    }
                }
            }
        }

        define_gf_group(cpi, frame_params, 0);
        if u32::from((*gf_group).update_type[(*cpi).gf_frame_index as usize]) != ARF_UPDATE
            && (*rc).frames_since_key > 0
        {
            process_first_pass_stats(cpi, &raw mut this_frame);
        }
        define_gf_group(cpi, frame_params, 1);
        av1_tf_info_filtering(&raw mut (*(*cpi).ppi).tf_info, cpi, gf_group);
        (*rc).frames_till_gf_update_due = (*p_rc).baseline_gf_interval;
        c_assert!(
            (*cpi).gf_frame_index == 0,
            c"cpi->gf_frame_index == 0",
            c"upstream/aom/av1/encoder/pass2_strategy.c",
            4300,
            c"av1_get_second_pass_params"
        );
    }

    c_assert!(
        ((*cpi).gf_frame_index as i32) < (*gf_group).size,
        c"cpi->gf_frame_index < gf_group->size",
        c"upstream/aom/av1/encoder/pass2_strategy.c",
        4315,
        c"av1_get_second_pass_params"
    );
    let ut = u32::from((*gf_group).update_type[(*cpi).gf_frame_index as usize]);
    if ut == ARF_UPDATE || ut == INTNL_ARF_UPDATE {
        reset_fpf_position(&raw mut (*cpi).twopass_frame, start_pos);
        let this_frame_ptr = read_frame_stats(
            twopass,
            &raw const (*cpi).twopass_frame,
            (*gf_group).arf_src_offset[(*cpi).gf_frame_index as usize] as i32,
        );
        set_twopass_params_based_on_fp_stats(cpi, this_frame_ptr);
    } else {
        (*cpi).twopass_frame.this_frame = if update_total_stats {
            start_pos
        } else {
            ptr::null()
        };
    }
    (*frame_params).frame_type = (*gf_group).frame_type[(*cpi).gf_frame_index as usize];
    av1_setup_target_rate(cpi);
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `(*(*cpi).ppi).twopass.stats_buf_ctx` are valid;
// when `stats_in_end` is non-null, `*stats_in_end` is the summary entry and `[start, end)` is init.
pub unsafe extern "C-unwind" fn av1_init_second_pass(cpi: *mut AV1_COMP) {
    let oxcf = &raw const (*cpi).oxcf;
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let frame_info = &raw const (*cpi).frame_info;
    let ctx = (*twopass).stats_buf_ctx;
    if (*ctx).stats_in_end.is_null() {
        return;
    }

    preprocess_stats_range(
        (*ctx).stats_in_start,
        (*ctx).stats_in_end,
        (*cpi).common.error,
    );

    let stats = (*ctx).total_stats;
    *stats = *(*ctx).stats_in_end;
    *(*ctx).total_left_stats = *stats;
    let frame_rate = 10_000_000.0 * (*stats).count / (*stats).duration;
    av1_new_framerate(cpi, frame_rate);
    (*twopass).bits_left =
        ((*stats).duration * (*oxcf).rc_cfg.target_bandwidth as f64 / 10_000_000.0) as i64;
    (*twopass).sr_update_lag = 1;
    let denom = if (*stats).count < 0.0 {
        (*stats).count - 0.000001
    } else {
        (*stats).count + 0.000001
    };
    let avg_error = (*stats).coded_error / denom;
    (*twopass).modified_error_min = avg_error * (*oxcf).rc_cfg.vbrmin_section as f64 / 100.0;
    (*twopass).modified_error_max = avg_error * (*oxcf).rc_cfg.vbrmax_section as f64 / 100.0;

    let mut s = (*cpi).twopass_frame.stats_in;
    let mut modified_error_total = 0.0;
    while s < (*ctx).stats_in_end as *const FIRSTPASS_STATS {
        modified_error_total += calculate_modified_err(frame_info, twopass, oxcf, s);
        s = s.offset(1);
    }
    (*twopass).modified_error_left = modified_error_total;

    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    (*p_rc).vbr_bits_off_target = 0;
    (*p_rc).vbr_bits_off_target_fast = 0;
    (*p_rc).rate_error_estimate = 0;
    (*twopass).kf_zeromotion_pct = 100;
    (*twopass).last_kfgroup_zeromotion_pct = 100;
    (*twopass).bpm_factor = 1.0;
    (*twopass).rolling_arf_group_target_bits = 1;
    (*twopass).rolling_arf_group_actual_bits = 1;
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `(*(*cpi).ppi).twopass.stats_buf_ctx` are valid pointers.
pub unsafe extern "C-unwind" fn av1_init_single_pass_lap(cpi: *mut AV1_COMP) {
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    if (*(*twopass).stats_buf_ctx).stats_in_end.is_null() {
        return;
    }
    (*twopass).sr_update_lag = 1;
    (*twopass).bits_left = 0;
    (*twopass).modified_error_min = 0.0;
    (*twopass).modified_error_max = 0.0;
    (*twopass).modified_error_left = 0.0;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    (*p_rc).vbr_bits_off_target = 0;
    (*p_rc).vbr_bits_off_target_fast = 0;
    (*p_rc).rate_error_estimate = 0;
    (*twopass).kf_zeromotion_pct = 100;
    (*twopass).last_kfgroup_zeromotion_pct = 100;
    (*twopass).bpm_factor = 1.0;
    (*twopass).rolling_arf_group_target_bits = 1;
    (*twopass).rolling_arf_group_actual_bits = 1;
}

// SAFETY: `cpi` and `(*cpi).ppi` are valid pointers.
pub unsafe extern "C-unwind" fn av1_twopass_postencode_update(cpi: *mut AV1_COMP) {
    let twopass = &raw mut (*(*cpi).ppi).twopass;
    let rc = &raw mut (*cpi).rc;
    let p_rc = &raw mut (*(*cpi).ppi).p_rc;
    let rc_cfg = &raw const (*cpi).oxcf.rc_cfg;

    if is_stat_consumption_stage(cpi) != 0
        && !((*cpi).use_ducky_encode != 0
            && u32::from((*cpi).ducky_encode_info.frame_info.gop_mode) == DUCKY_ENCODE_GOP_MODE_RCL)
        && (((*cpi).gf_frame_index as i32) < (*(*cpi).ppi).gf_group.size
            || (*rc).frames_to_key == 0)
    {
        let update_type =
            u32::from((*(*cpi).ppi).gf_group.update_type[(*cpi).gf_frame_index as usize]);
        if update_type != ARF_UPDATE && update_type != INTNL_ARF_UPDATE {
            let mut this_frame = core::ZERO_FP_STATS;
            c_assert!(
                (*cpi).twopass_frame.stats_in
                    > (*(*twopass).stats_buf_ctx).stats_in_start as *const FIRSTPASS_STATS,
                c"cpi->twopass_frame.stats_in > twopass->stats_buf_ctx->stats_in_start",
                c"upstream/aom/av1/encoder/pass2_strategy.c",
                4464,
                c"av1_twopass_postencode_update"
            );
            (*cpi).twopass_frame.stats_in = (*cpi).twopass_frame.stats_in.offset(-1);
            if (*(*cpi).ppi).lap_enabled != 0 {
                let _ =
                    input_stats_lap(twopass, &raw mut (*cpi).twopass_frame, &raw mut this_frame);
            } else {
                let _ = input_stats(twopass, &raw mut (*cpi).twopass_frame, &raw mut this_frame);
            }
        } else if (*(*cpi).ppi).lap_enabled != 0 {
            (*cpi).twopass_frame.stats_in = (*(*twopass).stats_buf_ctx).stats_in_start;
        }
    }

    let is_kf_gf_arf = frame_is_kf_gf_arf(cpi) != 0;
    let pyramid_level = (*(*cpi).ppi).gf_group.layer_depth[(*cpi).gf_frame_index as usize];
    let base_qindex = (*cpi).common.quant_params.base_qindex;
    let frame_type = (*cpi).common.current_frame.frame_type;
    let do_update_fast = (*cpi).do_update_vbr_bits_off_target_fast != 0;

    // Copy scalar fields from `twopass` so we never form `&mut TWO_PASS` over `firstpass_info`.
    let mut bits_left = (*twopass).bits_left;
    let mut rolling_target = (*twopass).rolling_arf_group_target_bits;
    let mut rolling_actual = (*twopass).rolling_arf_group_actual_bits;
    let mut kf_group_bits = (*twopass).kf_group_bits;
    let kf_zeromotion_pct = (*twopass).kf_zeromotion_pct;
    let mut last_kfgroup_zm = (*twopass).last_kfgroup_zeromotion_pct;
    let mut extend_minq = (*twopass).extend_minq;
    let mut extend_maxq = (*twopass).extend_maxq;

    // SAFETY: `rc_cfg`, `rc`, and `p_rc` are disjoint, valid, and initialized structs.
    core::postencode_rc_update(
        &*rc_cfg,
        &mut *rc,
        &mut *p_rc,
        &mut bits_left,
        &mut rolling_target,
        &mut rolling_actual,
        &mut kf_group_bits,
        kf_zeromotion_pct,
        &mut last_kfgroup_zm,
        &mut extend_minq,
        &mut extend_maxq,
        do_update_fast,
        pyramid_level,
        base_qindex,
        frame_type,
        is_kf_gf_arf,
    );

    (*twopass).bits_left = bits_left;
    (*twopass).rolling_arf_group_target_bits = rolling_target;
    (*twopass).rolling_arf_group_actual_bits = rolling_actual;
    (*twopass).kf_group_bits = kf_group_bits;
    (*twopass).last_kfgroup_zeromotion_pct = last_kfgroup_zm;
    (*twopass).extend_minq = extend_minq;
    (*twopass).extend_maxq = extend_maxq;

    let frame_parallel_level =
        (*(*cpi).ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize];
    if frame_parallel_level > 0 {
        let update_type = get_frame_update_type(
            &raw const (*(*cpi).ppi).gf_group,
            (*cpi).gf_frame_index as i32,
        );
        // SAFETY: `frame_probs` is disjoint from `cpi.frame_new_probs` and flag arrays.
        core::postencode_update_frame_probs(
            &mut (*(*cpi).ppi).frame_probs,
            &(*cpi).frame_new_probs,
            &(*cpi).do_update_frame_probs_txtype,
            &(*cpi).do_update_frame_probs_obmc,
            &(*cpi).do_update_frame_probs_warp,
            &(*cpi).do_update_frame_probs_interpfilter,
            (*cpi).num_frame_recode,
            frame_parallel_level,
            update_type,
        );
    }

    if (*cpi).common.show_frame != 0 && frame_parallel_level > 0 {
        (*cpi).framerate = (*cpi).new_framerate;
    }
}

#[cfg(test)]
mod tests {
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
}
