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

// Ported from upstream/aom/av1/encoder/ratectrl.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::avg::{aom_avg_4x4_c, aom_int_pro_col_c, aom_int_pro_row_c};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::av1::common::av1_common_int::{frame_is_intra_only, frame_is_sframe};
use crate::av1::common::common_data::{mi_size_high_log2, mi_size_wide_log2};
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::resize::av1_superres_scaled;
use crate::av1::encoder::aq_cyclicrefresh::{
    av1_cyclic_refresh_estimate_bits_at_q, av1_cyclic_refresh_rc_bits_per_mb,
};
use crate::av1::encoder::encodeframe::AV1_VAR_OFFS;
use crate::av1::encoder::encoder::{
    av1_resize_scaled, frame_is_kf_gf_arf, get_ref_frame_yv12_buf, has_no_stats_stage,
    is_frame_resize_pending, is_one_pass_rt_lag_params, is_stat_consumption_stage,
    is_stat_consumption_stage_twopass,
};
use crate::av1::encoder::encoder_utils::restore_all_coding_context;
use crate::av1::encoder::mcomp::av1_vector_match;
use crate::av1::encoder::svc_layercontext::{
    av1_check_ref_is_low_spatial_res_super_frame, av1_restore_layer_context,
    av1_svc_get_min_ref_dist, av1_svc_reset_temporal_layers, av1_update_temporal_layer_framerate,
};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

pub const RES_NUM: i32 = 2;
pub const MODE_NUM: i32 = 2;
pub const MIN_BPB_FACTOR: f64 = 0.005f64;
pub const MAX_BPB_FACTOR: i32 = 50;
pub const SUPERRES_QADJ_PER_DENOM_KEYFRAME_SOLO: i32 = 0;
pub const SUPERRES_QADJ_PER_DENOM_KEYFRAME: i32 = 2;
pub const SUPERRES_QADJ_PER_DENOM_ARFFRAME: i32 = 0;
pub const FRAME_OVERHEAD_BITS: i32 = 200;
pub const STATIC_MOTION_THRESH: i32 = 95;

static MINQ_LUTS: core_impl::MinqLuts = core_impl::MinqLuts::new(qindex_to_q_safe);

#[inline]
fn minq_luts() -> &'static core_impl::MinqLuts {
    &MINQ_LUTS
}

#[inline]
fn qindex_to_q_safe(qindex: i32, bit_depth: aom_bit_depth_t) -> f64 {
    let ac_q = av1_ac_quant_QTX(qindex, 0, bit_depth);
    core_impl::convert_ac_quant_to_q(ac_q, bit_depth)
}

#[forbid(unsafe_code)]
mod core_impl {
    use super::{
        minq_luts, qindex_to_q_safe, FRAME_OVERHEAD_BITS, MAX_BPB_FACTOR, MIN_BPB_FACTOR, MODE_NUM,
        RES_NUM, STATIC_MOTION_THRESH, SUPERRES_QADJ_PER_DENOM_ARFFRAME,
        SUPERRES_QADJ_PER_DENOM_KEYFRAME, SUPERRES_QADJ_PER_DENOM_KEYFRAME_SOLO,
    };
    use crate::aom_dsp::aom_dsp_common::{clamp, fclamp, saturate_cast_double_to_int};
    use crate::av1::common::alloccommon::av1_get_MBs;
    use crate::av1::common::common_data::{block_size_high, block_size_wide, mi_size_high_log2};
    use crate::av1::encoder::encoder::{av1_ref_frame_flag_list, is_altref_enabled};
    use crate::av1::encoder::encoder_utils::size_in_mi;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;
    use std::sync::OnceLock;

    const GF_HIGH_1: i32 = 2875;
    const GF_LOW_1: i32 = 562;
    const GF_HIGH_2: i32 = 4994;
    const GF_LOW_2: i32 = 100;
    const KF_HIGH: i32 = 8000;
    const KF_LOW: i32 = 553;
    const GF_HIGH_RTC: i32 = 2400;
    const GF_LOW_RTC: i32 = 300;
    const KF_HIGH_RTC: i32 = 5000;
    const KF_LOW_RTC: i32 = 400;

    const X1: [[[f64; 5]; 2]; 2] = [
        [
            [0.1771f64, 0.379f64, 0.3279f64, 0.6634f64, 1.385f64],
            [0.1917f64, 0.3760f64, 0.34570f64, 0.6916f64, 1.14820f64],
        ],
        [
            [0.15f64, 0.45f64, 0.30f64, 0.55f64, 0.90f64],
            [0.15f64, 0.45f64, 0.30f64, 0.55f64, 0.90f64],
        ],
    ];

    const RATE_FACTOR_LEVELS_MAP: [RATE_FACTOR_LEVEL; 7] = [
        KF_STD as RATE_FACTOR_LEVEL,
        INTER_NORMAL as RATE_FACTOR_LEVEL,
        GF_ARF_STD as RATE_FACTOR_LEVEL,
        GF_ARF_STD as RATE_FACTOR_LEVEL,
        INTER_NORMAL as RATE_FACTOR_LEVEL,
        INTER_NORMAL as RATE_FACTOR_LEVEL,
        GF_ARF_LOW as RATE_FACTOR_LEVEL,
    ];

    const GFBOOST_THRESH: [i32; 3] = [4000, 4000, 3000];
    const ARF_LAYER_DELTAS: [f64; 7] = [2.50, 2.00, 1.75, 1.50, 1.25, 1.15, 1.0];

    pub(super) struct MinqLutsForBd {
        pub(super) kf_low: [[[i32; 256]; 2]; 2],
        pub(super) kf_high: [[[i32; 256]; 2]; 2],
        pub(super) arfgf_low: [[[i32; 256]; 2]; 2],
        pub(super) arfgf_high: [[[i32; 256]; 2]; 2],
        pub(super) inter: [[[i32; 256]; 2]; 2],
        pub(super) rtc: [i32; 256],
    }

    pub(super) struct MinqLuts {
        q_at: fn(i32, aom_bit_depth_t) -> f64,
        b8: OnceLock<MinqLutsForBd>,
        b10: OnceLock<MinqLutsForBd>,
        b12: OnceLock<MinqLutsForBd>,
    }

    impl MinqLuts {
        pub(super) const fn new(q_at: fn(i32, aom_bit_depth_t) -> f64) -> Self {
            Self {
                q_at,
                b8: OnceLock::new(),
                b10: OnceLock::new(),
                b12: OnceLock::new(),
            }
        }

        #[inline]
        pub(super) fn for_bd(
            &self,
            bit_depth: aom_bit_depth_t,
            line: u32,
            func: &core::ffi::CStr,
        ) -> Option<&MinqLutsForBd> {
            match bit_depth as u32 {
                8 => Some(
                    self.b8
                        .get_or_init(|| build_minq_for_bd(AOM_BITS_8, &self.q_at)),
                ),
                10 => Some(
                    self.b10
                        .get_or_init(|| build_minq_for_bd(AOM_BITS_10, &self.q_at)),
                ),
                12 => Some(
                    self.b12
                        .get_or_init(|| build_minq_for_bd(AOM_BITS_12, &self.q_at)),
                ),
                _ => {
                    c_assert!(
                        false,
                        c"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10\" \" or AOM_BITS_12\"",
                        c"upstream/aom/av1/encoder/ratectrl.c",
                        line,
                        func
                    );
                    None
                }
            }
        }

        #[cfg(test)]
        pub(super) fn is_initialized(&self, bit_depth: aom_bit_depth_t) -> bool {
            match bit_depth as u32 {
                8 => self.b8.get().is_some(),
                10 => self.b10.get().is_some(),
                12 => self.b12.get().is_some(),
                _ => false,
            }
        }
    }

    #[inline]
    pub(super) fn convert_ac_quant_to_q(ac_q: i16, bit_depth: aom_bit_depth_t) -> f64 {
        match bit_depth as u32 {
            8 => ac_q as i32 as f64 / 4.0f64,
            10 => ac_q as i32 as f64 / 16.0f64,
            12 => ac_q as i32 as f64 / 64.0f64,
            _ => {
                c_assert!(
                    false,
                    c"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 or AOM_BITS_12\"",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    206,
                    c"av1_convert_qindex_to_q"
                );
                -1.0f64
            }
        }
    }

    #[inline]
    pub(super) fn find_qindex<F: Fn(i32, aom_bit_depth_t) -> f64>(
        desired_q: f64,
        bit_depth: aom_bit_depth_t,
        best_qindex: i32,
        worst_qindex: i32,
        q_at: F,
    ) -> i32 {
        c_assert!(
            best_qindex <= worst_qindex,
            c"best_qindex <= worst_qindex",
            c"upstream/aom/av1/encoder/ratectrl.c",
            2621,
            c"av1_find_qindex"
        );
        let mut low = best_qindex;
        let mut high = worst_qindex;
        while low < high {
            let mid = (low + high) >> 1;
            let mid_q = q_at(mid, bit_depth);
            if mid_q < desired_q {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        c_assert!(
            low == high,
            c"low == high",
            c"upstream/aom/av1/encoder/ratectrl.c",
            2633,
            c"av1_find_qindex"
        );
        c_assert!(
            q_at(low, bit_depth) >= desired_q || low == worst_qindex,
            c"av1_convert_qindex_to_q(low, bit_depth) >= desired_q || low == worst_qindex",
            c"upstream/aom/av1/encoder/ratectrl.c",
            2635,
            c"av1_find_qindex"
        );
        low
    }

    #[inline]
    pub(super) fn convert_q_to_qindex<F: Fn(i32, aom_bit_depth_t) -> f64>(
        q: f64,
        bit_depth: aom_bit_depth_t,
        q_at: F,
    ) -> i32 {
        let mut qindex = MINQ;
        while qindex < MAXQ && q_at(qindex, bit_depth) < q {
            qindex += 1;
        }
        qindex
    }

    #[inline]
    pub(super) fn compute_qdelta<F: Fn(i32, aom_bit_depth_t) -> f64>(
        best_quality: i32,
        worst_quality: i32,
        qstart: f64,
        qtarget: f64,
        bit_depth: aom_bit_depth_t,
        q_at: &F,
    ) -> i32 {
        let start_index = find_qindex(qstart, bit_depth, best_quality, worst_quality, q_at);
        let target_index = find_qindex(qtarget, bit_depth, best_quality, worst_quality, q_at);
        target_index - start_index
    }

    fn get_minq_index<F: Fn(i32, aom_bit_depth_t) -> f64>(
        maxq: f64,
        x3: f64,
        x2: f64,
        x1_0: f64,
        bit_depth: aom_bit_depth_t,
        q_at: &F,
    ) -> i32 {
        let poly = ((x3 * maxq + x2) * maxq + x1_0) * maxq;
        let minqtarget = if poly < maxq { poly } else { maxq };
        if minqtarget <= 2.0f64 {
            return 0;
        }
        find_qindex(minqtarget, bit_depth, 0, QINDEX_RANGE - 1, q_at)
    }

    fn build_minq_for_bd<F: Fn(i32, aom_bit_depth_t) -> f64>(
        bit_depth: aom_bit_depth_t,
        q_at: &F,
    ) -> MinqLutsForBd {
        let mut out = MinqLutsForBd {
            kf_low: [[[0; 256]; 2]; 2],
            kf_high: [[[0; 256]; 2]; 2],
            arfgf_low: [[[0; 256]; 2]; 2],
            arfgf_high: [[[0; 256]; 2]; 2],
            inter: [[[0; 256]; 2]; 2],
            rtc: [0; 256],
        };
        for i in 0..QINDEX_RANGE as usize {
            let maxq = q_at(i as i32, bit_depth);
            out.rtc[i] = get_minq_index(maxq, 0.00000271, -0.00113, 0.70, bit_depth, q_at);
            for mode in 0..MODE_NUM as usize {
                for res in 0..RES_NUM as usize {
                    out.kf_low[mode][res][i] =
                        get_minq_index(maxq, 0.000001, -0.0004, X1[mode][res][0], bit_depth, q_at);
                    out.kf_high[mode][res][i] = get_minq_index(
                        maxq,
                        0.0000021,
                        -0.00125,
                        X1[mode][res][1],
                        bit_depth,
                        q_at,
                    );
                    out.arfgf_low[mode][res][i] =
                        get_minq_index(maxq, 0.0000015, -0.0009, X1[mode][res][2], bit_depth, q_at);
                    out.arfgf_high[mode][res][i] = get_minq_index(
                        maxq,
                        0.0000021,
                        -0.00125,
                        X1[mode][res][3],
                        bit_depth,
                        q_at,
                    );
                    out.inter[mode][res][i] = get_minq_index(
                        maxq,
                        0.00000271,
                        -0.00113,
                        X1[mode][res][4],
                        bit_depth,
                        q_at,
                    );
                }
            }
        }
        out
    }

    #[inline]
    pub(super) fn resize_rate_factor(cfg_w: i32, cfg_h: i32, width: i32, height: i32) -> f64 {
        (cfg_w * cfg_h) as f64 / (width * height) as f64
    }

    #[inline]
    pub(super) fn get_bpmb_enumerator(frame_type: FRAME_TYPE, is_screen_content_type: i32) -> i32 {
        if is_screen_content_type != 0 {
            if frame_type as i32 == KEY_FRAME as i32 {
                1000000
            } else {
                750000
            }
        } else if frame_type as i32 == KEY_FRAME as i32 {
            2000000
        } else {
            1500000
        }
    }

    #[inline]
    fn adjust_rtc_keyframe(
        perc_spatial_flat_blocks: i32,
        last_encoded_size_keyframe: i32,
        last_target_size_keyframe: i32,
        frames_since_scene_change: i32,
        frames_since_key: i32,
        frame_spatial_variance: u64,
        enumerator: i32,
    ) -> i32 {
        if perc_spatial_flat_blocks > 70 {
            return enumerator;
        }
        if last_encoded_size_keyframe == 0 || frames_since_scene_change < frames_since_key {
            if frame_spatial_variance > 1000
                || (frame_spatial_variance > 500 && perc_spatial_flat_blocks == 0)
            {
                return enumerator << 3;
            } else if frame_spatial_variance > 500 && perc_spatial_flat_blocks < 10 {
                return enumerator << 2;
            } else if frame_spatial_variance > 400 {
                return enumerator << 1;
            }
        } else if frames_since_scene_change >= frames_since_key {
            if last_encoded_size_keyframe > 4 * last_target_size_keyframe
                && frame_spatial_variance > 500
            {
                return enumerator << 3;
            } else if last_encoded_size_keyframe > 2 * last_target_size_keyframe
                && frame_spatial_variance > 200
            {
                return enumerator << 2;
            } else if last_encoded_size_keyframe > last_target_size_keyframe {
                return enumerator << 1;
            }
        }
        enumerator
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rc_bits_per_mb(
        frame_type: FRAME_TYPE,
        is_screen_content_type: i32,
        bit_depth: aom_bit_depth_t,
        q: f64,
        correction_factor: f64,
        accurate_estimate: i32,
        rc_mode: aom_rc_mode,
        rec_sse: u64,
        mbs: i32,
        bit_est_ratio: i32,
        rc_adjust_keyframe: i32,
        max_intra_bitrate_pct: u32,
        svc_spatial_layer_id: i32,
        perc_spatial_flat_blocks: i32,
        last_encoded_size_keyframe: i32,
        last_target_size_keyframe: i32,
        frames_since_scene_change: i32,
        frames_since_key: i32,
        frame_spatial_variance: u64,
    ) -> i32 {
        let mut enumerator = get_bpmb_enumerator(frame_type, is_screen_content_type);
        c_assert!(
            correction_factor <= 50.0f64 && correction_factor >= 0.005f64,
            c"correction_factor <= MAX_BPB_FACTOR && correction_factor >= MIN_BPB_FACTOR",
            c"upstream/aom/av1/encoder/ratectrl.c",
            282,
            c"av1_rc_bits_per_mb"
        );
        if rc_mode as u32 == AOM_CBR as u32
            && frame_type as i32 != KEY_FRAME as i32
            && accurate_estimate != 0
            && rec_sse != u64::MAX
        {
            let sse_sqrt =
                (((rec_sse as f64).sqrt() as i32) << BPER_MB_NORMBITS) as f64 / mbs as f64;
            let ratio = if bit_est_ratio == 0 {
                (300000.0f64 / sse_sqrt) as i32
            } else {
                bit_est_ratio
            };
            enumerator = clamp((ratio as f64 * sse_sqrt) as i32, 20000, 170000);
        } else if rc_mode as u32 == AOM_CBR as u32
            && frame_type as i32 == KEY_FRAME as i32
            && rc_adjust_keyframe != 0
            && bit_depth as u32 == 8
            && max_intra_bitrate_pct > 0
            && svc_spatial_layer_id == 0
        {
            enumerator = adjust_rtc_keyframe(
                perc_spatial_flat_blocks,
                last_encoded_size_keyframe,
                last_target_size_keyframe,
                frames_since_scene_change,
                frames_since_key,
                frame_spatial_variance,
                enumerator,
            );
        }
        (enumerator as f64 * correction_factor / q) as i32
    }

    #[inline]
    pub(super) fn estimate_bits_from_bpm(bpm: i32, mbs: i32) -> i32 {
        let est = ((bpm as u64).wrapping_mul(mbs as u64) as i32) >> 9;
        est.max(200)
    }

    #[inline]
    pub(super) fn clamp_pframe_target_size(
        mut target: i64,
        frame_update_type: FRAME_UPDATE_TYPE,
        min_frame_bandwidth: i32,
        avg_frame_bandwidth: i32,
        max_frame_bandwidth: i32,
        max_inter_bitrate_pct: u32,
    ) -> i32 {
        let min_frame_target = min_frame_bandwidth.max(avg_frame_bandwidth >> 5);
        if frame_update_type as i32 == OVERLAY_UPDATE as i32
            || frame_update_type as i32 == INTNL_OVERLAY_UPDATE as i32
            || target < min_frame_target as i64
        {
            target = min_frame_target as i64;
        }
        if target > max_frame_bandwidth as i64 {
            target = max_frame_bandwidth as i64;
        }
        if max_inter_bitrate_pct != 0 {
            let max_rate = avg_frame_bandwidth as i64 * max_inter_bitrate_pct as i64 / 100i64;
            target = target.min(max_rate);
        }
        target as i32
    }

    #[inline]
    pub(super) fn clamp_iframe_target_size(
        mut target: i64,
        avg_frame_bandwidth: i32,
        max_frame_bandwidth: i32,
        max_intra_bitrate_pct: u32,
    ) -> i32 {
        if max_intra_bitrate_pct != 0 {
            let max_rate = avg_frame_bandwidth as i64 * max_intra_bitrate_pct as i64 / 100i64;
            target = target.min(max_rate);
        }
        if target > max_frame_bandwidth as i64 {
            target = max_frame_bandwidth as i64;
        }
        target as i32
    }

    #[inline]
    pub(super) fn next_buffer_level(
        cur_bits_off_target: i64,
        maximum_buffer_size: i64,
        show_frame: i32,
        avg_frame_bandwidth: i32,
        encoded_frame_size: i32,
        is_screen: bool,
    ) -> i64 {
        let mut bits = if show_frame == 0 {
            cur_bits_off_target - encoded_frame_size as i64
        } else {
            cur_bits_off_target + (avg_frame_bandwidth - encoded_frame_size) as i64
        };
        if bits >= maximum_buffer_size {
            bits = maximum_buffer_size;
        }
        if is_screen && bits < -maximum_buffer_size {
            bits = -maximum_buffer_size;
        }
        bits
    }

    #[inline]
    pub(super) fn next_layer_buffer_level(
        cur_bits_off_target: i64,
        maximum_buffer_size: i64,
        target_bandwidth: i64,
        framerate: f64,
        encoded_frame_size: i32,
        is_screen: bool,
    ) -> i64 {
        let mut bits = cur_bits_off_target
            + ((target_bandwidth as f64 / framerate).round() as i32 - encoded_frame_size) as i64;
        if bits >= maximum_buffer_size {
            bits = maximum_buffer_size;
        }
        if is_screen && bits < -maximum_buffer_size {
            bits = -maximum_buffer_size;
        }
        bits
    }

    #[inline]
    pub(super) fn default_min_gf_interval(width: i32, height: i32, framerate: f64) -> i32 {
        const FACTOR_SAFE: f64 = (3840 * 2160) as f64 * 20.0f64;
        let factor = width as f64 * height as f64 * framerate;
        let default_interval = clamp(
            (framerate * 0.125f64) as i32,
            MIN_GF_INTERVAL,
            MAX_GF_INTERVAL,
        );
        if factor <= FACTOR_SAFE {
            default_interval
        } else {
            default_interval.max((4.0f64 * factor / FACTOR_SAFE + 0.5f64) as i32)
        }
    }

    #[inline]
    pub(super) fn default_max_gf_interval(framerate: f64, min_gf_interval: i32) -> i32 {
        let mut interval = 32.min((framerate * 0.75f64) as i32);
        interval += interval & 0x1;
        interval = 32.max(interval);
        interval.max(min_gf_interval)
    }

    pub(super) struct PrimaryRcInitValues {
        pub(super) baseline_gf_interval: i32,
        pub(super) avg_frame_qindex_key: i32,
        pub(super) avg_frame_qindex_inter: i32,
        pub(super) avg_q: f64,
        pub(super) last_q_key: i32,
        pub(super) last_q_inter: i32,
        pub(super) rolling_target_bits: i32,
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_primary_rc_init(
        width: i32,
        height: i32,
        init_framerate: f64,
        mut min_gf_interval: i32,
        mut max_gf_interval: i32,
        mut worst_allowed_q: i32,
        orig_worst_allowed_q: i32,
        best_allowed_q: i32,
        target_seq_level_0: AV1_LEVEL,
        pass: aom_enc_pass,
        mode: aom_rc_mode,
        target_bandwidth: i64,
        avg_q: f64,
    ) -> PrimaryRcInitValues {
        if min_gf_interval == 0 {
            min_gf_interval = default_min_gf_interval(width, height, init_framerate);
        }
        if max_gf_interval == 0 {
            max_gf_interval = default_max_gf_interval(init_framerate, min_gf_interval);
        }
        let baseline_gf_interval = (min_gf_interval + max_gf_interval) / 2;
        if (target_seq_level_0 as i32) < SEQ_LEVELS as i32 {
            worst_allowed_q = 255;
        }
        let avg_qindex = if pass as u32 == AOM_RC_ONE_PASS as u32 && mode as u32 == AOM_CBR as u32 {
            worst_allowed_q
        } else {
            (worst_allowed_q + best_allowed_q) / 2
        };
        let bits_per_frame = target_bandwidth as f64 / init_framerate;
        let clamped_bpf = if bits_per_frame > i32::MAX as f64 {
            i32::MAX
        } else {
            bits_per_frame as i32
        };
        let rolling_target_bits = clamped_bpf.max(1);
        PrimaryRcInitValues {
            baseline_gf_interval,
            avg_frame_qindex_key: avg_qindex,
            avg_frame_qindex_inter: avg_qindex,
            avg_q,
            last_q_key: best_allowed_q,
            last_q_inter: orig_worst_allowed_q,
            rolling_target_bits,
        }
    }

    #[inline]
    pub(super) fn compute_gf_interval_range(
        cfg_min: i32,
        cfg_max: i32,
        width: i32,
        height: i32,
        framerate: f64,
        lap_enabled: bool,
    ) -> (i32, i32, i32) {
        let mut min_gf = cfg_min;
        let mut max_gf = cfg_max;
        if min_gf == 0 {
            min_gf = default_min_gf_interval(width, height, framerate);
        }
        if max_gf == 0 {
            max_gf = default_max_gf_interval(framerate, min_gf);
        }
        let static_max = if lap_enabled {
            max_gf + 1
        } else {
            MAX_STATIC_GF_GROUP_LENGTH
        };
        if max_gf > static_max {
            max_gf = static_max;
        }
        min_gf = min_gf.min(max_gf);
        (min_gf, max_gf, static_max)
    }

    #[inline]
    pub(super) fn compute_framerate_bandwidths(
        target_bandwidth: i64,
        framerate: f64,
        vbrmin_section: i32,
        vbrmax_section: i32,
        mbs: i32,
    ) -> (i32, i32, i32) {
        let avg_frame_bandwidth =
            saturate_cast_double_to_int((target_bandwidth as f64 / framerate).round());
        let vbr_min_bits = (avg_frame_bandwidth as i64 * vbrmin_section as i64 / 100i64)
            .min(i32::MAX as i64) as i32;
        let min_frame_bandwidth = vbr_min_bits.max(200);
        let vbr_max_bits = (avg_frame_bandwidth as i64 * vbrmax_section as i64 / 100i64)
            .min(i32::MAX as i64) as i32;
        let max_frame_bandwidth = (mbs * 250).max(2025000).max(vbr_max_bits);
        (
            avg_frame_bandwidth,
            min_frame_bandwidth,
            max_frame_bandwidth,
        )
    }

    #[inline]
    pub(super) fn get_rate_factor_level(update_type: FRAME_UPDATE_TYPE) -> RATE_FACTOR_LEVEL {
        c_assert!(
            (update_type as i32) < FRAME_UPDATE_TYPES as i32,
            c"update_type < FRAME_UPDATE_TYPES",
            c"upstream/aom/av1/encoder/ratectrl.c",
            821,
            c"get_rate_factor_level"
        );
        RATE_FACTOR_LEVELS_MAP[update_type as usize]
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn get_rate_correction_factor(
        frame_type: FRAME_TYPE,
        is_stat_consumption: bool,
        update_type: FRAME_UPDATE_TYPE,
        frame_parallel_level: i32,
        frame_level_rcf: &[f64; 4],
        p_rc_rcf: &[f64; 4],
        refresh_alt_ref: bool,
        refresh_golden: bool,
        is_src_frame_alt_ref: i32,
        use_svc: i32,
        rc_mode: aom_rc_mode,
        gf_cbr_boost_pct: u32,
        cfg_w: i32,
        cfg_h: i32,
        width: i32,
        height: i32,
    ) -> f64 {
        let pick = |lvl: RATE_FACTOR_LEVEL| -> f64 {
            if frame_parallel_level > 0 {
                frame_level_rcf[lvl as usize]
            } else {
                p_rc_rcf[lvl as usize]
            }
        };
        let mut rcf = if frame_type as i32 == KEY_FRAME as i32 {
            pick(KF_STD as RATE_FACTOR_LEVEL)
        } else if is_stat_consumption {
            pick(get_rate_factor_level(update_type))
        } else if (refresh_alt_ref || refresh_golden)
            && is_src_frame_alt_ref == 0
            && use_svc == 0
            && (rc_mode as u32 != AOM_CBR as u32 || gf_cbr_boost_pct > 20)
        {
            pick(GF_ARF_STD as RATE_FACTOR_LEVEL)
        } else {
            pick(INTER_NORMAL as RATE_FACTOR_LEVEL)
        };
        rcf *= resize_rate_factor(cfg_w, cfg_h, width, height);
        fclamp(rcf, MIN_BPB_FACTOR, MAX_BPB_FACTOR as f64)
    }

    pub(super) enum RcfTargetSlot {
        Primary(usize),
        FrameLevel(usize),
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_set_rcf(
        is_encode_stage: i32,
        mut factor: f64,
        frame_type: FRAME_TYPE,
        is_stat_consumption: bool,
        update_type: FRAME_UPDATE_TYPE,
        frame_parallel_level: i32,
        refresh_alt_ref: bool,
        refresh_golden: bool,
        is_src_frame_alt_ref: i32,
        use_svc: i32,
        rc_mode: aom_rc_mode,
        gf_cbr_boost_pct: u32,
        cfg_w: i32,
        cfg_h: i32,
        width: i32,
        height: i32,
    ) -> (RcfTargetSlot, f64) {
        factor /= resize_rate_factor(cfg_w, cfg_h, width, height);
        factor = fclamp(factor, MIN_BPB_FACTOR, MAX_BPB_FACTOR as f64);
        let slot = if frame_type as i32 == KEY_FRAME as i32 {
            RcfTargetSlot::Primary(KF_STD as usize)
        } else if is_stat_consumption {
            let lvl = get_rate_factor_level(update_type) as usize;
            if is_encode_stage != 0 && frame_parallel_level > 0 {
                RcfTargetSlot::FrameLevel(lvl)
            } else {
                RcfTargetSlot::Primary(lvl)
            }
        } else if (refresh_alt_ref || refresh_golden)
            && is_src_frame_alt_ref == 0
            && use_svc == 0
            && (rc_mode as u32 != AOM_CBR as u32 || gf_cbr_boost_pct > 20)
        {
            RcfTargetSlot::Primary(GF_ARF_STD as usize)
        } else if is_encode_stage != 0 && frame_parallel_level > 0 {
            RcfTargetSlot::FrameLevel(INTER_NORMAL as usize)
        } else {
            RcfTargetSlot::Primary(INTER_NORMAL as usize)
        };
        (slot, factor)
    }

    pub(super) struct RcfUpdateOutput {
        pub(super) rc_1_frame: i32,
        pub(super) new_rate_correction_factor: f64,
        pub(super) cr_adjust: Option<(i32, f64)>,
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_rcf_update(
        projected_size_based_on_q: i32,
        projected_frame_size: i32,
        mut rate_correction_factor: f64,
        is_screen_content_type: i32,
        cyclic_refresh_active: bool,
        this_frame_target: i32,
        cur_percent_refresh_adj: i32,
        cur_rate_ratio_qdelta_adj: f64,
    ) -> RcfUpdateOutput {
        let mut correction_factor = 1.0f64;
        if projected_size_based_on_q > FRAME_OVERHEAD_BITS {
            correction_factor = projected_frame_size as f64 / projected_size_based_on_q as f64;
        }
        if correction_factor < 0.25f64 {
            correction_factor = 0.25f64;
        }
        let rc_1_frame = if correction_factor > 1.1f64 {
            -1
        } else if correction_factor < 0.9f64 {
            1
        } else {
            0
        };
        let adjustment_limit = if correction_factor > 0.0f64 {
            let log_abs = correction_factor.log10().abs();
            let capped = if 0.5f64 < log_abs { 0.5f64 } else { log_abs };
            if is_screen_content_type != 0 {
                0.25f64 + 0.5f64 * capped
            } else {
                0.25f64 + 0.75f64 * capped
            }
        } else {
            0.75f64
        };
        let cr_adjust = if cyclic_refresh_active && this_frame_target > 0 {
            let mut pct_adj = cur_percent_refresh_adj;
            let mut ratio_adj = cur_rate_ratio_qdelta_adj;
            if correction_factor > 1.25f64 {
                pct_adj = (pct_adj - 1).max(-5);
                ratio_adj = if ratio_adj - 0.05f64 > -0.0f64 {
                    ratio_adj - 0.05f64
                } else {
                    -0.0f64
                };
            } else if correction_factor < 0.5f64 {
                pct_adj = (pct_adj + 1).min(5);
                ratio_adj = if ratio_adj + 0.05f64 < 0.25f64 {
                    ratio_adj + 0.05f64
                } else {
                    0.25f64
                };
            }
            Some((pct_adj, ratio_adj))
        } else {
            None
        };
        if correction_factor > 1.01f64 {
            correction_factor = 1.0f64 + (correction_factor - 1.0f64) * adjustment_limit;
            rate_correction_factor *= correction_factor;
            if rate_correction_factor > MAX_BPB_FACTOR as f64 {
                rate_correction_factor = MAX_BPB_FACTOR as f64;
            }
        } else if correction_factor < 0.99f64 {
            correction_factor = 1.0f64 / correction_factor;
            correction_factor = 1.0f64 + (correction_factor - 1.0f64) * adjustment_limit;
            correction_factor = 1.0f64 / correction_factor;
            rate_correction_factor *= correction_factor;
            if rate_correction_factor < MIN_BPB_FACTOR {
                rate_correction_factor = MIN_BPB_FACTOR;
            }
        }
        RcfUpdateOutput {
            rc_1_frame,
            new_rate_correction_factor: rate_correction_factor,
            cr_adjust,
        }
    }

    pub(super) fn find_closest_qindex_by_rate<F: Fn(i32) -> i32>(
        desired_bits_per_mb: i32,
        best_qindex: i32,
        worst_qindex: i32,
        bits_per_mb: F,
    ) -> i32 {
        c_assert!(
            best_qindex <= worst_qindex,
            c"best_qindex <= worst_qindex",
            c"upstream/aom/av1/encoder/ratectrl.c",
            1096,
            c"find_closest_qindex_by_rate"
        );
        let mut low = best_qindex;
        let mut high = worst_qindex;
        while low < high {
            let mid = (low + high) >> 1;
            if bits_per_mb(mid) > desired_bits_per_mb {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        c_assert!(
            low == high,
            c"low == high",
            c"upstream/aom/av1/encoder/ratectrl.c",
            1109,
            c"find_closest_qindex_by_rate"
        );
        let curr_q = low;
        let curr_bits = bits_per_mb(curr_q);
        let curr_bit_diff = if curr_bits <= desired_bits_per_mb {
            desired_bits_per_mb - curr_bits
        } else {
            i32::MAX
        };
        c_assert!(
            (curr_bit_diff != i32::MAX && curr_bit_diff >= 0) || curr_q == worst_qindex,
            c"(curr_bit_diff != INT_MAX && curr_bit_diff >= 0) || curr_q == worst_qindex",
            c"upstream/aom/av1/encoder/ratectrl.c",
            1119,
            c"find_closest_qindex_by_rate"
        );
        let prev_q = curr_q - 1;
        let prev_bit_diff = if curr_bit_diff == i32::MAX || curr_q == best_qindex {
            i32::MAX
        } else {
            let prev_bits = bits_per_mb(prev_q);
            c_assert!(
                prev_bits > desired_bits_per_mb,
                c"prev_bits_per_mb > desired_bits_per_mb",
                c"upstream/aom/av1/encoder/ratectrl.c",
                1129,
                c"find_closest_qindex_by_rate"
            );
            prev_bits - desired_bits_per_mb
        };
        if curr_bit_diff <= prev_bit_diff {
            curr_q
        } else {
            prev_q
        }
    }

    pub(super) fn find_qindex_by_rate<F: Fn(i32) -> i32>(
        desired_bits_per_mb: i32,
        best_qindex: i32,
        worst_qindex: i32,
        bits_per_mb: F,
    ) -> i32 {
        c_assert!(
            best_qindex <= worst_qindex,
            c"best_qindex <= worst_qindex",
            c"upstream/aom/av1/encoder/ratectrl.c",
            2656,
            c"find_qindex_by_rate"
        );
        let mut low = best_qindex;
        let mut high = worst_qindex;
        while low < high {
            let mid = (low + high) >> 1;
            if bits_per_mb(mid) > desired_bits_per_mb {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        c_assert!(
            low == high,
            c"low == high",
            c"upstream/aom/av1/encoder/ratectrl.c",
            2669,
            c"find_qindex_by_rate"
        );
        c_assert!(
            bits_per_mb(low) <= desired_bits_per_mb || low == worst_qindex,
            c"av1_rc_bits_per_mb(cpi, frame_type, low, 1.0, 0) <= desired_bits_per_mb || low == worst_qindex",
            c"upstream/aom/av1/encoder/ratectrl.c",
            2672,
            c"find_qindex_by_rate"
        );
        low
    }

    #[inline]
    pub(super) fn get_active_quality(
        q: i32,
        gfu_boost: i32,
        low: i32,
        high: i32,
        low_motion_minq: &[i32; 256],
        high_motion_minq: &[i32; 256],
    ) -> i32 {
        let qi = q as usize;
        if gfu_boost > high {
            low_motion_minq[qi]
        } else if gfu_boost < low {
            high_motion_minq[qi]
        } else {
            let gap = high - low;
            let offset = high - gfu_boost;
            let qdiff = high_motion_minq[qi] - low_motion_minq[qi];
            let adjustment = (offset * qdiff + (gap >> 1)) / gap;
            low_motion_minq[qi] + adjustment
        }
    }

    #[inline]
    pub(super) fn get_kf_active_quality(
        luts: &MinqLuts,
        kf_boost: i32,
        q: i32,
        bit_depth: aom_bit_depth_t,
        res_idx: i32,
        rtc_mode: bool,
    ) -> i32 {
        let bd = luts
            .for_bd(bit_depth, 1178, c"get_kf_active_quality")
            .expect("valid bit depth");
        let m = usize::from(rtc_mode);
        let r = usize::from(res_idx > 1);
        let (low, high) = if rtc_mode {
            (KF_LOW_RTC, KF_HIGH_RTC)
        } else {
            (KF_LOW, KF_HIGH)
        };
        get_active_quality(q, kf_boost, low, high, &bd.kf_low[m][r], &bd.kf_high[m][r])
    }

    #[inline]
    pub(super) fn get_gf_active_quality(
        luts: &MinqLuts,
        gfu_boost: i32,
        gfu_boost_average: i32,
        q: i32,
        bit_depth: aom_bit_depth_t,
        res_idx: i32,
        rtc_mode: bool,
    ) -> i32 {
        let bd = luts
            .for_bd(bit_depth, 1193, c"get_gf_active_quality_no_rc")
            .expect("valid bit depth");
        let m = usize::from(rtc_mode);
        let r = usize::from(res_idx > 1);
        let (low, high) = if !rtc_mode {
            if gfu_boost_average < GFBOOST_THRESH[res_idx as usize] {
                (GF_LOW_1, GF_HIGH_1)
            } else {
                (GF_LOW_2, GF_HIGH_2)
            }
        } else {
            (GF_LOW_RTC, GF_HIGH_RTC)
        };
        get_active_quality(
            q,
            gfu_boost,
            low,
            high,
            &bd.arfgf_low[m][r],
            &bd.arfgf_high[m][r],
        )
    }

    #[inline]
    pub(super) fn get_gf_high_motion_quality(
        luts: &MinqLuts,
        q: i32,
        bit_depth: aom_bit_depth_t,
        res_idx: i32,
        rtc_mode: bool,
    ) -> i32 {
        let bd = luts
            .for_bd(bit_depth, 1222, c"get_gf_high_motion_quality")
            .expect("valid bit depth");
        bd.arfgf_high[usize::from(rtc_mode)][usize::from(res_idx > 1)][q as usize]
    }

    #[inline]
    pub(super) fn res_idx_from_dims(width: i32, height: i32) -> i32 {
        let m = width.min(height);
        i32::from(m >= 480) + i32::from(m >= 608)
    }

    #[inline]
    pub(super) fn get_active_cq_level(
        rc_mode: aom_rc_mode,
        cq_level: i32,
        frames_to_key: i32,
        total_target_bits: i64,
        total_actual_bits: i64,
        intra_only: bool,
        superres_mode: aom_superres_mode,
        superres_denom: i32,
    ) -> i32 {
        const CQ_ADJUST_THRESHOLD: f64 = 0.1f64;
        let mut active_cq_level = cq_level;
        if (rc_mode as u32 == AOM_CQ as u32 || rc_mode as u32 == AOM_Q as u32)
            && (superres_mode as u32 == AOM_SUPERRES_QTHRESH as u32
                || superres_mode as u32 == AOM_SUPERRES_AUTO as u32)
            && superres_denom != SCALE_NUMERATOR
        {
            let mult = if intra_only && frames_to_key <= 1 {
                SUPERRES_QADJ_PER_DENOM_KEYFRAME_SOLO
            } else if intra_only {
                SUPERRES_QADJ_PER_DENOM_KEYFRAME
            } else {
                SUPERRES_QADJ_PER_DENOM_ARFFRAME
            };
            active_cq_level = (active_cq_level - (superres_denom - 8) * mult).max(0);
        }
        if rc_mode as u32 == AOM_CQ as u32 && total_target_bits > 0 {
            let x = total_actual_bits as f64 / total_target_bits as f64;
            if x < CQ_ADJUST_THRESHOLD {
                active_cq_level = (active_cq_level as f64 * x / CQ_ADJUST_THRESHOLD) as i32;
            }
        }
        active_cq_level
    }

    pub(super) struct AdjustQCbrInputs {
        pub(super) q: i32,
        pub(super) active_worst_quality: i32,
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) prev_frame_dims: Option<(i32, i32)>,
        pub(super) is_intra_only: bool,
        pub(super) bit_depth: aom_bit_depth_t,
        pub(super) rc_1_frame: i32,
        pub(super) rc_2_frame: i32,
        pub(super) q_1_frame: i32,
        pub(super) q_2_frame: i32,
        pub(super) frame_source_sad: u64,
        pub(super) avg_source_sad: u64,
        pub(super) prev_avg_source_sad: u64,
        pub(super) static_since_last_scene_change: i32,
        pub(super) frames_since_key: i32,
        pub(super) avg_frame_bandwidth: i32,
        pub(super) prev_avg_frame_bandwidth: i32,
        pub(super) rtc_external_ratectrl: i32,
        pub(super) best_quality: i32,
        pub(super) worst_quality: i32,
        pub(super) buffer_level: i64,
        pub(super) optimal_buffer_level: i64,
        pub(super) maximum_buffer_size: i64,
        pub(super) aq_mode: AQ_MODE,
        pub(super) apply_cyclic_refresh: i32,
        pub(super) cr_sb_index: i32,
        pub(super) cr_last_sb_index: i32,
        pub(super) cr_counter_encode_maxq: i32,
        pub(super) is_screen_content_type: i32,
        pub(super) use_svc: i32,
        pub(super) rc_faster_convergence_static: i32,
        pub(super) check_scene_detection: i32,
        pub(super) gf_cbr_boost_pct: u32,
        pub(super) refresh_alt_ref: bool,
        pub(super) refresh_golden: bool,
        pub(super) svc_current_superframe: u32,
        pub(super) svc_number_temporal_layers: i32,
        pub(super) svc_spatial_layer_id: i32,
        pub(super) svc_temporal_layer_id: i32,
        pub(super) resize_mode: RESIZE_MODE,
        pub(super) tl0_last_q_key: i32,
        pub(super) tl0_last_q_inter: i32,
        pub(super) tl0_avg_frame_bandwidth: i32,
        pub(super) bias_recovery_frame: bool,
        pub(super) min_ref_dist: i32,
    }

    pub(super) fn adjust_q_cbr<F: Fn(i32, aom_bit_depth_t) -> f64>(
        p: &AdjustQCbrInputs,
        q_at: &F,
    ) -> i32 {
        let mut q = p.q;
        let overshoot_buffer_low = p.rc_1_frame == -1
            && p.frame_source_sad > 1000
            && p.buffer_level < (p.optimal_buffer_level >> 1)
            && p.frames_since_key > 4;
        let mut max_delta_down;
        let mut max_delta_up = if overshoot_buffer_low { 120 } else { 20 };
        let change_avg_frame_bandwidth = (p.avg_frame_bandwidth - p.prev_avg_frame_bandwidth)
            .wrapping_abs() as f64
            > 0.1f64 * p.avg_frame_bandwidth as f64;
        if p.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 && p.apply_cyclic_refresh != 0 {
            if p.is_screen_content_type != 0 && p.cr_sb_index > p.cr_last_sb_index {
                max_delta_down = clamp(p.q_1_frame / 32, 1, 8);
            } else {
                max_delta_down = clamp(p.q_1_frame / 8, 1, 16);
            }
            if p.use_svc == 0 && p.is_screen_content_type != 0 {
                if p.buffer_level > p.optimal_buffer_level {
                    max_delta_up = 4.max(max_delta_down);
                } else if !overshoot_buffer_low {
                    max_delta_up = 8.max(max_delta_down);
                }
            }
        } else {
            max_delta_down = if p.is_screen_content_type != 0 {
                clamp(p.q_1_frame / 16, 1, 8)
            } else {
                clamp(p.q_1_frame / 8, 1, 16)
            };
        }

        if p.rc_faster_convergence_static == 1
            && p.check_scene_detection != 0
            && p.frame_source_sad == 0
            && p.static_since_last_scene_change != 0
            && p.buffer_level > (p.optimal_buffer_level >> 1)
            && p.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
            && p.cr_counter_encode_maxq > 4
        {
            let (qp_delta, qp_bias) = if p.buffer_level > p.optimal_buffer_level {
                (60, 32)
            } else {
                (32, 16)
            };
            if p.rc_1_frame == 1 {
                q -= qp_bias;
            }
            max_delta_down = max_delta_down.max(qp_delta);
            max_delta_up = max_delta_up.min(4);
        }

        let change_target_bits_mb = match p.prev_frame_dims {
            Some((pw, ph)) => p.width != pw || p.height != ph || change_avg_frame_bandwidth,
            None => false,
        };

        if !p.is_intra_only
            && p.frames_since_key > 1
            && p.q_1_frame > 0
            && p.q_2_frame > 0
            && (p.use_svc == 0 || p.svc_current_superframe > p.svc_number_temporal_layers as u32)
            && !change_target_bits_mb
            && p.rtc_external_ratectrl == 0
            && (p.gf_cbr_boost_pct == 0 || !(p.refresh_alt_ref || p.refresh_golden))
        {
            if p.rc_1_frame * p.rc_2_frame == -1
                && p.q_1_frame != p.q_2_frame
                && !overshoot_buffer_low
            {
                let lo = p.q_1_frame.min(p.q_2_frame);
                let hi = p.q_1_frame.max(p.q_2_frame);
                let qclamp = clamp(q, lo, hi);
                if p.rc_1_frame == -1 && q > qclamp && p.frames_since_key > 10 {
                    q = (q + qclamp) >> 1;
                } else {
                    q = qclamp;
                }
            }
            if p.check_scene_detection != 0
                && p.prev_avg_source_sad > 0
                && p.frames_since_key > 10
                && p.frame_source_sad > 0
                && p.rtc_external_ratectrl == 0
            {
                let delta = p.avg_source_sad as f64 / p.prev_avg_source_sad as f64 - 1.0f64;
                if delta < 0.0f64
                    && p.buffer_level > (p.optimal_buffer_level >> 2)
                    && q > (p.worst_quality >> 1)
                {
                    let q_adj_factor = 1.0f64 + 0.5f64 * (4.0f64 * delta).tanh();
                    let q_val = q_at(q, p.bit_depth);
                    q += compute_qdelta(
                        p.best_quality,
                        p.worst_quality,
                        q_val,
                        q_val * q_adj_factor,
                        p.bit_depth,
                        q_at,
                    );
                } else if p.q_1_frame - q > 0
                    && delta > 0.1f64
                    && p.buffer_level < p.maximum_buffer_size.min(p.optimal_buffer_level << 1)
                {
                    q = (3 * q + p.q_1_frame) >> 2;
                }
            }
            if p.q_1_frame - q > max_delta_down {
                q = p.q_1_frame - max_delta_down;
            } else if q - p.q_1_frame > max_delta_up {
                q = p.q_1_frame + max_delta_up;
            }
        }

        if p.svc_number_temporal_layers > 1
            && p.svc_spatial_layer_id == 0
            && !change_target_bits_mb
            && p.rtc_external_ratectrl == 0
            && p.resize_mode as i32 != RESIZE_DYNAMIC as i32
        {
            if p.svc_temporal_layer_id > 0 {
                let last_qindex_tl0 = if p.frames_since_key < p.svc_number_temporal_layers {
                    p.tl0_last_q_key
                } else {
                    p.tl0_last_q_inter
                };
                if p.avg_frame_bandwidth < p.tl0_avg_frame_bandwidth && q < last_qindex_tl0 - 4 {
                    q = last_qindex_tl0 - 4;
                }
            } else if p.svc_temporal_layer_id == 0
                && !p.is_intra_only
                && p.buffer_level > (p.optimal_buffer_level >> 2)
                && p.frame_source_sad < 100000
            {
                let delta_0 = if p.svc_number_temporal_layers == 2 {
                    4
                } else {
                    10
                };
                q -= delta_0;
            }
        }

        if p.use_svc == 0 {
            if let Some((pw, ph)) = p.prev_frame_dims {
                if (p.width * p.height) as f64 > 1.5f64 * pw as f64 * ph as f64 {
                    q = (q + p.active_worst_quality) >> 1;
                }
            }
        }
        if p.bias_recovery_frame {
            q -= p.min_ref_dist.min(20);
        }
        clamp(q, p.best_quality, p.worst_quality)
    }

    #[inline]
    pub(super) fn calc_active_worst_quality_no_stats_vbr(
        frame_type: FRAME_TYPE,
        curr_frame: u32,
        worst_quality: i32,
        last_q_key: i32,
        last_q_inter: i32,
        is_src_frame_alt_ref: i32,
        refresh_golden: bool,
        refresh_bwd_ref: bool,
        refresh_alt_ref: bool,
    ) -> i32 {
        let awq = if frame_type as i32 == KEY_FRAME as i32 {
            if curr_frame == 0 {
                worst_quality
            } else {
                last_q_key * 2
            }
        } else if is_src_frame_alt_ref == 0
            && (refresh_golden || refresh_bwd_ref || refresh_alt_ref)
        {
            if curr_frame == 1 {
                last_q_key * 5 / 4
            } else {
                last_q_inter
            }
        } else if curr_frame == 1 {
            last_q_key * 2
        } else {
            last_q_inter * 2
        };
        awq.min(worst_quality)
    }

    pub(super) struct WorstQCbrInputs {
        pub(super) is_intra_only: bool,
        pub(super) rc_compute_spatial_var_sc_kf: i32,
        pub(super) svc_number_spatial_layers: i32,
        pub(super) svc_number_temporal_layers: i32,
        pub(super) svc_temporal_layer_id: i32,
        pub(super) frame_spatial_variance: u64,
        pub(super) buffer_level: i64,
        pub(super) optimal_buffer_level: i64,
        pub(super) maximum_buffer_size: i64,
        pub(super) avg_frame_bandwidth: i32,
        pub(super) last_encoded_size_keyframe: i32,
        pub(super) last_target_size_keyframe: i32,
        pub(super) best_quality: i32,
        pub(super) worst_quality: i32,
        pub(super) avg_qindex_key: i32,
        pub(super) avg_qindex_inter: i32,
        pub(super) tl0_avg_qindex_key: i32,
        pub(super) tl0_last_q_key: i32,
        pub(super) frames_since_key: i32,
        pub(super) frame_number: u32,
        pub(super) aq_mode: AQ_MODE,
        pub(super) use_svc: i32,
        pub(super) content: aom_tune_content,
    }

    pub(super) fn calc_active_worst_quality_no_stats_cbr(p: &WorstQCbrInputs) -> i32 {
        let num_frames_weight_key = (5 * p.svc_number_temporal_layers) as u32;
        let critical_level = p.optimal_buffer_level >> 3;
        if p.is_intra_only {
            if p.rc_compute_spatial_var_sc_kf != 0
                && p.svc_number_spatial_layers == 1
                && p.frame_spatial_variance < 1000
                && p.buffer_level > p.optimal_buffer_level
                && p.optimal_buffer_level > ((p.avg_frame_bandwidth << 3) as i64)
                && p.last_encoded_size_keyframe < (p.last_target_size_keyframe << 3)
            {
                let ambient_qp = if p.buffer_level > ((9i64 * p.optimal_buffer_level) >> 3) {
                    p.avg_qindex_inter
                } else {
                    (p.worst_quality + p.avg_qindex_inter) >> 1
                };
                return p.worst_quality.min(ambient_qp.max(p.best_quality));
            }
            return p.worst_quality;
        }
        let avg_qindex_key = if p.svc_number_temporal_layers > 1 {
            p.tl0_avg_qindex_key.min(p.tl0_last_q_key)
        } else {
            p.avg_qindex_key
        };
        let mut ambient_qp = if p.svc_temporal_layer_id > 0
            && p.frames_since_key < 2 * p.svc_number_temporal_layers
        {
            avg_qindex_key
        } else if p.frame_number < num_frames_weight_key {
            p.avg_qindex_inter.min(avg_qindex_key)
        } else {
            p.avg_qindex_inter
        };
        ambient_qp = p.worst_quality.min(ambient_qp);

        if p.buffer_level > p.optimal_buffer_level {
            let (mut awq, max_adj_down) = if p.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
                && p.use_svc == 0
                && p.content as u32 == AOM_CONTENT_SCREEN as u32
            {
                let base = p.worst_quality.min(ambient_qp);
                (base, 4.min(base / 16))
            } else {
                let base = p.worst_quality.min(ambient_qp * 5 / 4);
                (base, base / 3)
            };
            if max_adj_down != 0 {
                let buff_lvl_step =
                    (p.maximum_buffer_size - p.optimal_buffer_level) / max_adj_down as i64;
                let adjustment = if buff_lvl_step != 0 {
                    ((p.buffer_level - p.optimal_buffer_level) / buff_lvl_step) as i32
                } else {
                    0
                };
                awq -= adjustment;
            }
            awq
        } else if p.buffer_level > critical_level {
            let mut awq = p.worst_quality.min(ambient_qp);
            if critical_level != 0 {
                let buff_lvl_step = p.optimal_buffer_level - critical_level;
                let adjustment = if buff_lvl_step != 0 {
                    ((p.worst_quality - ambient_qp) as i64
                        * (p.optimal_buffer_level - p.buffer_level)
                        / buff_lvl_step) as i32
                } else {
                    0
                };
                awq += adjustment;
            }
            awq
        } else {
            p.worst_quality
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn calc_active_best_quality_no_stats_cbr<F: Fn(i32, aom_bit_depth_t) -> f64>(
        luts: &MinqLuts,
        active_worst_quality: i32,
        width: i32,
        height: i32,
        cm_width: i32,
        cm_height: i32,
        bit_depth: aom_bit_depth_t,
        rtc_mode: bool,
        is_intra_only: bool,
        this_key_frame_forced: i32,
        last_boosted_qindex: i32,
        frame_number: u32,
        best_quality: i32,
        worst_quality: i32,
        kf_boost: i32,
        gfu_boost: i32,
        gfu_boost_average: i32,
        avg_qindex_key: i32,
        avg_qindex_inter: i32,
        is_src_frame_alt_ref: i32,
        use_svc: i32,
        gf_cbr_boost_pct: u32,
        refresh_golden: bool,
        refresh_alt_ref: bool,
        frames_since_key: i32,
        q_at: &F,
    ) -> i32 {
        let res_idx = res_idx_from_dims(cm_width, cm_height);
        let mut abq = best_quality;
        if is_intra_only {
            if this_key_frame_forced != 0 {
                let qindex = last_boosted_qindex;
                let last_boosted_q = q_at(qindex, bit_depth);
                let delta_qindex = compute_qdelta(
                    best_quality,
                    worst_quality,
                    last_boosted_q,
                    last_boosted_q * 0.75f64,
                    bit_depth,
                    q_at,
                );
                abq = (qindex + delta_qindex).max(best_quality);
            } else if frame_number > 0 {
                let mut q_adj_factor = 1.0f64;
                abq = get_kf_active_quality(
                    luts,
                    kf_boost,
                    avg_qindex_key,
                    bit_depth,
                    res_idx,
                    rtc_mode,
                );
                if width * height <= 352 * 288 {
                    q_adj_factor -= 0.25f64;
                }
                let q_val = q_at(abq, bit_depth);
                abq += compute_qdelta(
                    best_quality,
                    worst_quality,
                    q_val,
                    q_val * q_adj_factor,
                    bit_depth,
                    q_at,
                );
            }
        } else if is_src_frame_alt_ref == 0
            && use_svc == 0
            && gf_cbr_boost_pct != 0
            && (refresh_golden || refresh_alt_ref)
        {
            let mut q = active_worst_quality;
            if frames_since_key > 1 && avg_qindex_inter < active_worst_quality {
                q = avg_qindex_inter;
            }
            abq = get_gf_active_quality(
                luts,
                gfu_boost,
                gfu_boost_average,
                q,
                bit_depth,
                res_idx,
                rtc_mode,
            );
        } else {
            let bd = luts
                .for_bd(bit_depth, 1380, c"calc_active_best_quality_no_stats_cbr")
                .expect("valid bit depth");
            let avg_q = if frame_number > 1 {
                avg_qindex_inter
            } else {
                avg_qindex_key
            };
            let idx = if avg_q < active_worst_quality {
                avg_q
            } else {
                active_worst_quality
            };
            abq = bd.rtc[idx as usize];
        }
        abq
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn get_intra_q_and_bounds<F: Fn(i32, aom_bit_depth_t) -> f64>(
        luts: &MinqLuts,
        width: i32,
        height: i32,
        cm_width: i32,
        cm_height: i32,
        bit_depth: aom_bit_depth_t,
        rtc_mode: bool,
        rc_mode: aom_rc_mode,
        frames_to_key: i32,
        cq_level: i32,
        this_key_frame_forced: i32,
        last_boosted_qindex: i32,
        last_kf_qindex: i32,
        best_quality: i32,
        worst_quality: i32,
        kf_boost: i32,
        is_screen_content_type: i32,
        is_twopass_consume: bool,
        last_kfgroup_zeromotion_pct: i32,
        kf_zeromotion_pct: i32,
        superres_mode: aom_superres_mode,
        superres_denom: i32,
        mut active_worst_quality: i32,
        q_at: &F,
    ) -> (i32, i32) {
        let res_idx = res_idx_from_dims(cm_width, cm_height);
        let active_best_quality;
        if frames_to_key <= 1 && rc_mode as u32 == AOM_Q as u32 {
            active_best_quality = cq_level;
            active_worst_quality = cq_level;
        } else if this_key_frame_forced != 0 {
            if is_twopass_consume && last_kfgroup_zeromotion_pct >= STATIC_MOTION_THRESH {
                let qindex = last_kf_qindex.min(last_boosted_qindex);
                active_best_quality = qindex;
                let last_boosted_q = q_at(qindex, bit_depth);
                let delta_qindex = compute_qdelta(
                    best_quality,
                    worst_quality,
                    last_boosted_q,
                    last_boosted_q * 1.25f64,
                    bit_depth,
                    q_at,
                );
                active_worst_quality = (qindex + delta_qindex).min(active_worst_quality);
            } else {
                let qindex = last_boosted_qindex;
                let last_boosted_q = q_at(qindex, bit_depth);
                let delta_qindex = compute_qdelta(
                    best_quality,
                    worst_quality,
                    last_boosted_q,
                    last_boosted_q * 0.50f64,
                    bit_depth,
                    q_at,
                );
                active_best_quality = (qindex + delta_qindex).max(best_quality);
            }
        } else {
            let mut q_adj_factor = 1.0f64;
            let mut abq = get_kf_active_quality(
                luts,
                kf_boost,
                active_worst_quality,
                bit_depth,
                res_idx,
                rtc_mode,
            );
            if is_screen_content_type != 0 {
                abq /= 2;
            }
            if is_twopass_consume && kf_zeromotion_pct >= STATIC_KF_GROUP_THRESH {
                abq /= 3;
            }
            if width * height <= 352 * 288 {
                q_adj_factor -= 0.25f64;
            }
            if is_twopass_consume {
                q_adj_factor += 0.05f64 - 0.001f64 * kf_zeromotion_pct as f64;
            }
            let q_val = q_at(abq, bit_depth);
            abq += compute_qdelta(
                best_quality,
                worst_quality,
                q_val,
                q_val * q_adj_factor,
                bit_depth,
                q_at,
            );
            if rc_mode as u32 == AOM_Q as u32
                && (superres_mode as u32 == AOM_SUPERRES_QTHRESH as u32
                    || superres_mode as u32 == AOM_SUPERRES_AUTO as u32)
                && superres_denom != SCALE_NUMERATOR
            {
                abq = (abq - (superres_denom - 8) * 2).max(0);
            }
            active_best_quality = abq;
        }
        (active_best_quality, active_worst_quality)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn get_active_best_quality(
        luts: &MinqLuts,
        active_worst_quality: i32,
        cq_level: i32,
        bit_depth: aom_bit_depth_t,
        cm_width: i32,
        cm_height: i32,
        rtc_mode: bool,
        rc_mode: aom_rc_mode,
        update_type: FRAME_UPDATE_TYPE,
        large_scale_tiles: u32,
        refresh_golden: bool,
        refresh_alt_ref: bool,
        frames_since_key: i32,
        avg_qindex_inter: i32,
        gfu_boost: i32,
        gfu_boost_average: i32,
        arf_boost_factor: f32,
        arf_q: i32,
        pyramid_level: i32,
    ) -> i32 {
        let is_intrl_arf_boost = update_type as i32 == INTNL_ARF_UPDATE as i32;
        let mut is_leaf_frame = !(update_type as i32 == ARF_UPDATE as i32
            || update_type as i32 == GF_UPDATE as i32
            || is_intrl_arf_boost);
        let res_idx = res_idx_from_dims(cm_width, cm_height);
        if large_scale_tiles != 0 {
            is_leaf_frame = !(refresh_golden || refresh_alt_ref || is_intrl_arf_boost);
        }
        let is_overlay_frame = update_type as i32 == OVERLAY_UPDATE as i32
            || update_type as i32 == INTNL_OVERLAY_UPDATE as i32;
        if is_leaf_frame || is_overlay_frame {
            if rc_mode as u32 == AOM_Q as u32 {
                return cq_level;
            }
            let bd = luts
                .for_bd(bit_depth, 2081, c"get_active_best_quality")
                .expect("valid bit depth");
            let mut abq = bd.inter[usize::from(rtc_mode)][usize::from(res_idx > 1)]
                [active_worst_quality as usize];
            if rc_mode as u32 == AOM_CQ as u32 && abq < cq_level {
                abq = cq_level;
            }
            return abq;
        }
        let mut q = active_worst_quality;
        if frames_since_key > 1 && avg_qindex_inter < active_worst_quality {
            q = avg_qindex_inter;
        }
        if rc_mode as u32 == AOM_CQ as u32 && q < cq_level {
            q = cq_level;
        }
        let mut abq = get_gf_active_quality(
            luts,
            gfu_boost,
            gfu_boost_average,
            q,
            bit_depth,
            res_idx,
            rtc_mode,
        );
        if rc_mode as u32 == AOM_CQ as u32 {
            abq = abq * 15 / 16;
        }
        let min_boost = get_gf_high_motion_quality(luts, q, bit_depth, res_idx, rtc_mode);
        let boost = min_boost - abq;
        abq = min_boost - (boost as f32 * arf_boost_factor) as i32;
        if !is_intrl_arf_boost {
            return abq;
        }
        if rc_mode as u32 == AOM_Q as u32 || rc_mode as u32 == AOM_CQ as u32 {
            abq = arf_q;
        }
        let mut this_height = pyramid_level;
        while this_height > 1 {
            abq = (abq + active_worst_quality + 1) / 2;
            this_height -= 1;
        }
        abq
    }

    #[inline]
    pub(super) fn frame_type_qdelta_rate_factor(
        update_type: FRAME_UPDATE_TYPE,
        layer_depth: i32,
    ) -> f64 {
        let rf_lvl = get_rate_factor_level(update_type);
        let arf_layer = layer_depth.min(6) as usize;
        if rf_lvl as i32 == INTER_NORMAL as i32 {
            1.0f64
        } else {
            ARF_LAYER_DELTAS[arf_layer]
        }
    }

    #[inline]
    pub(super) fn compute_frame_size_bounds(
        rc_mode: aom_rc_mode,
        recode_tolerance: i32,
        frame_target: i32,
        max_frame_bandwidth: i32,
    ) -> (i32, i32) {
        if rc_mode as u32 == AOM_Q as u32 {
            (0, i32::MAX)
        } else {
            c_assert!(
                recode_tolerance <= 100,
                c"cpi->sf.hl_sf.recode_tolerance <= 100",
                c"upstream/aom/av1/encoder/ratectrl.c",
                2399,
                c"av1_rc_compute_frame_size_bounds"
            );
            let tolerance =
                100i64.max(recode_tolerance as i64 * frame_target as i64 / 100i64) as i32;
            let undershoot = (frame_target - tolerance).max(0);
            let overshoot =
                (frame_target as i64 + tolerance as i64).min(max_frame_bandwidth as i64) as i32;
            (undershoot, overshoot)
        }
    }

    #[inline]
    pub(super) fn compute_frame_target(
        mut target: i32,
        is_scaled: bool,
        rc_mode: aom_rc_mode,
        cfg_w: i32,
        cfg_h: i32,
        width: i32,
        height: i32,
    ) -> (i32, i32) {
        if is_scaled && rc_mode as u32 != AOM_CBR as u32 {
            target = saturate_cast_double_to_int(
                target as f64 * resize_rate_factor(cfg_w, cfg_h, width, height),
            );
        }
        let sb64_target_rate =
            (((target as i64) << 12) / (width * height) as i64).min(i32::MAX as i64) as i32;
        (target, sb64_target_rate)
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_vbr_rate_correction(
        this_frame_target: i32,
        vbr_bits_off_target: i64,
        vbr_bits_off_target_fast: i64,
        stats_count: f64,
        frame_number: u32,
        is_kf_gf_arf: bool,
        is_src_frame_alt_ref: i32,
        avg_frame_bandwidth: i32,
    ) -> (i32, Option<i32>) {
        let mut frame_target = this_frame_target as i64;
        let rem = stats_count - frame_number as f64;
        let frame_window = (if 16.0f64 < rem { 16.0f64 } else { rem }) as i32;
        if frame_window > 0 {
            let per_frame = (vbr_bits_off_target / frame_window as i64).wrapping_abs();
            let cap = frame_target * 50i64 / 100i64;
            let max_delta = per_frame.min(cap);
            frame_target += if vbr_bits_off_target >= 0 {
                max_delta
            } else {
                -max_delta
            };
        }
        let mut fast_extra_out = None;
        if !is_kf_gf_arf && vbr_bits_off_target_fast != 0 && is_src_frame_alt_ref == 0 {
            let one_frame_bits = (avg_frame_bandwidth as i64).max(frame_target);
            let mut fast_extra_bits = vbr_bits_off_target_fast.min(one_frame_bits);
            fast_extra_bits = fast_extra_bits
                .min((one_frame_bits / 8i64).max(vbr_bits_off_target_fast / 8i64))
                .min(i32::MAX as i64);
            if fast_extra_bits > 0 {
                frame_target += fast_extra_bits;
            }
            fast_extra_out = Some(fast_extra_bits as i32);
        }
        (frame_target.min(i32::MAX as i64) as i32, fast_extra_out)
    }

    #[inline]
    pub(super) fn calc_pframe_target_one_pass_vbr(
        is_rt_lag: bool,
        frame_update_type: FRAME_UPDATE_TYPE,
        avg_frame_bandwidth: i32,
        baseline_gf_interval: i32,
        min_frame_bandwidth: i32,
        max_frame_bandwidth: i32,
        max_inter_bitrate_pct: u32,
    ) -> i32 {
        let af_ratio = if is_rt_lag { 6 } else { 10 };
        let denom = (baseline_gf_interval + af_ratio - 1) as i64;
        let target = if frame_update_type as i32 == KF_UPDATE as i32
            || frame_update_type as i32 == GF_UPDATE as i32
            || frame_update_type as i32 == ARF_UPDATE as i32
        {
            avg_frame_bandwidth as i64 * baseline_gf_interval as i64 * af_ratio as i64 / denom
        } else {
            avg_frame_bandwidth as i64 * baseline_gf_interval as i64 / denom
        };
        clamp_pframe_target_size(
            target,
            frame_update_type,
            min_frame_bandwidth,
            avg_frame_bandwidth,
            max_frame_bandwidth,
            max_inter_bitrate_pct,
        )
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn calc_pframe_target_one_pass_cbr(
        is_rt_lag: bool,
        refresh_alt_ref: bool,
        refresh_golden: bool,
        optimal_buffer_level: i64,
        buffer_level: i64,
        avg_frame_bandwidth: i32,
        baseline_gf_interval: i32,
        gf_cbr_boost_pct: u32,
        frame_update_type: FRAME_UPDATE_TYPE,
        svc_avg_frame_size: Option<i32>,
        under_shoot_pct: i32,
        over_shoot_pct: i32,
        max_inter_bitrate_pct: u32,
    ) -> i32 {
        let mut diff = optimal_buffer_level - buffer_level;
        if is_rt_lag && (refresh_alt_ref || refresh_golden) {
            diff = diff.min(-optimal_buffer_level);
        }
        let one_pct_bits = 1i64 + optimal_buffer_level / 100i64;
        let mut min_frame_target = (avg_frame_bandwidth >> 4).max(200);
        let mut target = if gf_cbr_boost_pct != 0 {
            let af_ratio_pct = gf_cbr_boost_pct.wrapping_add(100) as i32;
            let denom = (baseline_gf_interval * 100 + af_ratio_pct - 100) as i64;
            if frame_update_type as i32 == GF_UPDATE as i32
                || frame_update_type as i32 == OVERLAY_UPDATE as i32
            {
                avg_frame_bandwidth as i64 * baseline_gf_interval as i64 * af_ratio_pct as i64
                    / denom
            } else {
                avg_frame_bandwidth as i64 * baseline_gf_interval as i64 * 100i64 / denom
            }
        } else {
            avg_frame_bandwidth as i64
        };
        if let Some(svc_avg) = svc_avg_frame_size {
            target = svc_avg as i64;
            min_frame_target = (svc_avg >> 4).max(200);
        }
        if diff > 0 {
            let pct_low = (diff / one_pct_bits).min(under_shoot_pct as i64) as i32;
            target -= target * pct_low as i64 / 200i64;
        } else if diff < 0 {
            let pct_high = ((-diff) / one_pct_bits).min(over_shoot_pct as i64) as i32;
            target += target * pct_high as i64 / 200i64;
        }
        if max_inter_bitrate_pct != 0 {
            let max_rate = avg_frame_bandwidth as i64 * max_inter_bitrate_pct as i64 / 100i64;
            target = target.min(max_rate);
        }
        target = target.min(i32::MAX as i64);
        min_frame_target.max(target as i32)
    }

    #[inline]
    pub(super) fn calc_iframe_target_one_pass_cbr(
        frame_number: u32,
        starting_buffer_level: i64,
        svc_number_temporal_layers: i32,
        framerate: f64,
        frames_since_key: i32,
        avg_frame_bandwidth: i32,
        max_frame_bandwidth: i32,
        max_intra_bitrate_pct: u32,
    ) -> i32 {
        let target = if frame_number == 0 {
            let mut t = (starting_buffer_level / 2i64).min(i32::MAX as i64) as i32 as i64;
            if svc_number_temporal_layers > 1 && t < (i32::MAX >> 2) as i64 {
                t <<= 2.min(svc_number_temporal_layers - 1);
            }
            t
        } else {
            let mut kf_boost = 32.max((2.0f64 * framerate - 16.0f64).round() as i32);
            if (frames_since_key as f64) < framerate / 2.0f64 {
                kf_boost = ((kf_boost * frames_since_key) as f64 / (framerate / 2.0f64)) as i32;
            }
            ((16 + kf_boost) as i64 * avg_frame_bandwidth as i64) >> 4
        };
        clamp_iframe_target_size(
            target,
            avg_frame_bandwidth,
            max_frame_bandwidth,
            max_intra_bitrate_pct,
        )
    }

    #[inline]
    pub(super) fn compute_golden_update(
        aq_mode: AQ_MODE,
        cr_percent_refresh: i32,
        gf_length_lvl: i32,
        avg_frame_low_motion: i32,
    ) -> i32 {
        const GF_LENGTH_MULT: [i32; 2] = [8, 4];
        let divisor = if aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
            cr_percent_refresh
        } else {
            10
        };
        let mut interval = if divisor > 0 {
            (GF_LENGTH_MULT[gf_length_lvl as usize] * (100 / divisor)).min(160)
        } else {
            FIXED_GF_INTERVAL_RT
        };
        if avg_frame_low_motion != 0 && avg_frame_low_motion < 40 {
            interval = 16;
        }
        interval
    }

    pub(super) struct RtcRefStructPlan {
        pub(super) ref_frame_flags: i32,
        pub(super) golden_frame_refresh: bool,
        pub(super) ref_idx: [i32; INTER_REFS_PER_FRAME as usize],
        pub(super) refresh: [i32; REF_FRAMES as usize],
        pub(super) gld_idx_1layer: i32,
        pub(super) rt_reduce_num_ref_buffers: i32,
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_rtc_ref_structure_one_layer(
        frame_number: u32,
        sad_based_adp_altref_lag: i32,
        avg_source_sad: u64,
        force_only_last_ref: i32,
        ref_frame_comp_nonrd_1: i32,
        gf_update: i32,
        frame_type: FRAME_TYPE,
    ) -> RtcRefStructPlan {
        let mut lag_alt = 4u32;
        if sad_based_adp_altref_lag != 0 {
            lag_alt = 6;
            const TH_FRAME_SAD: [[u64; 3]; 4] = [
                [18000, 18000, 18000],
                [25000, 25000, 25000],
                [40000, 30000, 20000],
                [30000, 25000, 20000],
            ];
            let th_idx = sad_based_adp_altref_lag - 1;
            c_assert!(
                th_idx < 4,
                c"th_idx < 4",
                c"upstream/aom/av1/encoder/ratectrl.c",
                3115,
                c"av1_set_rtc_reference_structure_one_layer"
            );
            let row = &TH_FRAME_SAD[th_idx as usize];
            if avg_source_sad > row[0] {
                lag_alt = 3;
            } else if avg_source_sad > row[1] {
                lag_alt = 4;
            } else if avg_source_sad > row[2] {
                lag_alt = 5;
            }
        }
        let mut ref_idx = [7i32; INTER_REFS_PER_FRAME as usize];
        let mut refresh = [0i32; REF_FRAMES as usize];
        let mut ref_frame_flags = AOM_LAST_FLAG as i32;
        if force_only_last_ref == 0 {
            ref_frame_flags ^= AOM_ALT_FLAG as i32;
            ref_frame_flags ^= AOM_GOLD_FLAG as i32;
            if ref_frame_comp_nonrd_1 != 0 {
                ref_frame_flags ^= AOM_LAST2_FLAG as i32;
            }
        }
        let sh = 6u32;
        let last_idx = if frame_number > 1 {
            frame_number.wrapping_sub(1).wrapping_rem(sh) as i32
        } else {
            0
        };
        let last_idx_refresh = frame_number.wrapping_rem(sh) as i32;
        let gld_idx = 6;
        let alt_ref_idx = if frame_number > lag_alt {
            frame_number.wrapping_sub(lag_alt).wrapping_rem(sh) as i32
        } else {
            0
        };
        let last2_idx = if ref_frame_comp_nonrd_1 != 0 && frame_number > 2 {
            frame_number.wrapping_sub(2).wrapping_rem(sh) as i32
        } else {
            0
        };
        ref_idx[0] = last_idx;
        ref_idx[1] = last_idx_refresh;
        if ref_frame_comp_nonrd_1 != 0 {
            ref_idx[1] = last2_idx;
            ref_idx[2] = last_idx_refresh;
        }
        ref_idx[3] = gld_idx;
        ref_idx[6] = alt_ref_idx;
        refresh[last_idx_refresh as usize] = 1;
        let mut golden_frame_refresh = false;
        if gf_update != 0 && frame_type as i32 != KEY_FRAME as i32 {
            golden_frame_refresh = true;
            refresh[gld_idx as usize] = 1;
        }
        let mut rt_reduce = 1i32;
        rt_reduce &= i32::from(ref_idx[0] < 7);
        rt_reduce &= i32::from(ref_idx[1] < 7);
        rt_reduce &= i32::from(ref_idx[3] < 7);
        rt_reduce &= i32::from(ref_idx[6] < 7);
        if ref_frame_comp_nonrd_1 != 0 {
            rt_reduce &= i32::from(ref_idx[2] < 7);
        }
        RtcRefStructPlan {
            ref_frame_flags,
            golden_frame_refresh,
            ref_idx,
            refresh,
            gld_idx_1layer: gld_idx,
            rt_reduce_num_ref_buffers: rt_reduce,
        }
    }

    #[inline]
    pub(super) fn block_is_active(
        active_map_4x4: &[u8],
        mi_cols: i32,
        mi_rows: i32,
        sbi_col: i32,
        sbi_row: i32,
    ) -> bool {
        let r = sbi_row << 4;
        let c = sbi_col << 4;
        let row_max = 16.min(mi_rows - r);
        let col_max = 16.min(mi_cols - c);
        let mut x = 0;
        while x < row_max {
            let mut y = 0;
            while y < col_max {
                if active_map_4x4[((r + x) * mi_cols + (c + y)) as usize] as i32
                    == AM_SEGMENT_ID_ACTIVE
                {
                    return true;
                }
                y += 4;
            }
            x += 4;
        }
        false
    }

    #[inline]
    pub(super) fn decide_key_frame(
        frame_number: u32,
        frame_flags: u32,
        use_svc: i32,
        auto_key: bool,
        frames_to_key: i32,
        svc_spatial_layer_id: i32,
        key_freq_max: i32,
        current_superframe: u32,
    ) -> bool {
        if frame_number == 0 || (frame_flags & FRAMEFLAGS_KEY as u32) != 0 {
            return true;
        }
        if use_svc == 0 {
            auto_key && frames_to_key == 0
        } else {
            svc_spatial_layer_id == 0
                && auto_key
                && (key_freq_max == 0 || current_superframe.wrapping_rem(key_freq_max as u32) == 0)
        }
    }

    #[inline]
    pub(super) fn compute_overshoot_q(
        cur_q: i32,
        worst_quality: i32,
        svc_spatial_layer_id: i32,
        inter_layer_pred_on: bool,
        rc_compute_spatial_var_sc_kf: i32,
        frame_spatial_variance: u64,
        frame_source_sad: u64,
        width: i32,
        height: i32,
        buffer_level: i64,
        optimal_buffer_level: i64,
        avg_source_sad: u64,
        is_screen_content: bool,
    ) -> i32 {
        if svc_spatial_layer_id > 0 && inter_layer_pred_on {
            (worst_quality + cur_q) >> 1
        } else if rc_compute_spatial_var_sc_kf != 0 {
            if frame_spatial_variance < 100 {
                (worst_quality + cur_q) >> 1
            } else if frame_spatial_variance < 400
                || (frame_source_sad < 80000 && frame_spatial_variance < 1000)
            {
                (3 * worst_quality + cur_q) >> 2
            } else {
                worst_quality
            }
        } else {
            let sad_thr = (64 * 64 * 32) as u64;
            let mut q = if width * height >= 1280 * 720
                && buffer_level > (optimal_buffer_level >> 1)
                && avg_source_sad < sad_thr
            {
                (cur_q + worst_quality) >> 1
            } else {
                (3 * worst_quality + cur_q) >> 2
            };
            if is_screen_content {
                q = worst_quality;
            }
            q
        }
    }

    #[inline]
    pub(super) fn should_postencode_drop_cbr(
        high_source_sad: i32,
        buffer_level: i64,
        optimal_buffer_level: i64,
        avg_frame_bandwidth: i32,
        frame_size_bits: usize,
        base_qindex: i32,
        worst_quality: i32,
    ) -> bool {
        let new_buffer_level = buffer_level + avg_frame_bandwidth as i64 - frame_size_bits as i64;
        let qp_thresh = 3 * (worst_quality >> 2);
        let buffer_thresh = optimal_buffer_level >> 2;
        high_source_sad == 0
            && new_buffer_level < buffer_thresh
            && frame_size_bits > 8u32.wrapping_mul(avg_frame_bandwidth as u32) as usize
            && base_qindex < qp_thresh
    }

    #[inline]
    pub(super) fn compute_dynamic_resize_step(
        cur_state: RESIZE_STATE,
        one_half_only: i32,
        down_size_on: bool,
        resize_avg_qp: i32,
        resize_count: i32,
        resize_buffer_underflow: i32,
        worst_quality: i32,
    ) -> (RESIZE_ACTION, RESIZE_STATE) {
        let avg_qp = resize_avg_qp / resize_count;
        if resize_buffer_underflow > (resize_count >> 2) && down_size_on {
            if cur_state as u32 == THREE_QUARTER as u32 {
                return (DOWN_ONEHALF, ONE_HALF);
            } else if cur_state as u32 == ORIG as u32 {
                return if one_half_only != 0 {
                    (DOWN_ONEHALF, ONE_HALF)
                } else {
                    (DOWN_THREEFOUR, THREE_QUARTER)
                };
            }
        } else if cur_state as u32 != ORIG as u32 && avg_qp < 70 * worst_quality / 100 {
            if cur_state as u32 == THREE_QUARTER as u32
                || avg_qp < 50 * worst_quality / 100
                || one_half_only != 0
            {
                return (UP_ORIG, ORIG);
            } else if cur_state as u32 == ONE_HALF as u32 {
                return (UP_THREEFOUR, THREE_QUARTER);
            }
        }
        (NO_RESIZE, cur_state)
    }

    #[inline]
    pub(super) fn compute_resize_dims_for_action(
        action: RESIZE_ACTION,
        cfg_w: i32,
        cfg_h: i32,
    ) -> (i32, i32) {
        let (num, den) =
            if action as i32 == DOWN_THREEFOUR as i32 || action as i32 == UP_THREEFOUR as i32 {
                (3, 4)
            } else if action as i32 == DOWN_ONEHALF as i32 {
                (1, 2)
            } else {
                (1, 1)
            };
        (cfg_w * num / den, cfg_h * num / den)
    }

    #[inline]
    pub(super) fn compute_resize_pending_dims(
        state: RESIZE_STATE,
        cfg_w: i32,
        cfg_h: i32,
    ) -> (i32, i32) {
        if state as u32 == THREE_QUARTER as u32 {
            ((3 + cfg_w * 3) >> 2, (3 + cfg_h * 3) >> 2)
        } else if state as u32 == ONE_HALF as u32 {
            ((1 + cfg_w) >> 1, (1 + cfg_h) >> 1)
        } else {
            (cfg_w, cfg_h)
        }
    }

    #[inline]
    pub(super) fn compute_scroll_pt_coords(
        pts: i32,
        src_w: i32,
        src_h: i32,
        sw_col: i32,
        sw_row: i32,
    ) -> (i32, i32) {
        let (fac, shift) = if pts == 1 {
            (1, 2)
        } else if pts == 2 {
            (3, 2)
        } else {
            (1, 1)
        };
        let raw_col = ((fac * src_w) >> shift) - 64;
        let raw_row = ((fac * src_h) >> shift) - 64;
        let pos_col = sw_col.max((src_w - sw_col - 1).min(raw_col));
        let pos_row = sw_row.max((src_h - sw_row - 1).min(raw_row));
        (pos_col, pos_row)
    }

    /// Pure-value snapshot of leaf `AV1_COMP`/`SequenceHeader` fields needed by
    /// bit-rate estimation helpers (`av1_rc_bits_per_mb`, `av1_estimate_bits_at_q`,
    /// `av1_compute_qdelta_by_rate`). Populated via raw leaf reads so concurrent
    /// FPMT or tile workers never fabricate whole-struct `&*cpi` borrows.
    #[derive(Clone, Copy)]
    pub(super) struct BpmSnap {
        pub(super) bit_depth: aom_bit_depth_t,
        pub(super) frame_type: FRAME_TYPE,
        pub(super) is_screen_content_type: i32,
        pub(super) accurate_bit_estimate: i32,
        pub(super) rc_mode: aom_rc_mode,
        pub(super) rec_sse: u64,
        pub(super) mbs: i32,
        pub(super) bit_est_ratio: i32,
        pub(super) rc_adjust_keyframe: i32,
        pub(super) max_intra_bitrate_pct: u32,
        pub(super) spatial_layer_id: i32,
        pub(super) perc_spatial_flat_blocks: i32,
        pub(super) last_encoded_size_keyframe: i32,
        pub(super) last_target_size_keyframe: i32,
        pub(super) frames_since_scene_change: i32,
        pub(super) frames_since_key: i32,
        pub(super) frame_spatial_variance: u64,
        pub(super) best_quality: i32,
        pub(super) worst_quality: i32,
    }

    /// Pure-value snapshot of disjoint leaf fields read from `cpi` and shared
    /// `ppi` (`p_rc`, `gf_group`, `rtc_ref`, `twopass`) for FPMT-safe rate
    /// control queries (`av1_rc_update_rate_correction_factors`,
    /// `av1_rc_regulate_q`, `av1_rc_pick_q_and_bounds`).
    #[derive(Clone, Copy)]
    pub(super) struct FpmtRcSnap {
        pub(super) bpm: BpmSnap,
        pub(super) cm_width: i32,
        pub(super) cm_height: i32,
        pub(super) frame_number: u32,
        pub(super) base_qindex: i32,
        pub(super) seg_enabled: u8,
        pub(super) superres_scale_denom: i32,
        pub(super) superres_mode: aom_superres_mode,
        pub(super) large_scale: u32,
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) sb_size: BLOCK_SIZE,
        pub(super) mib_size: i32,
        pub(super) unscaled_src_null: bool,
        pub(super) scaled_last_non_null: bool,
        pub(super) oxcf_mode: u8,
        pub(super) oxcf_width: i32,
        pub(super) oxcf_height: i32,
        pub(super) gf_cbr_boost_pct: u32,
        pub(super) cq_level: i32,
        pub(super) aq_mode: AQ_MODE,
        pub(super) content: aom_tune_content,
        pub(super) resize_mode: RESIZE_MODE,
        pub(super) overshoot_detection_cbr: u8,
        pub(super) rc_faster_convergence_static: i32,
        pub(super) check_scene_detection: i32,
        pub(super) rc_compute_spatial_var_sc_kf: i32,
        pub(super) refresh_golden: bool,
        pub(super) refresh_bwd: bool,
        pub(super) refresh_alt: bool,
        pub(super) rc: RATE_CONTROL,
        pub(super) svc_num_sl: i32,
        pub(super) svc_num_tl: i32,
        pub(super) svc_tl_id: i32,
        pub(super) svc_cur_superframe: u32,
        pub(super) use_svc: i32,
        pub(super) gf_update_type: FRAME_UPDATE_TYPE,
        pub(super) gf_layer_depth: i32,
        pub(super) cur_update_type: FRAME_UPDATE_TYPE,
        pub(super) cur_fp_level: i32,
        pub(super) cur_layer_depth: i32,
        pub(super) cur_frame_type: FRAME_TYPE,
        pub(super) prc_rcf: [f64; RATE_FACTOR_LEVELS as usize],
        pub(super) prc_buf_level: i64,
        pub(super) prc_opt_buf: i64,
        pub(super) prc_max_buf: i64,
        pub(super) prc_tot_target: i64,
        pub(super) prc_tot_actual: i64,
        pub(super) prc_this_kf_forced: i32,
        pub(super) prc_last_boosted: i32,
        pub(super) prc_last_kf_q: i32,
        pub(super) prc_kf_boost: i32,
        pub(super) prc_gfu_boost: i32,
        pub(super) prc_gfu_boost_avg: i32,
        pub(super) prc_arf_boost_factor: f32,
        pub(super) prc_arf_q: i32,
        pub(super) prc_avg_q: [i32; 4],
        pub(super) prc_last_q: [i32; 4],
        pub(super) prc_active_best_q: [i32; 7],
        pub(super) bias_recovery_frame: bool,
        pub(super) twopass_scalars: (i32, i32, i32, i32),
        pub(super) prev_dims: Option<(i32, i32)>,
        pub(super) tl0_scalars: Option<(i32, i32, i32, i32)>,
        pub(super) cr_scalars: Option<(i32, i32, i32, i32, i32, f64)>,
        pub(super) flags: [bool; 6],
    }

    #[inline]
    pub(super) fn rc_bits_per_mb_from_snap(
        s: &BpmSnap,
        frame_type: FRAME_TYPE,
        qindex: i32,
        correction_factor: f64,
        accurate_estimate: i32,
    ) -> i32 {
        let q = qindex_to_q_safe(qindex, s.bit_depth);
        rc_bits_per_mb(
            frame_type,
            s.is_screen_content_type,
            s.bit_depth,
            q,
            correction_factor,
            accurate_estimate,
            s.rc_mode,
            s.rec_sse,
            s.mbs,
            s.bit_est_ratio,
            s.rc_adjust_keyframe,
            s.max_intra_bitrate_pct,
            s.spatial_layer_id,
            s.perc_spatial_flat_blocks,
            s.last_encoded_size_keyframe,
            s.last_target_size_keyframe,
            s.frames_since_scene_change,
            s.frames_since_key,
            s.frame_spatial_variance,
        )
    }

    #[inline]
    pub(super) fn estimate_bits_at_q_from_snap(s: &BpmSnap, q: i32, correction_factor: f64) -> i32 {
        let bpm = rc_bits_per_mb_from_snap(
            s,
            s.frame_type,
            q,
            correction_factor,
            s.accurate_bit_estimate,
        );
        estimate_bits_from_bpm(bpm, s.mbs)
    }

    #[inline]
    pub(super) fn compute_qdelta_by_rate_from_snap(
        s: &BpmSnap,
        frame_type: FRAME_TYPE,
        qindex: i32,
        rate_target_ratio: f64,
    ) -> i32 {
        let base_bits_per_mb = rc_bits_per_mb_from_snap(s, frame_type, qindex, 1.0f64, 0);
        let target_bits_per_mb = (rate_target_ratio * base_bits_per_mb as f64) as i32;
        let target_index =
            find_qindex_by_rate(target_bits_per_mb, s.best_quality, s.worst_quality, |qi| {
                rc_bits_per_mb_from_snap(s, frame_type, qi, 1.0f64, 0)
            });
        target_index - qindex
    }

    pub(super) fn primary_rc_init(oxcf: &AV1EncoderConfig, p_rc: &mut PRIMARY_RATE_CONTROL) {
        let worst_allowed_q = oxcf.rc_cfg.worst_allowed_q;
        let bit_depth = oxcf.tool_cfg.bit_depth;
        let avg_q = qindex_to_q_safe(worst_allowed_q, bit_depth);
        let init = compute_primary_rc_init(
            oxcf.frm_dim_cfg.width,
            oxcf.frm_dim_cfg.height,
            oxcf.input_cfg.init_framerate,
            oxcf.gf_cfg.min_gf_interval,
            oxcf.gf_cfg.max_gf_interval,
            worst_allowed_q,
            worst_allowed_q,
            oxcf.rc_cfg.best_allowed_q,
            oxcf.target_seq_level_idx[0],
            oxcf.pass,
            oxcf.rc_cfg.mode,
            oxcf.rc_cfg.target_bandwidth,
            avg_q,
        );
        let starting_buf = p_rc.starting_buffer_level;
        p_rc.baseline_gf_interval = init.baseline_gf_interval;
        p_rc.this_key_frame_forced = 0;
        p_rc.next_key_frame_forced = 0;
        p_rc.ni_frames = 0;
        p_rc.tot_q = 0.0f64;
        p_rc.total_actual_bits = 0;
        p_rc.total_target_bits = 0;
        p_rc.buffer_level = starting_buf;
        p_rc.avg_frame_qindex[KEY_FRAME as usize] = init.avg_frame_qindex_key;
        p_rc.avg_frame_qindex[INTER_FRAME as usize] = init.avg_frame_qindex_inter;
        p_rc.avg_q = init.avg_q;
        p_rc.last_q[KEY_FRAME as usize] = init.last_q_key;
        p_rc.last_q[INTER_FRAME as usize] = init.last_q_inter;
        for i in 0..RATE_FACTOR_LEVELS as usize {
            p_rc.rate_correction_factors[i] = 0.7f64;
        }
        p_rc.rate_correction_factors[KF_STD as usize] = 1.0f64;
        p_rc.bits_off_target = starting_buf;
        p_rc.rolling_target_bits = init.rolling_target_bits;
        p_rc.rolling_actual_bits = init.rolling_target_bits;
    }

    pub(super) fn rc_init(oxcf: &AV1EncoderConfig, rc: &mut RATE_CONTROL) {
        let mut min_gf = oxcf.gf_cfg.min_gf_interval;
        let mut max_gf = oxcf.gf_cfg.max_gf_interval;
        let init_fr = oxcf.input_cfg.init_framerate;
        if min_gf == 0 {
            min_gf =
                default_min_gf_interval(oxcf.frm_dim_cfg.width, oxcf.frm_dim_cfg.height, init_fr);
        }
        if max_gf == 0 {
            max_gf = default_max_gf_interval(init_fr, min_gf);
        }
        rc.frames_since_key = 8;
        rc.frames_to_fwd_kf = oxcf.kf_cfg.fwd_kf_dist;
        rc.frames_till_gf_update_due = 0;
        rc.ni_av_qi = oxcf.rc_cfg.worst_allowed_q;
        rc.ni_tot_qi = 0;
        rc.min_gf_interval = min_gf;
        rc.max_gf_interval = max_gf;
        rc.avg_frame_low_motion = 0;
        rc.resize_state = ORIG;
        rc.resize_avg_qp = 0;
        rc.resize_buffer_underflow = 0;
        rc.resize_count = 0;
        rc.rtc_external_ratectrl = 0;
        rc.frame_level_fast_extra_bits = 0;
        rc.use_external_qp_one_pass = 0;
        rc.percent_blocks_inactive = 0;
        rc.force_max_q = 0;
        rc.postencode_drop = 0;
        rc.frames_since_scene_change = 0;
        rc.last_frame_low_source_sad = 0;
    }

    pub(super) fn rc_drop_frame_core(
        rc: &mut RATE_CONTROL,
        oxcf: &AV1EncoderConfig,
        cm: &AV1_COMMON,
        svc: &SVC,
        p_rc: &PRIMARY_RATE_CONTROL,
        use_svc: i32,
        layer_ctx: &[LAYER_CONTEXT],
    ) -> i32 {
        let drop_wm = oxcf.rc_cfg.drop_frames_water_mark;
        let max_consec = rc.max_consec_drop;
        let drop_consec = rc.drop_count_consec;
        let tl_id = svc.temporal_layer_id;
        let sl_id = svc.spatial_layer_id;
        let num_sl = svc.number_spatial_layers;
        let num_tl = svc.number_temporal_layers;
        let svc_is_kf = use_svc != 0 && layer_ctx[tl_id as usize].is_key_frame != 0;
        if cm.current_frame.frame_type as i32 == KEY_FRAME as i32
            || svc_is_kf
            || drop_wm == 0
            || (max_consec > 0 && drop_consec >= max_consec)
        {
            return 0;
        }
        let framedrop_mode = svc.framedrop_mode;
        if use_svc != 0
            && sl_id > 0
            && svc.drop_spatial_layer[(sl_id - 1) as usize]
            && framedrop_mode as u32 == AOM_FULL_SUPERFRAME_DROP as u32
        {
            return 1;
        }
        let buffer_level = p_rc.buffer_level;
        let optimal_buf = p_rc.optimal_buffer_level;
        let check_below = |drop_mark: i32| -> bool {
            if use_svc == 0 || num_sl == 1 || framedrop_mode as u32 == AOM_LAYER_DROP as u32 {
                buffer_level <= drop_mark as i64
            } else {
                for i in sl_id..num_sl {
                    let lc = &layer_ctx[(i * num_tl + tl_id) as usize];
                    if lc.target_bandwidth > 0 {
                        let mark = (drop_wm as i64 * lc.p_rc.optimal_buffer_level / 100i64) as i32;
                        if lc.p_rc.buffer_level <= mark as i64 {
                            return true;
                        }
                    }
                }
                false
            }
        };
        if check_below(-1) {
            rc.drop_count_consec = drop_consec + 1;
            return 1;
        }
        let drop_mark = (drop_wm as i64 * optimal_buf / 100i64) as i32;
        let below = check_below(drop_mark);
        let mut decim_fac = rc.decimation_factor;
        if !below && decim_fac > 0 {
            decim_fac -= 1;
        } else if below && decim_fac == 0 {
            decim_fac = 1;
        }
        rc.decimation_factor = decim_fac;
        if decim_fac > 0 {
            let decim_cnt = rc.decimation_count;
            if decim_cnt > 0 {
                rc.decimation_count = decim_cnt - 1;
                rc.drop_count_consec = drop_consec + 1;
                1
            } else {
                rc.decimation_count = decim_fac;
                0
            }
        } else {
            rc.decimation_count = 0;
            0
        }
    }

    pub(super) enum RcfWritePlan {
        None,
        ResetMaxq(i32),
        Update {
            base_qindex: i32,
            rc_1_frame: i32,
            cr_adjust: Option<(i32, f64)>,
            slot: RcfTargetSlot,
            factor: f64,
        },
    }

    pub(super) fn rc_update_rcf_plan(
        s: &FpmtRcSnap,
        is_encode_stage: i32,
        width: i32,
        height: i32,
        cr_estimate: impl FnOnce(f64) -> i32,
    ) -> RcfWritePlan {
        let [is_intra_only, _no_stats, is_stat_cons, ..] = s.flags;
        let rate_correction_factor = get_rate_correction_factor(
            s.bpm.frame_type,
            is_stat_cons,
            s.cur_update_type,
            s.cur_fp_level,
            &s.rc.frame_level_rate_correction_factors,
            &s.prc_rcf,
            s.refresh_alt,
            s.refresh_golden,
            s.rc.is_src_frame_alt_ref,
            s.use_svc,
            s.bpm.rc_mode,
            s.gf_cbr_boost_pct,
            s.oxcf_width,
            s.oxcf_height,
            width,
            height,
        );
        if s.rc.is_src_frame_alt_ref != 0 {
            return RcfWritePlan::None;
        }
        if s.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
            && s.overshoot_detection_cbr as i32 == FAST_DETECTION_MAXQ as i32
            && s.rc.high_source_sad != 0
            && s.cr_scalars.map_or(false, |c| c.3 == 0)
            && !is_intra_only
            && s.use_svc == 0
        {
            return RcfWritePlan::ResetMaxq(s.base_qindex);
        }
        let cr_active = s.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 && s.seg_enabled != 0;
        let projected = if cr_active {
            cr_estimate(rate_correction_factor)
        } else {
            estimate_bits_at_q_from_snap(&s.bpm, s.base_qindex, rate_correction_factor)
        };
        let (cur_pct, cur_ratio) = match (s.cr_scalars, cr_active) {
            (Some(c), true) => (c.4, c.5),
            _ => (0, 0.0),
        };
        let upd = compute_rcf_update(
            projected,
            s.rc.projected_frame_size,
            rate_correction_factor,
            s.bpm.is_screen_content_type,
            cr_active,
            s.rc.this_frame_target,
            cur_pct,
            cur_ratio,
        );
        let (slot, factor) = compute_set_rcf(
            is_encode_stage,
            upd.new_rate_correction_factor,
            s.bpm.frame_type,
            is_stat_cons,
            s.cur_update_type,
            s.cur_fp_level,
            s.refresh_alt,
            s.refresh_golden,
            s.rc.is_src_frame_alt_ref,
            s.use_svc,
            s.bpm.rc_mode,
            s.gf_cbr_boost_pct,
            s.oxcf_width,
            s.oxcf_height,
            width,
            height,
        );
        RcfWritePlan::Update {
            base_qindex: s.base_qindex,
            rc_1_frame: upd.rc_1_frame,
            cr_adjust: upd.cr_adjust,
            slot,
            factor,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rc_regulate_q_core(
        s: &FpmtRcSnap,
        target_bits_per_frame: i32,
        active_best_quality: i32,
        active_worst_quality: i32,
        width: i32,
        height: i32,
        cr_bits_per_mb: impl Fn(i32, f64) -> i32,
        min_ref_dist_fn: impl FnOnce() -> i32,
    ) -> i32 {
        let [is_intra_only, no_stats, is_stat_cons, ..] = s.flags;
        let mbs = av1_get_MBs(width, height);
        let correction_factor = get_rate_correction_factor(
            s.bpm.frame_type,
            is_stat_cons,
            s.cur_update_type,
            s.cur_fp_level,
            &s.rc.frame_level_rate_correction_factors,
            &s.prc_rcf,
            s.refresh_alt,
            s.refresh_golden,
            s.rc.is_src_frame_alt_ref,
            s.use_svc,
            s.bpm.rc_mode,
            s.gf_cbr_boost_pct,
            s.oxcf_width,
            s.oxcf_height,
            width,
            height,
        );
        let target_bits_per_mb =
            ((target_bits_per_frame as u64) << BPER_MB_NORMBITS).wrapping_div(mbs as u64) as i32;
        let use_cr = s.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
            && s.cr_scalars.map_or(false, |c| c.0 != 0);
        let q = find_closest_qindex_by_rate(
            target_bits_per_mb,
            active_best_quality,
            active_worst_quality,
            |qi| {
                if use_cr {
                    cr_bits_per_mb(qi, correction_factor)
                } else {
                    rc_bits_per_mb_from_snap(
                        &s.bpm,
                        s.bpm.frame_type,
                        qi,
                        correction_factor,
                        s.bpm.accurate_bit_estimate,
                    )
                }
            },
        );
        if s.bpm.rc_mode as u32 == AOM_CBR as u32 && no_stats {
            let (tl0_last_q_key, tl0_last_q_inter, tl0_avg_bw) =
                if s.svc_num_tl > 1 && s.bpm.spatial_layer_id == 0 && s.svc_tl_id > 0 {
                    let t = s.tl0_scalars.expect("layer_context initialized for SVC");
                    (t.1, t.2, t.3)
                } else {
                    (0, 0, 0)
                };
            let min_ref_dist = if s.bias_recovery_frame {
                min_ref_dist_fn()
            } else {
                0
            };
            let (cr_apply, cr_sb, cr_last_sb, cr_cnt) =
                if s.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
                    let c = s.cr_scalars.expect("cyclic_refresh initialized");
                    (c.0, c.1, c.2, c.3)
                } else {
                    (0, 0, 0, 0)
                };
            let adj_in = AdjustQCbrInputs {
                q,
                active_worst_quality,
                width,
                height,
                prev_frame_dims: s.prev_dims,
                is_intra_only,
                bit_depth: s.bpm.bit_depth,
                rc_1_frame: s.rc.rc_1_frame,
                rc_2_frame: s.rc.rc_2_frame,
                q_1_frame: s.rc.q_1_frame,
                q_2_frame: s.rc.q_2_frame,
                frame_source_sad: s.rc.frame_source_sad,
                avg_source_sad: s.rc.avg_source_sad,
                prev_avg_source_sad: s.rc.prev_avg_source_sad,
                static_since_last_scene_change: s.rc.static_since_last_scene_change,
                frames_since_key: s.rc.frames_since_key,
                avg_frame_bandwidth: s.rc.avg_frame_bandwidth,
                prev_avg_frame_bandwidth: s.rc.prev_avg_frame_bandwidth,
                rtc_external_ratectrl: s.rc.rtc_external_ratectrl,
                best_quality: s.rc.best_quality,
                worst_quality: s.rc.worst_quality,
                buffer_level: s.prc_buf_level,
                optimal_buffer_level: s.prc_opt_buf,
                maximum_buffer_size: s.prc_max_buf,
                aq_mode: s.aq_mode,
                apply_cyclic_refresh: cr_apply,
                cr_sb_index: cr_sb,
                cr_last_sb_index: cr_last_sb,
                cr_counter_encode_maxq: cr_cnt,
                is_screen_content_type: s.bpm.is_screen_content_type,
                use_svc: s.use_svc,
                rc_faster_convergence_static: s.rc_faster_convergence_static,
                check_scene_detection: s.check_scene_detection,
                gf_cbr_boost_pct: s.gf_cbr_boost_pct,
                refresh_alt_ref: s.refresh_alt,
                refresh_golden: s.refresh_golden,
                svc_current_superframe: s.svc_cur_superframe,
                svc_number_temporal_layers: s.svc_num_tl,
                svc_spatial_layer_id: s.bpm.spatial_layer_id,
                svc_temporal_layer_id: s.svc_tl_id,
                resize_mode: s.resize_mode,
                tl0_last_q_key,
                tl0_last_q_inter,
                tl0_avg_frame_bandwidth: tl0_avg_bw,
                bias_recovery_frame: s.bias_recovery_frame,
                min_ref_dist,
            };
            return adjust_q_cbr(&adj_in, &qindex_to_q_safe);
        }
        q
    }

    pub(super) struct PickQResult {
        pub(super) q: i32,
        pub(super) bottom: i32,
        pub(super) top: i32,
        pub(super) set_active_worst_q: Option<i32>,
        pub(super) update_arf_q: bool,
    }

    pub(super) fn compute_variance_onepass_rt_grid(
        sb_rows: i32,
        sb_cols: i32,
        mut avg_4x4: impl FnMut(i32, i32, i32, i32) -> u8,
        mut vf_block: impl FnMut(&[u8; 4096], i32, i32) -> u32,
    ) -> Option<u64> {
        let mut fsse = 0u64;
        let mut num_samples = 0i32;
        let mut src = crate::platform::Aligned32([0u8; 4096]);
        for sbr in 0..sb_rows {
            for sbc in 0..sb_cols {
                let mut i_0 = 0i32;
                while i_0 < 64 {
                    let mut j = 0i32;
                    while j < 64 {
                        let avg = avg_4x4(sbr, sbc, i_0, j);
                        for m in 0..4usize {
                            let row_off = ((i_0 as usize) + m) * 64 + (j as usize);
                            src.0[row_off..row_off + 4].fill(avg);
                        }
                        j += 4;
                    }
                    i_0 += 4;
                }
                let sse = vf_block(&src.0, sbr, sbc);
                fsse = fsse.wrapping_add(sse as u64);
                num_samples += 1;
            }
        }
        c_assert!(
            num_samples > 0,
            c"num_samples > 0",
            c"upstream/aom/av1/encoder/ratectrl.c",
            2345,
            c"rc_compute_variance_onepass_rt"
        );
        (num_samples > 0).then(|| fsse.max(1))
    }

    pub(super) fn rc_pick_q_and_bounds_core(
        s: &FpmtRcSnap,
        width: i32,
        height: i32,
        mut regulate_q: impl FnMut(i32, i32, i32) -> i32,
    ) -> PickQResult {
        let [is_intra_only, no_stats, _is_stat_cons, is_twopass_consume, is_scaled, is_kf_gf_arf] =
            s.flags;
        let (last_kf_zm, kf_zm, extend_minq, extend_maxq) = s.twopass_scalars;
        let luts = minq_luts();
        let rc_mode = s.bpm.rc_mode;
        let update_type = s.gf_update_type;
        let frame_type = s.bpm.frame_type;
        let frame_number = s.frame_number;
        let bit_depth = s.bpm.bit_depth;
        let cm_width = s.cm_width;
        let cm_height = s.cm_height;
        let best_quality = s.rc.best_quality;
        let worst_quality = s.rc.worst_quality;
        let this_frame_target = s.rc.this_frame_target;
        let max_frame_bandwidth = s.rc.max_frame_bandwidth;
        let rtc_mode = s.oxcf_mode as i32 == REALTIME as i32;
        let mut set_active_worst_q = None;

        let (q, bottom, top) = if (rc_mode as u32 != AOM_Q as u32
            || update_type as i32 == ARF_UPDATE as i32)
            && no_stats
        {
            if rc_mode as u32 == AOM_CBR as u32 {
                let (tl0_avg_qk, tl0_last_qk) = if s.svc_num_tl > 1 {
                    let t = s.tl0_scalars.expect("layer_context initialized");
                    (t.0, t.1)
                } else {
                    (0, 0)
                };
                let wq_in = WorstQCbrInputs {
                    is_intra_only,
                    rc_compute_spatial_var_sc_kf: s.rc_compute_spatial_var_sc_kf,
                    svc_number_spatial_layers: s.svc_num_sl,
                    svc_number_temporal_layers: s.svc_num_tl,
                    svc_temporal_layer_id: s.svc_tl_id,
                    frame_spatial_variance: s.rc.frame_spatial_variance,
                    buffer_level: s.prc_buf_level,
                    optimal_buffer_level: s.prc_opt_buf,
                    maximum_buffer_size: s.prc_max_buf,
                    avg_frame_bandwidth: s.rc.avg_frame_bandwidth,
                    last_encoded_size_keyframe: s.rc.last_encoded_size_keyframe,
                    last_target_size_keyframe: s.rc.last_target_size_keyframe,
                    best_quality,
                    worst_quality,
                    avg_qindex_key: s.prc_avg_q[KEY_FRAME as usize],
                    avg_qindex_inter: s.prc_avg_q[INTER_FRAME as usize],
                    tl0_avg_qindex_key: tl0_avg_qk,
                    tl0_last_q_key: tl0_last_qk,
                    frames_since_key: s.rc.frames_since_key,
                    frame_number,
                    aq_mode: s.aq_mode,
                    use_svc: s.use_svc,
                    content: s.content,
                };
                let mut awq = calc_active_worst_quality_no_stats_cbr(&wq_in);
                let mut abq = calc_active_best_quality_no_stats_cbr(
                    luts,
                    awq,
                    width,
                    height,
                    cm_width,
                    cm_height,
                    bit_depth,
                    rtc_mode,
                    is_intra_only,
                    s.prc_this_kf_forced,
                    s.prc_last_boosted,
                    frame_number,
                    best_quality,
                    worst_quality,
                    s.prc_kf_boost,
                    s.prc_gfu_boost,
                    s.prc_gfu_boost_avg,
                    s.prc_avg_q[KEY_FRAME as usize],
                    s.prc_avg_q[INTER_FRAME as usize],
                    s.rc.is_src_frame_alt_ref,
                    s.use_svc,
                    s.gf_cbr_boost_pct,
                    s.refresh_golden,
                    s.refresh_alt,
                    s.rc.frames_since_key,
                    &qindex_to_q_safe,
                );
                abq = clamp(abq, best_quality, worst_quality);
                awq = clamp(awq, abq, worst_quality);
                let mut top = awq;
                let bottom = abq;
                if frame_type as i32 == KEY_FRAME as i32
                    && s.prc_this_kf_forced == 0
                    && frame_number != 0
                {
                    let qdelta = compute_qdelta_by_rate_from_snap(&s.bpm, frame_type, awq, 2.0f64);
                    top = (awq + qdelta).max(bottom);
                }
                let mut q_cbr = regulate_q(this_frame_target, abq, awq);
                if q_cbr > top {
                    if this_frame_target >= max_frame_bandwidth {
                        top = q_cbr;
                    } else {
                        q_cbr = top;
                    }
                }
                set_active_worst_q = Some(top);
                c_assert!(
                    top <= worst_quality && top >= best_quality,
                    c"*top_index <= rc->worst_quality && *top_index >= rc->best_quality",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    1528,
                    c"rc_pick_q_and_bounds_no_stats_cbr"
                );
                c_assert!(
                    bottom <= worst_quality && bottom >= best_quality,
                    c"*bottom_index <= rc->worst_quality && *bottom_index >= rc->best_quality",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    1530,
                    c"rc_pick_q_and_bounds_no_stats_cbr"
                );
                c_assert!(
                    q_cbr <= worst_quality && q_cbr >= best_quality,
                    c"q <= rc->worst_quality && q >= rc->best_quality",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    1531,
                    c"rc_pick_q_and_bounds_no_stats_cbr"
                );
                (q_cbr, bottom, top)
            } else {
                let res_idx = res_idx_from_dims(cm_width, cm_height);
                c_assert!(
                    rc_mode as u32 == AOM_VBR as u32
                        || rc_mode as u32 == AOM_CQ as u32
                        || rc_mode as u32 == AOM_Q as u32,
                    c"rc_mode == AOM_VBR || (!USE_UNRESTRICTED_Q_IN_CQ_MODE && rc_mode == AOM_CQ) || rc_mode == AOM_Q",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    1608,
                    c"rc_pick_q_and_bounds_no_stats"
                );
                let cq_level = get_active_cq_level(
                    rc_mode,
                    s.cq_level,
                    s.rc.frames_to_key,
                    s.prc_tot_target,
                    s.prc_tot_actual,
                    is_intra_only,
                    s.superres_mode,
                    s.superres_scale_denom,
                );
                let is_src_alt = s.rc.is_src_frame_alt_ref;
                let mut awq = calc_active_worst_quality_no_stats_vbr(
                    frame_type,
                    frame_number,
                    worst_quality,
                    s.prc_last_q[KEY_FRAME as usize],
                    s.prc_last_q[INTER_FRAME as usize],
                    is_src_alt,
                    s.refresh_golden,
                    s.refresh_bwd,
                    s.refresh_alt,
                );
                let this_kf_forced = s.prc_this_kf_forced;
                let last_boosted = s.prc_last_boosted;
                let avg_qk = s.prc_avg_q[KEY_FRAME as usize];
                let avg_qi = s.prc_avg_q[INTER_FRAME as usize];
                let mut abq;
                if is_intra_only {
                    if rc_mode as u32 == AOM_Q as u32 {
                        let q_val = qindex_to_q_safe(cq_level, bit_depth);
                        let dq = compute_qdelta(
                            best_quality,
                            worst_quality,
                            q_val,
                            q_val * 0.25f64,
                            bit_depth,
                            &qindex_to_q_safe,
                        );
                        abq = (cq_level + dq).max(best_quality);
                    } else if this_kf_forced != 0 {
                        let q_val = qindex_to_q_safe(last_boosted, bit_depth);
                        let dq = compute_qdelta(
                            best_quality,
                            worst_quality,
                            q_val,
                            q_val * 0.75f64,
                            bit_depth,
                            &qindex_to_q_safe,
                        );
                        abq = (last_boosted + dq).max(best_quality);
                    } else {
                        let mut q_adj_factor = 1.0f64;
                        abq = get_kf_active_quality(
                            luts,
                            s.prc_kf_boost,
                            avg_qk,
                            bit_depth,
                            res_idx,
                            rtc_mode,
                        );
                        if width * height <= 352 * 288 {
                            q_adj_factor -= 0.25f64;
                        }
                        let q_val = qindex_to_q_safe(abq, bit_depth);
                        abq += compute_qdelta(
                            best_quality,
                            worst_quality,
                            q_val,
                            q_val * q_adj_factor,
                            bit_depth,
                            &qindex_to_q_safe,
                        );
                    }
                } else if is_src_alt == 0 && (s.refresh_golden || s.refresh_alt) {
                    let mut q0 = if s.rc.frames_since_key > 1 && avg_qi < awq {
                        avg_qi
                    } else {
                        avg_qk
                    };
                    if rc_mode as u32 == AOM_CQ as u32 {
                        q0 = q0.max(cq_level);
                        abq = get_gf_active_quality(
                            luts,
                            s.prc_gfu_boost,
                            s.prc_gfu_boost_avg,
                            q0,
                            bit_depth,
                            res_idx,
                            rtc_mode,
                        ) * 15
                            / 16;
                    } else if rc_mode as u32 == AOM_Q as u32 {
                        let q_val = qindex_to_q_safe(cq_level, bit_depth);
                        let factor = if s.refresh_alt { 0.40f64 } else { 0.50f64 };
                        let dq = compute_qdelta(
                            best_quality,
                            worst_quality,
                            q_val,
                            q_val * factor,
                            bit_depth,
                            &qindex_to_q_safe,
                        );
                        abq = (cq_level + dq).max(best_quality);
                    } else {
                        abq = get_gf_active_quality(
                            luts,
                            s.prc_gfu_boost,
                            s.prc_gfu_boost_avg,
                            q0,
                            bit_depth,
                            res_idx,
                            rtc_mode,
                        );
                    }
                } else if rc_mode as u32 == AOM_Q as u32 {
                    const DELTA_RATE: [f64; 16] = [
                        0.50, 1.0, 0.85, 1.0, 0.70, 1.0, 0.85, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                        0.0, 0.0,
                    ];
                    let q_val = qindex_to_q_safe(cq_level, bit_depth);
                    let rate_f =
                        DELTA_RATE[frame_number.wrapping_rem(FIXED_GF_INTERVAL as u32) as usize];
                    let dq = compute_qdelta(
                        best_quality,
                        worst_quality,
                        q_val,
                        q_val * rate_f,
                        bit_depth,
                        &qindex_to_q_safe,
                    );
                    abq = (cq_level + dq).max(best_quality);
                } else {
                    let bd = luts
                        .for_bd(bit_depth, 1619, c"rc_pick_q_and_bounds_no_stats")
                        .expect("valid bit depth");
                    let inter_minq = &bd.inter[usize::from(rtc_mode)][usize::from(res_idx > 1)];
                    abq = if frame_number > 1 {
                        inter_minq[avg_qi as usize]
                    } else {
                        inter_minq[avg_qk as usize]
                    };
                    if rc_mode as u32 == AOM_CQ as u32 && abq < cq_level {
                        abq = cq_level;
                    }
                }
                abq = clamp(abq, best_quality, worst_quality);
                awq = clamp(awq, abq, worst_quality);
                let bottom = abq;
                let mut qdelta = 0i32;
                if frame_type as i32 == KEY_FRAME as i32 && this_kf_forced == 0 && frame_number != 0
                {
                    qdelta = compute_qdelta_by_rate_from_snap(&s.bpm, frame_type, awq, 2.0f64);
                } else if is_src_alt == 0 && (s.refresh_golden || s.refresh_alt) {
                    qdelta = compute_qdelta_by_rate_from_snap(&s.bpm, frame_type, awq, 1.75f64);
                }
                let mut top = (awq + qdelta).max(bottom);
                let q_vbr = if rc_mode as u32 == AOM_Q as u32 {
                    abq
                } else if frame_type as i32 == KEY_FRAME as i32 && this_kf_forced != 0 {
                    last_boosted
                } else {
                    let mut q0 = regulate_q(this_frame_target, abq, awq);
                    if q0 > top {
                        if this_frame_target >= max_frame_bandwidth {
                            top = q0;
                        } else {
                            q0 = top;
                        }
                    }
                    q0
                };
                c_assert!(
                    top <= worst_quality && top >= best_quality,
                    c"*top_index <= rc->worst_quality && *top_index >= rc->best_quality",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    1766,
                    c"rc_pick_q_and_bounds_no_stats"
                );
                c_assert!(
                    bottom <= worst_quality && bottom >= best_quality,
                    c"*bottom_index <= rc->worst_quality && *bottom_index >= rc->best_quality",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    1768,
                    c"rc_pick_q_and_bounds_no_stats"
                );
                c_assert!(
                    q_vbr <= worst_quality && q_vbr >= best_quality,
                    c"q <= rc->worst_quality && q >= rc->best_quality",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    1769,
                    c"rc_pick_q_and_bounds_no_stats"
                );
                (q_vbr, bottom, top)
            }
        } else {
            c_assert!(
                !no_stats
                    || (rc_mode as u32 == AOM_Q as u32 && update_type as i32 != ARF_UPDATE as i32),
                c"IMPLIES(has_no_stats_stage(cpi), cpi->oxcf.rc_cfg.mode == AOM_Q && gf_group->update_type[gf_index] != ARF_UPDATE)",
                c"upstream/aom/av1/encoder/ratectrl.c",
                2199,
                c"rc_pick_q_and_bounds"
            );
            let cq_level = get_active_cq_level(
                rc_mode,
                s.cq_level,
                s.rc.frames_to_key,
                s.prc_tot_target,
                s.prc_tot_actual,
                is_intra_only,
                s.superres_mode,
                s.superres_scale_denom,
            );
            let this_kf_forced = s.prc_this_kf_forced;
            let last_boosted = s.prc_last_boosted;
            let last_kf_q = s.prc_last_kf_q;
            let pyramid_level = s.gf_layer_depth;
            let mut awq = s.rc.active_worst_quality;

            if rc_mode as u32 == AOM_Q as u32 {
                let mut abq = if is_intra_only {
                    let (b, w) = get_intra_q_and_bounds(
                        luts,
                        width,
                        height,
                        cm_width,
                        cm_height,
                        bit_depth,
                        rtc_mode,
                        rc_mode,
                        s.rc.frames_to_key,
                        cq_level,
                        this_kf_forced,
                        last_boosted,
                        last_kf_q,
                        best_quality,
                        worst_quality,
                        s.prc_kf_boost,
                        s.bpm.is_screen_content_type,
                        is_twopass_consume,
                        last_kf_zm,
                        kf_zm,
                        s.superres_mode,
                        s.superres_scale_denom,
                        awq,
                        &qindex_to_q_safe,
                    );
                    awq = w;
                    b
                } else {
                    get_active_best_quality(
                        luts,
                        awq,
                        cq_level,
                        bit_depth,
                        cm_width,
                        cm_height,
                        rtc_mode,
                        rc_mode,
                        update_type,
                        s.large_scale,
                        s.refresh_golden,
                        s.refresh_alt,
                        s.rc.frames_since_key,
                        s.prc_avg_q[INTER_FRAME as usize],
                        s.prc_gfu_boost,
                        s.prc_gfu_boost_avg,
                        s.prc_arf_boost_factor,
                        s.prc_arf_q,
                        pyramid_level,
                    )
                };
                if cq_level > 0 {
                    abq = abq.max(1);
                }
                let top = clamp(awq, best_quality, worst_quality);
                let bottom = clamp(abq, best_quality, worst_quality);
                c_assert!(
                    top <= worst_quality && top >= best_quality,
                    c"*top_index <= rc->worst_quality && *top_index >= rc->best_quality",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    2165,
                    c"rc_pick_q_and_bounds_q_mode"
                );
                c_assert!(
                    bottom <= worst_quality && bottom >= best_quality,
                    c"*bottom_index <= rc->worst_quality && *bottom_index >= rc->best_quality",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    2167,
                    c"rc_pick_q_and_bounds_q_mode"
                );
                (bottom, bottom, top)
            } else {
                let is_intrl_arf_boost = update_type as i32 == INTNL_ARF_UPDATE as i32;
                let mut abq = if is_intra_only {
                    let (b, w) = get_intra_q_and_bounds(
                        luts,
                        width,
                        height,
                        cm_width,
                        cm_height,
                        bit_depth,
                        rtc_mode,
                        rc_mode,
                        s.rc.frames_to_key,
                        cq_level,
                        this_kf_forced,
                        last_boosted,
                        last_kf_q,
                        best_quality,
                        worst_quality,
                        s.prc_kf_boost,
                        s.bpm.is_screen_content_type,
                        is_twopass_consume,
                        last_kf_zm,
                        kf_zm,
                        s.superres_mode,
                        s.superres_scale_denom,
                        awq,
                        &qindex_to_q_safe,
                    );
                    awq = w;
                    b
                } else {
                    let b = if pyramid_level <= 1 || pyramid_level > MAX_ARF_LAYERS {
                        get_active_best_quality(
                            luts,
                            awq,
                            cq_level,
                            bit_depth,
                            cm_width,
                            cm_height,
                            rtc_mode,
                            rc_mode,
                            update_type,
                            s.large_scale,
                            s.refresh_golden,
                            s.refresh_alt,
                            s.rc.frames_since_key,
                            s.prc_avg_q[INTER_FRAME as usize],
                            s.prc_gfu_boost,
                            s.prc_gfu_boost_avg,
                            s.prc_arf_boost_factor,
                            s.prc_arf_q,
                            pyramid_level,
                        )
                    } else {
                        let prev_abq = s.prc_active_best_q[(pyramid_level - 1) as usize] + 1;
                        let clamped_b = prev_abq.min(awq);
                        clamped_b + (awq - clamped_b) / 2
                    };
                    if s.rc.is_src_frame_alt_ref == 0
                        && (s.refresh_golden || s.refresh_alt || is_intrl_arf_boost)
                    {
                        awq = (b + 3 * awq + 2) / 4;
                    }
                    b
                };
                abq -= extend_minq / 4;
                awq += extend_maxq;
                if !is_intra_only || this_kf_forced == 0 || last_kf_zm < STATIC_MOTION_THRESH {
                    let rf = frame_type_qdelta_rate_factor(s.cur_update_type, s.cur_layer_depth);
                    let qdelta =
                        compute_qdelta_by_rate_from_snap(&s.bpm, s.cur_frame_type, awq, rf);
                    awq = (awq + qdelta).max(abq);
                }
                if is_scaled && !is_kf_gf_arf {
                    let qdelta = compute_qdelta_by_rate_from_snap(&s.bpm, frame_type, abq, 2.0f64);
                    abq = (abq + qdelta).max(best_quality);
                }
                abq = clamp(abq, best_quality, worst_quality);
                awq = clamp(awq, abq, worst_quality);

                let q_out = if is_intra_only
                    && this_kf_forced == 0
                    && kf_zm >= STATIC_KF_GROUP_THRESH
                    && s.rc.frames_to_key > 1
                {
                    abq
                } else if is_intra_only && this_kf_forced != 0 {
                    let q0 = if last_kf_zm >= STATIC_MOTION_THRESH {
                        last_kf_q.min(last_boosted)
                    } else {
                        last_boosted.min((abq + awq) / 2)
                    };
                    clamp(q0, abq, awq)
                } else {
                    let mut q0 = regulate_q(this_frame_target, abq, awq);
                    if q0 > awq && this_frame_target < max_frame_bandwidth {
                        q0 = awq;
                    }
                    q0.max(abq)
                };
                if this_frame_target >= max_frame_bandwidth && q_out > awq {
                    awq = q_out;
                }
                c_assert!(
                    awq <= worst_quality && awq >= best_quality,
                    c"*top_index <= rc->worst_quality && *top_index >= rc->best_quality",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    2277,
                    c"rc_pick_q_and_bounds"
                );
                c_assert!(
                    abq <= worst_quality && abq >= best_quality,
                    c"*bottom_index <= rc->worst_quality && *bottom_index >= rc->best_quality",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    2279,
                    c"rc_pick_q_and_bounds"
                );
                c_assert!(
                    q_out <= worst_quality && q_out >= best_quality,
                    c"q <= rc->worst_quality && q >= rc->best_quality",
                    c"upstream/aom/av1/encoder/ratectrl.c",
                    2280,
                    c"rc_pick_q_and_bounds"
                );
                (q_out, abq, awq)
            }
        };
        PickQResult {
            q,
            bottom,
            top,
            set_active_worst_q,
            update_arf_q: update_type as i32 == ARF_UPDATE as i32,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rc_postencode_update_apply(
        rc: &mut RATE_CONTROL,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        oxcf: &AV1EncoderConfig,
        cm: &AV1_COMMON,
        refresh_frame: &RefreshFrameInfo,
        svc: &SVC,
        gf_group: &GF_GROUP,
        gf_frame_index: u8,
        rec_sse: u64,
        accurate_bit_estimate: i32,
        bit_depth: aom_bit_depth_t,
        use_svc: i32,
        is_scaled: bool,
        is_sframe: bool,
        projected: i32,
        layer_ctx: &mut [LAYER_CONTEXT],
    ) {
        let is_intrnl_arf =
            gf_group.update_type[gf_frame_index as usize] as i32 == INTNL_ARF_UPDATE as i32;
        let qindex = cm.quant_params.base_qindex;
        let width = cm.width;
        let height = cm.height;
        let frame_type = cm.current_frame.frame_type;
        let rc_mode = oxcf.rc_cfg.mode;

        if rc_mode as u32 == AOM_CBR as u32
            && frame_type as i32 != KEY_FRAME as i32
            && accurate_bit_estimate != 0
        {
            let q = qindex_to_q_safe(qindex, bit_depth);
            let this_ratio = (projected as f64 * q / (rec_sse as f64).sqrt()) as i32;
            rc.bit_est_ratio = if rc.bit_est_ratio == 0 {
                this_ratio
            } else {
                (7 * rc.bit_est_ratio + this_ratio) / 8
            };
        }

        let refresh_golden = refresh_frame.golden_frame;
        let refresh_alt = refresh_frame.alt_ref_frame;
        let is_src_alt = rc.is_src_frame_alt_ref;

        if frame_type as i32 == KEY_FRAME as i32 {
            p_rc.last_q[KEY_FRAME as usize] = qindex;
            let prev_avg = p_rc.avg_frame_qindex[KEY_FRAME as usize];
            p_rc.avg_frame_qindex[KEY_FRAME as usize] = (3 * prev_avg + qindex + 2) >> 2;
            if svc.spatial_layer_id == 0 {
                rc.last_encoded_size_keyframe = projected;
                rc.last_target_size_keyframe = rc.this_frame_target;
            }
        } else if (use_svc != 0 && rc_mode as u32 == AOM_CBR as u32)
            || rc.rtc_external_ratectrl != 0
            || (is_src_alt == 0 && !(refresh_golden || is_intrnl_arf || refresh_alt))
        {
            p_rc.last_q[INTER_FRAME as usize] = qindex;
            let prev_avg = p_rc.avg_frame_qindex[INTER_FRAME as usize];
            p_rc.avg_frame_qindex[INTER_FRAME as usize] = (3 * prev_avg + qindex + 2) >> 2;
            p_rc.ni_frames += 1;
            p_rc.tot_q += qindex_to_q_safe(qindex, bit_depth);
            rc.ni_tot_qi += qindex;
            p_rc.avg_q = p_rc.tot_q / p_rc.ni_frames as f64;
            rc.ni_av_qi = rc.ni_tot_qi / p_rc.ni_frames;
        }

        if qindex < p_rc.last_boosted_qindex
            || frame_type as i32 == KEY_FRAME as i32
            || (p_rc.constrained_gf_group == 0
                && (refresh_alt || is_intrnl_arf || (refresh_golden && is_src_alt == 0)))
        {
            p_rc.last_boosted_qindex = qindex;
        }
        if frame_type as i32 == KEY_FRAME as i32 {
            p_rc.last_kf_qindex = qindex;
        }

        let show_frame = cm.show_frame;
        let avg_bw = rc.avg_frame_bandwidth;
        let is_screen = oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as u32;
        let next_buf = next_buffer_level(
            p_rc.bits_off_target,
            p_rc.maximum_buffer_size,
            show_frame,
            avg_bw,
            projected,
            is_screen,
        );
        p_rc.bits_off_target = next_buf;
        p_rc.buffer_level = next_buf;
        if use_svc != 0 {
            let cur_tl = svc.temporal_layer_id;
            let num_tl = svc.number_temporal_layers;
            let sl = svc.spatial_layer_id;
            for tl in (cur_tl + 1)..num_tl {
                let lc = &mut layer_ctx[(sl * num_tl + tl) as usize];
                let lbuf = next_layer_buffer_level(
                    lc.p_rc.bits_off_target,
                    lc.p_rc.maximum_buffer_size,
                    lc.target_bandwidth,
                    lc.framerate,
                    projected,
                    is_screen,
                );
                lc.p_rc.bits_off_target = lbuf;
                lc.p_rc.buffer_level = lbuf;
            }
        }

        rc.prev_avg_frame_bandwidth = avg_bw;
        if is_scaled {
            let factor = resize_rate_factor(
                oxcf.frm_dim_cfg.width,
                oxcf.frm_dim_cfg.height,
                width,
                height,
            );
            rc.this_frame_target =
                saturate_cast_double_to_int(rc.this_frame_target as f64 / factor);
        }
        if frame_type as i32 != KEY_FRAME as i32 {
            let rt = p_rc.rolling_target_bits as i64;
            let ra = p_rc.rolling_actual_bits as i64;
            let tft = rc.this_frame_target as i64;
            p_rc.rolling_target_bits = ((rt * 3 + tft + 2) >> 2) as i32;
            p_rc.rolling_actual_bits = ((ra * 3 + projected as i64 + 2) >> 2) as i32;
        }
        p_rc.total_actual_bits += projected as i64;
        if show_frame != 0 {
            p_rc.total_target_bits += avg_bw as i64;
        }

        if is_altref_enabled(oxcf.gf_cfg.lag_in_frames, oxcf.gf_cfg.enable_auto_arf) != 0
            && refresh_alt
            && frame_type as i32 != KEY_FRAME as i32
            && !is_sframe
        {
            rc.frames_since_golden = 0;
        } else if refresh_golden || is_src_alt != 0 {
            rc.frames_since_golden = 0;
        } else if show_frame != 0 {
            rc.frames_since_golden += 1;
        }

        if frame_type as i32 == KEY_FRAME as i32 {
            rc.frames_since_key = 0;
            rc.frames_since_scene_change = 0;
        }
        if refresh_golden {
            rc.frame_num_last_gf_refresh = cm.current_frame.frame_number as i32;
        }
        let fne = rc.frame_number_encoded;
        if rc.frame_source_sad < 10000 {
            rc.last_frame_low_source_sad = fne;
        }
        rc.prev_coded_width = width;
        rc.prev_coded_height = height;
        rc.frame_number_encoded = fne.wrapping_add(1);
        rc.prev_frame_is_dropped = 0;
        rc.drop_count_consec = 0;
    }

    pub(super) fn rc_postencode_update_drop_frame_core(
        rc: &mut RATE_CONTROL,
        svc: &mut SVC,
        oxcf: &AV1EncoderConfig,
        cm: &AV1_COMMON,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        use_svc: i32,
        layer_ctx: &mut [LAYER_CONTEXT],
    ) {
        let avg_bw = rc.avg_frame_bandwidth;
        let is_screen = oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as u32;
        let next_buf = next_buffer_level(
            p_rc.bits_off_target,
            p_rc.maximum_buffer_size,
            cm.show_frame,
            avg_bw,
            0,
            is_screen,
        );
        p_rc.bits_off_target = next_buf;
        p_rc.buffer_level = next_buf;
        if use_svc != 0 {
            let cur_tl = svc.temporal_layer_id;
            let num_tl = svc.number_temporal_layers;
            let sl = svc.spatial_layer_id;
            for tl in (cur_tl + 1)..num_tl {
                let lc = &mut layer_ctx[(sl * num_tl + tl) as usize];
                let lbuf = next_layer_buffer_level(
                    lc.p_rc.bits_off_target,
                    lc.p_rc.maximum_buffer_size,
                    lc.target_bandwidth,
                    lc.framerate,
                    0,
                    is_screen,
                );
                lc.p_rc.bits_off_target = lbuf;
                lc.p_rc.buffer_level = lbuf;
            }
        }
        rc.rc_2_frame = 0;
        rc.rc_1_frame = 0;
        rc.prev_avg_frame_bandwidth = avg_bw;
        rc.prev_coded_width = cm.width;
        rc.prev_coded_height = cm.height;
        rc.prev_frame_is_dropped = 1;
        if rc.high_source_sad != 0 {
            rc.avg_source_sad = 0;
        }
        let num_sl = svc.number_spatial_layers;
        let sl_id = svc.spatial_layer_id;
        if use_svc != 0 && num_sl > 1 {
            svc.last_layer_dropped[sl_id as usize] = true;
            svc.drop_spatial_layer[sl_id as usize] = true;
        }
        if sl_id == num_sl - 1 {
            svc.prev_number_spatial_layers = num_sl;
        }
        svc.prev_number_temporal_layers = svc.number_temporal_layers;
    }

    pub(super) fn rc_update_framerate_core(
        rc: &mut RATE_CONTROL,
        oxcf: &AV1EncoderConfig,
        framerate: f64,
        lap_enabled: bool,
        width: i32,
        height: i32,
    ) {
        let mbs = av1_get_MBs(width, height);
        let (avg_bw, min_bw, max_bw) = compute_framerate_bandwidths(
            oxcf.rc_cfg.target_bandwidth,
            framerate,
            oxcf.rc_cfg.vbrmin_section,
            oxcf.rc_cfg.vbrmax_section,
            mbs,
        );
        let (min_gf, max_gf, static_max) = compute_gf_interval_range(
            oxcf.gf_cfg.min_gf_interval,
            oxcf.gf_cfg.max_gf_interval,
            oxcf.frm_dim_cfg.width,
            oxcf.frm_dim_cfg.height,
            framerate,
            lap_enabled,
        );
        rc.avg_frame_bandwidth = avg_bw;
        rc.min_frame_bandwidth = min_bw;
        rc.max_frame_bandwidth = max_bw;
        rc.min_gf_interval = min_gf;
        rc.max_gf_interval = max_gf;
        rc.static_scene_max_gf_interval = static_max;
    }

    pub(super) fn rc_set_target_rate_core(
        cpi: &mut AV1_COMP,
        p_rc: &PRIMARY_RATE_CONTROL,
        stats_count: f64,
        is_kf_gf_arf: bool,
        is_scaled: bool,
        width: i32,
        height: i32,
    ) {
        let mut target_rate = cpi.rc.base_frame_target;
        let rc_mode = cpi.oxcf.rc_cfg.mode;
        if rc_mode as u32 == AOM_VBR as u32 || rc_mode as u32 == AOM_CQ as u32 {
            let (adj_target, fast_extra) = compute_vbr_rate_correction(
                target_rate,
                p_rc.vbr_bits_off_target,
                p_rc.vbr_bits_off_target_fast,
                stats_count,
                cpi.common.current_frame.frame_number,
                is_kf_gf_arf,
                cpi.rc.is_src_frame_alt_ref,
                cpi.rc.avg_frame_bandwidth,
            );
            target_rate = adj_target;
            if let Some(extra) = fast_extra {
                cpi.rc.frame_level_fast_extra_bits = extra;
                cpi.do_update_vbr_bits_off_target_fast = 1;
            }
        }
        let (this_target, sb64_target) = compute_frame_target(
            target_rate,
            is_scaled,
            cpi.oxcf.rc_cfg.mode,
            cpi.oxcf.frm_dim_cfg.width,
            cpi.oxcf.frm_dim_cfg.height,
            width,
            height,
        );
        cpi.rc.this_frame_target = this_target;
        cpi.rc.sb64_target_rate = sb64_target;
    }

    #[inline]
    pub(super) fn calc_pframe_target_cbr_from_parts(
        cpi: &AV1_COMP,
        p_rc: &PRIMARY_RATE_CONTROL,
        use_svc: i32,
        layer_ctx: &[LAYER_CONTEXT],
        is_rt_lag: bool,
        frame_update_type: FRAME_UPDATE_TYPE,
    ) -> i32 {
        let svc_avg = if use_svc != 0 {
            let layer = (cpi.svc.spatial_layer_id * cpi.svc.number_temporal_layers
                + cpi.svc.temporal_layer_id) as usize;
            Some(layer_ctx[layer].avg_frame_size)
        } else {
            None
        };
        calc_pframe_target_one_pass_cbr(
            is_rt_lag,
            cpi.refresh_frame.alt_ref_frame,
            cpi.refresh_frame.golden_frame,
            p_rc.optimal_buffer_level,
            p_rc.buffer_level,
            cpi.rc.avg_frame_bandwidth,
            p_rc.baseline_gf_interval,
            cpi.oxcf.rc_cfg.gf_cbr_boost_pct,
            frame_update_type,
            svc_avg,
            cpi.oxcf.rc_cfg.under_shoot_pct,
            cpi.oxcf.rc_cfg.over_shoot_pct,
            cpi.oxcf.rc_cfg.max_inter_bitrate_pct,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn set_baseline_gf_interval_core(
        rc: &mut RATE_CONTROL,
        gf_frame_index: &mut u8,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        gf_group: &mut GF_GROUP,
        oxcf: &AV1EncoderConfig,
        gf_length_lvl: i32,
        use_svc: i32,
        svc: &SVC,
        cr_percent_refresh: i32,
        layer_ctx: &mut [LAYER_CONTEXT],
        frame_type: FRAME_TYPE,
    ) {
        let aq_mode = oxcf.q_cfg.aq_mode;
        let cr_pct = if aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
            cr_percent_refresh
        } else {
            10
        };
        let mut interval =
            compute_golden_update(aq_mode, cr_pct, gf_length_lvl, rc.avg_frame_low_motion);
        let frames_to_key = rc.frames_to_key;
        let auto_key = oxcf.kf_cfg.auto_key;
        if interval > frames_to_key && auto_key {
            interval = frames_to_key;
        }
        let mut gfu_boost = DEFAULT_GF_BOOST_RT;
        let mut constrained = i32::from(interval >= frames_to_key && auto_key);
        if use_svc != 0 {
            interval = MAX_STATIC_GF_GROUP_LENGTH - 1;
            gfu_boost = 1;
            constrained = 0;
            let num_layers = (svc.number_spatial_layers * svc.number_temporal_layers) as usize;
            for lc in &mut layer_ctx[..num_layers] {
                lc.p_rc.baseline_gf_interval = interval;
                lc.p_rc.gfu_boost = gfu_boost;
                lc.p_rc.constrained_gf_group = constrained;
                lc.rc.frames_till_gf_update_due = interval;
                lc.group_index = 0;
            }
        }
        p_rc.baseline_gf_interval = interval;
        p_rc.gfu_boost = gfu_boost;
        p_rc.constrained_gf_group = constrained;
        rc.frames_till_gf_update_due = interval;
        *gf_frame_index = 0;
        gf_group.size = interval;
        gf_group.update_type[0] = if frame_type as i32 == KEY_FRAME as i32 {
            KF_UPDATE as FRAME_UPDATE_TYPE
        } else {
            GF_UPDATE as FRAME_UPDATE_TYPE
        };
        gf_group.refbuf_state[0] = if frame_type as i32 == KEY_FRAME as i32 {
            REFBUF_RESET as REFBUF_STATE
        } else {
            REFBUF_UPDATE as REFBUF_STATE
        };
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn adjust_gf_refresh_qp_one_pass_rt_core(
        cpi: &mut AV1_COMP,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        gf_group: &mut GF_GROUP,
        rtc_ref: &mut RTC_REF,
        use_svc: i32,
        cr_percent_refresh: i32,
        is_resize_pending: bool,
        layer_ctx: &mut [LAYER_CONTEXT],
    ) {
        if is_resize_pending || cpi.rc.high_source_sad != 0 {
            return;
        }
        let avg_qp = p_rc.avg_frame_qindex[INTER_FRAME as usize];
        let f_due = cpi.rc.frames_till_gf_update_due;
        let base_gf = p_rc.baseline_gf_interval;
        let frame_num = cpi.common.current_frame.frame_number;
        let last_gf = cpi.rc.frame_num_last_gf_refresh as u32;
        let base_qindex = cpi.common.quant_params.base_qindex;
        let avg_low_m = cpi.rc.avg_frame_low_motion;
        let gld_idx = rtc_ref.gld_idx_1layer as usize;

        let mut gf_update_changed = false;
        if frame_num.wrapping_sub(last_gf) < FIXED_GF_INTERVAL_RT as u32
            && f_due == 1
            && base_qindex > avg_qp
        {
            rtc_ref.refresh[gld_idx] = 0;
            cpi.refresh_frame.golden_frame = false;
            gf_update_changed = true;
        } else if f_due <= base_gf - 10
            && (base_qindex < 87 * avg_qp / 100 || (avg_low_m != 0 && avg_low_m < 20))
        {
            rtc_ref.refresh[gld_idx] = 1;
            cpi.refresh_frame.golden_frame = true;
            gf_update_changed = true;
        }
        if gf_update_changed {
            set_baseline_gf_interval_core(
                &mut cpi.rc,
                &mut cpi.gf_frame_index,
                p_rc,
                gf_group,
                &cpi.oxcf,
                cpi.sf.rt_sf.gf_length_lvl,
                use_svc,
                &cpi.svc,
                cr_percent_refresh,
                layer_ctx,
                INTER_FRAME as FRAME_TYPE,
            );
            let mut refresh_mask = 0i32;
            for i in 0..INTER_REFS_PER_FRAME as usize {
                let map_idx = rtc_ref.ref_idx[i];
                refresh_mask |= rtc_ref.refresh[map_idx as usize] << map_idx;
            }
            cpi.common.current_frame.refresh_frame_flags = refresh_mask;
        }
    }

    pub(super) fn set_rtc_reference_structure_one_layer_core(
        cpi: &mut AV1_COMP,
        rtc_ref: &mut RTC_REF,
        gf_update: i32,
    ) {
        let frame_number = if cpi.oxcf.rc_cfg.drop_frames_water_mark != 0 {
            cpi.rc.frame_number_encoded
        } else {
            cpi.common.current_frame.frame_number
        };
        let plan = compute_rtc_ref_structure_one_layer(
            frame_number,
            cpi.sf.rt_sf.sad_based_adp_altref_lag,
            cpi.rc.avg_source_sad,
            cpi.sf.rt_sf.force_only_last_ref,
            cpi.sf.rt_sf.ref_frame_comp_nonrd[1],
            gf_update,
            cpi.common.current_frame.frame_type,
        );
        cpi.ext_flags.refresh_frame.update_pending = true;
        cpi.ext_flags.ref_frame_flags = plan.ref_frame_flags;
        cpi.ext_flags.refresh_frame.last_frame = true;
        cpi.ext_flags.refresh_frame.golden_frame = plan.golden_frame_refresh;
        cpi.ext_flags.refresh_frame.alt_ref_frame = false;
        rtc_ref.ref_idx = plan.ref_idx;
        rtc_ref.refresh = plan.refresh;
        rtc_ref.gld_idx_1layer = plan.gld_idx_1layer;
        cpi.rt_reduce_num_ref_buffers = plan.rt_reduce_num_ref_buffers;
    }

    #[derive(Clone, Copy)]
    pub(super) struct SceneDetectSetup {
        pub(super) sb_cols: i32,
        pub(super) sb_rows: i32,
        pub(super) border: i32,
        pub(super) alloc_sad_blk: Option<i32>,
        pub(super) min_thresh: u32,
        pub(super) thresh: i32,
        pub(super) is_screen: bool,
        pub(super) prev_avg: u64,
    }

    pub(super) fn scene_detect_prepare(
        cpi: &mut AV1_COMP,
        seq: &SequenceHeader,
        src_width: i32,
        src_height: i32,
        is_rt_lag: bool,
    ) -> SceneDetectSetup {
        cpi.rc.high_source_sad = 0;
        cpi.rc.percent_blocks_with_motion = 0;
        cpi.rc.max_block_source_sad = 0;
        let prev_avg = cpi.rc.avg_source_sad;
        cpi.rc.prev_avg_source_sad = prev_avg;

        let num_sl = cpi.svc.number_spatial_layers;
        let (width, height) = if num_sl > 1 {
            (cpi.oxcf.frm_dim_cfg.width, cpi.oxcf.frm_dim_cfg.height)
        } else {
            (cpi.common.width, cpi.common.height)
        };
        let (num_mi_cols, num_mi_rows) = if num_sl > 1 {
            (size_in_mi(src_width), size_in_mi(src_height))
        } else {
            (cpi.common.mi_params.mi_cols, cpi.common.mi_params.mi_rows)
        };
        let is_screen = cpi.oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as u32;
        let cm_w = cpi.common.width;
        let cm_h = cpi.common.height;
        let framerate = cpi.framerate;
        let min_thresh: u32 = if cpi.sf.rt_sf.higher_thresh_scene_detection != 0 {
            if cm_w * cm_h <= 320 * 240 && framerate < 10.0f64 {
                50000
            } else {
                100000
            }
        } else if is_screen {
            8000
        } else {
            10000
        };
        let thresh = if (cm_w * cm_h <= 320 * 240 && framerate < 10.0f64) || is_screen {
            5
        } else {
            6
        };
        let sb_size_by_mb = if seq.sb_size as i32 == BLOCK_128X128 as i32 {
            seq.mib_size >> 1
        } else {
            seq.mib_size
        };
        let sb_cols = (num_mi_cols + sb_size_by_mb - 1) / sb_size_by_mb;
        let sb_rows = (num_mi_rows + sb_size_by_mb - 1) / sb_size_by_mb;
        let border =
            i32::from(cpi.rc.prev_frame_is_dropped != 0 || cpi.svc.number_temporal_layers > 1);
        let alloc_sad_blk = if width == cpi.common.render_width
            && height == cpi.common.render_height
            && num_sl == 1
            && !is_rt_lag
        {
            let want = sb_cols * sb_rows;
            (cpi.src_sad_blk_alloc_size != want).then_some(want)
        } else {
            None
        };
        SceneDetectSetup {
            sb_cols,
            sb_rows,
            border,
            alloc_sad_blk,
            min_thresh,
            thresh,
            is_screen,
            prev_avg,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn scene_detect_run_and_finalize(
        cpi: &mut AV1_COMP,
        seq: &SequenceHeader,
        setup: &SceneDetectSetup,
        src_width: i32,
        src_height: i32,
        is_rt_lag: bool,
        active_map: Option<&[u8]>,
        mut sad_blk: Option<&mut [u64]>,
        layer_ctx: &mut [LAYER_CONTEXT],
        mut eval_sad_64x64: impl FnMut(i32, i32) -> u64,
        mut eval_scroll_pt: impl FnMut(i32, i32, i32, i32, i32, i32, i32, i32) -> (i32, i32, i32, i32),
    ) {
        let mi_cols = cpi.common.mi_params.mi_cols;
        let mi_rows = cpi.common.mi_params.mi_rows;
        let mut avg_sad = 0u64;
        let mut num_samples = 0i32;
        let mut num_zero_temp_sad = 0i32;
        let mut max_block_sad = 0u64;
        for sbi_row in 0..(setup.sb_rows - setup.border) {
            for sbi_col in 0..setup.sb_cols {
                let block_active = match active_map {
                    Some(am) => block_is_active(am, mi_cols, mi_rows, sbi_col, sbi_row),
                    None => true,
                };
                let tmp_sad = if block_active {
                    eval_sad_64x64(sbi_row, sbi_col)
                } else {
                    0u64
                };
                if let Some(buf) = sad_blk.as_deref_mut() {
                    buf[(sbi_col + sbi_row * setup.sb_cols) as usize] = tmp_sad;
                }
                avg_sad = avg_sad.wrapping_add(tmp_sad);
                num_samples += 1;
                if tmp_sad == 0 {
                    num_zero_temp_sad += 1;
                }
                if tmp_sad > max_block_sad {
                    max_block_sad = tmp_sad;
                }
            }
        }
        cpi.rc.max_block_source_sad = max_block_sad;
        if num_samples > 0 {
            avg_sad = avg_sad.wrapping_div(num_samples as u64);
        }
        let thresh_zero = if avg_sad > 8u32.wrapping_mul(setup.min_thresh) as u64 {
            3 * (num_samples >> 2)
        } else {
            num_samples >> 1
        };
        let cur_avg_sad = cpi.rc.avg_source_sad;
        let high_sad_thresh = setup
            .min_thresh
            .max(cur_avg_sad.wrapping_mul(setup.thresh as u64) as u32)
            as u64;
        let num_sl = cpi.svc.number_spatial_layers;
        let high_source_sad = i32::from(
            avg_sad > high_sad_thresh
                && cpi.rc.frames_since_key > 1 + num_sl
                && num_zero_temp_sad < thresh_zero,
        );
        cpi.rc.high_source_sad = high_source_sad;
        let new_avg_sad = (3u64.wrapping_mul(cur_avg_sad).wrapping_add(avg_sad)) >> 2;
        cpi.rc.avg_source_sad = new_avg_sad;
        cpi.rc.frame_source_sad = avg_sad;
        if num_samples > 0 {
            cpi.rc.percent_blocks_with_motion =
                (num_samples - num_zero_temp_sad) * 100 / num_samples;
        }
        if avg_sad > 0 {
            cpi.rc.static_since_last_scene_change = 0;
        }
        if high_source_sad != 0 {
            cpi.rc.frames_since_scene_change = 0;
            cpi.rc.static_since_last_scene_change = 1;
        }

        let scale = if src_width * src_height > 1920 * 1080 {
            30
        } else {
            10
        };
        let thresh_high_motion = (scale * 64 * 64) as u64;
        let num_tl = cpi.svc.number_temporal_layers;
        let tl_id = cpi.svc.temporal_layer_id;
        let cm_w = cpi.common.width;
        let cm_h = cpi.common.height;
        if tl_id == 0 && cpi.rc.drop_count_consec < 3 {
            let mut high_motion_screen = 0i32;
            if cpi.oxcf.speed >= 11
                && !is_rt_lag
                && setup.is_screen
                && cpi.rc.num_col_blscroll_last_tl0 < 5
                && cpi.rc.num_row_blscroll_last_tl0 < 5
                && cpi.rc.percent_blocks_with_motion > 40
                && setup.prev_avg > thresh_high_motion
                && new_avg_sad > thresh_high_motion
                && cpi
                    .rc
                    .frame_number_encoded
                    .wrapping_sub(cpi.rc.last_frame_low_source_sad)
                    > 12
                && cpi.rc.avg_frame_low_motion < 60
                && src_width >= 1280
                && src_height >= 720
            {
                high_motion_screen = 1;
                if seq.bit_depth as u32 == 8 {
                    let mut sw_row = if avg_sad > 20000 { 512 } else { 192 };
                    let mut sw_col = if avg_sad > 20000 { 512 } else { 160 };
                    if cm_w * cm_h >= 3840 * 2160 && num_tl > 1 {
                        sw_row <<= 1;
                        sw_col <<= 1;
                    }
                    let num_pts = if src_width * src_height >= 1920 * 1080 {
                        3
                    } else {
                        1
                    };
                    let border_px = (cpi.oxcf.border_in_pixels >> 4) << 4;
                    let bw = block_size_wide[BLOCK_128X128 as usize] as i32;
                    let bh = block_size_high[BLOCK_128X128 as usize] as i32;
                    let row_norm = mi_size_high_log2[BLOCK_128X128 as usize] as i32 + 1;
                    let col_norm = 3 + (bw >> 5);
                    for pts in 0..num_pts {
                        let (pos_col, pos_row) =
                            compute_scroll_pt_coords(pts, src_width, src_height, sw_col, sw_row);
                        if pos_col >= 0
                            && pos_col < src_width - 64
                            && pos_row >= 0
                            && pos_row < src_height - 64
                        {
                            let s_w = if pos_col - sw_col < -border_px
                                || pos_col + sw_col > cm_w + border_px
                            {
                                border_px
                            } else {
                                sw_col
                            };
                            let s_h = if pos_row - sw_row < -border_px
                                || pos_row + sw_row > cm_h + border_px
                            {
                                border_px
                            } else {
                                sw_row
                            };
                            let (mut best_mv_col, mut best_mv_row, best_sad_col, best_sad_row) =
                                eval_scroll_pt(
                                    pos_col, pos_row, s_w, s_h, bw, bh, row_norm, col_norm,
                                );
                            let y_sad = if best_sad_col < best_sad_row {
                                best_mv_row = 0;
                                best_sad_col as u32
                            } else {
                                best_mv_col = 0;
                                best_sad_row as u32
                            };
                            let sad_thresh = if best_mv_col.wrapping_abs() > 150
                                || best_mv_row.wrapping_abs() > 150
                            {
                                300u32
                            } else {
                                150u32
                            };
                            if y_sad < sad_thresh
                                && (best_mv_col.wrapping_abs() > 16
                                    || best_mv_row.wrapping_abs() > 16)
                            {
                                high_motion_screen = 0;
                                break;
                            }
                        }
                    }
                }
            }
            cpi.rc.high_motion_content_screen_rtc = high_motion_screen;
            if num_sl > 1 || num_tl > 1 {
                for sl in 0..num_sl {
                    for tl in 1..num_tl {
                        layer_ctx[(sl * num_tl + tl) as usize]
                            .rc
                            .high_motion_content_screen_rtc = high_motion_screen;
                    }
                }
            }
        }
        if num_sl > 1 {
            let pct_motion = cpi.rc.percent_blocks_with_motion;
            for sl in 0..num_sl {
                let lc = &mut layer_ctx[(sl * num_tl + tl_id) as usize];
                lc.rc.high_source_sad = high_source_sad;
                lc.rc.frame_source_sad = avg_sad;
                lc.rc.avg_source_sad = new_avg_sad;
                lc.rc.percent_blocks_with_motion = pct_motion;
                lc.rc.max_block_source_sad = max_block_sad;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn resize_reset_rc_pre(
        cpi: &mut AV1_COMP,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        use_svc: i32,
        is_rt_lag: bool,
        is_intra_only: bool,
        layer_ctx: &[LAYER_CONTEXT],
        resize_width: i32,
        resize_height: i32,
        prev_width: i32,
        prev_height: i32,
    ) -> (i32, i32, i32, f64) {
        let tot_scale_change =
            (resize_width * resize_height) as f64 / (prev_width * prev_height) as f64;
        cpi.svc.skip_mvsearch_last = 0;
        cpi.svc.skip_mvsearch_gf = 0;
        cpi.svc.skip_mvsearch_altref = 0;
        let opt = p_rc.optimal_buffer_level;
        p_rc.buffer_level = opt;
        p_rc.bits_off_target = opt;
        let target_bits = calc_pframe_target_cbr_from_parts(
            cpi,
            p_rc,
            use_svc,
            layer_ctx,
            is_rt_lag,
            INTER_FRAME as FRAME_UPDATE_TYPE,
        );
        cpi.rc.this_frame_target = target_bits;
        let worst_q = cpi.rc.worst_quality;
        let mut avg_qi = p_rc.avg_frame_qindex[INTER_FRAME as usize];
        if tot_scale_change > 4.0f64 {
            avg_qi = worst_q;
        } else if tot_scale_change > 1.0f64 {
            avg_qi = (avg_qi + worst_q) >> 1;
        }
        p_rc.avg_frame_qindex[INTER_FRAME as usize] = avg_qi;
        let num_tl = cpi.svc.number_temporal_layers;
        let (tl0_avg_qk, tl0_last_qk) = if num_tl > 1 {
            (
                layer_ctx[0].p_rc.avg_frame_qindex[KEY_FRAME as usize],
                layer_ctx[0].p_rc.last_q[KEY_FRAME as usize],
            )
        } else {
            (0, 0)
        };
        let awq = calc_active_worst_quality_no_stats_cbr(&WorstQCbrInputs {
            is_intra_only,
            rc_compute_spatial_var_sc_kf: cpi.sf.rt_sf.rc_compute_spatial_var_sc_kf,
            svc_number_spatial_layers: cpi.svc.number_spatial_layers,
            svc_number_temporal_layers: num_tl,
            svc_temporal_layer_id: cpi.svc.temporal_layer_id,
            frame_spatial_variance: cpi.rc.frame_spatial_variance,
            buffer_level: opt,
            optimal_buffer_level: opt,
            maximum_buffer_size: p_rc.maximum_buffer_size,
            avg_frame_bandwidth: cpi.rc.avg_frame_bandwidth,
            last_encoded_size_keyframe: cpi.rc.last_encoded_size_keyframe,
            last_target_size_keyframe: cpi.rc.last_target_size_keyframe,
            best_quality: cpi.rc.best_quality,
            worst_quality: worst_q,
            avg_qindex_key: p_rc.avg_frame_qindex[KEY_FRAME as usize],
            avg_qindex_inter: avg_qi,
            tl0_avg_qindex_key: tl0_avg_qk,
            tl0_last_q_key: tl0_last_qk,
            frames_since_key: cpi.rc.frames_since_key,
            frame_number: cpi.common.current_frame.frame_number,
            aq_mode: cpi.oxcf.q_cfg.aq_mode,
            use_svc,
            content: cpi.oxcf.tune_cfg.content,
        });
        (target_bits, cpi.rc.best_quality, awq, tot_scale_change)
    }

    pub(super) fn resize_reset_rc_post(
        cpi: &AV1_COMP,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        layer_ctx: &mut [LAYER_CONTEXT],
        qindex: i32,
        tot_scale_change: f64,
    ) {
        let worst_q = cpi.rc.worst_quality;
        let avg_qi = p_rc.avg_frame_qindex[INTER_FRAME as usize];
        let mut rcf = p_rc.rate_correction_factors[INTER_NORMAL as usize];
        let last_qi = p_rc.last_q[INTER_FRAME as usize];
        if tot_scale_change < 1.0f64 && qindex > 90 * worst_q / 100 {
            rcf *= 0.85f64;
        }
        if tot_scale_change >= 1.0f64 {
            if tot_scale_change < 4.0f64 && qindex > 130 * last_qi / 100 {
                rcf *= 0.8f64;
            }
            if qindex <= 120 * last_qi / 100 {
                rcf *= 1.5f64;
            }
        }
        p_rc.rate_correction_factors[INTER_NORMAL as usize] = rcf;
        let num_tl = cpi.svc.number_temporal_layers;
        if num_tl > 1 {
            let sl = cpi.svc.spatial_layer_id;
            let rstate = cpi.rc.resize_state;
            for tl in 0..num_tl {
                let lc = &mut layer_ctx[(sl * num_tl + tl) as usize];
                let lopt = lc.p_rc.optimal_buffer_level;
                lc.rc.resize_state = rstate;
                lc.p_rc.buffer_level = lopt;
                lc.p_rc.bits_off_target = lopt;
                lc.p_rc.rate_correction_factors[INTER_NORMAL as usize] = rcf;
                lc.p_rc.avg_frame_qindex[INTER_FRAME as usize] = avg_qi;
            }
        }
    }

    pub(super) fn rt_params_setup_frame_type(
        cpi: &mut AV1_COMP,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        gf_group: &mut GF_GROUP,
        rtc_ref: &mut RTC_REF,
        use_svc: i32,
        layer_ctx: &mut [LAYER_CONTEXT],
        frame_flags: u32,
        min_ref_dist_opt: Option<i32>,
    ) -> (FRAME_TYPE, bool) {
        let sl = cpi.svc.spatial_layer_id;
        let tl = cpi.svc.temporal_layer_id;
        let num_tl = cpi.svc.number_temporal_layers;
        let layer = (sl * num_tl + tl) as usize;
        rtc_ref.bias_recovery_frame = min_ref_dist_opt.map_or(false, |d| d != i32::MAX && d >= 4);
        let frame_number = cpi.common.current_frame.frame_number;
        let is_key = decide_key_frame(
            frame_number,
            frame_flags,
            use_svc,
            cpi.oxcf.kf_cfg.auto_key,
            cpi.rc.frames_to_key,
            sl,
            cpi.oxcf.kf_cfg.key_freq_max,
            cpi.svc.current_superframe,
        );
        let gf_idx = cpi.gf_frame_index as usize;
        let mut need_svc_reset = false;
        let mut ft: FRAME_TYPE;
        if is_key {
            ft = KEY_FRAME as FRAME_TYPE;
            p_rc.this_key_frame_forced = i32::from(frame_number != 0 && cpi.rc.frames_to_key == 0);
            cpi.rc.frames_to_key = cpi.oxcf.kf_cfg.key_freq_max;
            p_rc.kf_boost = DEFAULT_KF_BOOST_RT;
            gf_group.update_type[gf_idx] = KF_UPDATE as FRAME_UPDATE_TYPE;
            gf_group.frame_type[gf_idx] = KEY_FRAME as FRAME_TYPE;
            gf_group.refbuf_state[gf_idx] = REFBUF_RESET as REFBUF_STATE;
            if use_svc != 0 {
                if frame_number > 0 {
                    need_svc_reset = true;
                }
                layer_ctx[layer].is_key_frame = 1;
            }
            cpi.rc.frame_number_encoded = 0;
            rtc_ref.non_reference_frame = 0;
            cpi.rc.static_since_last_scene_change = 0;
        } else {
            ft = INTER_FRAME as FRAME_TYPE;
            gf_group.update_type[gf_idx] = LF_UPDATE as FRAME_UPDATE_TYPE;
            gf_group.frame_type[gf_idx] = INTER_FRAME as FRAME_TYPE;
            gf_group.refbuf_state[gf_idx] = REFBUF_UPDATE as REFBUF_STATE;
            if use_svc != 0 {
                let is_kf_val = if sl == 0 {
                    0
                } else {
                    layer_ctx[tl as usize].is_key_frame
                };
                layer_ctx[layer].is_key_frame = is_kf_val;
            }
            if rtc_ref.set_ref_frame_config != 0 && rtc_ref.reference.iter().all(|&r| r == 0) {
                ft = INTRA_ONLY_FRAME as FRAME_TYPE;
            }
        }
        (ft, need_svc_reset)
    }

    pub(super) fn rt_params_dynamic_resize_step(
        cpi: &mut AV1_COMP,
        p_rc: &PRIMARY_RATE_CONTROL,
    ) -> Option<(i32, i32)> {
        let cfg_w = cpi.oxcf.frm_dim_cfg.width;
        let cfg_h = cpi.oxcf.frm_dim_cfg.height;
        let width = cpi.common.width;
        let height = cpi.common.height;
        let mut reset_dims = None;
        if cpi.svc.number_spatial_layers == 1 && cpi.svc.temporal_layer_id == 0 {
            if cpi.common.current_frame.frame_type as i32 == KEY_FRAME as i32 {
                cpi.rc.resize_avg_qp = 0;
                cpi.rc.resize_count = 0;
                cpi.rc.resize_buffer_underflow = 0;
            } else {
                let min_w = 160 * 4 / 3;
                let min_h = 90 * 4 / 3;
                let down_size_on = width * height >= min_w * min_h;
                let fr = cpi.framerate;
                if (cpi.rc.frames_since_key as f64) > fr && cpi.rc.high_source_sad == 0 {
                    let window = 60.max((3.0f64 * fr) as i32);
                    cpi.rc.resize_avg_qp += p_rc.last_q[INTER_FRAME as usize];
                    if p_rc.buffer_level
                        < (30i64 * p_rc.optimal_buffer_level / 100i64) as i32 as i64
                    {
                        cpi.rc.resize_buffer_underflow += 1;
                    }
                    cpi.rc.resize_count += 1;
                    if cpi.rc.resize_count >= window {
                        let (action, next_state) = compute_dynamic_resize_step(
                            cpi.rc.resize_state,
                            1,
                            down_size_on,
                            cpi.rc.resize_avg_qp,
                            cpi.rc.resize_count,
                            cpi.rc.resize_buffer_underflow,
                            cpi.rc.worst_quality,
                        );
                        cpi.rc.resize_state = next_state;
                        cpi.rc.resize_avg_qp = 0;
                        cpi.rc.resize_count = 0;
                        cpi.rc.resize_buffer_underflow = 0;
                        if action as i32 != NO_RESIZE as i32 {
                            reset_dims = Some(compute_resize_dims_for_action(action, cfg_w, cfg_h));
                        }
                    }
                }
            }
        }
        reset_dims
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rt_params_finalize(
        cpi: &mut AV1_COMP,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        gf_group: &mut GF_GROUP,
        use_svc: i32,
        is_rt_lag: bool,
        is_scaled: bool,
        is_resize_pending: bool,
        cr_percent_refresh: i32,
        layer_ctx: &mut [LAYER_CONTEXT],
        ft: FRAME_TYPE,
    ) {
        let sl = cpi.svc.spatial_layer_id;
        let tl = cpi.svc.temporal_layer_id;
        let num_sl = cpi.svc.number_spatial_layers;
        let num_tl = cpi.svc.number_temporal_layers;
        let layer = (sl * num_tl + tl) as usize;
        if cpi.rc.rtc_external_ratectrl == 0
            && (is_resize_pending
                || cpi.rc.high_source_sad != 0
                || cpi.rc.frames_till_gf_update_due == 0)
            && tl == 0
            && sl == 0
        {
            set_baseline_gf_interval_core(
                &mut cpi.rc,
                &mut cpi.gf_frame_index,
                p_rc,
                gf_group,
                &cpi.oxcf,
                cpi.sf.rt_sf.gf_length_lvl,
                use_svc,
                &cpi.svc,
                cr_percent_refresh,
                layer_ctx,
                ft,
            );
        }
        let rc_mode = cpi.oxcf.rc_cfg.mode;
        let upd_type = gf_group.update_type[cpi.gf_frame_index as usize];
        let is_intra_ft = ft as i32 == KEY_FRAME as i32 || ft as i32 == INTRA_ONLY_FRAME as i32;
        let target = if rc_mode as u32 == AOM_CBR as u32 {
            if is_intra_ft {
                calc_iframe_target_one_pass_cbr(
                    cpi.common.current_frame.frame_number,
                    p_rc.starting_buffer_level,
                    num_tl,
                    cpi.framerate,
                    cpi.rc.frames_since_key,
                    cpi.rc.avg_frame_bandwidth,
                    cpi.rc.max_frame_bandwidth,
                    cpi.oxcf.rc_cfg.max_intra_bitrate_pct,
                )
            } else {
                calc_pframe_target_cbr_from_parts(
                    cpi, p_rc, use_svc, layer_ctx, is_rt_lag, upd_type,
                )
            }
        } else if is_intra_ft {
            clamp_iframe_target_size(
                cpi.rc.avg_frame_bandwidth as i64 * 25i64,
                cpi.rc.avg_frame_bandwidth,
                cpi.rc.max_frame_bandwidth,
                cpi.oxcf.rc_cfg.max_intra_bitrate_pct,
            )
        } else {
            calc_pframe_target_one_pass_vbr(
                is_rt_lag,
                upd_type,
                cpi.rc.avg_frame_bandwidth,
                p_rc.baseline_gf_interval,
                cpi.rc.min_frame_bandwidth,
                cpi.rc.max_frame_bandwidth,
                cpi.oxcf.rc_cfg.max_inter_bitrate_pct,
            )
        };
        if rc_mode as u32 == AOM_Q as u32 {
            cpi.rc.active_worst_quality = cpi.oxcf.rc_cfg.cq_level;
        }
        let (this_target, sb64_target) = compute_frame_target(
            target,
            is_scaled,
            rc_mode,
            cpi.oxcf.frm_dim_cfg.width,
            cpi.oxcf.frm_dim_cfg.height,
            cpi.common.width,
            cpi.common.height,
        );
        cpi.rc.this_frame_target = this_target;
        cpi.rc.sb64_target_rate = sb64_target;
        cpi.rc.base_frame_target = target;
        cpi.common.current_frame.frame_type = ft;

        if use_svc != 0
            && cpi.svc.use_flexible_mode == 0
            && cpi.svc.ksvc_fixed_mode != 0
            && num_sl > 1
            && layer_ctx[layer].is_key_frame == 0
        {
            cpi.ext_flags.ref_frame_flags ^= AOM_GOLD_FLAG as i32;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn encodedframe_overshoot_cbr_core(
        cpi: &mut AV1_COMP,
        seq: &SequenceHeader,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        cr: &mut CYCLIC_REFRESH,
        layer_ctx: &mut [LAYER_CONTEXT],
        q: &mut i32,
        inter_layer_pred_on: bool,
    ) -> i32 {
        let is_screen = cpi.oxcf.tune_cfg.content as u32 == AOM_CONTENT_SCREEN as u32;
        cr.counter_encode_maxq_scene_change = 0;
        let sl = cpi.svc.spatial_layer_id;
        let new_q = compute_overshoot_q(
            *q,
            cpi.rc.worst_quality,
            sl,
            inter_layer_pred_on,
            cpi.sf.rt_sf.rc_compute_spatial_var_sc_kf,
            cpi.rc.frame_spatial_variance,
            cpi.rc.frame_source_sad,
            cpi.common.width,
            cpi.common.height,
            p_rc.buffer_level,
            p_rc.optimal_buffer_level,
            cpi.rc.avg_source_sad,
            is_screen,
        );
        *q = new_q;
        let opt = p_rc.optimal_buffer_level;
        p_rc.avg_frame_qindex[INTER_FRAME as usize] = new_q;
        p_rc.buffer_level = opt;
        p_rc.bits_off_target = opt;
        cpi.rc.rc_1_frame = 0;
        cpi.rc.rc_2_frame = 0;

        let target_bits_per_mb = ((cpi.rc.avg_frame_bandwidth as u64) << BPER_MB_NORMBITS)
            .wrapping_div(cpi.common.mi_params.MBs as u64) as i32;
        let q2 = qindex_to_q_safe(new_q, seq.bit_depth);
        let enumerator =
            get_bpmb_enumerator(INTER_NORMAL as i32 as FRAME_TYPE, i32::from(is_screen));
        let mut rcf = p_rc.rate_correction_factors[INTER_NORMAL as usize];
        let new_cf = target_bits_per_mb as f64 * q2 / enumerator as f64;
        if new_cf > rcf {
            rcf = ((new_cf + rcf) / 2.0f64).min(MAX_BPB_FACTOR as f64);
            p_rc.rate_correction_factors[INTER_NORMAL as usize] = rcf;
        }

        let num_tl = cpi.svc.number_temporal_layers;
        if num_tl > 1 && (sl == 0 || !inter_layer_pred_on) {
            for tl in 0..num_tl {
                let lc = &mut layer_ctx[(sl * num_tl + tl) as usize];
                let lopt = lc.p_rc.optimal_buffer_level;
                lc.p_rc.avg_frame_qindex[INTER_FRAME as usize] = new_q;
                lc.p_rc.buffer_level = lopt;
                lc.p_rc.bits_off_target = lopt;
                lc.rc.rc_1_frame = 0;
                lc.rc.rc_2_frame = 0;
                lc.p_rc.rate_correction_factors[INTER_NORMAL as usize] = rcf;
            }
        }
        1
    }

    pub(super) fn postencode_drop_cbr_reset(
        rc: &mut RATE_CONTROL,
        p_rc: &mut PRIMARY_RATE_CONTROL,
        svc: &SVC,
        layer_ctx: &mut [LAYER_CONTEXT],
        worst_q: i32,
    ) {
        let opt = p_rc.optimal_buffer_level;
        rc.force_max_q = 1;
        p_rc.avg_frame_qindex[INTER_FRAME as usize] = worst_q;
        p_rc.buffer_level = opt;
        p_rc.bits_off_target = opt;
        rc.rc_1_frame = 0;
        rc.rc_2_frame = 0;
        let num_sl = svc.number_spatial_layers;
        let num_tl = svc.number_temporal_layers;
        if num_sl > 1 || num_tl > 1 {
            for sl in 0..num_sl {
                for tl in 0..num_tl {
                    let lc = &mut layer_ctx[(sl * num_tl + tl) as usize];
                    let lopt = lc.p_rc.optimal_buffer_level;
                    lc.rc.force_max_q = 1;
                    lc.p_rc.avg_frame_qindex[INTER_FRAME as usize] = worst_q;
                    lc.p_rc.buffer_level = lopt;
                    lc.p_rc.bits_off_target = lopt;
                    lc.rc.rc_1_frame = 0;
                    lc.rc.rc_2_frame = 0;
                }
            }
        }
    }

    #[derive(Clone, Copy)]
    pub(super) struct CbrRecSsePlan {
        pub(super) set_max: bool,
        pub(super) run_grid: Option<(i32, i32)>,
    }

    pub(super) fn plan_cbr_rec_sse(s: &FpmtRcSnap) -> CbrRecSsePlan {
        let no_stats = s.flags[1];
        let set_max = (s.bpm.rc_mode as u32 != AOM_Q as u32
            || s.gf_update_type as i32 == ARF_UPDATE as i32)
            && no_stats
            && s.bpm.rc_mode as u32 == AOM_CBR as u32;
        if !set_max
            || s.bpm.accurate_bit_estimate == 0
            || s.bpm.frame_type as i32 == KEY_FRAME as i32
            || s.unscaled_src_null
            || s.scaled_last_non_null
        {
            return CbrRecSsePlan {
                set_max,
                run_grid: None,
            };
        }
        let sb_mb = if s.sb_size as i32 == BLOCK_128X128 as i32 {
            s.mib_size >> 1
        } else {
            s.mib_size
        };
        let sb_cols = (s.mi_cols + sb_mb - 1) / sb_mb;
        let sb_rows = (s.mi_rows + sb_mb - 1) / sb_mb;
        CbrRecSsePlan {
            set_max: true,
            run_grid: Some((sb_rows, sb_cols)),
        }
    }

    pub(super) fn scene_detect_check_reset(
        cpi: &AV1_COMP,
        usrc_null: bool,
        ulast_null: bool,
        is_rt_lag: bool,
    ) -> bool {
        let num_sl = cpi.svc.number_spatial_layers;
        let (w, h) = if num_sl > 1 {
            (cpi.oxcf.frm_dim_cfg.width, cpi.oxcf.frm_dim_cfg.height)
        } else {
            (cpi.common.width, cpi.common.height)
        };
        w != cpi.common.render_width
            || h != cpi.common.render_height
            || num_sl > 1
            || usrc_null
            || ulast_null
            || is_rt_lag
    }

    pub(super) fn rt_params_apply_max_consec_drop(cpi: &mut AV1_COMP) {
        let max_consec_ms = cpi.oxcf.rc_cfg.max_consec_drop_ms;
        if max_consec_ms > 0 {
            let fr = cpi.framerate;
            let fr_eff = if fr > 1.0f64 { fr.round() } else { fr };
            cpi.rc.max_consec_drop =
                saturate_cast_double_to_int((max_consec_ms as f64 * fr_eff / 1000.0f64).ceil());
        }
    }

    pub(super) enum RtSceneAction {
        InactiveZero,
        RunSceneDetect,
        FreeSadBlk,
        None,
    }

    pub(super) fn rt_params_scene_action(cpi: &mut AV1_COMP) -> RtSceneAction {
        let (w, h) = (cpi.common.width, cpi.common.height);
        if cpi.active_map.enabled != 0 && cpi.rc.percent_blocks_inactive == 100 {
            cpi.rc.frame_source_sad = 0;
            cpi.rc.avg_source_sad = 3u64.wrapping_mul(cpi.rc.avg_source_sad) >> 2;
            cpi.rc.percent_blocks_with_motion = 0;
            cpi.rc.high_source_sad = 0;
            RtSceneAction::InactiveZero
        } else if cpi.sf.rt_sf.check_scene_detection != 0 && cpi.svc.spatial_layer_id == 0 {
            if cpi.rc.prev_coded_width == w && cpi.rc.prev_coded_height == h {
                RtSceneAction::RunSceneDetect
            } else {
                RtSceneAction::FreeSadBlk
            }
        } else {
            RtSceneAction::None
        }
    }

    pub(super) fn rt_params_spatial_var_dims(
        cpi: &AV1_COMP,
        seq: &SequenceHeader,
        ft: FRAME_TYPE,
    ) -> Option<(i32, i32)> {
        if cpi.sf.rt_sf.rc_compute_spatial_var_sc_kf != 0
            && (ft as i32 == KEY_FRAME as i32 || cpi.rc.high_source_sad != 0)
            && cpi.svc.spatial_layer_id == 0
            && seq.use_highbitdepth == 0
            && cpi.oxcf.rc_cfg.max_intra_bitrate_pct > 0
        {
            let sb_mb = if seq.sb_size as i32 == BLOCK_128X128 as i32 {
                seq.mib_size >> 1
            } else {
                seq.mib_size
            };
            Some((
                (cpi.common.mi_params.mi_rows + sb_mb - 1) / sb_mb,
                (cpi.common.mi_params.mi_cols + sb_mb - 1) / sb_mb,
            ))
        } else {
            None
        }
    }

    pub(super) fn rt_params_compute_spatial_var(
        rc: &mut RATE_CONTROL,
        sb_rows: i32,
        sb_cols: i32,
        mut eval_vf64: impl FnMut(i32, i32) -> u32,
    ) {
        let (mut avg_var, mut num_samples, mut num_zero) = (0u64, 0i32, 0i32);
        rc.perc_spatial_flat_blocks = 0;
        for r in 0..sb_rows {
            for c in 0..sb_cols {
                let var = eval_vf64(r, c);
                avg_var = avg_var.wrapping_add(var as u64);
                num_samples += 1;
                if var == 0 {
                    num_zero += 1;
                }
            }
        }
        if num_samples > 0 {
            rc.perc_spatial_flat_blocks = 100 * num_zero / num_samples;
            avg_var = avg_var.wrapping_div(num_samples as u64);
        }
        rc.frame_spatial_variance = avg_var >> 12;
    }

    pub(super) fn rt_params_compute_reset_dims(
        cpi: &mut AV1_COMP,
        p_rc: &PRIMARY_RATE_CONTROL,
        is_resize_pending: bool,
    ) -> Option<(i32, i32)> {
        if cpi.oxcf.resize_cfg.resize_mode as i32 == RESIZE_DYNAMIC as i32 {
            let dims = rt_params_dynamic_resize_step(cpi, p_rc);
            let (pw, ph) = compute_resize_pending_dims(
                cpi.rc.resize_state,
                cpi.oxcf.frm_dim_cfg.width,
                cpi.oxcf.frm_dim_cfg.height,
            );
            cpi.resize_pending_params.width = pw;
            cpi.resize_pending_params.height = ph;
            dims
        } else if is_resize_pending {
            Some((
                cpi.resize_pending_params.width,
                cpi.resize_pending_params.height,
            ))
        } else {
            None
        }
    }

    pub(super) fn rt_params_need_min_ref_dist(cpi: &AV1_COMP, rtc_ref: &RTC_REF) -> bool {
        rtc_ref.set_ref_frame_config != 0
            && cpi.svc.number_temporal_layers == 1
            && cpi.svc.number_spatial_layers == 1
            && rtc_ref.reference_was_previous_frame
    }

    pub(super) fn check_inter_layer_pred(
        sl: i32,
        rf: i32,
        mut is_low_res: impl FnMut(i32) -> bool,
    ) -> bool {
        sl > 0
            && [LAST_FRAME, GOLDEN_FRAME, ALTREF_FRAME].iter().any(|&f| {
                (rf & av1_ref_frame_flag_list[f as usize] as i32) != 0 && is_low_res(f as i32)
            })
    }

    pub(super) trait RcOps {
        fn op(&self, op: RcOp<'_>) -> RcOut;
        fn with_main_mut<R>(
            &self,
            f: impl FnOnce(
                &mut AV1_COMP,
                &SequenceHeader,
                &mut PRIMARY_RATE_CONTROL,
                &mut GF_GROUP,
                &mut RTC_REF,
                i32,
                &mut [LAYER_CONTEXT],
            ) -> R,
        ) -> R;
    }

    pub(super) enum RcOp<'a> {
        Avg4x4(i32, i32),
        Vf64Pre(&'a [u8; 4096], i32, i32),
        Vf64Spatial(i32, i32),
        FreeSadBlk,
        AllocSadBlk(i32),
        Sdf64(i32, i32),
        IntProMatch {
            pos_col: i32,
            pos_row: i32,
            s_w: i32,
            s_h: i32,
            bw: i32,
            bh: i32,
            row_norm: i32,
            col_norm: i32,
        },
        ReadBpmSnap,
        ReadFpmtSnap(i32),
        CrEstimateBits(f64),
        CrBitsPerMb(i32, f64),
        SvcMinRefDist,
        ApplyRcfPlan(RcfWritePlan),
        RunCbrRecSseIfMatch(i32, i32),
        RegulateQ(i32, i32, i32, i32, i32),
        ApplyPickQ {
            set_max: bool,
            rec_sse: Option<u64>,
            awq: Option<i32>,
            arf_q: Option<i32>,
        },
        SvcUpdateRestore,
        SvcResetKeyLayer,
        RunSceneDetect,
        RunSpatialVar(i32, i32),
        QueryFlags,
        RestoreAndDropUpdate,
        IsLowResRef(i32),
        SceneDetectInputInfo,
        RunSceneDetectBody {
            src_w: i32,
            src_h: i32,
            is_rt_lag: bool,
            setup: SceneDetectSetup,
        },
        PostencodePreUpdate(i32),
    }

    pub(super) enum RcOut {
        Unit,
        Bool(bool),
        U8(u8),
        I32(i32),
        U32(u32),
        U64(u64),
        OptU64(Option<u64>),
        IntPro(i32, i32, i32, i32),
        Bpm(BpmSnap),
        Fpmt(Box<FpmtRcSnap>),
        Flags([bool; 4], i32, f64),
        SceneInput {
            usrc_null: bool,
            ulast_null: bool,
            dims_match: bool,
            src_w: i32,
            src_h: i32,
            is_rt_lag: bool,
        },
    }

    pub(super) fn run_cbr_rec_sse<H: RcOps>(host: &H, sb_rows: i32, sb_cols: i32) -> Option<u64> {
        compute_variance_onepass_rt_grid(
            sb_rows,
            sb_cols,
            |r, c, i, j| match host.op(RcOp::Avg4x4(r * 64 + i, c * 64 + j)) {
                RcOut::U8(v) => v,
                _ => unreachable!(),
            },
            |blk, r, c| match host.op(RcOp::Vf64Pre(blk, r, c)) {
                RcOut::U32(v) => v,
                _ => unreachable!(),
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_scene_detect_with_host<H: RcOps>(
        host: &H,
        cpi: &mut AV1_COMP,
        seq: &SequenceHeader,
        setup: &SceneDetectSetup,
        src_w: i32,
        src_h: i32,
        is_rt_lag: bool,
        am: Option<&[u8]>,
        sad_blk: Option<&mut [u64]>,
        lc: &mut [LAYER_CONTEXT],
    ) {
        scene_detect_run_and_finalize(
            cpi,
            seq,
            setup,
            src_w,
            src_h,
            is_rt_lag,
            am,
            sad_blk,
            lc,
            |r, c| match host.op(RcOp::Sdf64(r, c)) {
                RcOut::U64(v) => v,
                _ => unreachable!(),
            },
            |pos_col, pos_row, s_w, s_h, bw, bh, row_norm, col_norm| match host.op(
                RcOp::IntProMatch {
                    pos_col,
                    pos_row,
                    s_w,
                    s_h,
                    bw,
                    bh,
                    row_norm,
                    col_norm,
                },
            ) {
                RcOut::IntPro(a, b, c, d) => (a, b, c, d),
                _ => unreachable!(),
            },
        );
    }

    pub(super) fn update_rcf_driver<H: RcOps>(
        host: &H,
        is_encode_stage: i32,
        width: i32,
        height: i32,
    ) {
        let RcOut::Fpmt(snap) = host.op(RcOp::ReadFpmtSnap(-1)) else {
            unreachable!()
        };
        let plan = rc_update_rcf_plan(&snap, is_encode_stage, width, height, |cf| {
            match host.op(RcOp::CrEstimateBits(cf)) {
                RcOut::I32(v) => v,
                _ => unreachable!(),
            }
        });
        host.op(RcOp::ApplyRcfPlan(plan));
    }

    pub(super) fn regulate_q_driver<H: RcOps>(
        host: &H,
        target: i32,
        abq: i32,
        awq: i32,
        width: i32,
        height: i32,
    ) -> i32 {
        let RcOut::Fpmt(snap) = host.op(RcOp::ReadFpmtSnap(-1)) else {
            unreachable!()
        };
        rc_regulate_q_core(
            &snap,
            target,
            abq,
            awq,
            width,
            height,
            |qi, cf| match host.op(RcOp::CrBitsPerMb(qi, cf)) {
                RcOut::I32(v) => v,
                _ => unreachable!(),
            },
            || match host.op(RcOp::SvcMinRefDist) {
                RcOut::I32(v) => v,
                _ => unreachable!(),
            },
        )
    }

    pub(super) fn pick_q_driver<H: RcOps>(
        host: &H,
        width: i32,
        height: i32,
        gf_index: i32,
    ) -> PickQResult {
        let RcOut::Fpmt(mut snap) = host.op(RcOp::ReadFpmtSnap(gf_index)) else {
            unreachable!()
        };
        let plan = plan_cbr_rec_sse(&snap);
        if plan.set_max {
            snap.bpm.rec_sse = u64::MAX;
            host.op(RcOp::ApplyPickQ {
                set_max: true,
                rec_sse: None,
                awq: None,
                arf_q: None,
            });
        }
        if let Some((sb_rows, sb_cols)) = plan.run_grid {
            if let RcOut::OptU64(Some(v)) = host.op(RcOp::RunCbrRecSseIfMatch(sb_rows, sb_cols)) {
                snap.bpm.rec_sse = v;
                host.op(RcOp::ApplyPickQ {
                    set_max: false,
                    rec_sse: Some(v),
                    awq: None,
                    arf_q: None,
                });
            }
        }
        let res = rc_pick_q_and_bounds_core(&snap, width, height, |tgt, abq, awq| {
            match host.op(RcOp::RegulateQ(tgt, abq, awq, width, height)) {
                RcOut::I32(v) => v,
                _ => unreachable!(),
            }
        });
        host.op(RcOp::ApplyPickQ {
            set_max: false,
            rec_sse: None,
            awq: res.set_active_worst_q,
            arf_q: res.update_arf_q.then_some(res.q),
        });
        res
    }

    pub(super) fn scene_detect_driver<H: RcOps>(host: &H) {
        let RcOut::SceneInput {
            usrc_null,
            ulast_null,
            dims_match,
            src_w,
            src_h,
            is_rt_lag,
        } = host.op(RcOp::SceneDetectInputInfo)
        else {
            unreachable!()
        };
        let need_reset = host.with_main_mut(|cpi, _, _, _, _, _, _| {
            scene_detect_check_reset(cpi, usrc_null, ulast_null, is_rt_lag)
        });
        if need_reset {
            host.op(RcOp::FreeSadBlk);
        }
        if usrc_null || ulast_null {
            return;
        }
        if !dims_match {
            host.op(RcOp::FreeSadBlk);
            return;
        }
        let setup = host.with_main_mut(|cpi, seq, _, _, _, _, _| {
            scene_detect_prepare(cpi, seq, src_w, src_h, is_rt_lag)
        });
        if let Some(want) = setup.alloc_sad_blk {
            host.op(RcOp::AllocSadBlk(want));
        }
        host.op(RcOp::RunSceneDetectBody {
            src_w,
            src_h,
            is_rt_lag,
            setup,
        });
    }

    pub(super) fn rt_params_driver<H: RcOps>(host: &H, frame_flags: u32) -> FRAME_TYPE {
        let use_svc = host.with_main_mut(|cpi, _, _, _, _, use_svc, _| {
            rt_params_apply_max_consec_drop(cpi);
            use_svc
        });
        if use_svc != 0 {
            host.op(RcOp::SvcUpdateRestore);
        }
        let need_mrd = host
            .with_main_mut(|cpi, _, _, _, rtc_ref, _, _| rt_params_need_min_ref_dist(cpi, rtc_ref));
        let min_ref_dist = need_mrd.then(|| match host.op(RcOp::SvcMinRefDist) {
            RcOut::I32(v) => v,
            _ => unreachable!(),
        });
        let (ft, need_svc_reset) = host.with_main_mut(|cpi, _, p_rc, gf, rtc_ref, us, lc| {
            rt_params_setup_frame_type(cpi, p_rc, gf, rtc_ref, us, lc, frame_flags, min_ref_dist)
        });
        if need_svc_reset {
            host.op(RcOp::SvcResetKeyLayer);
        }
        let action = host.with_main_mut(|cpi, _, _, _, _, _, _| rt_params_scene_action(cpi));
        match action {
            RtSceneAction::RunSceneDetect => {
                host.op(RcOp::RunSceneDetect);
            }
            RtSceneAction::FreeSadBlk => {
                host.op(RcOp::FreeSadBlk);
            }
            _ => {}
        }
        if let Some((sr, sc)) =
            host.with_main_mut(|cpi, seq, _, _, _, _, _| rt_params_spatial_var_dims(cpi, seq, ft))
        {
            host.op(RcOp::RunSpatialVar(sr, sc));
        }
        let RcOut::Flags([is_rp, is_rt_lag, is_intra_only, _], _, _) = host.op(RcOp::QueryFlags)
        else {
            unreachable!()
        };
        let reset_dims = host.with_main_mut(|cpi, _, p_rc, _, _, _, _| {
            rt_params_compute_reset_dims(cpi, p_rc, is_rp)
        });
        if let Some((rw, rh)) = reset_dims {
            let (tb, bq, awq, sc) = host.with_main_mut(|cpi, _, p_rc, _, _, us, lc| {
                let (w, h) = (cpi.common.width, cpi.common.height);
                resize_reset_rc_pre(cpi, p_rc, us, is_rt_lag, is_intra_only, lc, rw, rh, w, h)
            });
            let RcOut::I32(qi) = host.op(RcOp::RegulateQ(tb, bq, awq, rw, rh)) else {
                unreachable!()
            };
            host.with_main_mut(|cpi, _, p_rc, _, _, _, lc| {
                resize_reset_rc_post(cpi, p_rc, lc, qi, sc)
            });
        }
        let RcOut::Flags([is_rp2, is_rt_lag2, _, is_scaled], cr_pct, _) = host.op(RcOp::QueryFlags)
        else {
            unreachable!()
        };
        host.with_main_mut(|cpi, _, p_rc, gf, _, us, lc| {
            rt_params_finalize(
                cpi, p_rc, gf, us, is_rt_lag2, is_scaled, is_rp2, cr_pct, lc, ft,
            );
        });
        ft
    }

    pub(super) fn postencode_update_driver<H: RcOps>(host: &H, bytes_used: u64) {
        let projected = (bytes_used << 3) as i32;
        host.op(RcOp::PostencodePreUpdate(projected));
        let RcOut::Flags([_, _, is_sframe, is_scaled], _, _) = host.op(RcOp::QueryFlags) else {
            unreachable!()
        };
        host.with_main_mut(|cpi, seq, p_rc, gf, _, use_svc, lc| {
            rc_postencode_update_apply(
                &mut cpi.rc,
                p_rc,
                &cpi.oxcf,
                &cpi.common,
                &cpi.refresh_frame,
                &cpi.svc,
                gf,
                cpi.gf_frame_index,
                cpi.rec_sse,
                cpi.sf.hl_sf.accurate_bit_estimate,
                seq.bit_depth,
                use_svc,
                is_scaled,
                is_sframe,
                projected,
                lc,
            );
        });
    }

    pub(super) fn postencode_drop_cbr_driver<H: RcOps>(host: &H, size: &mut usize) -> i32 {
        let sz_bits = *size << 3;
        let drop_it = host.with_main_mut(|cpi, _, p_rc, _, _, _, _| {
            should_postencode_drop_cbr(
                cpi.rc.high_source_sad,
                p_rc.buffer_level,
                p_rc.optimal_buffer_level,
                cpi.rc.avg_frame_bandwidth,
                sz_bits,
                cpi.common.quant_params.base_qindex,
                cpi.rc.worst_quality,
            )
        });
        if !drop_it {
            return 0;
        }
        *size = 0;
        host.op(RcOp::RestoreAndDropUpdate);
        host.with_main_mut(|cpi, _, p_rc, _, _, _, lc| {
            let wq = cpi.rc.worst_quality;
            postencode_drop_cbr_reset(&mut cpi.rc, p_rc, &cpi.svc, lc, wq);
        });
        1
    }
}

/// Kept for parity with upstream `av1_initialize_enc`; `MINQ_LUTS` initializes
/// each bit-depth table lazily via `OnceLock` on first actual lookup so paths
/// that never consult a min-q LUT (such as still-image `AOM_Q` encodes) pay no
/// table-build cost.
pub extern "C-unwind" fn av1_rc_init_minq_luts() {}

pub extern "C-unwind" fn av1_convert_qindex_to_q(qindex: i32, bit_depth: aom_bit_depth_t) -> f64 {
    qindex_to_q_safe(qindex, bit_depth)
}

pub extern "C-unwind" fn av1_convert_q_to_qindex(q: f64, bit_depth: aom_bit_depth_t) -> i32 {
    core_impl::convert_q_to_qindex(q, bit_depth, qindex_to_q_safe)
}

pub extern "C-unwind" fn av1_rc_get_default_min_gf_interval(
    width: i32,
    height: i32,
    framerate: f64,
) -> i32 {
    core_impl::default_min_gf_interval(width, height, framerate)
}

pub extern "C-unwind" fn av1_find_qindex(
    desired_q: f64,
    bit_depth: aom_bit_depth_t,
    best_qindex: i32,
    worst_qindex: i32,
) -> i32 {
    core_impl::find_qindex(
        desired_q,
        bit_depth,
        best_qindex,
        worst_qindex,
        qindex_to_q_safe,
    )
}

mod raw_host {
    use ::core::cell::Cell;
    use ::core::marker::PhantomData;
    use ::core::mem::size_of;
    use ::core::ptr;
    use ::core::slice;

    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) enum RcAccess {
        ReadOnly,
        FpmtMut,
        MainMut,
    }

    struct BorrowGuard<'b>(&'b Cell<bool>);
    impl Drop for BorrowGuard<'_> {
        fn drop(&mut self) {
            self.0.set(false);
        }
    }

    /// Private pixel/FFI host for `ratectrl.rs`. Only constructed via
    /// `pub(super) unsafe fn new` inside `unsafe` public shims.
    pub(super) struct RawRcHost<'a> {
        cpi: *mut AV1_COMP,
        frame_input: *const EncodeFrameInput,
        access: RcAccess,
        borrowed: Cell<bool>,
        src_y: *const u8,
        src_st: i32,
        src_w_lim: i32,
        src_h_lim: i32,
        other_y: *const u8,
        other_st: i32,
        other_w_lim: i32,
        other_h_lim: i32,
        other_border: i32,
        max_r: i32,
        max_c: i32,
        vf: aom_variance_fn_t,
        sdf: aom_sad_fn_t,
        err: *mut aom_internal_error_info,
        _marker: PhantomData<&'a mut ()>,
    }

    impl<'a> RawRcHost<'a> {
        // SAFETY: caller guarantees any non-null `cpi` and `frame_input` are valid
        // for `'a`; `RcAccess::MainMut` holds only on exclusive main-thread calls,
        // `RcAccess::FpmtMut` holds only when `cpi` is mutable on the calling FPMT/main thread.
        pub(super) unsafe fn new(
            cpi: *mut AV1_COMP,
            frame_input: *const EncodeFrameInput,
            access: RcAccess,
        ) -> Self {
            Self {
                cpi,
                frame_input,
                access,
                borrowed: Cell::new(false),
                src_y: ptr::null(),
                src_st: 0,
                src_w_lim: 0,
                src_h_lim: 0,
                other_y: ptr::null(),
                other_st: 0,
                other_w_lim: 0,
                other_h_lim: 0,
                other_border: 0,
                max_r: 0,
                max_c: 0,
                vf: None,
                sdf: None,
                err: ptr::null_mut(),
                _marker: PhantomData,
            }
        }

        #[cfg(test)]
        pub(super) fn with_test_planes(
            src: &'a [u8],
            stride: i32,
            w: i32,
            h: i32,
            err: &'a mut aom_internal_error_info,
        ) -> Self {
            assert!(
                stride >= 0 && w >= 0 && h >= 0 && (h as usize) * (stride as usize) <= src.len()
            );
            Self::with_planes(
                ptr::null_mut(),
                src.as_ptr(),
                stride,
                w,
                h,
                src.as_ptr(),
                stride,
                w,
                h,
                0,
                1,
                1,
                None,
                None,
                err,
            )
        }

        #[allow(clippy::too_many_arguments)]
        fn with_planes(
            cpi: *mut AV1_COMP,
            src_y: *const u8,
            src_st: i32,
            src_w_lim: i32,
            src_h_lim: i32,
            other_y: *const u8,
            other_st: i32,
            other_w_lim: i32,
            other_h_lim: i32,
            other_border: i32,
            max_r: i32,
            max_c: i32,
            vf: aom_variance_fn_t,
            sdf: aom_sad_fn_t,
            err: *mut aom_internal_error_info,
        ) -> Self {
            Self {
                cpi,
                frame_input: ptr::null(),
                access: RcAccess::ReadOnly,
                borrowed: Cell::new(false),
                src_y,
                src_st,
                src_w_lim,
                src_h_lim,
                other_y,
                other_st,
                other_w_lim,
                other_h_lim,
                other_border,
                max_r,
                max_c,
                vf,
                sdf,
                err,
                _marker: PhantomData,
            }
        }
    }

    struct BpmRaw {
        bit_depth: aom_bit_depth_t,
        frame_type: FRAME_TYPE,
        is_sc: i32,
        acc_est: i32,
        rec_sse: u64,
        mbs: i32,
        rc_cfg: RateControlCfg,
        rt_sf: REAL_TIME_SPEED_FEATURES,
        rc: RATE_CONTROL,
        svc: SVC,
    }

    fn build_bpm(r: &BpmRaw) -> core_impl::BpmSnap {
        core_impl::BpmSnap {
            bit_depth: r.bit_depth,
            frame_type: r.frame_type,
            is_screen_content_type: r.is_sc,
            accurate_bit_estimate: r.acc_est,
            rc_mode: r.rc_cfg.mode,
            rec_sse: r.rec_sse,
            mbs: r.mbs,
            bit_est_ratio: r.rc.bit_est_ratio,
            rc_adjust_keyframe: r.rt_sf.rc_adjust_keyframe,
            max_intra_bitrate_pct: r.rc_cfg.max_intra_bitrate_pct,
            spatial_layer_id: r.svc.spatial_layer_id,
            perc_spatial_flat_blocks: r.rc.perc_spatial_flat_blocks,
            last_encoded_size_keyframe: r.rc.last_encoded_size_keyframe,
            last_target_size_keyframe: r.rc.last_target_size_keyframe,
            frames_since_scene_change: r.rc.frames_since_scene_change,
            frames_since_key: r.rc.frames_since_key,
            frame_spatial_variance: r.rc.frame_spatial_variance,
            best_quality: r.rc.best_quality,
            worst_quality: r.rc.worst_quality,
        }
    }

    struct FpmtRaw {
        bpm: BpmRaw,
        oxcf_mode: u8,
        dim: FrameDimensionCfg,
        aq_mode: AQ_MODE,
        tune_cfg: TuneCfg,
        resize_cfg: ResizeCfg,
        refresh: RefreshFrameInfo,
        cm: (
            i32,
            i32,
            u32,
            i32,
            u8,
            i32,
            aom_superres_mode,
            u32,
            i32,
            i32,
            BLOCK_SIZE,
            i32,
            bool,
            bool,
        ),
        use_svc: i32,
        gf: (
            FRAME_UPDATE_TYPE,
            i32,
            FRAME_UPDATE_TYPE,
            i32,
            i32,
            FRAME_TYPE,
        ),
        prc: (
            [f64; 4],
            i64,
            i64,
            i64,
            i64,
            i64,
            i32,
            i32,
            i32,
            i32,
            i32,
            i32,
            f32,
            i32,
            [i32; 4],
            [i32; 4],
            [i32; 7],
        ),
        bias_rf: bool,
        tp: (i32, i32, i32, i32),
        prev: Option<(i32, i32)>,
        tl0: Option<(i32, i32, i32, i32)>,
        cr: Option<(i32, i32, i32, i32, i32, f64)>,
        flags: [bool; 6],
    }

    fn build_fpmt(r: FpmtRaw) -> Box<core_impl::FpmtRcSnap> {
        let bpm = build_bpm(&r.bpm);
        Box::new(core_impl::FpmtRcSnap {
            bpm,
            cm_width: r.cm.0,
            cm_height: r.cm.1,
            frame_number: r.cm.2,
            base_qindex: r.cm.3,
            seg_enabled: r.cm.4,
            superres_scale_denom: r.cm.5,
            superres_mode: r.cm.6,
            large_scale: r.cm.7,
            mi_rows: r.cm.8,
            mi_cols: r.cm.9,
            sb_size: r.cm.10,
            mib_size: r.cm.11,
            unscaled_src_null: r.cm.12,
            scaled_last_non_null: r.cm.13,
            oxcf_mode: r.oxcf_mode,
            oxcf_width: r.dim.width,
            oxcf_height: r.dim.height,
            gf_cbr_boost_pct: r.bpm.rc_cfg.gf_cbr_boost_pct,
            cq_level: r.bpm.rc_cfg.cq_level,
            aq_mode: r.aq_mode,
            content: r.tune_cfg.content,
            resize_mode: r.resize_cfg.resize_mode,
            overshoot_detection_cbr: r.bpm.rt_sf.overshoot_detection_cbr,
            rc_faster_convergence_static: r.bpm.rt_sf.rc_faster_convergence_static,
            check_scene_detection: r.bpm.rt_sf.check_scene_detection,
            rc_compute_spatial_var_sc_kf: r.bpm.rt_sf.rc_compute_spatial_var_sc_kf,
            refresh_golden: r.refresh.golden_frame,
            refresh_bwd: r.refresh.bwd_ref_frame,
            refresh_alt: r.refresh.alt_ref_frame,
            rc: r.bpm.rc,
            svc_num_sl: r.bpm.svc.number_spatial_layers,
            svc_num_tl: r.bpm.svc.number_temporal_layers,
            svc_tl_id: r.bpm.svc.temporal_layer_id,
            svc_cur_superframe: r.bpm.svc.current_superframe,
            use_svc: r.use_svc,
            gf_update_type: r.gf.0,
            gf_layer_depth: r.gf.1,
            cur_update_type: r.gf.2,
            cur_fp_level: r.gf.3,
            cur_layer_depth: r.gf.4,
            cur_frame_type: r.gf.5,
            prc_rcf: r.prc.0,
            prc_buf_level: r.prc.1,
            prc_opt_buf: r.prc.2,
            prc_max_buf: r.prc.3,
            prc_tot_target: r.prc.4,
            prc_tot_actual: r.prc.5,
            prc_this_kf_forced: r.prc.6,
            prc_last_boosted: r.prc.7,
            prc_last_kf_q: r.prc.8,
            prc_kf_boost: r.prc.9,
            prc_gfu_boost: r.prc.10,
            prc_gfu_boost_avg: r.prc.11,
            prc_arf_boost_factor: r.prc.12,
            prc_arf_q: r.prc.13,
            prc_avg_q: r.prc.14,
            prc_last_q: r.prc.15,
            prc_active_best_q: r.prc.16,
            bias_recovery_frame: r.bias_rf,
            twopass_scalars: r.tp,
            prev_dims: r.prev,
            tl0_scalars: r.tl0,
            cr_scalars: r.cr,
            flags: r.flags,
        })
    }

    enum RawRcRes {
        Out(core_impl::RcOut),
        Bpm(BpmRaw),
        Fpmt(Box<FpmtRaw>),
    }

    impl core_impl::RcOps for RawRcHost<'_> {
        fn with_main_mut<R>(
            &self,
            f: impl FnOnce(
                &mut AV1_COMP,
                &SequenceHeader,
                &mut PRIMARY_RATE_CONTROL,
                &mut GF_GROUP,
                &mut RTC_REF,
                i32,
                &mut [LAYER_CONTEXT],
            ) -> R,
        ) -> R {
            assert!(
                self.access == RcAccess::MainMut && !self.cpi.is_null(),
                "with_main_mut requires exclusive main-thread cpi"
            );
            assert!(
                !self.borrowed.replace(true),
                "re-entrant RawRcHost::with_main_mut"
            );
            let _guard = BorrowGuard(&self.borrowed);
            // SAFETY: `RcAccess::MainMut` holds only on main-thread shims with valid `cpi`/`ppi`,
            // and `self.borrowed` prevents re-entrant mutable borrows or `op` calls.
            let (c, seq, p_rc, gf, rtc, us, lc) = unsafe {
                let (cpi, ppi) = (self.cpi, (*self.cpi).ppi);
                let seq_p = (*cpi).common.seq_params;
                assert!(
                    !ppi.is_null() && !seq_p.is_null(),
                    "with_main_mut null ppi or seq_params"
                );
                let (lc_p, n) = (
                    (*cpi).svc.layer_context,
                    ((*cpi).svc.number_spatial_layers * (*cpi).svc.number_temporal_layers).max(0)
                        as usize,
                );
                let lc = if ((*ppi).use_svc != 0 || n > 1) && !lc_p.is_null() && n > 0 {
                    slice::from_raw_parts_mut(lc_p, n)
                } else {
                    &mut []
                };
                let use_svc = (*ppi).use_svc;
                (
                    &mut *cpi,
                    &*seq_p,
                    &mut (*ppi).p_rc,
                    &mut (*ppi).gf_group,
                    &mut (*ppi).rtc_ref,
                    use_svc,
                    lc,
                )
            };
            f(c, seq, p_rc, gf, rtc, us, lc)
        }

        fn op(&self, op: core_impl::RcOp<'_>) -> core_impl::RcOut {
            assert!(
                !self.borrowed.get(),
                "re-entrant RawRcHost::op during with_main_mut"
            );
            let mut intpro_bufs = (
                ptr::null_mut::<i16>(),
                ptr::null_mut::<i16>(),
                ptr::null_mut::<i16>(),
                ptr::null_mut::<i16>(),
            );
            match &op {
                core_impl::RcOp::Vf64Pre(_, r, c) => {
                    assert!(
                        !self.other_y.is_null()
                            && self.vf.is_some()
                            && *r >= 0
                            && *c >= 0
                            && *r < self.max_r
                            && *c < self.max_c
                            && (i64::from(*r) + 1) * 64 <= i64::from(self.other_h_lim)
                            && (i64::from(*c) + 1) * 64 <= i64::from(self.other_w_lim),
                        "rc vf64_pre OOB"
                    );
                }
                core_impl::RcOp::Vf64Spatial(r, c) => {
                    assert!(
                        !self.src_y.is_null()
                            && self.vf.is_some()
                            && *r >= 0
                            && *c >= 0
                            && *r < self.max_r
                            && *c < self.max_c
                            && (i64::from(*r) + 1) * 64 <= i64::from(self.src_h_lim)
                            && (i64::from(*c) + 1) * 64 <= i64::from(self.src_w_lim),
                        "rc vf64_spatial OOB"
                    );
                }
                core_impl::RcOp::Sdf64(r, c) => {
                    assert!(
                        !self.src_y.is_null()
                            && !self.other_y.is_null()
                            && self.sdf.is_some()
                            && *r >= 0
                            && *c >= 0
                            && *r < self.max_r
                            && *c < self.max_c
                            && (i64::from(*r) + 1) * 64 <= i64::from(self.src_h_lim)
                            && (i64::from(*c) + 1) * 64 <= i64::from(self.src_w_lim)
                            && (i64::from(*r) + 1) * 64 <= i64::from(self.other_h_lim)
                            && (i64::from(*c) + 1) * 64 <= i64::from(self.other_w_lim),
                        "rc sdf64 OOB"
                    );
                }
                core_impl::RcOp::Avg4x4(r, c) => {
                    assert!(
                        !self.src_y.is_null()
                            && *r >= 0
                            && *c >= 0
                            && i64::from(*r) + 4 <= i64::from(self.src_h_lim)
                            && i64::from(*c) + 4 <= i64::from(self.src_w_lim),
                        "rc pel OOB"
                    );
                }
                core_impl::RcOp::IntProMatch {
                    pos_col,
                    pos_row,
                    s_w,
                    s_h,
                    bw,
                    bh,
                    ..
                } => {
                    let (pr, pc, sw, sh, bwi, bhi) = (
                        i64::from(*pos_row),
                        i64::from(*pos_col),
                        i64::from(*s_w),
                        i64::from(*s_h),
                        i64::from(*bw),
                        i64::from(*bh),
                    );
                    assert!(
                        sw >= 0
                            && sh >= 0
                            && bwi == 128
                            && bhi == 128
                            && !self.src_y.is_null()
                            && !self.other_y.is_null()
                            && !self.err.is_null()
                            && pr >= 0
                            && pc >= 0
                            && pr + bhi <= i64::from(self.src_h_lim)
                            && pc + bwi <= i64::from(self.src_w_lim)
                            && pr - sh >= -i64::from(self.other_border)
                            && pr + sh + bhi <= i64::from(self.other_h_lim)
                            && pc - sw >= -i64::from(self.other_border)
                            && pc + sw + bwi <= i64::from(self.other_w_lim),
                        "rc intpro OOB"
                    );
                    let rw = usize::try_from(sw * 2 + bwi).expect("rc intpro rw overflow");
                    let rh = usize::try_from(sh * 2 + bhi).expect("rc intpro rh overflow");
                    intpro_bufs = (
                        aom_malloc(rw * size_of::<i16>()).cast(),
                        aom_malloc(rh * size_of::<i16>()).cast(),
                        aom_malloc((*bw as usize) * size_of::<i16>()).cast(),
                        aom_malloc((*bh as usize) * size_of::<i16>()).cast(),
                    );
                }
                core_impl::RcOp::ApplyPickQ { .. } | core_impl::RcOp::ApplyRcfPlan(_) => {
                    assert!(
                        self.access != RcAccess::ReadOnly && !self.cpi.is_null(),
                        "mutating RcOp rejected on ReadOnly host"
                    );
                }
                core_impl::RcOp::FreeSadBlk
                | core_impl::RcOp::AllocSadBlk(_)
                | core_impl::RcOp::SvcUpdateRestore
                | core_impl::RcOp::SvcResetKeyLayer
                | core_impl::RcOp::RunSceneDetect
                | core_impl::RcOp::RunSpatialVar(_, _)
                | core_impl::RcOp::RestoreAndDropUpdate
                | core_impl::RcOp::RunSceneDetectBody { .. }
                | core_impl::RcOp::PostencodePreUpdate(_) => {
                    assert!(
                        self.access == RcAccess::MainMut && !self.cpi.is_null(),
                        "main-thread mutating RcOp requires MainMut host"
                    );
                }
                _ => assert!(!self.cpi.is_null(), "null cpi"),
            }
            // SAFETY: `RawRcHost` invariant + access/re-entrancy/bounds checks above guarantee valid
            // pointers. FPMT-reachable reads copy per-frame `cpi` sub-structs by value (no `&*cpi`)
            // and read shared `ppi` (`gf_group`, `p_rc`, `twopass`, `rtc_ref`) strictly via leaf fields.
            let res = unsafe {
                let cpi = self.cpi;
                let read_bpm = || -> BpmRaw {
                    let cm = &raw const (*cpi).common;
                    assert!(!(*cm).seq_params.is_null(), "null seq_params");
                    BpmRaw {
                        bit_depth: (*(*cm).seq_params).bit_depth,
                        frame_type: (*cm).current_frame.frame_type,
                        is_sc: (*cpi).is_screen_content_type,
                        acc_est: (*cpi).sf.hl_sf.accurate_bit_estimate,
                        rec_sse: (*cpi).rec_sse,
                        mbs: (*cm).mi_params.MBs,
                        rc_cfg: ptr::read(&raw const (*cpi).oxcf.rc_cfg),
                        rt_sf: ptr::read(&raw const (*cpi).sf.rt_sf),
                        rc: ptr::read(&raw const (*cpi).rc),
                        svc: ptr::read(&raw const (*cpi).svc),
                    }
                };
                match op {
                    core_impl::RcOp::ReadBpmSnap => RawRcRes::Bpm(read_bpm()),
                    core_impl::RcOp::ReadFpmtSnap(gf_index) => {
                        let (cm, ppi) = (&raw const (*cpi).common, (*cpi).ppi);
                        assert!(
                            !ppi.is_null() && !(*cm).seq_params.is_null(),
                            "ReadFpmtSnap null ppi or seq_params"
                        );
                        let (seq, cur_gi) = ((*cm).seq_params, (*cpi).gf_frame_index as usize);
                        let gi = if gf_index >= 0 {
                            gf_index as usize
                        } else {
                            cur_gi
                        };
                        assert!(
                            gi < MAX_STATIC_GF_GROUP_LENGTH as usize
                                && cur_gi < MAX_STATIC_GF_GROUP_LENGTH as usize,
                            "ReadFpmtSnap gf_index OOB"
                        );
                        let (gf, tp, p_rc) = (
                            &raw const (*ppi).gf_group,
                            &raw const (*ppi).twopass,
                            &raw const (*ppi).p_rc,
                        );
                        let (prev, lc0, cr) = (
                            (*cm).prev_frame,
                            (*cpi).svc.layer_context,
                            (*cpi).cyclic_refresh,
                        );
                        RawRcRes::Fpmt(Box::new(FpmtRaw {
                            bpm: read_bpm(),
                            oxcf_mode: (*cpi).oxcf.mode,
                            dim: ptr::read(&raw const (*cpi).oxcf.frm_dim_cfg),
                            aq_mode: (*cpi).oxcf.q_cfg.aq_mode,
                            tune_cfg: ptr::read(&raw const (*cpi).oxcf.tune_cfg),
                            resize_cfg: ptr::read(&raw const (*cpi).oxcf.resize_cfg),
                            refresh: ptr::read(&raw const (*cpi).refresh_frame),
                            cm: (
                                (*cm).width,
                                (*cm).height,
                                (*cm).current_frame.frame_number,
                                (*cm).quant_params.base_qindex,
                                (*cm).seg.enabled,
                                (*cm).superres_scale_denominator as i32,
                                (*cpi).superres_mode,
                                (*cm).tiles.large_scale,
                                (*cm).mi_params.mi_rows,
                                (*cm).mi_params.mi_cols,
                                (*seq).sb_size,
                                (*seq).mib_size,
                                (*cpi).unscaled_source.is_null(),
                                !(*cpi).scaled_ref_buf[(LAST_FRAME as i32 - 1) as usize].is_null(),
                            ),
                            use_svc: (*ppi).use_svc,
                            gf: (
                                (*gf).update_type[gi],
                                (*gf).layer_depth[gi],
                                (*gf).update_type[cur_gi],
                                (*gf).frame_parallel_level[cur_gi],
                                (*gf).layer_depth[cur_gi],
                                (*gf).frame_type[cur_gi],
                            ),
                            prc: (
                                (*p_rc).rate_correction_factors,
                                (*p_rc).buffer_level,
                                (*p_rc).optimal_buffer_level,
                                (*p_rc).maximum_buffer_size,
                                (*p_rc).total_target_bits,
                                (*p_rc).total_actual_bits,
                                (*p_rc).this_key_frame_forced,
                                (*p_rc).last_boosted_qindex,
                                (*p_rc).last_kf_qindex,
                                (*p_rc).kf_boost,
                                (*p_rc).gfu_boost,
                                (*p_rc).gfu_boost_average,
                                (*p_rc).arf_boost_factor,
                                (*p_rc).arf_q,
                                (*p_rc).avg_frame_qindex,
                                (*p_rc).last_q,
                                (*p_rc).active_best_quality,
                            ),
                            bias_rf: (*ppi).rtc_ref.bias_recovery_frame,
                            tp: (
                                (*tp).last_kfgroup_zeromotion_pct,
                                (*tp).kf_zeromotion_pct,
                                (*tp).extend_minq,
                                (*tp).extend_maxq,
                            ),
                            prev: (!prev.is_null()).then(|| ((*prev).width, (*prev).height)),
                            tl0: (!lc0.is_null()).then(|| {
                                (
                                    (*lc0).p_rc.avg_frame_qindex[KEY_FRAME as usize],
                                    (*lc0).p_rc.last_q[KEY_FRAME as usize],
                                    (*lc0).p_rc.last_q[INTER_FRAME as usize],
                                    (*lc0).rc.avg_frame_bandwidth,
                                )
                            }),
                            cr: (!cr.is_null()).then(|| {
                                (
                                    (*cr).apply_cyclic_refresh,
                                    (*cr).sb_index,
                                    (*cr).last_sb_index,
                                    (*cr).counter_encode_maxq_scene_change,
                                    (*cr).percent_refresh_adjustment,
                                    (*cr).rate_ratio_qdelta_adjustment,
                                )
                            }),
                            flags: [
                                frame_is_intra_only(cm) != 0,
                                has_no_stats_stage(cpi) != 0,
                                is_stat_consumption_stage(cpi) != 0,
                                is_stat_consumption_stage_twopass(cpi) != 0,
                                av1_superres_scaled(cm) != 0 || av1_resize_scaled(cm) != 0,
                                frame_is_kf_gf_arf(cpi) != 0,
                            ],
                        }))
                    }
                    core_impl::RcOp::Avg4x4(r, c) => {
                        let off = (i64::from(r) * i64::from(self.src_st) + i64::from(c)) as isize;
                        RawRcRes::Out(core_impl::RcOut::U8(aom_avg_4x4_c(
                            self.src_y.offset(off),
                            self.src_st,
                        ) as u8))
                    }
                    core_impl::RcOp::Vf64Pre(blk, r, c) => {
                        let mut sse = 0u32;
                        let off = (i64::from(r) * 64 * i64::from(self.other_st) + i64::from(c) * 64)
                            as isize;
                        (self.vf.expect("non-null"))(
                            blk.as_ptr(),
                            64,
                            self.other_y.offset(off),
                            self.other_st,
                            &raw mut sse,
                        );
                        RawRcRes::Out(core_impl::RcOut::U32(sse))
                    }
                    core_impl::RcOp::Vf64Spatial(r, c) => {
                        let mut sse = 0u32;
                        let off = (i64::from(r) * 64 * i64::from(self.src_st) + i64::from(c) * 64)
                            as isize;
                        RawRcRes::Out(core_impl::RcOut::U32((self.vf.expect("non-null"))(
                            self.src_y.offset(off),
                            self.src_st,
                            (&raw const AV1_VAR_OFFS).cast::<u8>(),
                            0,
                            &raw mut sse,
                        )))
                    }
                    core_impl::RcOp::Sdf64(r, c) => {
                        let s_off = (i64::from(r) * 64 * i64::from(self.src_st) + i64::from(c) * 64)
                            as isize;
                        let o_off = (i64::from(r) * 64 * i64::from(self.other_st)
                            + i64::from(c) * 64) as isize;
                        RawRcRes::Out(core_impl::RcOut::U64((self.sdf.expect("non-null"))(
                            self.src_y.offset(s_off),
                            self.src_st,
                            self.other_y.offset(o_off),
                            self.other_st,
                        ) as u64))
                    }
                    core_impl::RcOp::FreeSadBlk => {
                        aom_free((*cpi).src_sad_blk_64x64.cast());
                        (*cpi).src_sad_blk_64x64 = ptr::null_mut();
                        (*cpi).src_sad_blk_alloc_size = 0;
                        RawRcRes::Out(core_impl::RcOut::Unit)
                    }
                    core_impl::RcOp::AllocSadBlk(want) => {
                        assert!(
                            want >= 0 && !(*cpi).common.error.is_null(),
                            "AllocSadBlk negative want or null error"
                        );
                        aom_free((*cpi).src_sad_blk_64x64.cast());
                        (*cpi).src_sad_blk_64x64 = ptr::null_mut();
                        (*cpi).src_sad_blk_alloc_size = 0;
                        let err = (*cpi).common.error;
                        c_assert!(
                            (*err).setjmp != 0,
                            c"((cm)->error)->setjmp",
                            c"upstream/aom/av1/encoder/ratectrl.c",
                            3370,
                            c"av1_rc_scene_detection_onepass_rt"
                        );
                        let p = aom_calloc(want as usize, size_of::<u64>()) as *mut u64;
                        (*cpi).src_sad_blk_64x64 = p;
                        if p.is_null() {
                            if cfg!(debug_assertions) {
                                aom_internal_error(
                                    err,
                                    AOM_CODEC_MEM_ERROR,
                                    c"Failed to allocate cpi->src_sad_blk_64x64 at %s:%d".as_ptr(),
                                    c"upstream/aom/av1/encoder/ratectrl.c".as_ptr(),
                                    3370,
                                );
                            } else {
                                aom_internal_error(
                                    err,
                                    AOM_CODEC_MEM_ERROR,
                                    c"Failed to allocate cpi->src_sad_blk_64x64".as_ptr(),
                                );
                            }
                        }
                        (*cpi).src_sad_blk_alloc_size = want;
                        RawRcRes::Out(core_impl::RcOut::Unit)
                    }
                    core_impl::RcOp::IntProMatch {
                        pos_col,
                        pos_row,
                        s_w,
                        s_h,
                        bw,
                        bh,
                        row_norm,
                        col_norm,
                    } => {
                        let (hb, vb, sh, sv) = intpro_bufs;
                        if hb.is_null() || vb.is_null() || sh.is_null() || sv.is_null() {
                            aom_free(hb.cast());
                            aom_free(vb.cast());
                            aom_free(sh.cast());
                            aom_free(sv.cast());
                            aom_internal_error(
                                self.err,
                                AOM_CODEC_MEM_ERROR,
                                c"Failed to allocate hbuf, vbuf, src_hbuf, or src_vbuf".as_ptr(),
                            );
                        }
                        let (sb, lsb) = (
                            self.src_y.offset(
                                (i64::from(pos_row) * i64::from(self.src_st) + i64::from(pos_col))
                                    as isize,
                            ),
                            self.other_y.offset(
                                (i64::from(pos_row) * i64::from(self.other_st) + i64::from(pos_col))
                                    as isize,
                            ),
                        );
                        aom_int_pro_row_c(
                            hb,
                            lsb.offset(-(s_w as isize)),
                            self.other_st,
                            (s_w << 1) + bw,
                            bh,
                            row_norm,
                        );
                        aom_int_pro_col_c(
                            vb,
                            lsb.offset(-(i64::from(s_h) * i64::from(self.other_st)) as isize),
                            self.other_st,
                            bw,
                            (s_h << 1) + bh,
                            col_norm,
                        );
                        aom_int_pro_row_c(sh, sb, self.src_st, bw, bh, row_norm);
                        aom_int_pro_col_c(sv, sb, self.src_st, bw, bh, col_norm);
                        let (mut sc, mut sr) = (0i32, 0i32);
                        let mv_c = av1_vector_match(
                            hb,
                            sh,
                            mi_size_wide_log2[BLOCK_128X128 as usize] as i32,
                            s_w,
                            s_w,
                            1,
                            &raw mut sc,
                        );
                        let mv_r = av1_vector_match(
                            vb,
                            sv,
                            mi_size_high_log2[BLOCK_128X128 as usize] as i32,
                            s_h,
                            s_h,
                            1,
                            &raw mut sr,
                        );
                        aom_free(hb.cast());
                        aom_free(vb.cast());
                        aom_free(sh.cast());
                        aom_free(sv.cast());
                        RawRcRes::Out(core_impl::RcOut::IntPro(mv_c, mv_r, sc, sr))
                    }
                    core_impl::RcOp::CrEstimateBits(cf) => {
                        assert!(
                            !(*cpi).cyclic_refresh.is_null() && !(*cpi).common.seq_params.is_null(),
                            "CrEstimateBits null cyclic_refresh or seq_params"
                        );
                        RawRcRes::Out(core_impl::RcOut::I32(
                            av1_cyclic_refresh_estimate_bits_at_q(cpi, cf),
                        ))
                    }
                    core_impl::RcOp::CrBitsPerMb(qi, cf) => {
                        assert!(
                            !(*cpi).cyclic_refresh.is_null() && !(*cpi).common.seq_params.is_null(),
                            "CrBitsPerMb null cyclic_refresh or seq_params"
                        );
                        RawRcRes::Out(core_impl::RcOut::I32(av1_cyclic_refresh_rc_bits_per_mb(
                            cpi, qi, cf,
                        )))
                    }
                    core_impl::RcOp::SvcMinRefDist => {
                        RawRcRes::Out(core_impl::RcOut::I32(av1_svc_get_min_ref_dist(cpi)))
                    }
                    core_impl::RcOp::ApplyRcfPlan(plan) => {
                        match plan {
                            core_impl::RcfWritePlan::None => {}
                            core_impl::RcfWritePlan::ResetMaxq(q) => {
                                (*cpi).rc.q_2_frame = q;
                                (*cpi).rc.q_1_frame = q;
                                (*cpi).rc.rc_2_frame = 0;
                                (*cpi).rc.rc_1_frame = 0;
                            }
                            core_impl::RcfWritePlan::Update {
                                base_qindex,
                                rc_1_frame,
                                cr_adjust,
                                slot,
                                factor,
                            } => {
                                (*cpi).rc.q_2_frame = (*cpi).rc.q_1_frame;
                                (*cpi).rc.q_1_frame = base_qindex;
                                (*cpi).rc.rc_2_frame = (*cpi).rc.rc_1_frame;
                                (*cpi).rc.rc_1_frame = rc_1_frame;
                                if let Some((pa, ra)) = cr_adjust {
                                    let cr = (*cpi).cyclic_refresh;
                                    if !cr.is_null() {
                                        (*cr).percent_refresh_adjustment = pa;
                                        (*cr).rate_ratio_qdelta_adjustment = ra;
                                    }
                                }
                                match slot {
                                    core_impl::RcfTargetSlot::Primary(i) => {
                                        assert!(
                                            !(*cpi).ppi.is_null() && i < 4,
                                            "ApplyRcfPlan Primary null ppi or OOB"
                                        );
                                        (*(*cpi).ppi).p_rc.rate_correction_factors[i] = factor
                                    }
                                    core_impl::RcfTargetSlot::FrameLevel(i) => {
                                        assert!(i < 4, "ApplyRcfPlan FrameLevel OOB");
                                        (*cpi).rc.frame_level_rate_correction_factors[i] = factor
                                    }
                                }
                            }
                        }
                        RawRcRes::Out(core_impl::RcOut::Unit)
                    }
                    core_impl::RcOp::RunCbrRecSseIfMatch(sb_r, sb_c) => {
                        let (usrc, yv) = (
                            (*cpi).unscaled_source,
                            get_ref_frame_yv12_buf(
                                &raw const (*cpi).common,
                                LAST_FRAME as MV_REFERENCE_FRAME,
                            ),
                        );
                        assert!(
                            sb_r >= 0
                                && sb_c >= 0
                                && !(*cpi).ppi.is_null()
                                && !usrc.is_null()
                                && !yv.is_null(),
                            "RunCbrRecSseIfMatch invalid dims or null plane"
                        );
                        let v = if (*usrc).c2rust_unnamed.widths == (*yv).c2rust_unnamed.widths
                            && (*usrc).c2rust_unnamed_0.heights == (*yv).c2rust_unnamed_0.heights
                        {
                            let (sw, sh) = (
                                (*usrc).c2rust_unnamed.c2rust_unnamed.y_width + (*usrc).border,
                                (*usrc).c2rust_unnamed_0.c2rust_unnamed.y_height + (*usrc).border,
                            );
                            let (ow, oh) = (
                                (*yv).c2rust_unnamed.widths[0] + (*yv).border,
                                (*yv).c2rust_unnamed_0.heights[0] + (*yv).border,
                            );
                            assert!(
                                sb_r * 64 <= sh
                                    && sb_c * 64 <= sw
                                    && sb_r * 64 <= oh
                                    && sb_c * 64 <= ow,
                                "RunCbrRecSseIfMatch sb dims OOB"
                            );
                            let h = Self::with_planes(
                                cpi,
                                (*usrc).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                                (*usrc).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                                sw,
                                sh,
                                (*yv).c2rust_unnamed_4.buffers[0],
                                (*yv).c2rust_unnamed_3.strides[0],
                                ow,
                                oh,
                                (*yv).border,
                                sb_r,
                                sb_c,
                                (*(*cpi).ppi).fn_ptr[BLOCK_64X64 as usize].vf,
                                None,
                                ptr::null_mut(),
                            );
                            Some(core_impl::run_cbr_rec_sse(&h, sb_r, sb_c).unwrap_or(0))
                        } else {
                            None
                        };
                        RawRcRes::Out(core_impl::RcOut::OptU64(v))
                    }
                    core_impl::RcOp::RegulateQ(t, b, wq, w, h) => RawRcRes::Out(
                        core_impl::RcOut::I32(av1_rc_regulate_q(cpi, t, b, wq, w, h)),
                    ),
                    core_impl::RcOp::ApplyPickQ {
                        set_max,
                        rec_sse,
                        awq,
                        arf_q,
                    } => {
                        if set_max {
                            (*cpi).rec_sse = u64::MAX;
                        }
                        if let Some(v) = rec_sse {
                            (*cpi).rec_sse = v;
                        }
                        if let Some(v) = awq {
                            (*cpi).rc.active_worst_quality = v;
                        }
                        if let Some(v) = arf_q {
                            assert!(!(*cpi).ppi.is_null(), "ApplyPickQ null ppi");
                            (*(*cpi).ppi).p_rc.arf_q = v;
                        }
                        RawRcRes::Out(core_impl::RcOut::Unit)
                    }
                    core_impl::RcOp::SvcUpdateRestore => {
                        assert!(
                            !(*cpi).svc.layer_context.is_null(),
                            "SvcUpdateRestore null layer_context"
                        );
                        av1_update_temporal_layer_framerate(cpi);
                        av1_restore_layer_context(cpi);
                        RawRcRes::Out(core_impl::RcOut::Unit)
                    }
                    core_impl::RcOp::SvcResetKeyLayer => {
                        assert!(
                            !(*cpi).svc.layer_context.is_null(),
                            "SvcResetKeyLayer null layer_context"
                        );
                        let total = usize::try_from((*cpi).svc.number_spatial_layers)
                            .ok()
                            .and_then(|s| {
                                usize::try_from((*cpi).svc.number_temporal_layers)
                                    .ok()?
                                    .checked_mul(s)
                            })
                            .unwrap_or(0);
                        let l = usize::try_from(
                            (*cpi).svc.spatial_layer_id * (*cpi).svc.number_temporal_layers
                                + (*cpi).svc.temporal_layer_id,
                        )
                        .expect("SvcResetKeyLayer negative layer");
                        assert!(l < total, "SvcResetKeyLayer layer OOB");
                        av1_svc_reset_temporal_layers(cpi, 1);
                        (*(*cpi).svc.layer_context.add(l)).is_key_frame = 1;
                        RawRcRes::Out(core_impl::RcOut::Unit)
                    }
                    core_impl::RcOp::RunSceneDetect => {
                        assert!(
                            !self.frame_input.is_null(),
                            "RunSceneDetect null frame_input"
                        );
                        av1_rc_scene_detection_onepass_rt(cpi, self.frame_input);
                        RawRcRes::Out(core_impl::RcOut::Unit)
                    }
                    core_impl::RcOp::RunSpatialVar(sb_r, sb_c) => {
                        assert!(
                            sb_r >= 0
                                && sb_c >= 0
                                && !(*cpi).ppi.is_null()
                                && !self.frame_input.is_null()
                                && !(*self.frame_input).source.is_null(),
                            "RunSpatialVar null frame_input or negative dims"
                        );
                        let src = (*self.frame_input).source;
                        let (sw, sh) = (
                            (*src).c2rust_unnamed.c2rust_unnamed.y_width + (*src).border,
                            (*src).c2rust_unnamed_0.c2rust_unnamed.y_height + (*src).border,
                        );
                        assert!(
                            sb_r * 64 <= sh && sb_c * 64 <= sw,
                            "RunSpatialVar sb dims OOB"
                        );
                        let h = Self::with_planes(
                            ptr::null_mut(),
                            (*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                            (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                            sw,
                            sh,
                            ptr::null(),
                            0,
                            0,
                            0,
                            0,
                            sb_r,
                            sb_c,
                            (*(*cpi).ppi).fn_ptr[BLOCK_64X64 as usize].vf,
                            None,
                            ptr::null_mut(),
                        );
                        core_impl::rt_params_compute_spatial_var(
                            &mut (*cpi).rc,
                            sb_r,
                            sb_c,
                            |r, c| match core_impl::RcOps::op(
                                &h,
                                core_impl::RcOp::Vf64Spatial(r, c),
                            ) {
                                core_impl::RcOut::U32(v) => v,
                                _ => unreachable!(),
                            },
                        );
                        RawRcRes::Out(core_impl::RcOut::Unit)
                    }
                    core_impl::RcOp::QueryFlags => {
                        let cm = &raw const (*cpi).common;
                        let cr_pct = if (*cpi).oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
                        {
                            assert!(
                                !(*cpi).cyclic_refresh.is_null(),
                                "QueryFlags null cyclic_refresh"
                            );
                            (*(*cpi).cyclic_refresh).percent_refresh
                        } else {
                            10
                        };
                        let sc = if (*cpi).oxcf.rc_cfg.mode as u32 == AOM_VBR as u32
                            || (*cpi).oxcf.rc_cfg.mode as u32 == AOM_CQ as u32
                        {
                            assert!(
                                !(*cpi).ppi.is_null()
                                    && !(*(*cpi).ppi).twopass.stats_buf_ctx.is_null(),
                                "QueryFlags null ppi or stats_buf_ctx"
                            );
                            let ts = (*(*(*cpi).ppi).twopass.stats_buf_ctx).total_stats;
                            if ts.is_null() {
                                0.0
                            } else {
                                (*ts).count
                            }
                        } else {
                            0.0
                        };
                        RawRcRes::Out(core_impl::RcOut::Flags(
                            [
                                is_frame_resize_pending(cpi) != 0,
                                is_one_pass_rt_lag_params(cpi) != 0,
                                frame_is_intra_only(cm) != 0 || frame_is_sframe(cm) != 0,
                                av1_superres_scaled(cm) != 0 || av1_resize_scaled(cm) != 0,
                            ],
                            cr_pct,
                            sc,
                        ))
                    }
                    core_impl::RcOp::RestoreAndDropUpdate => {
                        (*cpi).is_dropped_frame = true;
                        restore_all_coding_context(cpi);
                        av1_rc_postencode_update_drop_frame(cpi);
                        RawRcRes::Out(core_impl::RcOut::Unit)
                    }
                    core_impl::RcOp::IsLowResRef(f) => RawRcRes::Out(core_impl::RcOut::Bool(
                        av1_check_ref_is_low_spatial_res_super_frame(cpi, f),
                    )),
                    core_impl::RcOp::SceneDetectInputInfo => {
                        assert!(
                            !self.frame_input.is_null(),
                            "SceneDetectInputInfo null frame_input"
                        );
                        let (usrc, ulast) =
                            ((*self.frame_input).source, (*self.frame_input).last_source);
                        let (sw, sh, dm) = if !usrc.is_null() && !ulast.is_null() {
                            let (w, h) = (
                                (*usrc).c2rust_unnamed.c2rust_unnamed.y_width,
                                (*usrc).c2rust_unnamed_0.c2rust_unnamed.y_height,
                            );
                            (
                                w,
                                h,
                                w == (*ulast).c2rust_unnamed.c2rust_unnamed.y_width
                                    && h == (*ulast).c2rust_unnamed_0.c2rust_unnamed.y_height,
                            )
                        } else {
                            (0, 0, false)
                        };
                        RawRcRes::Out(core_impl::RcOut::SceneInput {
                            usrc_null: usrc.is_null(),
                            ulast_null: ulast.is_null(),
                            dims_match: dm,
                            src_w: sw,
                            src_h: sh,
                            is_rt_lag: is_one_pass_rt_lag_params(cpi) != 0,
                        })
                    }
                    core_impl::RcOp::RunSceneDetectBody {
                        src_w,
                        src_h,
                        is_rt_lag,
                        setup,
                    } => {
                        assert!(
                            !self.frame_input.is_null()
                                && !(*cpi).ppi.is_null()
                                && !(*cpi).common.seq_params.is_null(),
                            "RunSceneDetectBody null frame_input/ppi/seq_params"
                        );
                        let (usrc, ulast) =
                            ((*self.frame_input).source, (*self.frame_input).last_source);
                        assert!(
                            !usrc.is_null() && !ulast.is_null(),
                            "RunSceneDetectBody null source or last_source"
                        );
                        let am = ((*cpi).active_map.enabled != 0
                            && (*cpi).rc.percent_blocks_inactive > 0)
                            .then(|| {
                                assert!(
                                    !(*cpi).active_map.map.is_null(),
                                    "RunSceneDetectBody null active_map"
                                );
                                let mi_cnt = usize::try_from((*cpi).common.mi_params.mi_rows)
                                    .ok()
                                    .and_then(|r| {
                                        usize::try_from((*cpi).common.mi_params.mi_cols)
                                            .ok()?
                                            .checked_mul(r)
                                    })
                                    .expect("RunSceneDetectBody mi dims overflow");
                                slice::from_raw_parts((*cpi).active_map.map, mi_cnt)
                            });
                        let sad_blk = (!(*cpi).src_sad_blk_64x64.is_null()).then(|| {
                            let sad_cnt = usize::try_from(setup.sb_rows)
                                .ok()
                                .and_then(|r| usize::try_from(setup.sb_cols).ok()?.checked_mul(r))
                                .expect("RunSceneDetectBody sad_blk dims overflow");
                            let alloc_cnt = usize::try_from((*cpi).src_sad_blk_alloc_size)
                                .expect("RunSceneDetectBody negative sad_blk alloc_size");
                            assert!(
                                sad_cnt <= alloc_cnt,
                                "RunSceneDetectBody sad_blk exceeds src_sad_blk_alloc_size"
                            );
                            slice::from_raw_parts_mut((*cpi).src_sad_blk_64x64, sad_cnt)
                        });
                        let (lc_p, n) = (
                            (*cpi).svc.layer_context,
                            ((*cpi).svc.number_spatial_layers * (*cpi).svc.number_temporal_layers)
                                .max(0) as usize,
                        );
                        let lc = if ((*cpi).svc.number_spatial_layers > 1
                            || (*cpi).svc.number_temporal_layers > 1)
                            && !lc_p.is_null()
                            && n > 0
                        {
                            slice::from_raw_parts_mut(lc_p, n)
                        } else {
                            &mut []
                        };
                        let h = Self::with_planes(
                            ptr::null_mut(),
                            (*usrc).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                            (*usrc).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                            (*usrc).c2rust_unnamed.c2rust_unnamed.y_width + (*usrc).border,
                            (*usrc).c2rust_unnamed_0.c2rust_unnamed.y_height + (*usrc).border,
                            (*ulast).c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                            (*ulast).c2rust_unnamed_3.c2rust_unnamed.y_stride,
                            (*ulast).c2rust_unnamed.c2rust_unnamed.y_width + (*ulast).border,
                            (*ulast).c2rust_unnamed_0.c2rust_unnamed.y_height + (*ulast).border,
                            (*ulast).border,
                            setup.sb_rows,
                            setup.sb_cols,
                            None,
                            (*(*cpi).ppi).fn_ptr[BLOCK_64X64 as usize].sdf,
                            (*cpi).common.error,
                        );
                        core_impl::run_scene_detect_with_host(
                            &h,
                            &mut *cpi,
                            &*(*cpi).common.seq_params,
                            &setup,
                            src_w,
                            src_h,
                            is_rt_lag,
                            am,
                            sad_blk,
                            lc,
                        );
                        RawRcRes::Out(core_impl::RcOut::Unit)
                    }
                    core_impl::RcOp::PostencodePreUpdate(projected) => {
                        (*cpi).rc.projected_frame_size = projected;
                        av1_rc_update_rate_correction_factors(
                            cpi,
                            0,
                            (*cpi).common.width,
                            (*cpi).common.height,
                        );
                        RawRcRes::Out(core_impl::RcOut::Unit)
                    }
                }
            };
            match res {
                RawRcRes::Out(o) => o,
                RawRcRes::Bpm(r) => core_impl::RcOut::Bpm(build_bpm(&r)),
                RawRcRes::Fpmt(r) => core_impl::RcOut::Fpmt(build_fpmt(*r)),
            }
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `common.seq_params`.
pub unsafe extern "C-unwind" fn av1_rc_bits_per_mb(
    cpi: *const AV1_COMP,
    frame_type: FRAME_TYPE,
    qindex: i32,
    correction_factor: f64,
    accurate_estimate: i32,
) -> i32 {
    let h = raw_host::RawRcHost::new(cpi.cast_mut(), ptr::null(), raw_host::RcAccess::ReadOnly);
    let core_impl::RcOut::Bpm(s) = core_impl::RcOps::op(&h, core_impl::RcOp::ReadBpmSnap) else {
        unreachable!()
    };
    core_impl::rc_bits_per_mb_from_snap(
        &s,
        frame_type,
        qindex,
        correction_factor,
        accurate_estimate,
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`.
pub unsafe extern "C-unwind" fn av1_estimate_bits_at_q(
    cpi: *const AV1_COMP,
    q: i32,
    correction_factor: f64,
) -> i32 {
    let h = raw_host::RawRcHost::new(cpi.cast_mut(), ptr::null(), raw_host::RcAccess::ReadOnly);
    let core_impl::RcOut::Bpm(s) = core_impl::RcOps::op(&h, core_impl::RcOp::ReadBpmSnap) else {
        unreachable!()
    };
    core_impl::estimate_bits_at_q_from_snap(&s, q, correction_factor)
}

// SAFETY: caller guarantees `oxcf` and `p_rc` point to valid structures.
pub unsafe extern "C-unwind" fn av1_primary_rc_init(
    oxcf: *const AV1EncoderConfig,
    p_rc: *mut PRIMARY_RATE_CONTROL,
) {
    core_impl::primary_rc_init(&*oxcf, &mut *p_rc);
}

// SAFETY: caller guarantees `oxcf` and `rc` point to valid structures.
pub unsafe extern "C-unwind" fn av1_rc_init(oxcf: *const AV1EncoderConfig, rc: *mut RATE_CONTROL) {
    core_impl::rc_init(&*oxcf, &mut *rc);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// (when `use_svc != 0`) allocated `svc.layer_context`.
pub unsafe extern "C-unwind" fn av1_rc_drop_frame(cpi: *mut AV1_COMP) -> i32 {
    let h = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::MainMut);
    core_impl::RcOps::with_main_mut(&h, |c, _, p_rc, _, _, us, lc| {
        core_impl::rc_drop_frame_core(&mut c.rc, &c.oxcf, &c.common, &c.svc, p_rc, us, lc)
    })
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// (when cyclic refresh is active) non-null `cpi->cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_rc_update_rate_correction_factors(
    cpi: *mut AV1_COMP,
    is_encode_stage: i32,
    width: i32,
    height: i32,
) {
    let h = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::FpmtMut);
    core_impl::update_rcf_driver(&h, is_encode_stage, width, height);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// `common.seq_params`, and (when cyclic refresh / SVC is active) valid pointers.
pub unsafe extern "C-unwind" fn av1_rc_regulate_q(
    cpi: *const AV1_COMP,
    target_bits_per_frame: i32,
    active_best_quality: i32,
    active_worst_quality: i32,
    width: i32,
    height: i32,
) -> i32 {
    let h = raw_host::RawRcHost::new(cpi.cast_mut(), ptr::null(), raw_host::RcAccess::ReadOnly);
    core_impl::regulate_q_driver(
        &h,
        target_bits_per_frame,
        active_best_quality,
        active_worst_quality,
        width,
        height,
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// `common.seq_params`, and `bottom_index`/`top_index` point to valid writable `i32`s.
pub unsafe extern "C-unwind" fn av1_rc_pick_q_and_bounds(
    cpi: *mut AV1_COMP,
    width: i32,
    height: i32,
    gf_index: i32,
    bottom_index: *mut i32,
    top_index: *mut i32,
) -> i32 {
    let h = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::FpmtMut);
    let res = core_impl::pick_q_driver(&h, width, height, gf_index);
    top_index.write(res.top);
    bottom_index.write(res.bottom);
    res.q
}

// SAFETY: caller guarantees `cpi`, `frame_under_shoot_limit`, and `frame_over_shoot_limit`
// point to valid targets.
pub unsafe extern "C-unwind" fn av1_rc_compute_frame_size_bounds(
    cpi: *const AV1_COMP,
    frame_target: i32,
    frame_under_shoot_limit: *mut i32,
    frame_over_shoot_limit: *mut i32,
) {
    let (under, over) = core_impl::compute_frame_size_bounds(
        (*cpi).oxcf.rc_cfg.mode,
        (*cpi).sf.hl_sf.recode_tolerance,
        frame_target,
        (*cpi).rc.max_frame_bandwidth,
    );
    frame_under_shoot_limit.write(under);
    frame_over_shoot_limit.write(over);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` and `width * height > 0`.
pub unsafe extern "C-unwind" fn av1_rc_set_frame_target(
    cpi: *mut AV1_COMP,
    target: i32,
    width: i32,
    height: i32,
) {
    let cm = &raw const (*cpi).common;
    let is_scaled = av1_superres_scaled(cm) != 0 || av1_resize_scaled(cm) != 0;
    let (t, sb) = core_impl::compute_frame_target(
        target,
        is_scaled,
        (*cpi).oxcf.rc_cfg.mode,
        (*cpi).oxcf.frm_dim_cfg.width,
        (*cpi).oxcf.frm_dim_cfg.height,
        width,
        height,
    );
    (*cpi).rc.this_frame_target = t;
    (*cpi).rc.sb64_target_rate = sb;
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// (when `use_svc != 0`) allocated `svc.layer_context`.
pub unsafe extern "C-unwind" fn av1_rc_postencode_update(cpi: *mut AV1_COMP, bytes_used: u64) {
    let h = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::MainMut);
    core_impl::postencode_update_driver(&h, bytes_used);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// (when `use_svc != 0`) allocated `svc.layer_context`.
pub unsafe extern "C-unwind" fn av1_rc_postencode_update_drop_frame(cpi: *mut AV1_COMP) {
    let h = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::MainMut);
    core_impl::RcOps::with_main_mut(&h, |c, _, p_rc, _, _, us, lc| {
        core_impl::rc_postencode_update_drop_frame_core(
            &mut c.rc, &mut c.svc, &c.oxcf, &c.common, p_rc, us, lc,
        )
    });
}

// SAFETY: caller guarantees `rc` points to a valid `RATE_CONTROL`.
pub unsafe extern "C-unwind" fn av1_compute_qdelta(
    rc: *const RATE_CONTROL,
    qstart: f64,
    qtarget: f64,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    core_impl::compute_qdelta(
        (*rc).best_quality,
        (*rc).worst_quality,
        qstart,
        qtarget,
        bit_depth,
        &qindex_to_q_safe,
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`.
pub unsafe extern "C-unwind" fn av1_compute_qdelta_by_rate(
    cpi: *const AV1_COMP,
    frame_type: FRAME_TYPE,
    qindex: i32,
    rate_target_ratio: f64,
) -> i32 {
    let h = raw_host::RawRcHost::new(cpi.cast_mut(), ptr::null(), raw_host::RcAccess::ReadOnly);
    let core_impl::RcOut::Bpm(s) = core_impl::RcOps::op(&h, core_impl::RcOp::ReadBpmSnap) else {
        unreachable!()
    };
    core_impl::compute_qdelta_by_rate_from_snap(&s, frame_type, qindex, rate_target_ratio)
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_rc_update_framerate(
    cpi: *mut AV1_COMP,
    width: i32,
    height: i32,
) {
    core_impl::rc_update_framerate_core(
        &mut (*cpi).rc,
        &(*cpi).oxcf,
        (*cpi).framerate,
        (*(*cpi).ppi).lap_enabled != 0,
        width,
        height,
    );
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_set_target_rate(cpi: *mut AV1_COMP, width: i32, height: i32) {
    let h = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::MainMut);
    let core_impl::RcOut::Flags([_, _, _, is_scaled], _, sc) =
        core_impl::RcOps::op(&h, core_impl::RcOp::QueryFlags)
    else {
        unreachable!()
    };
    let is_kf_gf_arf = frame_is_kf_gf_arf(cpi) != 0;
    core_impl::RcOps::with_main_mut(&h, |c, _, p_rc, _, _, _, _| {
        core_impl::rc_set_target_rate_core(c, p_rc, sc, is_kf_gf_arf, is_scaled, width, height)
    });
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_calc_pframe_target_size_one_pass_vbr(
    cpi: *const AV1_COMP,
    frame_update_type: FRAME_UPDATE_TYPE,
) -> i32 {
    core_impl::calc_pframe_target_one_pass_vbr(
        is_one_pass_rt_lag_params(cpi) != 0,
        frame_update_type,
        (*cpi).rc.avg_frame_bandwidth,
        (*(*cpi).ppi).p_rc.baseline_gf_interval,
        (*cpi).rc.min_frame_bandwidth,
        (*cpi).rc.max_frame_bandwidth,
        (*cpi).oxcf.rc_cfg.max_inter_bitrate_pct,
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`.
pub unsafe extern "C-unwind" fn av1_calc_iframe_target_size_one_pass_vbr(
    cpi: *const AV1_COMP,
) -> i32 {
    core_impl::clamp_iframe_target_size(
        (*cpi).rc.avg_frame_bandwidth as i64 * 25i64,
        (*cpi).rc.avg_frame_bandwidth,
        (*cpi).rc.max_frame_bandwidth,
        (*cpi).oxcf.rc_cfg.max_intra_bitrate_pct,
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// (when `use_svc != 0`) allocated `svc.layer_context`.
pub unsafe extern "C-unwind" fn av1_calc_pframe_target_size_one_pass_cbr(
    cpi: *const AV1_COMP,
    frame_update_type: FRAME_UPDATE_TYPE,
) -> i32 {
    let ppi = (*cpi).ppi;
    let svc_avg = if (*ppi).use_svc != 0 {
        let l = ((*cpi).svc.spatial_layer_id * (*cpi).svc.number_temporal_layers
            + (*cpi).svc.temporal_layer_id) as usize;
        Some((*(*cpi).svc.layer_context.add(l)).avg_frame_size)
    } else {
        None
    };
    core_impl::calc_pframe_target_one_pass_cbr(
        is_one_pass_rt_lag_params(cpi) != 0,
        (*cpi).refresh_frame.alt_ref_frame,
        (*cpi).refresh_frame.golden_frame,
        (*ppi).p_rc.optimal_buffer_level,
        (*ppi).p_rc.buffer_level,
        (*cpi).rc.avg_frame_bandwidth,
        (*ppi).p_rc.baseline_gf_interval,
        (*cpi).oxcf.rc_cfg.gf_cbr_boost_pct,
        frame_update_type,
        svc_avg,
        (*cpi).oxcf.rc_cfg.under_shoot_pct,
        (*cpi).oxcf.rc_cfg.over_shoot_pct,
        (*cpi).oxcf.rc_cfg.max_inter_bitrate_pct,
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_calc_iframe_target_size_one_pass_cbr(
    cpi: *const AV1_COMP,
) -> i32 {
    core_impl::calc_iframe_target_one_pass_cbr(
        (*cpi).common.current_frame.frame_number,
        (*(*cpi).ppi).p_rc.starting_buffer_level,
        (*cpi).svc.number_temporal_layers,
        (*cpi).framerate,
        (*cpi).rc.frames_since_key,
        (*cpi).rc.avg_frame_bandwidth,
        (*cpi).rc.max_frame_bandwidth,
        (*cpi).oxcf.rc_cfg.max_intra_bitrate_pct,
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_adjust_gf_refresh_qp_one_pass_rt(cpi: *mut AV1_COMP) {
    let h = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::MainMut);
    let core_impl::RcOut::Flags([is_rp, ..], cr_pct, _) =
        core_impl::RcOps::op(&h, core_impl::RcOp::QueryFlags)
    else {
        unreachable!()
    };
    core_impl::RcOps::with_main_mut(&h, |c, _, p_rc, gf, rtc, us, lc| {
        core_impl::adjust_gf_refresh_qp_one_pass_rt_core(c, p_rc, gf, rtc, us, cr_pct, is_rp, lc)
    });
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_set_rtc_reference_structure_one_layer(
    cpi: *mut AV1_COMP,
    gf_update: i32,
) {
    core_impl::set_rtc_reference_structure_one_layer_core(
        &mut *cpi,
        &mut (*(*cpi).ppi).rtc_ref,
        gf_update,
    );
}

// SAFETY: caller guarantees `cpi` and `frame_input` point to valid structures, `ppi` is
// valid, `common.error` has an active jump buffer, and source/last_source Y planes cover
// the frame dimensions.
pub unsafe extern "C-unwind" fn av1_rc_scene_detection_onepass_rt(
    cpi: *mut AV1_COMP,
    frame_input: *const EncodeFrameInput,
) {
    let h = raw_host::RawRcHost::new(cpi, frame_input, raw_host::RcAccess::MainMut);
    core_impl::scene_detect_driver(&h);
}

// SAFETY: caller guarantees `cpi`, `frame_type`, and `frame_input` point to valid structures,
// `ppi` is valid, and (when `use_svc != 0`) `svc.layer_context` is allocated.
pub unsafe extern "C-unwind" fn av1_get_one_pass_rt_params(
    cpi: *mut AV1_COMP,
    frame_type: *mut FRAME_TYPE,
    frame_input: *const EncodeFrameInput,
    frame_flags: u32,
) {
    let h = raw_host::RawRcHost::new(cpi, frame_input, raw_host::RcAccess::MainMut);
    frame_type.write(core_impl::rt_params_driver(&h, frame_flags));
}

// SAFETY: caller guarantees `cpi` and `q` point to valid structures, `ppi` and
// `cpi->cyclic_refresh` are valid, and (when `number_temporal_layers > 1`)
// `svc.layer_context` is allocated.
pub unsafe extern "C-unwind" fn av1_encodedframe_overshoot_cbr(
    cpi: *mut AV1_COMP,
    q: *mut i32,
) -> i32 {
    let h = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::MainMut);
    let il = core_impl::check_inter_layer_pred(
        (*cpi).svc.spatial_layer_id,
        (*cpi).ref_frame_flags,
        |f| {
            matches!(
                core_impl::RcOps::op(&h, core_impl::RcOp::IsLowResRef(f)),
                core_impl::RcOut::Bool(true)
            )
        },
    );
    let cr = (*cpi).cyclic_refresh;
    core_impl::RcOps::with_main_mut(&h, |c, seq, p_rc, _, _, _, lc| {
        core_impl::encodedframe_overshoot_cbr_core(c, seq, p_rc, &mut *cr, lc, &mut *q, il)
    })
}

// SAFETY: caller guarantees `cpi` and `size` point to valid structures, `ppi` is valid,
// and (when multi-layer SVC is enabled) `svc.layer_context` is allocated.
pub unsafe extern "C-unwind" fn av1_postencode_drop_cbr(
    cpi: *mut AV1_COMP,
    size: *mut usize,
) -> i32 {
    let h = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::MainMut);
    core_impl::postencode_drop_cbr_driver(&h, &mut *size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minq_luts_and_qindex_roundtrip() {
        av1_rc_init_minq_luts();
        for bd in [AOM_BITS_8, AOM_BITS_10, AOM_BITS_12] {
            let q0 = av1_convert_qindex_to_q(0, bd);
            let q128 = av1_convert_qindex_to_q(128, bd);
            let q255 = av1_convert_qindex_to_q(255, bd);
            assert!(q0 <= q128 && q128 <= q255);
            assert_eq!(av1_find_qindex(q128, bd, 0, 255), 128);
            assert_eq!(av1_convert_q_to_qindex(q128, bd), 128);
        }

        // Verify lazy per-bit-depth initialization: still-image AOM_Q intra path
        // must not populate any bit-depth LUT, and looking up one bit depth must
        // leave the other bit depths uninitialized.
        let fresh = core_impl::MinqLuts::new(qindex_to_q_safe);
        assert!(!fresh.is_initialized(AOM_BITS_8));
        assert!(!fresh.is_initialized(AOM_BITS_10));
        assert!(!fresh.is_initialized(AOM_BITS_12));

        let (abq, awq) = core_impl::get_intra_q_and_bounds(
            &fresh,
            640,
            480,
            640,
            480,
            AOM_BITS_8,
            false,
            AOM_Q as aom_rc_mode,
            1,
            120,
            0,
            120,
            120,
            0,
            255,
            0,
            0,
            false,
            0,
            0,
            AOM_SUPERRES_NONE as aom_superres_mode,
            SCALE_NUMERATOR,
            255,
            &qindex_to_q_safe,
        );
        assert_eq!((abq, awq), (120, 120));
        assert!(!fresh.is_initialized(AOM_BITS_8));
        assert!(!fresh.is_initialized(AOM_BITS_10));
        assert!(!fresh.is_initialized(AOM_BITS_12));

        let bd8 = fresh
            .for_bd(AOM_BITS_8, 0, c"test")
            .expect("8-bit LUT initializes lazily");
        assert!(fresh.is_initialized(AOM_BITS_8));
        assert!(!fresh.is_initialized(AOM_BITS_10));
        assert!(!fresh.is_initialized(AOM_BITS_12));
        assert_eq!(bd8.rtc[0], 0);
        assert!(bd8.rtc[255] >= bd8.rtc[128] && bd8.rtc[128] >= bd8.rtc[0]);
    }

    #[test]
    fn gf_intervals_and_frame_size_bounds() {
        assert_eq!(av1_rc_get_default_min_gf_interval(1920, 1080, 30.0), 4);
        assert_eq!(core_impl::default_max_gf_interval(30.0, 4), 32);
        assert_eq!(
            core_impl::compute_frame_size_bounds(AOM_Q as aom_rc_mode, 25, 10000, 50000),
            (0, i32::MAX)
        );
        assert_eq!(
            core_impl::compute_frame_size_bounds(AOM_VBR as aom_rc_mode, 25, 10000, 50000),
            (7500, 12500)
        );
        assert_eq!(
            core_impl::compute_frame_size_bounds(AOM_CBR as aom_rc_mode, 50, 10000, 12000),
            (5000, 12000)
        );
    }

    #[test]
    fn cbr_buffer_and_drop_logic() {
        let b = core_impl::next_buffer_level(1000, 5000, 1, 2000, 500, false);
        assert_eq!(b, 2500);
        let b_clamped = core_impl::next_buffer_level(4000, 5000, 1, 2000, 500, false);
        assert_eq!(b_clamped, 5000);
        let b_screen = core_impl::next_buffer_level(-4500, 5000, 1, 1000, 5000, true);
        assert_eq!(b_screen, -5000);
        assert!(core_impl::should_postencode_drop_cbr(
            0, 1000, 10000, 500, 5000, 100, 255
        ));
        assert!(!core_impl::should_postencode_drop_cbr(
            1, 1000, 10000, 500, 5000, 100, 255
        ));
    }

    #[test]
    fn rtc_reference_structure_and_dynamic_resize() {
        let plan = core_impl::compute_rtc_ref_structure_one_layer(
            10,
            2,
            26000,
            0,
            1,
            1,
            INTER_FRAME as FRAME_TYPE,
        );
        assert_eq!(plan.ref_idx[0], 3);
        assert_eq!(plan.ref_idx[1], 2);
        assert_eq!(plan.ref_idx[2], 4);
        assert_eq!(plan.ref_idx[3], 6);
        assert_eq!(plan.ref_idx[6], 1);
        assert!(plan.golden_frame_refresh);
        assert_eq!(plan.refresh[4], 1);
        assert_eq!(plan.refresh[6], 1);

        let (act, st) = core_impl::compute_dynamic_resize_step(ORIG, 0, true, 12000, 60, 20, 255);
        assert_eq!(act, DOWN_THREEFOUR);
        assert_eq!(st, THREE_QUARTER);
    }

    #[cfg(all(not(miri), feature = "encode", feature = "decode"))]
    fn make_moving_i420_frame(w: usize, h: usize, frame_idx: usize) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let mut y = vec![0u8; w * h];
        let cw = w / 2;
        let ch = h / 2;
        let mut u = vec![0u8; cw * ch];
        let mut v = vec![0u8; cw * ch];
        let shift_x = frame_idx * 3;
        let shift_y = frame_idx * 2;
        for row in 0..h {
            for col in 0..w {
                let x = col + shift_x;
                let yy = row + shift_y;
                let band = (((x / 16) + (yy / 16)) & 1) as u8 * 80;
                let grad = ((x.wrapping_mul(5) ^ yy.wrapping_mul(3)) & 0x3f) as u8;
                y[row * w + col] = 32u8.wrapping_add(band).wrapping_add(grad);
            }
        }
        for row in 0..ch {
            for col in 0..cw {
                let idx = row * cw + col;
                u[idx] = 96u8.wrapping_add((((col + frame_idx * 2) * 3) & 0x3f) as u8);
                v[idx] = 160u8.wrapping_sub((((row + frame_idx * 2) * 3) & 0x3f) as u8);
            }
        }
        (y, u, v)
    }

    #[cfg(all(not(miri), feature = "encode", feature = "decode"))]
    fn encode_and_decode_sequence(
        cfg: &crate::EncodeConfig,
        controls: &[crate::EncoderControl],
        width: usize,
        height: usize,
        num_frames: usize,
    ) -> usize {
        use crate::{DecodeConfig, Decoder, EncodeFlags, Encoder, Frame, Packet, PixelFormat};

        let mut enc = Encoder::open(cfg).expect("open encoder");
        for &ctrl in controls {
            enc.set_control(ctrl).expect("set encoder control");
        }
        let mut packets_out: Vec<Vec<u8>> = Vec::new();
        for f in 0..num_frames {
            let (y, u, v) = make_moving_i420_frame(width, height, f);
            let frame = Frame::from_u8(
                width as u32,
                height as u32,
                PixelFormat::I420,
                [&y, &u, &v],
                [width, width / 2, width / 2],
            )
            .expect("build frame");
            let mut pkts = enc
                .encode(&frame, f as i64, 1, EncodeFlags::NONE)
                .expect("encode frame");
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    packets_out.push(fp.data.to_vec());
                }
            }
        }
        // Loop flush until the encoder drains all lagged/buffered frames.
        loop {
            let mut emitted = 0usize;
            {
                let mut pkts = enc.flush(-1, 0, EncodeFlags::NONE).expect("flush encoder");
                while let Some(pkt) = pkts.next_packet() {
                    if let Packet::Frame(fp) = pkt {
                        packets_out.push(fp.data.to_vec());
                        emitted += 1;
                    }
                }
            }
            if emitted == 0 {
                break;
            }
        }
        drop(enc);

        let mut dec = Decoder::open(DecodeConfig {
            threads: 1,
            allow_lowbitdepth: true,
        })
        .expect("open decoder");
        let mut decoded_frames = 0usize;
        for data in &packets_out {
            dec.decode(data).expect("decode packet");
            while let Some(pic) = dec.next_picture().expect("next picture") {
                assert_eq!(pic.width(), width as u32);
                assert_eq!(pic.height(), height as u32);
                decoded_frames += 1;
            }
        }
        decoded_frames
    }

    #[cfg(all(not(miri), feature = "encode", feature = "decode"))]
    #[test]
    fn multiframe_vbr_lookahead_and_gop_roundtrip() {
        use crate::{EncodeConfig, EncoderControl, RateControlMode, Usage};

        let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).expect("default good quality");
        cfg.set_size(128, 128)
            .set_end_usage(RateControlMode::Vbr)
            .set_target_bitrate(180)
            .set_lag_in_frames(5)
            .set_limit(8)
            .set_threads(1);
        let decoded = encode_and_decode_sequence(&cfg, &[EncoderControl::CpuUsed(6)], 128, 128, 8);
        assert_eq!(decoded, 8, "all 8 VBR lagged frames must emit and decode");
    }

    #[cfg(all(not(miri), feature = "encode", feature = "decode"))]
    #[test]
    fn multiframe_realtime_cbr_nonrd_vbp_and_cyclic_refresh_roundtrip() {
        use crate::{EncodeConfig, EncoderControl, RateControlMode, Usage};

        let mut cfg = EncodeConfig::default_for(Usage::Realtime).expect("default realtime");
        cfg.set_size(128, 128)
            .set_end_usage(RateControlMode::Cbr)
            .set_target_bitrate(160)
            .set_lag_in_frames(0)
            .set_limit(8)
            .set_threads(1);
        let decoded = encode_and_decode_sequence(
            &cfg,
            &[
                EncoderControl::CpuUsed(8),
                EncoderControl::AqMode(CYCLIC_REFRESH_AQ as u32),
            ],
            128,
            128,
            8,
        );
        assert_eq!(
            decoded, 8,
            "all 8 realtime CBR + cyclic refresh frames must emit and decode"
        );
    }

    #[cfg(all(not(miri), feature = "encode", feature = "decode"))]
    #[test]
    fn multiframe_realtime_screen_content_nonrd_roundtrip() {
        use crate::{EncodeConfig, EncoderControl, RateControlMode, Usage};

        let mut cfg = EncodeConfig::default_for(Usage::Realtime).expect("default realtime");
        cfg.set_size(64, 64)
            .set_end_usage(RateControlMode::Cbr)
            .set_target_bitrate(120)
            .set_lag_in_frames(0)
            .set_limit(6)
            .set_threads(1);
        let decoded = encode_and_decode_sequence(
            &cfg,
            &[
                EncoderControl::CpuUsed(9),
                EncoderControl::AqMode(CYCLIC_REFRESH_AQ as u32),
                EncoderControl::TuneContent(AOM_CONTENT_SCREEN as i32),
                EncoderControl::EnablePalette(true),
                EncoderControl::EnableIntrabc(true),
            ],
            64,
            64,
            6,
        );
        assert_eq!(
            decoded, 6,
            "all 6 realtime screen-content frames must emit and decode"
        );
    }

    #[test]
    fn raw_rc_host_bounds_null_on_free_and_concurrent_bpm_are_sound() {
        use ::core::mem::MaybeUninit;
        use core_impl::RcOps;

        struct SyncCpi(*const AV1_COMP);
        unsafe impl Send for SyncCpi {}
        unsafe impl Sync for SyncCpi {}

        let ppi =
            Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed())).cast::<AV1_PRIMARY>();
        let cpi = Box::into_raw(Box::new(MaybeUninit::<AV1_COMP>::zeroed())).cast::<AV1_COMP>();
        let mut err = MaybeUninit::<aom_internal_error_info>::zeroed();
        // SAFETY: `ppi`, `cpi`, and `err` are exclusively owned here for the test.
        unsafe {
            (*err.as_mut_ptr()).setjmp = 1;
            (*ppi).seq_params.bit_depth = AOM_BITS_8;
            (*cpi).ppi = ppi;
            (*cpi).common.seq_params = &raw mut (*ppi).seq_params;
            (*cpi).common.error = err.as_mut_ptr();
            (*cpi).common.mi_params.MBs = 64;
            (*cpi).rc.best_quality = 0;
            (*cpi).rc.worst_quality = 255;

            let host = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::ReadOnly);
            // OOB block/pel indices must panic rather than offset unchecked.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.op(core_impl::RcOp::Sdf64(2, 0));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.op(core_impl::RcOp::Avg4x4(-1, 0));
            }))
            .is_err());
            // `with_main_mut` and mutating `ApplyPickQ` must reject `ReadOnly` hosts.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.with_main_mut(|_, _, _, _, _, _, _| {});
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.op(core_impl::RcOp::ApplyPickQ {
                    set_max: true,
                    rec_sse: None,
                    awq: None,
                    arf_q: None,
                });
            }))
            .is_err());
            // Null `frame_input` in `SceneDetectInputInfo` panics cleanly.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.op(core_impl::RcOp::SceneDetectInputInfo);
            }))
            .is_err());
            // Null plane / OOB dims in `RunCbrRecSseIfMatch` and `RunSpatialVar` panic cleanly.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                host.op(core_impl::RcOp::RunCbrRecSseIfMatch(1, 1));
            }))
            .is_err());
            let main_host = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::MainMut);
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                main_host.op(core_impl::RcOp::RunSpatialVar(1, 1));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                main_host.op(core_impl::RcOp::IntProMatch {
                    pos_col: 0,
                    pos_row: 0,
                    s_w: 8,
                    s_h: 8,
                    bw: 16,
                    bh: 16,
                    row_norm: 0,
                    col_norm: 0,
                });
            }))
            .is_err());
            // Frame-edge `RunSpatialVar` with non-null plane rejects OOB block dims.
            let mut y_buf = [0u8; 64 * 64];
            let mut yv = MaybeUninit::<YV12_BUFFER_CONFIG>::zeroed().assume_init();
            yv.c2rust_unnamed.c2rust_unnamed.y_width = 60;
            yv.c2rust_unnamed_0.c2rust_unnamed.y_height = 60;
            yv.c2rust_unnamed_3.c2rust_unnamed.y_stride = 64;
            yv.c2rust_unnamed_4.c2rust_unnamed.y_buffer = y_buf.as_mut_ptr();
            yv.border = 0;
            let mut fin = MaybeUninit::<EncodeFrameInput>::zeroed().assume_init();
            fin.source = &raw mut yv;
            let fin_host =
                raw_host::RawRcHost::new(cpi, &raw const fin, raw_host::RcAccess::MainMut);
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                fin_host.op(core_impl::RcOp::RunSpatialVar(1, 1));
            }))
            .is_err());
            // Re-entrant `with_main_mut` and `op` inside `with_main_mut` must panic cleanly.
            main_host.with_main_mut(|_, _, _, _, _, _, _| {
                assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    main_host.with_main_mut(|_, _, _, _, _, _, _| {});
                }))
                .is_err());
                assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    main_host.op(core_impl::RcOp::ReadBpmSnap);
                }))
                .is_err());
            });

            // AllocSadBlk + FreeSadBlk maintain null-on-free invariant via aom_calloc/aom_free.
            main_host.op(core_impl::RcOp::AllocSadBlk(4));
            assert!(!(*cpi).src_sad_blk_64x64.is_null());
            assert_eq!((*cpi).src_sad_blk_alloc_size, 4);
            main_host.op(core_impl::RcOp::FreeSadBlk);
            assert!((*cpi).src_sad_blk_64x64.is_null());
            assert_eq!((*cpi).src_sad_blk_alloc_size, 0);

            // Concurrent read-only BPM queries on shared `cpi` (Rule B: no `&*cpi`).
            let shared = SyncCpi(cpi);
            std::thread::scope(|s| {
                let p = &shared;
                let t1 = s
                    .spawn(move || av1_rc_bits_per_mb(p.0, INTER_FRAME as FRAME_TYPE, 100, 1.0, 0));
                let t2 = s.spawn(move || {
                    av1_compute_qdelta_by_rate(p.0, INTER_FRAME as FRAME_TYPE, 100, 1.5)
                });
                let bpm = t1.join().unwrap();
                let qd = t2.join().unwrap();
                assert!(bpm > 0);
                assert!(qd <= 0);
            });

            drop(Box::from_raw(cpi.cast::<MaybeUninit<AV1_COMP>>()));
            drop(Box::from_raw(ppi.cast::<MaybeUninit<AV1_PRIMARY>>()));
        }
    }

    #[test]
    fn raw_rc_host_centralized_rule_a_guards_miri_safe() {
        use ::core::mem::MaybeUninit;
        use core_impl::RcOps;

        let ppi =
            Box::into_raw(Box::new(MaybeUninit::<AV1_PRIMARY>::zeroed())).cast::<AV1_PRIMARY>();
        let cpi = Box::into_raw(Box::new(MaybeUninit::<AV1_COMP>::zeroed())).cast::<AV1_COMP>();
        let mut err = MaybeUninit::<aom_internal_error_info>::zeroed();
        // SAFETY: `ppi`, `cpi`, and `err` are exclusively owned by this test.
        unsafe {
            (*err.as_mut_ptr()).setjmp = 1;
            (*ppi).seq_params.bit_depth = AOM_BITS_8;
            (*cpi).ppi = ppi;
            (*cpi).common.seq_params = &raw mut (*ppi).seq_params;
            (*cpi).common.error = err.as_mut_ptr();

            let main_host = raw_host::RawRcHost::new(cpi, ptr::null(), raw_host::RcAccess::MainMut);

            // 1. Null `stats_buf_ctx` in `QueryFlags` (VBR mode) panics cleanly.
            (*cpi).oxcf.rc_cfg.mode = AOM_VBR;
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                main_host.op(core_impl::RcOp::QueryFlags);
            }))
            .is_err());
            (*cpi).oxcf.rc_cfg.mode = AOM_CBR;

            // 2. Null `cyclic_refresh` in `QueryFlags`, `CrEstimateBits`, `CrBitsPerMb`.
            (*cpi).oxcf.q_cfg.aq_mode = CYCLIC_REFRESH_AQ as AQ_MODE;
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                main_host.op(core_impl::RcOp::QueryFlags);
            }))
            .is_err());
            (*cpi).oxcf.q_cfg.aq_mode = NO_AQ as AQ_MODE;
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                main_host.op(core_impl::RcOp::CrEstimateBits(1.0));
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                main_host.op(core_impl::RcOp::CrBitsPerMb(100, 1.0));
            }))
            .is_err());

            // 3. Null `layer_context` in `SvcResetKeyLayer` and `SvcUpdateRestore`.
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                main_host.op(core_impl::RcOp::SvcResetKeyLayer);
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                main_host.op(core_impl::RcOp::SvcUpdateRestore);
            }))
            .is_err());

            // 4. Null `frame_input` in `RunSceneDetectBody` panics cleanly.
            let bad_setup = core_impl::SceneDetectSetup {
                sb_cols: 4,
                sb_rows: 4,
                border: 0,
                alloc_sad_blk: None,
                min_thresh: 0,
                thresh: 5,
                is_screen: false,
                prev_avg: 0,
            };
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                main_host.op(core_impl::RcOp::RunSceneDetectBody {
                    src_w: 256,
                    src_h: 256,
                    is_rt_lag: false,
                    setup: bad_setup,
                });
            }))
            .is_err());

            // 5. `RunSceneDetectBody` rejects `sb_rows * sb_cols > src_sad_blk_alloc_size`.
            let mut y_buf = [0u8; 64 * 64];
            let mut yv = MaybeUninit::<YV12_BUFFER_CONFIG>::zeroed().assume_init();
            yv.c2rust_unnamed.c2rust_unnamed.y_width = 64;
            yv.c2rust_unnamed_0.c2rust_unnamed.y_height = 64;
            yv.c2rust_unnamed_3.c2rust_unnamed.y_stride = 64;
            yv.c2rust_unnamed_4.c2rust_unnamed.y_buffer = y_buf.as_mut_ptr();
            let yv_ptr = &raw mut yv;
            let mut fin = MaybeUninit::<EncodeFrameInput>::zeroed().assume_init();
            fin.source = yv_ptr;
            fin.last_source = yv_ptr;
            let mut sad_small = [0u64; 2];
            (*cpi).src_sad_blk_64x64 = sad_small.as_mut_ptr();
            (*cpi).src_sad_blk_alloc_size = 2;
            let fin_host =
                raw_host::RawRcHost::new(cpi, &raw const fin, raw_host::RcAccess::MainMut);
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                fin_host.op(core_impl::RcOp::RunSceneDetectBody {
                    src_w: 256,
                    src_h: 256,
                    is_rt_lag: false,
                    setup: bad_setup,
                });
            }))
            .is_err());
            (*cpi).src_sad_blk_64x64 = ptr::null_mut();
            (*cpi).src_sad_blk_alloc_size = 0;

            // 6. `IntProMatch` rejects non-128x128 block dims AND i32::MAX overflow probes,
            //    and `Avg4x4` rejects i32::MAX overflow probes (with overflow-checks=false).
            let mut err_val = err.assume_init();
            let plane_host =
                raw_host::RawRcHost::with_test_planes(&y_buf, 64, 64, 64, &mut err_val);
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                plane_host.op(core_impl::RcOp::IntProMatch {
                    pos_col: 0,
                    pos_row: 0,
                    s_w: 0,
                    s_h: 0,
                    bw: 64,
                    bh: 64,
                    row_norm: 0,
                    col_norm: 0,
                });
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                plane_host.op(core_impl::RcOp::IntProMatch {
                    pos_col: i32::MAX,
                    pos_row: 0,
                    s_w: 0,
                    s_h: 0,
                    bw: 128,
                    bh: 128,
                    row_norm: 0,
                    col_norm: 0,
                });
            }))
            .is_err());
            assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                plane_host.op(core_impl::RcOp::Avg4x4(0, i32::MAX));
            }))
            .is_err());

            drop(Box::from_raw(cpi.cast::<MaybeUninit<AV1_COMP>>()));
            drop(Box::from_raw(ppi.cast::<MaybeUninit<AV1_PRIMARY>>()));
        }
    }
}
