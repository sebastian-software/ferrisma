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

use core::mem::size_of;
use core::ptr;
use core::slice;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::avg::{aom_avg_4x4_c, aom_int_pro_col_c, aom_int_pro_row_c};
use crate::aom_mem::aom_mem::{aom_calloc, aom_free, aom_malloc};
use crate::av1::common::alloccommon::av1_get_MBs;
use crate::av1::common::av1_common_int::{frame_is_intra_only, frame_is_sframe};
use crate::av1::common::common_data::{
    block_size_high, block_size_wide, mi_size_high_log2, mi_size_wide_log2,
};
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::resize::av1_superres_scaled;
use crate::av1::encoder::aq_cyclicrefresh::{
    av1_cyclic_refresh_estimate_bits_at_q, av1_cyclic_refresh_rc_bits_per_mb,
};
use crate::av1::encoder::encodeframe::AV1_VAR_OFFS;
use crate::av1::encoder::encoder::{
    av1_ref_frame_flag_list, av1_resize_scaled, frame_is_kf_gf_arf, get_ref_frame_yv12_buf,
    has_no_stats_stage, is_altref_enabled, is_frame_resize_pending, is_one_pass_rt_lag_params,
    is_stat_consumption_stage, is_stat_consumption_stage_twopass,
};
use crate::av1::encoder::encoder_utils::{restore_all_coding_context, size_in_mi};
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
    // SAFETY: `av1_ac_quant_QTX` only reads immutable static quantizer tables.
    let ac_q = unsafe { av1_ac_quant_QTX(qindex, 0, bit_depth) };
    core_impl::convert_ac_quant_to_q(ac_q, bit_depth)
}

#[forbid(unsafe_code)]
mod core_impl {
    use super::{
        FRAME_OVERHEAD_BITS, MAX_BPB_FACTOR, MIN_BPB_FACTOR, MODE_NUM, RES_NUM,
        STATIC_MOTION_THRESH, SUPERRES_QADJ_PER_DENOM_ARFFRAME, SUPERRES_QADJ_PER_DENOM_KEYFRAME,
        SUPERRES_QADJ_PER_DENOM_KEYFRAME_SOLO,
    };
    use crate::aom_dsp::aom_dsp_common::{clamp, fclamp, saturate_cast_double_to_int};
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

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `common.seq_params`.
pub unsafe extern "C-unwind" fn av1_rc_bits_per_mb(
    cpi: *const AV1_COMP,
    frame_type: FRAME_TYPE,
    qindex: i32,
    correction_factor: f64,
    accurate_estimate: i32,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let bit_depth = (&raw const (*(&raw const (*cm).seq_params).read()).bit_depth).read();
    let q = qindex_to_q_safe(qindex, bit_depth);
    core_impl::rc_bits_per_mb(
        frame_type,
        (&raw const (*cpi).is_screen_content_type).read(),
        bit_depth,
        q,
        correction_factor,
        accurate_estimate,
        (&raw const (*cpi).oxcf.rc_cfg.mode).read(),
        (&raw const (*cpi).rec_sse).read(),
        (&raw const (*cm).mi_params.MBs).read(),
        (&raw const (*cpi).rc.bit_est_ratio).read(),
        (&raw const (*cpi).sf.rt_sf.rc_adjust_keyframe).read(),
        (&raw const (*cpi).oxcf.rc_cfg.max_intra_bitrate_pct).read(),
        (&raw const (*cpi).svc.spatial_layer_id).read(),
        (&raw const (*cpi).rc.perc_spatial_flat_blocks).read(),
        (&raw const (*cpi).rc.last_encoded_size_keyframe).read(),
        (&raw const (*cpi).rc.last_target_size_keyframe).read(),
        (&raw const (*cpi).rc.frames_since_scene_change).read(),
        (&raw const (*cpi).rc.frames_since_key).read(),
        (&raw const (*cpi).rc.frame_spatial_variance).read(),
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`.
pub unsafe extern "C-unwind" fn av1_estimate_bits_at_q(
    cpi: *const AV1_COMP,
    q: i32,
    correction_factor: f64,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let frame_type = (&raw const (*cm).current_frame.frame_type).read();
    let mbs = (&raw const (*cm).mi_params.MBs).read();
    let bpm = av1_rc_bits_per_mb(
        cpi,
        frame_type,
        q,
        correction_factor,
        (&raw const (*cpi).sf.hl_sf.accurate_bit_estimate).read(),
    );
    core_impl::estimate_bits_from_bpm(bpm, mbs)
}

// SAFETY: caller guarantees `oxcf` and `p_rc` point to valid structures.
pub unsafe extern "C-unwind" fn av1_primary_rc_init(
    oxcf: *const AV1EncoderConfig,
    p_rc: *mut PRIMARY_RATE_CONTROL,
) {
    let worst_allowed_q = (&raw const (*oxcf).rc_cfg.worst_allowed_q).read();
    let bit_depth = (&raw const (*oxcf).tool_cfg.bit_depth).read();
    let avg_q = qindex_to_q_safe(worst_allowed_q, bit_depth);
    let init = core_impl::compute_primary_rc_init(
        (&raw const (*oxcf).frm_dim_cfg.width).read(),
        (&raw const (*oxcf).frm_dim_cfg.height).read(),
        (&raw const (*oxcf).input_cfg.init_framerate).read(),
        (&raw const (*oxcf).gf_cfg.min_gf_interval).read(),
        (&raw const (*oxcf).gf_cfg.max_gf_interval).read(),
        worst_allowed_q,
        worst_allowed_q,
        (&raw const (*oxcf).rc_cfg.best_allowed_q).read(),
        (&raw const (*oxcf).target_seq_level_idx[0]).read(),
        (&raw const (*oxcf).pass).read(),
        (&raw const (*oxcf).rc_cfg.mode).read(),
        (&raw const (*oxcf).rc_cfg.target_bandwidth).read(),
        avg_q,
    );
    let starting_buf = (&raw const (*p_rc).starting_buffer_level).read();
    (&raw mut (*p_rc).baseline_gf_interval).write(init.baseline_gf_interval);
    (&raw mut (*p_rc).this_key_frame_forced).write(0);
    (&raw mut (*p_rc).next_key_frame_forced).write(0);
    (&raw mut (*p_rc).ni_frames).write(0);
    (&raw mut (*p_rc).tot_q).write(0.0f64);
    (&raw mut (*p_rc).total_actual_bits).write(0);
    (&raw mut (*p_rc).total_target_bits).write(0);
    (&raw mut (*p_rc).buffer_level).write(starting_buf);
    (&raw mut (*p_rc).avg_frame_qindex[KEY_FRAME as usize]).write(init.avg_frame_qindex_key);
    (&raw mut (*p_rc).avg_frame_qindex[INTER_FRAME as usize]).write(init.avg_frame_qindex_inter);
    (&raw mut (*p_rc).avg_q).write(init.avg_q);
    (&raw mut (*p_rc).last_q[KEY_FRAME as usize]).write(init.last_q_key);
    (&raw mut (*p_rc).last_q[INTER_FRAME as usize]).write(init.last_q_inter);
    for i in 0..RATE_FACTOR_LEVELS as usize {
        (&raw mut (*p_rc).rate_correction_factors[i]).write(0.7f64);
    }
    (&raw mut (*p_rc).rate_correction_factors[KF_STD as usize]).write(1.0f64);
    (&raw mut (*p_rc).bits_off_target).write(starting_buf);
    (&raw mut (*p_rc).rolling_target_bits).write(init.rolling_target_bits);
    (&raw mut (*p_rc).rolling_actual_bits).write(init.rolling_target_bits);
}

// SAFETY: caller guarantees `oxcf` and `rc` point to valid structures.
pub unsafe extern "C-unwind" fn av1_rc_init(oxcf: *const AV1EncoderConfig, rc: *mut RATE_CONTROL) {
    let mut min_gf = (&raw const (*oxcf).gf_cfg.min_gf_interval).read();
    let mut max_gf = (&raw const (*oxcf).gf_cfg.max_gf_interval).read();
    let init_fr = (&raw const (*oxcf).input_cfg.init_framerate).read();
    if min_gf == 0 {
        min_gf = core_impl::default_min_gf_interval(
            (&raw const (*oxcf).frm_dim_cfg.width).read(),
            (&raw const (*oxcf).frm_dim_cfg.height).read(),
            init_fr,
        );
    }
    if max_gf == 0 {
        max_gf = core_impl::default_max_gf_interval(init_fr, min_gf);
    }
    (&raw mut (*rc).frames_since_key).write(8);
    (&raw mut (*rc).frames_to_fwd_kf).write((&raw const (*oxcf).kf_cfg.fwd_kf_dist).read());
    (&raw mut (*rc).frames_till_gf_update_due).write(0);
    (&raw mut (*rc).ni_av_qi).write((&raw const (*oxcf).rc_cfg.worst_allowed_q).read());
    (&raw mut (*rc).ni_tot_qi).write(0);
    (&raw mut (*rc).min_gf_interval).write(min_gf);
    (&raw mut (*rc).max_gf_interval).write(max_gf);
    (&raw mut (*rc).avg_frame_low_motion).write(0);
    (&raw mut (*rc).resize_state).write(ORIG);
    (&raw mut (*rc).resize_avg_qp).write(0);
    (&raw mut (*rc).resize_buffer_underflow).write(0);
    (&raw mut (*rc).resize_count).write(0);
    (&raw mut (*rc).rtc_external_ratectrl).write(0);
    (&raw mut (*rc).frame_level_fast_extra_bits).write(0);
    (&raw mut (*rc).use_external_qp_one_pass).write(0);
    (&raw mut (*rc).percent_blocks_inactive).write(0);
    (&raw mut (*rc).force_max_q).write(0);
    (&raw mut (*rc).postencode_drop).write(0);
    (&raw mut (*rc).frames_since_scene_change).write(0);
    (&raw mut (*rc).last_frame_low_source_sad).write(0);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// (when `use_svc != 0`) allocated `svc.layer_context`.
pub unsafe extern "C-unwind" fn av1_rc_drop_frame(cpi: *mut AV1_COMP) -> i32 {
    let ppi = (&raw const (*cpi).ppi).read();
    let use_svc = (&raw const (*ppi).use_svc).read();
    let drop_wm = (&raw const (*cpi).oxcf.rc_cfg.drop_frames_water_mark).read();
    let max_consec = (&raw const (*cpi).rc.max_consec_drop).read();
    let drop_consec = (&raw const (*cpi).rc.drop_count_consec).read();
    let tl_id = (&raw const (*cpi).svc.temporal_layer_id).read();
    let sl_id = (&raw const (*cpi).svc.spatial_layer_id).read();
    let num_sl = (&raw const (*cpi).svc.number_spatial_layers).read();
    let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
    let svc_is_kf = if use_svc != 0 {
        let lc = (&raw const (*cpi).svc.layer_context).read();
        (&raw const (*lc.offset(tl_id as isize)).is_key_frame).read() != 0
    } else {
        false
    };
    if (&raw const (*cpi).common.current_frame.frame_type).read() as i32 == KEY_FRAME as i32
        || svc_is_kf
        || drop_wm == 0
        || (max_consec > 0 && drop_consec >= max_consec)
    {
        return 0;
    }
    let framedrop_mode = (&raw const (*cpi).svc.framedrop_mode).read();
    if use_svc != 0
        && sl_id > 0
        && (&raw const (*cpi).svc.drop_spatial_layer[(sl_id - 1) as usize]).read()
        && framedrop_mode as u32 == AOM_FULL_SUPERFRAME_DROP as u32
    {
        return 1;
    }
    let buffer_level = (&raw const (*ppi).p_rc.buffer_level).read();
    let optimal_buf = (&raw const (*ppi).p_rc.optimal_buffer_level).read();
    let check_below = |drop_mark: i32| -> bool {
        if use_svc == 0 || num_sl == 1 || framedrop_mode as u32 == AOM_LAYER_DROP as u32 {
            buffer_level <= drop_mark as i64
        } else {
            let lc_base = (&raw const (*cpi).svc.layer_context).read();
            for i in sl_id..num_sl {
                let lc = lc_base.add((i * num_tl + tl_id) as usize);
                if (&raw const (*lc).target_bandwidth).read() > 0 {
                    let opt = (&raw const (*lc).p_rc.optimal_buffer_level).read();
                    let mark = (drop_wm as i64 * opt / 100i64) as i32;
                    if (&raw const (*lc).p_rc.buffer_level).read() <= mark as i64 {
                        return true;
                    }
                }
            }
            false
        }
    };
    if check_below(-1) {
        (&raw mut (*cpi).rc.drop_count_consec).write(drop_consec + 1);
        return 1;
    }
    let drop_mark = (drop_wm as i64 * optimal_buf / 100i64) as i32;
    let below = check_below(drop_mark);
    let mut decim_fac = (&raw const (*cpi).rc.decimation_factor).read();
    if !below && decim_fac > 0 {
        decim_fac -= 1;
    } else if below && decim_fac == 0 {
        decim_fac = 1;
    }
    (&raw mut (*cpi).rc.decimation_factor).write(decim_fac);
    if decim_fac > 0 {
        let decim_cnt = (&raw const (*cpi).rc.decimation_count).read();
        if decim_cnt > 0 {
            (&raw mut (*cpi).rc.decimation_count).write(decim_cnt - 1);
            (&raw mut (*cpi).rc.drop_count_consec).write(drop_consec + 1);
            1
        } else {
            (&raw mut (*cpi).rc.decimation_count).write(decim_fac);
            0
        }
    } else {
        (&raw mut (*cpi).rc.decimation_count).write(0);
        0
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// (when cyclic refresh is active) non-null `cpi->cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_rc_update_rate_correction_factors(
    cpi: *mut AV1_COMP,
    is_encode_stage: i32,
    width: i32,
    height: i32,
) {
    let cm = &raw const (*cpi).common;
    let ppi = (&raw const (*cpi).ppi).read();
    let gf_idx = (&raw const (*cpi).gf_frame_index).read() as usize;
    let frame_type = (&raw const (*cm).current_frame.frame_type).read();
    let is_stat_cons = is_stat_consumption_stage(cpi) != 0;
    let update_type = (&raw const (*ppi).gf_group.update_type[gf_idx]).read();
    let fp_level = (&raw const (*ppi).gf_group.frame_parallel_level[gf_idx]).read();
    let refresh_alt = (&raw const (*cpi).refresh_frame.alt_ref_frame).read();
    let refresh_gold = (&raw const (*cpi).refresh_frame.golden_frame).read();
    let is_src_alt = (&raw const (*cpi).rc.is_src_frame_alt_ref).read();
    let use_svc = (&raw const (*ppi).use_svc).read();
    let rc_mode = (&raw const (*cpi).oxcf.rc_cfg.mode).read();
    let gf_cbr_boost_pct = (&raw const (*cpi).oxcf.rc_cfg.gf_cbr_boost_pct).read();
    let cfg_w = (&raw const (*cpi).oxcf.frm_dim_cfg.width).read();
    let cfg_h = (&raw const (*cpi).oxcf.frm_dim_cfg.height).read();

    let rate_correction_factor = core_impl::get_rate_correction_factor(
        frame_type,
        is_stat_cons,
        update_type,
        fp_level,
        &(&raw const (*cpi).rc.frame_level_rate_correction_factors).read(),
        &(&raw const (*ppi).p_rc.rate_correction_factors).read(),
        refresh_alt,
        refresh_gold,
        is_src_alt,
        use_svc,
        rc_mode,
        gf_cbr_boost_pct,
        cfg_w,
        cfg_h,
        width,
        height,
    );
    let aq_mode = (&raw const (*cpi).oxcf.q_cfg.aq_mode).read();
    let cyclic_refresh_active =
        aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 && (&raw const (*cm).seg.enabled).read() != 0;
    if is_src_alt != 0 {
        return;
    }
    let cr = (&raw const (*cpi).cyclic_refresh).read();
    let base_qindex = (&raw const (*cm).quant_params.base_qindex).read();
    if aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (&raw const (*cpi).sf.rt_sf.overshoot_detection_cbr).read() as i32
            == FAST_DETECTION_MAXQ as i32
        && (&raw const (*cpi).rc.high_source_sad).read() != 0
        && (&raw const (*cr).counter_encode_maxq_scene_change).read() == 0
        && frame_is_intra_only(cm) == 0
        && use_svc == 0
    {
        (&raw mut (*cpi).rc.q_2_frame).write(base_qindex);
        (&raw mut (*cpi).rc.q_1_frame).write(base_qindex);
        (&raw mut (*cpi).rc.rc_2_frame).write(0);
        (&raw mut (*cpi).rc.rc_1_frame).write(0);
        return;
    }
    let projected_size_based_on_q = if cyclic_refresh_active {
        av1_cyclic_refresh_estimate_bits_at_q(cpi, rate_correction_factor)
    } else {
        av1_estimate_bits_at_q(cpi, base_qindex, rate_correction_factor)
    };
    let cur_pct_adj = if cyclic_refresh_active {
        (&raw const (*cr).percent_refresh_adjustment).read()
    } else {
        0
    };
    let cur_ratio_adj = if cyclic_refresh_active {
        (&raw const (*cr).rate_ratio_qdelta_adjustment).read()
    } else {
        0.0
    };
    let upd = core_impl::compute_rcf_update(
        projected_size_based_on_q,
        (&raw const (*cpi).rc.projected_frame_size).read(),
        rate_correction_factor,
        (&raw const (*cpi).is_screen_content_type).read(),
        cyclic_refresh_active,
        (&raw const (*cpi).rc.this_frame_target).read(),
        cur_pct_adj,
        cur_ratio_adj,
    );
    let q_1 = (&raw const (*cpi).rc.q_1_frame).read();
    let rc_1 = (&raw const (*cpi).rc.rc_1_frame).read();
    (&raw mut (*cpi).rc.q_2_frame).write(q_1);
    (&raw mut (*cpi).rc.q_1_frame).write(base_qindex);
    (&raw mut (*cpi).rc.rc_2_frame).write(rc_1);
    (&raw mut (*cpi).rc.rc_1_frame).write(upd.rc_1_frame);
    if let Some((pct_adj, ratio_adj)) = upd.cr_adjust {
        (&raw mut (*cr).percent_refresh_adjustment).write(pct_adj);
        (&raw mut (*cr).rate_ratio_qdelta_adjustment).write(ratio_adj);
    }
    let (slot, factor) = core_impl::compute_set_rcf(
        is_encode_stage,
        upd.new_rate_correction_factor,
        frame_type,
        is_stat_cons,
        update_type,
        fp_level,
        refresh_alt,
        refresh_gold,
        is_src_alt,
        use_svc,
        rc_mode,
        gf_cbr_boost_pct,
        cfg_w,
        cfg_h,
        width,
        height,
    );
    match slot {
        core_impl::RcfTargetSlot::Primary(i) => {
            (&raw mut (*ppi).p_rc.rate_correction_factors[i]).write(factor);
        }
        core_impl::RcfTargetSlot::FrameLevel(i) => {
            (&raw mut (*cpi).rc.frame_level_rate_correction_factors[i]).write(factor);
        }
    }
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
    let cm = &raw const (*cpi).common;
    let ppi = (&raw const (*cpi).ppi).read();
    let gf_idx = (&raw const (*cpi).gf_frame_index).read() as usize;
    let mbs = av1_get_MBs(width, height);
    let correction_factor = core_impl::get_rate_correction_factor(
        (&raw const (*cm).current_frame.frame_type).read(),
        is_stat_consumption_stage(cpi) != 0,
        (&raw const (*ppi).gf_group.update_type[gf_idx]).read(),
        (&raw const (*ppi).gf_group.frame_parallel_level[gf_idx]).read(),
        &(&raw const (*cpi).rc.frame_level_rate_correction_factors).read(),
        &(&raw const (*ppi).p_rc.rate_correction_factors).read(),
        (&raw const (*cpi).refresh_frame.alt_ref_frame).read(),
        (&raw const (*cpi).refresh_frame.golden_frame).read(),
        (&raw const (*cpi).rc.is_src_frame_alt_ref).read(),
        (&raw const (*ppi).use_svc).read(),
        (&raw const (*cpi).oxcf.rc_cfg.mode).read(),
        (&raw const (*cpi).oxcf.rc_cfg.gf_cbr_boost_pct).read(),
        (&raw const (*cpi).oxcf.frm_dim_cfg.width).read(),
        (&raw const (*cpi).oxcf.frm_dim_cfg.height).read(),
        width,
        height,
    );
    let target_bits_per_mb =
        ((target_bits_per_frame as u64) << BPER_MB_NORMBITS).wrapping_div(mbs as u64) as i32;
    let aq_mode = (&raw const (*cpi).oxcf.q_cfg.aq_mode).read();
    let cr = (&raw const (*cpi).cyclic_refresh).read();
    let use_cr = aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
        && (&raw const (*cr).apply_cyclic_refresh).read() != 0;
    let frame_type = (&raw const (*cm).current_frame.frame_type).read();
    let acc_est = (&raw const (*cpi).sf.hl_sf.accurate_bit_estimate).read();
    let q = core_impl::find_closest_qindex_by_rate(
        target_bits_per_mb,
        active_best_quality,
        active_worst_quality,
        |qi| {
            if use_cr {
                av1_cyclic_refresh_rc_bits_per_mb(cpi, qi, correction_factor)
            } else {
                av1_rc_bits_per_mb(cpi, frame_type, qi, correction_factor, acc_est)
            }
        },
    );
    let rc_mode = (&raw const (*cpi).oxcf.rc_cfg.mode).read();
    if rc_mode as u32 == AOM_CBR as u32 && has_no_stats_stage(cpi) != 0 {
        let prev_frame = (&raw const (*cm).prev_frame).read();
        let prev_dims = if prev_frame.is_null() {
            None
        } else {
            Some((
                (&raw const (*prev_frame).width).read(),
                (&raw const (*prev_frame).height).read(),
            ))
        };
        let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
        let sl_id = (&raw const (*cpi).svc.spatial_layer_id).read();
        let tl_id = (&raw const (*cpi).svc.temporal_layer_id).read();
        let (tl0_last_q_key, tl0_last_q_inter, tl0_avg_bw) =
            if num_tl > 1 && sl_id == 0 && tl_id > 0 {
                let lc0 = (&raw const (*cpi).svc.layer_context).read();
                (
                    (&raw const (*lc0).p_rc.last_q[KEY_FRAME as usize]).read(),
                    (&raw const (*lc0).p_rc.last_q[INTER_FRAME as usize]).read(),
                    (&raw const (*lc0).rc.avg_frame_bandwidth).read(),
                )
            } else {
                (0, 0, 0)
            };
        let bias_rec = (&raw const (*ppi).rtc_ref.bias_recovery_frame).read();
        let min_ref_dist = if bias_rec {
            av1_svc_get_min_ref_dist(cpi)
        } else {
            0
        };
        let (cr_apply, cr_sb, cr_last_sb, cr_cnt) = if aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
            (
                (&raw const (*cr).apply_cyclic_refresh).read(),
                (&raw const (*cr).sb_index).read(),
                (&raw const (*cr).last_sb_index).read(),
                (&raw const (*cr).counter_encode_maxq_scene_change).read(),
            )
        } else {
            (0, 0, 0, 0)
        };
        let adj_in = core_impl::AdjustQCbrInputs {
            q,
            active_worst_quality,
            width,
            height,
            prev_frame_dims: prev_dims,
            is_intra_only: frame_is_intra_only(cm) != 0,
            bit_depth: (&raw const (*(&raw const (*cm).seq_params).read()).bit_depth).read(),
            rc_1_frame: (&raw const (*cpi).rc.rc_1_frame).read(),
            rc_2_frame: (&raw const (*cpi).rc.rc_2_frame).read(),
            q_1_frame: (&raw const (*cpi).rc.q_1_frame).read(),
            q_2_frame: (&raw const (*cpi).rc.q_2_frame).read(),
            frame_source_sad: (&raw const (*cpi).rc.frame_source_sad).read(),
            avg_source_sad: (&raw const (*cpi).rc.avg_source_sad).read(),
            prev_avg_source_sad: (&raw const (*cpi).rc.prev_avg_source_sad).read(),
            static_since_last_scene_change: (&raw const (*cpi).rc.static_since_last_scene_change)
                .read(),
            frames_since_key: (&raw const (*cpi).rc.frames_since_key).read(),
            avg_frame_bandwidth: (&raw const (*cpi).rc.avg_frame_bandwidth).read(),
            prev_avg_frame_bandwidth: (&raw const (*cpi).rc.prev_avg_frame_bandwidth).read(),
            rtc_external_ratectrl: (&raw const (*cpi).rc.rtc_external_ratectrl).read(),
            best_quality: (&raw const (*cpi).rc.best_quality).read(),
            worst_quality: (&raw const (*cpi).rc.worst_quality).read(),
            buffer_level: (&raw const (*ppi).p_rc.buffer_level).read(),
            optimal_buffer_level: (&raw const (*ppi).p_rc.optimal_buffer_level).read(),
            maximum_buffer_size: (&raw const (*ppi).p_rc.maximum_buffer_size).read(),
            aq_mode,
            apply_cyclic_refresh: cr_apply,
            cr_sb_index: cr_sb,
            cr_last_sb_index: cr_last_sb,
            cr_counter_encode_maxq: cr_cnt,
            is_screen_content_type: (&raw const (*cpi).is_screen_content_type).read(),
            use_svc: (&raw const (*ppi).use_svc).read(),
            rc_faster_convergence_static: (&raw const (*cpi).sf.rt_sf.rc_faster_convergence_static)
                .read(),
            check_scene_detection: (&raw const (*cpi).sf.rt_sf.check_scene_detection).read(),
            gf_cbr_boost_pct: (&raw const (*cpi).oxcf.rc_cfg.gf_cbr_boost_pct).read(),
            refresh_alt_ref: (&raw const (*cpi).refresh_frame.alt_ref_frame).read(),
            refresh_golden: (&raw const (*cpi).refresh_frame.golden_frame).read(),
            svc_current_superframe: (&raw const (*cpi).svc.current_superframe).read(),
            svc_number_temporal_layers: num_tl,
            svc_spatial_layer_id: sl_id,
            svc_temporal_layer_id: tl_id,
            resize_mode: (&raw const (*cpi).oxcf.resize_cfg.resize_mode).read(),
            tl0_last_q_key,
            tl0_last_q_inter,
            tl0_avg_frame_bandwidth: tl0_avg_bw,
            bias_recovery_frame: bias_rec,
            min_ref_dist,
        };
        return core_impl::adjust_q_cbr(&adj_in, &qindex_to_q_safe);
    }
    q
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
    let luts = minq_luts();
    let cm = &raw const (*cpi).common;
    let ppi = (&raw const (*cpi).ppi).read();
    let rc_mode = (&raw const (*cpi).oxcf.rc_cfg.mode).read();
    let update_type = (&raw const (*ppi).gf_group.update_type[gf_index as usize]).read();
    let frame_type = (&raw const (*cm).current_frame.frame_type).read();
    let frame_number = (&raw const (*cm).current_frame.frame_number).read();
    let is_intra_only = frame_is_intra_only(cm) != 0;
    let no_stats = has_no_stats_stage(cpi) != 0;
    let seq_params = (&raw const (*cm).seq_params).read();
    let bit_depth = (&raw const (*seq_params).bit_depth).read();
    let cm_width = (&raw const (*cm).width).read();
    let cm_height = (&raw const (*cm).height).read();
    let best_quality = (&raw const (*cpi).rc.best_quality).read();
    let worst_quality = (&raw const (*cpi).rc.worst_quality).read();
    let this_frame_target = (&raw const (*cpi).rc.this_frame_target).read();
    let max_frame_bandwidth = (&raw const (*cpi).rc.max_frame_bandwidth).read();
    let rtc_mode = (&raw const (*cpi).oxcf.mode).read() as i32 == REALTIME as i32;
    let use_svc = (&raw const (*ppi).use_svc).read();

    let q = if (rc_mode as u32 != AOM_Q as u32 || update_type as i32 == ARF_UPDATE as i32)
        && no_stats
    {
        if rc_mode as u32 == AOM_CBR as u32 {
            (&raw mut (*cpi).rec_sse).write(u64::MAX);
            if (&raw const (*cpi).sf.hl_sf.accurate_bit_estimate).read() != 0
                && frame_type as i32 != KEY_FRAME as i32
            {
                // rc_compute_variance_onepass_rt
                let unscaled_src = (&raw const (*cpi).unscaled_source).read();
                let scaled_last =
                    (&raw const (*cpi).scaled_ref_buf[(LAST_FRAME as i32 - 1) as usize]).read();
                if !unscaled_src.is_null() && scaled_last.is_null() {
                    let yv12 = get_ref_frame_yv12_buf(cm, LAST_FRAME as MV_REFERENCE_FRAME);
                    let same_dims = (&raw const (*unscaled_src).c2rust_unnamed.widths).read()
                        == (&raw const (*yv12).c2rust_unnamed.widths).read()
                        && (&raw const (*unscaled_src).c2rust_unnamed_0.heights).read()
                            == (&raw const (*yv12).c2rust_unnamed_0.heights).read();
                    if same_dims {
                        let mut src_y =
                            (&raw const (*unscaled_src).c2rust_unnamed_4.c2rust_unnamed.y_buffer)
                                .read() as *const u8;
                        let src_ystride =
                            (&raw const (*unscaled_src).c2rust_unnamed_3.c2rust_unnamed.y_stride)
                                .read();
                        let mut pre_y =
                            (&raw const (*yv12).c2rust_unnamed_4.buffers[0]).read() as *const u8;
                        let pre_ystride = (&raw const (*yv12).c2rust_unnamed_3.strides[0]).read();
                        let sb_size_by_mb = if (&raw const (*seq_params).sb_size).read() as i32
                            == BLOCK_128X128 as i32
                        {
                            (&raw const (*seq_params).mib_size).read() >> 1
                        } else {
                            (&raw const (*seq_params).mib_size).read()
                        };
                        let sb_cols = ((&raw const (*cm).mi_params.mi_cols).read() + sb_size_by_mb
                            - 1)
                            / sb_size_by_mb;
                        let sb_rows = ((&raw const (*cm).mi_params.mi_rows).read() + sb_size_by_mb
                            - 1)
                            / sb_size_by_mb;
                        let vf = (&raw const (*ppi).fn_ptr[BLOCK_64X64 as usize].vf)
                            .read()
                            .expect("non-null function pointer");
                        let mut fsse = 0u64;
                        let mut num_samples = 0i32;
                        (&raw mut (*cpi).rec_sse).write(0);
                        let mut src = crate::platform::Aligned32([0u8; 4096]);
                        for _ in 0..sb_rows {
                            for _ in 0..sb_cols {
                                let mut sse = 0u32;
                                let mut i_0 = 0i32;
                                while i_0 < 64 {
                                    let mut j = 0i32;
                                    while j < 64 {
                                        let avg = aom_avg_4x4_c(
                                            src_y.offset((i_0 * src_ystride + j) as isize),
                                            src_ystride,
                                        ) as u8;
                                        for m in 0..4usize {
                                            let row_off = ((i_0 as usize) + m) * 64 + (j as usize);
                                            src.0[row_off..row_off + 4].fill(avg);
                                        }
                                        j += 4;
                                    }
                                    i_0 += 4;
                                }
                                vf(src.0.as_ptr(), 64, pre_y, pre_ystride, &raw mut sse);
                                fsse = fsse.wrapping_add(sse as u64);
                                num_samples += 1;
                                src_y = src_y.offset(64);
                                pre_y = pre_y.offset(64);
                            }
                            src_y = src_y.offset(((src_ystride << 6) - (sb_cols << 6)) as isize);
                            pre_y = pre_y.offset(((pre_ystride << 6) - (sb_cols << 6)) as isize);
                        }
                        c_assert!(
                            num_samples > 0,
                            c"num_samples > 0",
                            c"upstream/aom/av1/encoder/ratectrl.c",
                            2345,
                            c"rc_compute_variance_onepass_rt"
                        );
                        if num_samples > 0 {
                            (&raw mut (*cpi).rec_sse).write(fsse.max(1));
                        }
                    }
                }
            }
            // rc_pick_q_and_bounds_no_stats_cbr
            let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
            let (tl0_avg_qk, tl0_last_qk) = if num_tl > 1 {
                let lc0 = (&raw const (*cpi).svc.layer_context).read();
                (
                    (&raw const (*lc0).p_rc.avg_frame_qindex[KEY_FRAME as usize]).read(),
                    (&raw const (*lc0).p_rc.last_q[KEY_FRAME as usize]).read(),
                )
            } else {
                (0, 0)
            };
            let wq_in = core_impl::WorstQCbrInputs {
                is_intra_only,
                rc_compute_spatial_var_sc_kf: (&raw const (*cpi)
                    .sf
                    .rt_sf
                    .rc_compute_spatial_var_sc_kf)
                    .read(),
                svc_number_spatial_layers: (&raw const (*cpi).svc.number_spatial_layers).read(),
                svc_number_temporal_layers: num_tl,
                svc_temporal_layer_id: (&raw const (*cpi).svc.temporal_layer_id).read(),
                frame_spatial_variance: (&raw const (*cpi).rc.frame_spatial_variance).read(),
                buffer_level: (&raw const (*ppi).p_rc.buffer_level).read(),
                optimal_buffer_level: (&raw const (*ppi).p_rc.optimal_buffer_level).read(),
                maximum_buffer_size: (&raw const (*ppi).p_rc.maximum_buffer_size).read(),
                avg_frame_bandwidth: (&raw const (*cpi).rc.avg_frame_bandwidth).read(),
                last_encoded_size_keyframe: (&raw const (*cpi).rc.last_encoded_size_keyframe)
                    .read(),
                last_target_size_keyframe: (&raw const (*cpi).rc.last_target_size_keyframe).read(),
                best_quality,
                worst_quality,
                avg_qindex_key: (&raw const (*ppi).p_rc.avg_frame_qindex[KEY_FRAME as usize])
                    .read(),
                avg_qindex_inter: (&raw const (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize])
                    .read(),
                tl0_avg_qindex_key: tl0_avg_qk,
                tl0_last_q_key: tl0_last_qk,
                frames_since_key: (&raw const (*cpi).rc.frames_since_key).read(),
                frame_number,
                aq_mode: (&raw const (*cpi).oxcf.q_cfg.aq_mode).read(),
                use_svc,
                content: (&raw const (*cpi).oxcf.tune_cfg.content).read(),
            };
            let mut awq = core_impl::calc_active_worst_quality_no_stats_cbr(&wq_in);
            let mut abq = core_impl::calc_active_best_quality_no_stats_cbr(
                luts,
                awq,
                width,
                height,
                cm_width,
                cm_height,
                bit_depth,
                rtc_mode,
                is_intra_only,
                (&raw const (*ppi).p_rc.this_key_frame_forced).read(),
                (&raw const (*ppi).p_rc.last_boosted_qindex).read(),
                frame_number,
                best_quality,
                worst_quality,
                (&raw const (*ppi).p_rc.kf_boost).read(),
                (&raw const (*ppi).p_rc.gfu_boost).read(),
                (&raw const (*ppi).p_rc.gfu_boost_average).read(),
                (&raw const (*ppi).p_rc.avg_frame_qindex[KEY_FRAME as usize]).read(),
                (&raw const (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize]).read(),
                (&raw const (*cpi).rc.is_src_frame_alt_ref).read(),
                use_svc,
                (&raw const (*cpi).oxcf.rc_cfg.gf_cbr_boost_pct).read(),
                (&raw const (*cpi).refresh_frame.golden_frame).read(),
                (&raw const (*cpi).refresh_frame.alt_ref_frame).read(),
                (&raw const (*cpi).rc.frames_since_key).read(),
                &qindex_to_q_safe,
            );
            abq = crate::aom_dsp::aom_dsp_common::clamp(abq, best_quality, worst_quality);
            awq = crate::aom_dsp::aom_dsp_common::clamp(awq, abq, worst_quality);
            let mut top = awq;
            let bottom = abq;
            if frame_type as i32 == KEY_FRAME as i32
                && (&raw const (*ppi).p_rc.this_key_frame_forced).read() == 0
                && frame_number != 0
            {
                let qdelta = av1_compute_qdelta_by_rate(cpi, frame_type, awq, 2.0f64);
                top = (awq + qdelta).max(bottom);
            }
            let mut q_cbr = av1_rc_regulate_q(cpi, this_frame_target, abq, awq, width, height);
            if q_cbr > top {
                if this_frame_target >= max_frame_bandwidth {
                    top = q_cbr;
                } else {
                    q_cbr = top;
                }
            }
            top_index.write(top);
            bottom_index.write(bottom);
            (&raw mut (*cpi).rc.active_worst_quality).write(top);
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
            q_cbr
        } else {
            // rc_pick_q_and_bounds_no_stats
            let res_idx = core_impl::res_idx_from_dims(cm_width, cm_height);
            c_assert!(
                rc_mode as u32 == AOM_VBR as u32
                    || rc_mode as u32 == AOM_CQ as u32
                    || rc_mode as u32 == AOM_Q as u32,
                c"rc_mode == AOM_VBR || (!USE_UNRESTRICTED_Q_IN_CQ_MODE && rc_mode == AOM_CQ) || rc_mode == AOM_Q",
                c"upstream/aom/av1/encoder/ratectrl.c",
                1608,
                c"rc_pick_q_and_bounds_no_stats"
            );
            let cq_level = core_impl::get_active_cq_level(
                rc_mode,
                (&raw const (*cpi).oxcf.rc_cfg.cq_level).read(),
                (&raw const (*cpi).rc.frames_to_key).read(),
                (&raw const (*ppi).p_rc.total_target_bits).read(),
                (&raw const (*ppi).p_rc.total_actual_bits).read(),
                is_intra_only,
                (&raw const (*cpi).superres_mode).read(),
                (&raw const (*cm).superres_scale_denominator).read() as i32,
            );
            let refresh_golden = (&raw const (*cpi).refresh_frame.golden_frame).read();
            let refresh_bwd = (&raw const (*cpi).refresh_frame.bwd_ref_frame).read();
            let refresh_alt = (&raw const (*cpi).refresh_frame.alt_ref_frame).read();
            let is_src_alt = (&raw const (*cpi).rc.is_src_frame_alt_ref).read();
            let mut awq = core_impl::calc_active_worst_quality_no_stats_vbr(
                frame_type,
                frame_number,
                worst_quality,
                (&raw const (*ppi).p_rc.last_q[KEY_FRAME as usize]).read(),
                (&raw const (*ppi).p_rc.last_q[INTER_FRAME as usize]).read(),
                is_src_alt,
                refresh_golden,
                refresh_bwd,
                refresh_alt,
            );
            let this_kf_forced = (&raw const (*ppi).p_rc.this_key_frame_forced).read();
            let last_boosted = (&raw const (*ppi).p_rc.last_boosted_qindex).read();
            let avg_qk = (&raw const (*ppi).p_rc.avg_frame_qindex[KEY_FRAME as usize]).read();
            let avg_qi = (&raw const (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize]).read();
            let mut abq;
            if is_intra_only {
                if rc_mode as u32 == AOM_Q as u32 {
                    let q_val = qindex_to_q_safe(cq_level, bit_depth);
                    let dq = core_impl::compute_qdelta(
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
                    let dq = core_impl::compute_qdelta(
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
                    abq = core_impl::get_kf_active_quality(
                        luts,
                        (&raw const (*ppi).p_rc.kf_boost).read(),
                        avg_qk,
                        bit_depth,
                        res_idx,
                        rtc_mode,
                    );
                    if width * height <= 352 * 288 {
                        q_adj_factor -= 0.25f64;
                    }
                    let q_val = qindex_to_q_safe(abq, bit_depth);
                    abq += core_impl::compute_qdelta(
                        best_quality,
                        worst_quality,
                        q_val,
                        q_val * q_adj_factor,
                        bit_depth,
                        &qindex_to_q_safe,
                    );
                }
            } else if is_src_alt == 0 && (refresh_golden || refresh_alt) {
                let mut q0 = if (&raw const (*cpi).rc.frames_since_key).read() > 1 && avg_qi < awq {
                    avg_qi
                } else {
                    avg_qk
                };
                if rc_mode as u32 == AOM_CQ as u32 {
                    q0 = q0.max(cq_level);
                    abq = core_impl::get_gf_active_quality(
                        luts,
                        (&raw const (*ppi).p_rc.gfu_boost).read(),
                        (&raw const (*ppi).p_rc.gfu_boost_average).read(),
                        q0,
                        bit_depth,
                        res_idx,
                        rtc_mode,
                    ) * 15
                        / 16;
                } else if rc_mode as u32 == AOM_Q as u32 {
                    let q_val = qindex_to_q_safe(cq_level, bit_depth);
                    let factor = if refresh_alt { 0.40f64 } else { 0.50f64 };
                    let dq = core_impl::compute_qdelta(
                        best_quality,
                        worst_quality,
                        q_val,
                        q_val * factor,
                        bit_depth,
                        &qindex_to_q_safe,
                    );
                    abq = (cq_level + dq).max(best_quality);
                } else {
                    abq = core_impl::get_gf_active_quality(
                        luts,
                        (&raw const (*ppi).p_rc.gfu_boost).read(),
                        (&raw const (*ppi).p_rc.gfu_boost_average).read(),
                        q0,
                        bit_depth,
                        res_idx,
                        rtc_mode,
                    );
                }
            } else if rc_mode as u32 == AOM_Q as u32 {
                const DELTA_RATE: [f64; 16] = [
                    0.50, 1.0, 0.85, 1.0, 0.70, 1.0, 0.85, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                    0.0,
                ];
                let q_val = qindex_to_q_safe(cq_level, bit_depth);
                let rate_f =
                    DELTA_RATE[frame_number.wrapping_rem(FIXED_GF_INTERVAL as u32) as usize];
                let dq = core_impl::compute_qdelta(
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
            abq = crate::aom_dsp::aom_dsp_common::clamp(abq, best_quality, worst_quality);
            awq = crate::aom_dsp::aom_dsp_common::clamp(awq, abq, worst_quality);
            let bottom = abq;
            let mut qdelta = 0i32;
            if frame_type as i32 == KEY_FRAME as i32 && this_kf_forced == 0 && frame_number != 0 {
                qdelta = av1_compute_qdelta_by_rate(cpi, frame_type, awq, 2.0f64);
            } else if is_src_alt == 0 && (refresh_golden || refresh_alt) {
                qdelta = av1_compute_qdelta_by_rate(cpi, frame_type, awq, 1.75f64);
            }
            let mut top = (awq + qdelta).max(bottom);
            let q_vbr = if rc_mode as u32 == AOM_Q as u32 {
                abq
            } else if frame_type as i32 == KEY_FRAME as i32 && this_kf_forced != 0 {
                last_boosted
            } else {
                let mut q0 = av1_rc_regulate_q(cpi, this_frame_target, abq, awq, width, height);
                if q0 > top {
                    if this_frame_target >= max_frame_bandwidth {
                        top = q0;
                    } else {
                        q0 = top;
                    }
                }
                q0
            };
            top_index.write(top);
            bottom_index.write(bottom);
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
            q_vbr
        }
    } else {
        // rc_pick_q_and_bounds (and Q mode)
        c_assert!(
            !no_stats || (rc_mode as u32 == AOM_Q as u32 && update_type as i32 != ARF_UPDATE as i32),
            c"IMPLIES(has_no_stats_stage(cpi), cpi->oxcf.rc_cfg.mode == AOM_Q && gf_group->update_type[gf_index] != ARF_UPDATE)",
            c"upstream/aom/av1/encoder/ratectrl.c",
            2199,
            c"rc_pick_q_and_bounds"
        );
        let cq_level = core_impl::get_active_cq_level(
            rc_mode,
            (&raw const (*cpi).oxcf.rc_cfg.cq_level).read(),
            (&raw const (*cpi).rc.frames_to_key).read(),
            (&raw const (*ppi).p_rc.total_target_bits).read(),
            (&raw const (*ppi).p_rc.total_actual_bits).read(),
            is_intra_only,
            (&raw const (*cpi).superres_mode).read(),
            (&raw const (*cm).superres_scale_denominator).read() as i32,
        );
        let is_twopass_consume = is_stat_consumption_stage_twopass(cpi) != 0;
        let this_kf_forced = (&raw const (*ppi).p_rc.this_key_frame_forced).read();
        let last_boosted = (&raw const (*ppi).p_rc.last_boosted_qindex).read();
        let last_kf_q = (&raw const (*ppi).p_rc.last_kf_qindex).read();
        let last_kf_zm = (&raw const (*ppi).twopass.last_kfgroup_zeromotion_pct).read();
        let kf_zm = (&raw const (*ppi).twopass.kf_zeromotion_pct).read();
        let pyramid_level = (&raw const (*ppi).gf_group.layer_depth[gf_index as usize]).read();
        let refresh_golden = (&raw const (*cpi).refresh_frame.golden_frame).read();
        let refresh_alt = (&raw const (*cpi).refresh_frame.alt_ref_frame).read();
        let mut awq = (&raw const (*cpi).rc.active_worst_quality).read();

        if rc_mode as u32 == AOM_Q as u32 {
            let mut abq = if is_intra_only {
                let (b, w) = core_impl::get_intra_q_and_bounds(
                    luts,
                    width,
                    height,
                    cm_width,
                    cm_height,
                    bit_depth,
                    rtc_mode,
                    rc_mode,
                    (&raw const (*cpi).rc.frames_to_key).read(),
                    cq_level,
                    this_kf_forced,
                    last_boosted,
                    last_kf_q,
                    best_quality,
                    worst_quality,
                    (&raw const (*ppi).p_rc.kf_boost).read(),
                    (&raw const (*cpi).is_screen_content_type).read(),
                    is_twopass_consume,
                    last_kf_zm,
                    kf_zm,
                    (&raw const (*cpi).superres_mode).read(),
                    (&raw const (*cm).superres_scale_denominator).read() as i32,
                    awq,
                    &qindex_to_q_safe,
                );
                awq = w;
                b
            } else {
                core_impl::get_active_best_quality(
                    luts,
                    awq,
                    cq_level,
                    bit_depth,
                    cm_width,
                    cm_height,
                    rtc_mode,
                    rc_mode,
                    update_type,
                    (&raw const (*cm).tiles.large_scale).read(),
                    refresh_golden,
                    refresh_alt,
                    (&raw const (*cpi).rc.frames_since_key).read(),
                    (&raw const (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize]).read(),
                    (&raw const (*ppi).p_rc.gfu_boost).read(),
                    (&raw const (*ppi).p_rc.gfu_boost_average).read(),
                    (&raw const (*ppi).p_rc.arf_boost_factor).read(),
                    (&raw const (*ppi).p_rc.arf_q).read(),
                    pyramid_level,
                )
            };
            if cq_level > 0 {
                abq = abq.max(1);
            }
            let top = crate::aom_dsp::aom_dsp_common::clamp(awq, best_quality, worst_quality);
            let bottom = crate::aom_dsp::aom_dsp_common::clamp(abq, best_quality, worst_quality);
            top_index.write(top);
            bottom_index.write(bottom);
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
            bottom
        } else {
            let is_intrl_arf_boost = update_type as i32 == INTNL_ARF_UPDATE as i32;
            let mut abq = if is_intra_only {
                let (b, w) = core_impl::get_intra_q_and_bounds(
                    luts,
                    width,
                    height,
                    cm_width,
                    cm_height,
                    bit_depth,
                    rtc_mode,
                    rc_mode,
                    (&raw const (*cpi).rc.frames_to_key).read(),
                    cq_level,
                    this_kf_forced,
                    last_boosted,
                    last_kf_q,
                    best_quality,
                    worst_quality,
                    (&raw const (*ppi).p_rc.kf_boost).read(),
                    (&raw const (*cpi).is_screen_content_type).read(),
                    is_twopass_consume,
                    last_kf_zm,
                    kf_zm,
                    (&raw const (*cpi).superres_mode).read(),
                    (&raw const (*cm).superres_scale_denominator).read() as i32,
                    awq,
                    &qindex_to_q_safe,
                );
                awq = w;
                b
            } else {
                let b = if pyramid_level <= 1 || pyramid_level > MAX_ARF_LAYERS {
                    core_impl::get_active_best_quality(
                        luts,
                        awq,
                        cq_level,
                        bit_depth,
                        cm_width,
                        cm_height,
                        rtc_mode,
                        rc_mode,
                        update_type,
                        (&raw const (*cm).tiles.large_scale).read(),
                        refresh_golden,
                        refresh_alt,
                        (&raw const (*cpi).rc.frames_since_key).read(),
                        (&raw const (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize]).read(),
                        (&raw const (*ppi).p_rc.gfu_boost).read(),
                        (&raw const (*ppi).p_rc.gfu_boost_average).read(),
                        (&raw const (*ppi).p_rc.arf_boost_factor).read(),
                        (&raw const (*ppi).p_rc.arf_q).read(),
                        pyramid_level,
                    )
                } else {
                    let prev_abq = (&raw const (*ppi).p_rc.active_best_quality
                        [(pyramid_level - 1) as usize])
                        .read()
                        + 1;
                    let clamped_b = prev_abq.min(awq);
                    clamped_b + (awq - clamped_b) / 2
                };
                if (&raw const (*cpi).rc.is_src_frame_alt_ref).read() == 0
                    && (refresh_golden || refresh_alt || is_intrl_arf_boost)
                {
                    awq = (b + 3 * awq + 2) / 4;
                }
                b
            };
            // adjust_active_best_and_worst_quality
            abq -= (&raw const (*ppi).twopass.extend_minq).read() / 4;
            awq += (&raw const (*ppi).twopass.extend_maxq).read();
            if !is_intra_only || this_kf_forced == 0 || last_kf_zm < STATIC_MOTION_THRESH {
                let cur_gf_idx = (&raw const (*cpi).gf_frame_index).read() as usize;
                let rf = core_impl::frame_type_qdelta_rate_factor(
                    (&raw const (*ppi).gf_group.update_type[cur_gf_idx]).read(),
                    (&raw const (*ppi).gf_group.layer_depth[cur_gf_idx]).read(),
                );
                let gf_ft = (&raw const (*ppi).gf_group.frame_type[cur_gf_idx]).read();
                let qdelta = av1_compute_qdelta_by_rate(cpi, gf_ft, awq, rf);
                awq = (awq + qdelta).max(abq);
            }
            if (av1_superres_scaled(cm) != 0 || av1_resize_scaled(cm) != 0)
                && frame_is_kf_gf_arf(cpi) == 0
            {
                let qdelta = av1_compute_qdelta_by_rate(cpi, frame_type, abq, 2.0f64);
                abq = (abq + qdelta).max(best_quality);
            }
            abq = crate::aom_dsp::aom_dsp_common::clamp(abq, best_quality, worst_quality);
            awq = crate::aom_dsp::aom_dsp_common::clamp(awq, abq, worst_quality);

            // get_q
            let q_out = if is_intra_only
                && this_kf_forced == 0
                && kf_zm >= STATIC_KF_GROUP_THRESH
                && (&raw const (*cpi).rc.frames_to_key).read() > 1
            {
                abq
            } else if is_intra_only && this_kf_forced != 0 {
                let q0 = if last_kf_zm >= STATIC_MOTION_THRESH {
                    last_kf_q.min(last_boosted)
                } else {
                    last_boosted.min((abq + awq) / 2)
                };
                crate::aom_dsp::aom_dsp_common::clamp(q0, abq, awq)
            } else {
                let mut q0 = av1_rc_regulate_q(cpi, this_frame_target, abq, awq, width, height);
                if q0 > awq && this_frame_target < max_frame_bandwidth {
                    q0 = awq;
                }
                q0.max(abq)
            };
            if this_frame_target >= max_frame_bandwidth && q_out > awq {
                awq = q_out;
            }
            top_index.write(awq);
            bottom_index.write(abq);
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
            q_out
        }
    };
    if update_type as i32 == ARF_UPDATE as i32 {
        (&raw mut (*ppi).p_rc.arf_q).write(q);
    }
    q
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
        (&raw const (*cpi).oxcf.rc_cfg.mode).read(),
        (&raw const (*cpi).sf.hl_sf.recode_tolerance).read(),
        frame_target,
        (&raw const (*cpi).rc.max_frame_bandwidth).read(),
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
    let (this_target, sb64_target) = core_impl::compute_frame_target(
        target,
        is_scaled,
        (&raw const (*cpi).oxcf.rc_cfg.mode).read(),
        (&raw const (*cpi).oxcf.frm_dim_cfg.width).read(),
        (&raw const (*cpi).oxcf.frm_dim_cfg.height).read(),
        width,
        height,
    );
    (&raw mut (*cpi).rc.this_frame_target).write(this_target);
    (&raw mut (*cpi).rc.sb64_target_rate).write(sb64_target);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// (when `use_svc != 0`) allocated `svc.layer_context`.
pub unsafe extern "C-unwind" fn av1_rc_postencode_update(cpi: *mut AV1_COMP, bytes_used: u64) {
    let cm = &raw const (*cpi).common;
    let ppi = (&raw const (*cpi).ppi).read();
    let gf_idx = (&raw const (*cpi).gf_frame_index).read() as usize;
    let is_intrnl_arf =
        (&raw const (*ppi).gf_group.update_type[gf_idx]).read() as i32 == INTNL_ARF_UPDATE as i32;
    let qindex = (&raw const (*cm).quant_params.base_qindex).read();
    let width = (&raw const (*cm).width).read();
    let height = (&raw const (*cm).height).read();
    let frame_type = (&raw const (*cm).current_frame.frame_type).read();
    let projected = (bytes_used << 3) as i32;
    (&raw mut (*cpi).rc.projected_frame_size).write(projected);

    av1_rc_update_rate_correction_factors(cpi, 0, width, height);

    let bit_depth = (&raw const (*(&raw const (*cm).seq_params).read()).bit_depth).read();
    let rc_mode = (&raw const (*cpi).oxcf.rc_cfg.mode).read();
    if rc_mode as u32 == AOM_CBR as u32
        && frame_type as i32 != KEY_FRAME as i32
        && (&raw const (*cpi).sf.hl_sf.accurate_bit_estimate).read() != 0
    {
        let q = qindex_to_q_safe(qindex, bit_depth);
        let rec_sse = (&raw const (*cpi).rec_sse).read();
        let this_ratio = (projected as f64 * q / (rec_sse as f64).sqrt()) as i32;
        let cur_ratio = (&raw const (*cpi).rc.bit_est_ratio).read();
        let next_ratio = if cur_ratio == 0 {
            this_ratio
        } else {
            (7 * cur_ratio + this_ratio) / 8
        };
        (&raw mut (*cpi).rc.bit_est_ratio).write(next_ratio);
    }

    let refresh_golden = (&raw const (*cpi).refresh_frame.golden_frame).read();
    let refresh_alt = (&raw const (*cpi).refresh_frame.alt_ref_frame).read();
    let is_src_alt = (&raw const (*cpi).rc.is_src_frame_alt_ref).read();
    let use_svc = (&raw const (*ppi).use_svc).read();

    if frame_type as i32 == KEY_FRAME as i32 {
        (&raw mut (*ppi).p_rc.last_q[KEY_FRAME as usize]).write(qindex);
        let prev_avg = (&raw const (*ppi).p_rc.avg_frame_qindex[KEY_FRAME as usize]).read();
        (&raw mut (*ppi).p_rc.avg_frame_qindex[KEY_FRAME as usize])
            .write((3 * prev_avg + qindex + 2) >> 2);
        if (&raw const (*cpi).svc.spatial_layer_id).read() == 0 {
            (&raw mut (*cpi).rc.last_encoded_size_keyframe).write(projected);
            let tft = (&raw const (*cpi).rc.this_frame_target).read();
            (&raw mut (*cpi).rc.last_target_size_keyframe).write(tft);
        }
    } else if (use_svc != 0 && rc_mode as u32 == AOM_CBR as u32)
        || (&raw const (*cpi).rc.rtc_external_ratectrl).read() != 0
        || (is_src_alt == 0 && !(refresh_golden || is_intrnl_arf || refresh_alt))
    {
        (&raw mut (*ppi).p_rc.last_q[INTER_FRAME as usize]).write(qindex);
        let prev_avg = (&raw const (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize]).read();
        (&raw mut (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize])
            .write((3 * prev_avg + qindex + 2) >> 2);
        let ni_frames = (&raw const (*ppi).p_rc.ni_frames).read() + 1;
        let tot_q = (&raw const (*ppi).p_rc.tot_q).read() + qindex_to_q_safe(qindex, bit_depth);
        let ni_tot_qi = (&raw const (*cpi).rc.ni_tot_qi).read() + qindex;
        (&raw mut (*ppi).p_rc.ni_frames).write(ni_frames);
        (&raw mut (*ppi).p_rc.tot_q).write(tot_q);
        (&raw mut (*ppi).p_rc.avg_q).write(tot_q / ni_frames as f64);
        (&raw mut (*cpi).rc.ni_tot_qi).write(ni_tot_qi);
        (&raw mut (*cpi).rc.ni_av_qi).write(ni_tot_qi / ni_frames);
    }

    if qindex < (&raw const (*ppi).p_rc.last_boosted_qindex).read()
        || frame_type as i32 == KEY_FRAME as i32
        || ((&raw const (*ppi).p_rc.constrained_gf_group).read() == 0
            && (refresh_alt || is_intrnl_arf || (refresh_golden && is_src_alt == 0)))
    {
        (&raw mut (*ppi).p_rc.last_boosted_qindex).write(qindex);
    }
    if frame_type as i32 == KEY_FRAME as i32 {
        (&raw mut (*ppi).p_rc.last_kf_qindex).write(qindex);
    }

    // update_buffer_level
    let show_frame = (&raw const (*cm).show_frame).read();
    let avg_bw = (&raw const (*cpi).rc.avg_frame_bandwidth).read();
    let is_screen =
        (&raw const (*cpi).oxcf.tune_cfg.content).read() as u32 == AOM_CONTENT_SCREEN as u32;
    let next_buf = core_impl::next_buffer_level(
        (&raw const (*ppi).p_rc.bits_off_target).read(),
        (&raw const (*ppi).p_rc.maximum_buffer_size).read(),
        show_frame,
        avg_bw,
        projected,
        is_screen,
    );
    (&raw mut (*ppi).p_rc.bits_off_target).write(next_buf);
    (&raw mut (*ppi).p_rc.buffer_level).write(next_buf);
    if use_svc != 0 {
        let cur_tl = (&raw const (*cpi).svc.temporal_layer_id).read();
        let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
        let sl = (&raw const (*cpi).svc.spatial_layer_id).read();
        let lc_base = (&raw const (*cpi).svc.layer_context).read();
        for tl in (cur_tl + 1)..num_tl {
            let lc = lc_base.add((sl * num_tl + tl) as usize);
            let lbuf = core_impl::next_layer_buffer_level(
                (&raw const (*lc).p_rc.bits_off_target).read(),
                (&raw const (*lc).p_rc.maximum_buffer_size).read(),
                (&raw const (*lc).target_bandwidth).read(),
                (&raw const (*lc).framerate).read(),
                projected,
                is_screen,
            );
            (&raw mut (*lc).p_rc.bits_off_target).write(lbuf);
            (&raw mut (*lc).p_rc.buffer_level).write(lbuf);
        }
    }

    (&raw mut (*cpi).rc.prev_avg_frame_bandwidth).write(avg_bw);
    if av1_superres_scaled(cm) != 0 || av1_resize_scaled(cm) != 0 {
        let tft = (&raw const (*cpi).rc.this_frame_target).read();
        let factor = core_impl::resize_rate_factor(
            (&raw const (*cpi).oxcf.frm_dim_cfg.width).read(),
            (&raw const (*cpi).oxcf.frm_dim_cfg.height).read(),
            width,
            height,
        );
        (&raw mut (*cpi).rc.this_frame_target).write(
            crate::aom_dsp::aom_dsp_common::saturate_cast_double_to_int(tft as f64 / factor),
        );
    }
    if frame_type as i32 != KEY_FRAME as i32 {
        let rt = (&raw const (*ppi).p_rc.rolling_target_bits).read() as i64;
        let ra = (&raw const (*ppi).p_rc.rolling_actual_bits).read() as i64;
        let tft = (&raw const (*cpi).rc.this_frame_target).read() as i64;
        (&raw mut (*ppi).p_rc.rolling_target_bits).write(((rt * 3 + tft + 2) >> 2) as i32);
        (&raw mut (*ppi).p_rc.rolling_actual_bits)
            .write(((ra * 3 + projected as i64 + 2) >> 2) as i32);
    }
    let tot_act = (&raw const (*ppi).p_rc.total_actual_bits).read() + projected as i64;
    let tot_tgt = (&raw const (*ppi).p_rc.total_target_bits).read()
        + if show_frame != 0 { avg_bw as i64 } else { 0 };
    (&raw mut (*ppi).p_rc.total_actual_bits).write(tot_act);
    (&raw mut (*ppi).p_rc.total_target_bits).write(tot_tgt);

    if is_altref_enabled(
        (&raw const (*cpi).oxcf.gf_cfg.lag_in_frames).read(),
        (&raw const (*cpi).oxcf.gf_cfg.enable_auto_arf).read(),
    ) != 0
        && refresh_alt
        && frame_type as i32 != KEY_FRAME as i32
        && frame_is_sframe(cm) == 0
    {
        (&raw mut (*cpi).rc.frames_since_golden).write(0);
    } else if refresh_golden || is_src_alt != 0 {
        (&raw mut (*cpi).rc.frames_since_golden).write(0);
    } else if show_frame != 0 {
        let fsg = (&raw const (*cpi).rc.frames_since_golden).read();
        (&raw mut (*cpi).rc.frames_since_golden).write(fsg + 1);
    }

    if frame_type as i32 == KEY_FRAME as i32 {
        (&raw mut (*cpi).rc.frames_since_key).write(0);
        (&raw mut (*cpi).rc.frames_since_scene_change).write(0);
    }
    if refresh_golden {
        (&raw mut (*cpi).rc.frame_num_last_gf_refresh)
            .write((&raw const (*cm).current_frame.frame_number).read() as i32);
    }
    let fne = (&raw const (*cpi).rc.frame_number_encoded).read();
    if (&raw const (*cpi).rc.frame_source_sad).read() < 10000 {
        (&raw mut (*cpi).rc.last_frame_low_source_sad).write(fne);
    }
    (&raw mut (*cpi).rc.prev_coded_width).write(width);
    (&raw mut (*cpi).rc.prev_coded_height).write(height);
    (&raw mut (*cpi).rc.frame_number_encoded).write(fne.wrapping_add(1));
    (&raw mut (*cpi).rc.prev_frame_is_dropped).write(0);
    (&raw mut (*cpi).rc.drop_count_consec).write(0);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// (when `use_svc != 0`) allocated `svc.layer_context`.
pub unsafe extern "C-unwind" fn av1_rc_postencode_update_drop_frame(cpi: *mut AV1_COMP) {
    let ppi = (&raw const (*cpi).ppi).read();
    let avg_bw = (&raw const (*cpi).rc.avg_frame_bandwidth).read();
    let use_svc = (&raw const (*ppi).use_svc).read();
    let is_screen =
        (&raw const (*cpi).oxcf.tune_cfg.content).read() as u32 == AOM_CONTENT_SCREEN as u32;
    let next_buf = core_impl::next_buffer_level(
        (&raw const (*ppi).p_rc.bits_off_target).read(),
        (&raw const (*ppi).p_rc.maximum_buffer_size).read(),
        (&raw const (*cpi).common.show_frame).read(),
        avg_bw,
        0,
        is_screen,
    );
    (&raw mut (*ppi).p_rc.bits_off_target).write(next_buf);
    (&raw mut (*ppi).p_rc.buffer_level).write(next_buf);
    if use_svc != 0 {
        let cur_tl = (&raw const (*cpi).svc.temporal_layer_id).read();
        let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
        let sl = (&raw const (*cpi).svc.spatial_layer_id).read();
        let lc_base = (&raw const (*cpi).svc.layer_context).read();
        for tl in (cur_tl + 1)..num_tl {
            let lc = lc_base.add((sl * num_tl + tl) as usize);
            let lbuf = core_impl::next_layer_buffer_level(
                (&raw const (*lc).p_rc.bits_off_target).read(),
                (&raw const (*lc).p_rc.maximum_buffer_size).read(),
                (&raw const (*lc).target_bandwidth).read(),
                (&raw const (*lc).framerate).read(),
                0,
                is_screen,
            );
            (&raw mut (*lc).p_rc.bits_off_target).write(lbuf);
            (&raw mut (*lc).p_rc.buffer_level).write(lbuf);
        }
    }
    (&raw mut (*cpi).rc.rc_2_frame).write(0);
    (&raw mut (*cpi).rc.rc_1_frame).write(0);
    (&raw mut (*cpi).rc.prev_avg_frame_bandwidth).write(avg_bw);
    (&raw mut (*cpi).rc.prev_coded_width).write((&raw const (*cpi).common.width).read());
    (&raw mut (*cpi).rc.prev_coded_height).write((&raw const (*cpi).common.height).read());
    (&raw mut (*cpi).rc.prev_frame_is_dropped).write(1);
    if (&raw const (*cpi).rc.high_source_sad).read() != 0 {
        (&raw mut (*cpi).rc.avg_source_sad).write(0);
    }
    let num_sl = (&raw const (*cpi).svc.number_spatial_layers).read();
    let sl_id = (&raw const (*cpi).svc.spatial_layer_id).read();
    if use_svc != 0 && num_sl > 1 {
        (&raw mut (*cpi).svc.last_layer_dropped[sl_id as usize]).write(true);
        (&raw mut (*cpi).svc.drop_spatial_layer[sl_id as usize]).write(true);
    }
    if sl_id == num_sl - 1 {
        (&raw mut (*cpi).svc.prev_number_spatial_layers).write(num_sl);
    }
    let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
    (&raw mut (*cpi).svc.prev_number_temporal_layers).write(num_tl);
}

// SAFETY: caller guarantees `rc` points to a valid `RATE_CONTROL`.
pub unsafe extern "C-unwind" fn av1_compute_qdelta(
    rc: *const RATE_CONTROL,
    qstart: f64,
    qtarget: f64,
    bit_depth: aom_bit_depth_t,
) -> i32 {
    core_impl::compute_qdelta(
        (&raw const (*rc).best_quality).read(),
        (&raw const (*rc).worst_quality).read(),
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
    let base_bits_per_mb = av1_rc_bits_per_mb(cpi, frame_type, qindex, 1.0f64, 0);
    let target_bits_per_mb = (rate_target_ratio * base_bits_per_mb as f64) as i32;
    let target_index = core_impl::find_qindex_by_rate(
        target_bits_per_mb,
        (&raw const (*cpi).rc.best_quality).read(),
        (&raw const (*cpi).rc.worst_quality).read(),
        |qi| av1_rc_bits_per_mb(cpi, frame_type, qi, 1.0f64, 0),
    );
    target_index - qindex
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_rc_update_framerate(
    cpi: *mut AV1_COMP,
    width: i32,
    height: i32,
) {
    let ppi = (&raw const (*cpi).ppi).read();
    let mbs = av1_get_MBs(width, height);
    let framerate = (&raw const (*cpi).framerate).read();
    let (avg_bw, min_bw, max_bw) = core_impl::compute_framerate_bandwidths(
        (&raw const (*cpi).oxcf.rc_cfg.target_bandwidth).read(),
        framerate,
        (&raw const (*cpi).oxcf.rc_cfg.vbrmin_section).read(),
        (&raw const (*cpi).oxcf.rc_cfg.vbrmax_section).read(),
        mbs,
    );
    let (min_gf, max_gf, static_max) = core_impl::compute_gf_interval_range(
        (&raw const (*cpi).oxcf.gf_cfg.min_gf_interval).read(),
        (&raw const (*cpi).oxcf.gf_cfg.max_gf_interval).read(),
        (&raw const (*cpi).oxcf.frm_dim_cfg.width).read(),
        (&raw const (*cpi).oxcf.frm_dim_cfg.height).read(),
        framerate,
        (&raw const (*ppi).lap_enabled).read() != 0,
    );
    (&raw mut (*cpi).rc.avg_frame_bandwidth).write(avg_bw);
    (&raw mut (*cpi).rc.min_frame_bandwidth).write(min_bw);
    (&raw mut (*cpi).rc.max_frame_bandwidth).write(max_bw);
    (&raw mut (*cpi).rc.min_gf_interval).write(min_gf);
    (&raw mut (*cpi).rc.max_gf_interval).write(max_gf);
    (&raw mut (*cpi).rc.static_scene_max_gf_interval).write(static_max);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_set_target_rate(cpi: *mut AV1_COMP, width: i32, height: i32) {
    let mut target_rate = (&raw const (*cpi).rc.base_frame_target).read();
    let rc_mode = (&raw const (*cpi).oxcf.rc_cfg.mode).read();
    if rc_mode as u32 == AOM_VBR as u32 || rc_mode as u32 == AOM_CQ as u32 {
        let ppi = (&raw const (*cpi).ppi).read();
        let total_stats =
            (&raw const (*(&raw const (*ppi).twopass.stats_buf_ctx).read()).total_stats).read();
        let stats_count = if total_stats.is_null() {
            0.0f64
        } else {
            (&raw const (*total_stats).count).read()
        };
        let (adj_target, fast_extra) = core_impl::compute_vbr_rate_correction(
            target_rate,
            (&raw const (*ppi).p_rc.vbr_bits_off_target).read(),
            (&raw const (*ppi).p_rc.vbr_bits_off_target_fast).read(),
            stats_count,
            (&raw const (*cpi).common.current_frame.frame_number).read(),
            frame_is_kf_gf_arf(cpi) != 0,
            (&raw const (*cpi).rc.is_src_frame_alt_ref).read(),
            (&raw const (*cpi).rc.avg_frame_bandwidth).read(),
        );
        target_rate = adj_target;
        if let Some(extra) = fast_extra {
            (&raw mut (*cpi).rc.frame_level_fast_extra_bits).write(extra);
            (&raw mut (*cpi).do_update_vbr_bits_off_target_fast).write(1);
        }
    }
    av1_rc_set_frame_target(cpi, target_rate, width, height);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_calc_pframe_target_size_one_pass_vbr(
    cpi: *const AV1_COMP,
    frame_update_type: FRAME_UPDATE_TYPE,
) -> i32 {
    let ppi = (&raw const (*cpi).ppi).read();
    core_impl::calc_pframe_target_one_pass_vbr(
        is_one_pass_rt_lag_params(cpi) != 0,
        frame_update_type,
        (&raw const (*cpi).rc.avg_frame_bandwidth).read(),
        (&raw const (*ppi).p_rc.baseline_gf_interval).read(),
        (&raw const (*cpi).rc.min_frame_bandwidth).read(),
        (&raw const (*cpi).rc.max_frame_bandwidth).read(),
        (&raw const (*cpi).oxcf.rc_cfg.max_inter_bitrate_pct).read(),
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`.
pub unsafe extern "C-unwind" fn av1_calc_iframe_target_size_one_pass_vbr(
    cpi: *const AV1_COMP,
) -> i32 {
    let avg_bw = (&raw const (*cpi).rc.avg_frame_bandwidth).read();
    core_impl::clamp_iframe_target_size(
        avg_bw as i64 * 25i64,
        avg_bw,
        (&raw const (*cpi).rc.max_frame_bandwidth).read(),
        (&raw const (*cpi).oxcf.rc_cfg.max_intra_bitrate_pct).read(),
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// (when `use_svc != 0`) allocated `svc.layer_context`.
pub unsafe extern "C-unwind" fn av1_calc_pframe_target_size_one_pass_cbr(
    cpi: *const AV1_COMP,
    frame_update_type: FRAME_UPDATE_TYPE,
) -> i32 {
    let ppi = (&raw const (*cpi).ppi).read();
    let svc_avg = if (&raw const (*ppi).use_svc).read() != 0 {
        let layer = (&raw const (*cpi).svc.spatial_layer_id).read()
            * (&raw const (*cpi).svc.number_temporal_layers).read()
            + (&raw const (*cpi).svc.temporal_layer_id).read();
        let lc = (&raw const (*cpi).svc.layer_context)
            .read()
            .add(layer as usize);
        Some((&raw const (*lc).avg_frame_size).read())
    } else {
        None
    };
    core_impl::calc_pframe_target_one_pass_cbr(
        is_one_pass_rt_lag_params(cpi) != 0,
        (&raw const (*cpi).refresh_frame.alt_ref_frame).read(),
        (&raw const (*cpi).refresh_frame.golden_frame).read(),
        (&raw const (*ppi).p_rc.optimal_buffer_level).read(),
        (&raw const (*ppi).p_rc.buffer_level).read(),
        (&raw const (*cpi).rc.avg_frame_bandwidth).read(),
        (&raw const (*ppi).p_rc.baseline_gf_interval).read(),
        (&raw const (*cpi).oxcf.rc_cfg.gf_cbr_boost_pct).read(),
        frame_update_type,
        svc_avg,
        (&raw const (*cpi).oxcf.rc_cfg.under_shoot_pct).read(),
        (&raw const (*cpi).oxcf.rc_cfg.over_shoot_pct).read(),
        (&raw const (*cpi).oxcf.rc_cfg.max_inter_bitrate_pct).read(),
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_calc_iframe_target_size_one_pass_cbr(
    cpi: *const AV1_COMP,
) -> i32 {
    let ppi = (&raw const (*cpi).ppi).read();
    core_impl::calc_iframe_target_one_pass_cbr(
        (&raw const (*cpi).common.current_frame.frame_number).read(),
        (&raw const (*ppi).p_rc.starting_buffer_level).read(),
        (&raw const (*cpi).svc.number_temporal_layers).read(),
        (&raw const (*cpi).framerate).read(),
        (&raw const (*cpi).rc.frames_since_key).read(),
        (&raw const (*cpi).rc.avg_frame_bandwidth).read(),
        (&raw const (*cpi).rc.max_frame_bandwidth).read(),
        (&raw const (*cpi).oxcf.rc_cfg.max_intra_bitrate_pct).read(),
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// (when `use_svc != 0`) allocated `svc.layer_context`.
unsafe fn set_baseline_gf_interval_shim(cpi: *mut AV1_COMP, frame_type: FRAME_TYPE) {
    let ppi = (&raw const (*cpi).ppi).read();
    let aq_mode = (&raw const (*cpi).oxcf.q_cfg.aq_mode).read();
    let cr_pct = if aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
        (&raw const (*(&raw const (*cpi).cyclic_refresh).read()).percent_refresh).read()
    } else {
        10
    };
    let mut interval = core_impl::compute_golden_update(
        aq_mode,
        cr_pct,
        (&raw const (*cpi).sf.rt_sf.gf_length_lvl).read(),
        (&raw const (*cpi).rc.avg_frame_low_motion).read(),
    );
    let frames_to_key = (&raw const (*cpi).rc.frames_to_key).read();
    let auto_key = (&raw const (*cpi).oxcf.kf_cfg.auto_key).read();
    if interval > frames_to_key && auto_key {
        interval = frames_to_key;
    }
    let mut gfu_boost = DEFAULT_GF_BOOST_RT;
    let mut constrained = i32::from(interval >= frames_to_key && auto_key);
    if (&raw const (*ppi).use_svc).read() != 0 {
        interval = MAX_STATIC_GF_GROUP_LENGTH - 1;
        gfu_boost = 1;
        constrained = 0;
        let num_layers = (&raw const (*cpi).svc.number_spatial_layers).read()
            * (&raw const (*cpi).svc.number_temporal_layers).read();
        let lc_base = (&raw const (*cpi).svc.layer_context).read();
        for layer in 0..num_layers as usize {
            let lc = lc_base.add(layer);
            (&raw mut (*lc).p_rc.baseline_gf_interval).write(interval);
            (&raw mut (*lc).p_rc.gfu_boost).write(gfu_boost);
            (&raw mut (*lc).p_rc.constrained_gf_group).write(constrained);
            (&raw mut (*lc).rc.frames_till_gf_update_due).write(interval);
            (&raw mut (*lc).group_index).write(0);
        }
    }
    (&raw mut (*ppi).p_rc.baseline_gf_interval).write(interval);
    (&raw mut (*ppi).p_rc.gfu_boost).write(gfu_boost);
    (&raw mut (*ppi).p_rc.constrained_gf_group).write(constrained);
    (&raw mut (*cpi).rc.frames_till_gf_update_due).write(interval);
    (&raw mut (*cpi).gf_frame_index).write(0);
    (&raw mut (*ppi).gf_group.size).write(interval);
    (&raw mut (*ppi).gf_group.update_type[0]).write(if frame_type as i32 == KEY_FRAME as i32 {
        KF_UPDATE as FRAME_UPDATE_TYPE
    } else {
        GF_UPDATE as FRAME_UPDATE_TYPE
    });
    (&raw mut (*ppi).gf_group.refbuf_state[0]).write(if frame_type as i32 == KEY_FRAME as i32 {
        REFBUF_RESET as REFBUF_STATE
    } else {
        REFBUF_UPDATE as REFBUF_STATE
    });
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_adjust_gf_refresh_qp_one_pass_rt(cpi: *mut AV1_COMP) {
    if is_frame_resize_pending(cpi) != 0 || (&raw const (*cpi).rc.high_source_sad).read() != 0 {
        return;
    }
    let ppi = (&raw const (*cpi).ppi).read();
    let avg_qp = (&raw const (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize]).read();
    let f_due = (&raw const (*cpi).rc.frames_till_gf_update_due).read();
    let base_gf = (&raw const (*ppi).p_rc.baseline_gf_interval).read();
    let frame_num = (&raw const (*cpi).common.current_frame.frame_number).read();
    let last_gf = (&raw const (*cpi).rc.frame_num_last_gf_refresh).read() as u32;
    let base_qindex = (&raw const (*cpi).common.quant_params.base_qindex).read();
    let avg_low_m = (&raw const (*cpi).rc.avg_frame_low_motion).read();
    let gld_idx = (&raw const (*ppi).rtc_ref.gld_idx_1layer).read() as usize;

    let mut gf_update_changed = false;
    if frame_num.wrapping_sub(last_gf) < FIXED_GF_INTERVAL_RT as u32
        && f_due == 1
        && base_qindex > avg_qp
    {
        (&raw mut (*ppi).rtc_ref.refresh[gld_idx]).write(0);
        (&raw mut (*cpi).refresh_frame.golden_frame).write(false);
        gf_update_changed = true;
    } else if f_due <= base_gf - 10
        && (base_qindex < 87 * avg_qp / 100 || (avg_low_m != 0 && avg_low_m < 20))
    {
        (&raw mut (*ppi).rtc_ref.refresh[gld_idx]).write(1);
        (&raw mut (*cpi).refresh_frame.golden_frame).write(true);
        gf_update_changed = true;
    }
    if gf_update_changed {
        set_baseline_gf_interval_shim(cpi, INTER_FRAME as FRAME_TYPE);
        let mut refresh_mask = 0i32;
        for i in 0..INTER_REFS_PER_FRAME as usize {
            let map_idx = (&raw const (*ppi).rtc_ref.ref_idx[i]).read();
            refresh_mask |= (&raw const (*ppi).rtc_ref.refresh[map_idx as usize]).read() << map_idx;
        }
        (&raw mut (*cpi).common.current_frame.refresh_frame_flags).write(refresh_mask);
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_set_rtc_reference_structure_one_layer(
    cpi: *mut AV1_COMP,
    gf_update: i32,
) {
    let ppi = (&raw const (*cpi).ppi).read();
    let frame_number = if (&raw const (*cpi).oxcf.rc_cfg.drop_frames_water_mark).read() != 0 {
        (&raw const (*cpi).rc.frame_number_encoded).read()
    } else {
        (&raw const (*cpi).common.current_frame.frame_number).read()
    };
    let plan = core_impl::compute_rtc_ref_structure_one_layer(
        frame_number,
        (&raw const (*cpi).sf.rt_sf.sad_based_adp_altref_lag).read(),
        (&raw const (*cpi).rc.avg_source_sad).read(),
        (&raw const (*cpi).sf.rt_sf.force_only_last_ref).read(),
        (&raw const (*cpi).sf.rt_sf.ref_frame_comp_nonrd[1]).read(),
        gf_update,
        (&raw const (*cpi).common.current_frame.frame_type).read(),
    );
    (&raw mut (*cpi).ext_flags.refresh_frame.update_pending).write(true);
    (&raw mut (*cpi).ext_flags.ref_frame_flags).write(plan.ref_frame_flags);
    (&raw mut (*cpi).ext_flags.refresh_frame.last_frame).write(true);
    (&raw mut (*cpi).ext_flags.refresh_frame.golden_frame).write(plan.golden_frame_refresh);
    (&raw mut (*cpi).ext_flags.refresh_frame.alt_ref_frame).write(false);
    (&raw mut (*ppi).rtc_ref.ref_idx).write(plan.ref_idx);
    (&raw mut (*ppi).rtc_ref.refresh).write(plan.refresh);
    (&raw mut (*ppi).rtc_ref.gld_idx_1layer).write(plan.gld_idx_1layer);
    (&raw mut (*cpi).rt_reduce_num_ref_buffers).write(plan.rt_reduce_num_ref_buffers);
}

// SAFETY: caller guarantees `cpi` and `frame_input` point to valid structures, `ppi` is
// valid, `common.error` has an active jump buffer, and source/last_source Y planes cover
// the frame dimensions.
pub unsafe extern "C-unwind" fn av1_rc_scene_detection_onepass_rt(
    cpi: *mut AV1_COMP,
    frame_input: *const EncodeFrameInput,
) {
    let cm = &raw mut (*cpi).common;
    let ppi = (&raw const (*cpi).ppi).read();
    let unscaled_src = (&raw const (*frame_input).source).read();
    let unscaled_last_src = (&raw const (*frame_input).last_source).read();
    let num_sl = (&raw const (*cpi).svc.number_spatial_layers).read();
    let (width, height) = if num_sl > 1 {
        (
            (&raw const (*cpi).oxcf.frm_dim_cfg.width).read(),
            (&raw const (*cpi).oxcf.frm_dim_cfg.height).read(),
        )
    } else {
        (
            (&raw const (*cm).width).read(),
            (&raw const (*cm).height).read(),
        )
    };
    let render_w = (&raw const (*cm).render_width).read();
    let render_h = (&raw const (*cm).render_height).read();
    let is_rt_lag = is_one_pass_rt_lag_params(cpi) != 0;
    if width != render_w
        || height != render_h
        || num_sl > 1
        || unscaled_src.is_null()
        || unscaled_last_src.is_null()
        || is_rt_lag
    {
        aom_free((&raw const (*cpi).src_sad_blk_64x64).read().cast());
        (&raw mut (*cpi).src_sad_blk_64x64).write(ptr::null_mut());
        (&raw mut (*cpi).src_sad_blk_alloc_size).write(0);
    }
    if unscaled_src.is_null() || unscaled_last_src.is_null() {
        return;
    }
    let mut src_y = (&raw const (*unscaled_src).c2rust_unnamed_4.c2rust_unnamed.y_buffer).read();
    let src_ystride = (&raw const (*unscaled_src).c2rust_unnamed_3.c2rust_unnamed.y_stride).read();
    let src_width = (&raw const (*unscaled_src).c2rust_unnamed.c2rust_unnamed.y_width).read();
    let src_height = (&raw const (*unscaled_src).c2rust_unnamed_0.c2rust_unnamed.y_height).read();
    let mut last_src_y = (&raw const (*unscaled_last_src)
        .c2rust_unnamed_4
        .c2rust_unnamed
        .y_buffer)
        .read();
    let last_src_ystride = (&raw const (*unscaled_last_src)
        .c2rust_unnamed_3
        .c2rust_unnamed
        .y_stride)
        .read();
    let last_src_width =
        (&raw const (*unscaled_last_src).c2rust_unnamed.c2rust_unnamed.y_width).read();
    let last_src_height = (&raw const (*unscaled_last_src)
        .c2rust_unnamed_0
        .c2rust_unnamed
        .y_height)
        .read();
    if src_width != last_src_width || src_height != last_src_height {
        aom_free((&raw const (*cpi).src_sad_blk_64x64).read().cast());
        (&raw mut (*cpi).src_sad_blk_64x64).write(ptr::null_mut());
        (&raw mut (*cpi).src_sad_blk_alloc_size).write(0);
        return;
    }

    (&raw mut (*cpi).rc.high_source_sad).write(0);
    (&raw mut (*cpi).rc.percent_blocks_with_motion).write(0);
    (&raw mut (*cpi).rc.max_block_source_sad).write(0);
    let prev_avg = (&raw const (*cpi).rc.avg_source_sad).read();
    (&raw mut (*cpi).rc.prev_avg_source_sad).write(prev_avg);

    let (num_mi_cols, num_mi_rows) = if num_sl > 1 {
        (size_in_mi(src_width), size_in_mi(src_height))
    } else {
        (
            (&raw const (*cm).mi_params.mi_cols).read(),
            (&raw const (*cm).mi_params.mi_rows).read(),
        )
    };
    let content = (&raw const (*cpi).oxcf.tune_cfg.content).read();
    let is_screen = content as u32 == AOM_CONTENT_SCREEN as u32;
    let cm_w = (&raw const (*cm).width).read();
    let cm_h = (&raw const (*cm).height).read();
    let framerate = (&raw const (*cpi).framerate).read();
    let min_thresh: u32 = if (&raw const (*cpi).sf.rt_sf.higher_thresh_scene_detection).read() != 0
    {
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
    let thresh: i32 = if (cm_w * cm_h <= 320 * 240 && framerate < 10.0f64) || is_screen {
        5
    } else {
        6
    };
    let seq_params = (&raw const (*cm).seq_params).read();
    let sb_size_by_mb = if (&raw const (*seq_params).sb_size).read() as i32 == BLOCK_128X128 as i32
    {
        (&raw const (*seq_params).mib_size).read() >> 1
    } else {
        (&raw const (*seq_params).mib_size).read()
    };
    let sb_cols = (num_mi_cols + sb_size_by_mb - 1) / sb_size_by_mb;
    let sb_rows = (num_mi_rows + sb_size_by_mb - 1) / sb_size_by_mb;
    let border = i32::from(
        (&raw const (*cpi).rc.prev_frame_is_dropped).read() != 0
            || (&raw const (*cpi).svc.number_temporal_layers).read() > 1,
    );
    if width == render_w && height == render_h && num_sl == 1 && !is_rt_lag {
        let want = sb_cols * sb_rows;
        if (&raw const (*cpi).src_sad_blk_alloc_size).read() != want {
            aom_free((&raw const (*cpi).src_sad_blk_64x64).read().cast());
            let err = (&raw const (*cm).error).read();
            c_assert!(
                (&raw const (*err).setjmp).read() != 0,
                c"((cm)->error)->setjmp",
                c"upstream/aom/av1/encoder/ratectrl.c",
                3370,
                c"av1_rc_scene_detection_onepass_rt"
            );
            let ptr_sad = aom_calloc(want as usize, size_of::<u64>()) as *mut u64;
            (&raw mut (*cpi).src_sad_blk_64x64).write(ptr_sad);
            if ptr_sad.is_null() {
                if cfg!(debug_assertions) {
                    aom_internal_error(
                        err,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->src_sad_blk_64x64 at %s:%d\0" as *const u8
                            as *const core::ffi::c_char,
                        b"upstream/aom/av1/encoder/ratectrl.c\0" as *const u8
                            as *const core::ffi::c_char,
                        3370,
                    );
                } else {
                    aom_internal_error(
                        err,
                        AOM_CODEC_MEM_ERROR,
                        b"Failed to allocate cpi->src_sad_blk_64x64\0" as *const u8
                            as *const core::ffi::c_char,
                    );
                }
            }
            (&raw mut (*cpi).src_sad_blk_alloc_size).write(want);
        }
    }

    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let mi_rows = (&raw const (*cm).mi_params.mi_rows).read();
    let active_map_enabled = (&raw const (*cpi).active_map.enabled).read() != 0
        && (&raw const (*cpi).rc.percent_blocks_inactive).read() > 0;
    let active_map_slice = if active_map_enabled {
        Some(slice::from_raw_parts(
            (&raw const (*cpi).active_map.map).read(),
            (mi_rows * mi_cols) as usize,
        ))
    } else {
        None
    };
    let sdf64 = (&raw const (*ppi).fn_ptr[BLOCK_64X64 as usize].sdf)
        .read()
        .expect("non-null function pointer");
    let sad_blk_ptr = (&raw const (*cpi).src_sad_blk_64x64).read();

    let mut avg_sad = 0u64;
    let mut num_samples = 0i32;
    let mut num_zero_temp_sad = 0i32;
    let mut max_block_sad = 0u64;
    for sbi_row in 0..(sb_rows - border) {
        for sbi_col in 0..sb_cols {
            let block_active = match active_map_slice {
                Some(am) => core_impl::block_is_active(am, mi_cols, mi_rows, sbi_col, sbi_row),
                None => true,
            };
            let tmp_sad = if block_active {
                sdf64(src_y, src_ystride, last_src_y, last_src_ystride) as u64
            } else {
                0u64
            };
            if !sad_blk_ptr.is_null() {
                sad_blk_ptr
                    .offset((sbi_col + sbi_row * sb_cols) as isize)
                    .write(tmp_sad);
            }
            avg_sad = avg_sad.wrapping_add(tmp_sad);
            num_samples += 1;
            if tmp_sad == 0 {
                num_zero_temp_sad += 1;
            }
            if tmp_sad > max_block_sad {
                max_block_sad = tmp_sad;
            }
            src_y = src_y.offset(64);
            last_src_y = last_src_y.offset(64);
        }
        src_y = src_y.offset(((src_ystride << 6) - (sb_cols << 6)) as isize);
        last_src_y = last_src_y.offset(((last_src_ystride << 6) - (sb_cols << 6)) as isize);
    }
    (&raw mut (*cpi).rc.max_block_source_sad).write(max_block_sad);

    if num_samples > 0 {
        avg_sad = avg_sad.wrapping_div(num_samples as u64);
    }
    let thresh_zero = if avg_sad > 8u32.wrapping_mul(min_thresh) as u64 {
        3 * (num_samples >> 2)
    } else {
        num_samples >> 1
    };
    let cur_avg_sad = (&raw const (*cpi).rc.avg_source_sad).read();
    let high_sad_thresh = min_thresh.max(cur_avg_sad.wrapping_mul(thresh as u64) as u32) as u64;
    let high_source_sad = i32::from(
        avg_sad > high_sad_thresh
            && (&raw const (*cpi).rc.frames_since_key).read() > 1 + num_sl
            && num_zero_temp_sad < thresh_zero,
    );
    (&raw mut (*cpi).rc.high_source_sad).write(high_source_sad);
    let new_avg_sad = (3u64.wrapping_mul(cur_avg_sad).wrapping_add(avg_sad)) >> 2;
    (&raw mut (*cpi).rc.avg_source_sad).write(new_avg_sad);
    (&raw mut (*cpi).rc.frame_source_sad).write(avg_sad);
    if num_samples > 0 {
        (&raw mut (*cpi).rc.percent_blocks_with_motion)
            .write((num_samples - num_zero_temp_sad) * 100 / num_samples);
    }
    if avg_sad > 0 {
        (&raw mut (*cpi).rc.static_since_last_scene_change).write(0);
    }
    if high_source_sad != 0 {
        (&raw mut (*cpi).rc.frames_since_scene_change).write(0);
        (&raw mut (*cpi).rc.static_since_last_scene_change).write(1);
    }

    let scale = if src_width * src_height > 1920 * 1080 {
        30
    } else {
        10
    };
    let thresh_high_motion = (scale * 64 * 64) as u64;
    let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
    let tl_id = (&raw const (*cpi).svc.temporal_layer_id).read();
    if tl_id == 0 && (&raw const (*cpi).rc.drop_count_consec).read() < 3 {
        let mut high_motion_screen = 0i32;
        if (&raw const (*cpi).oxcf.speed).read() >= 11
            && !is_rt_lag
            && is_screen
            && (&raw const (*cpi).rc.num_col_blscroll_last_tl0).read() < 5
            && (&raw const (*cpi).rc.num_row_blscroll_last_tl0).read() < 5
            && (&raw const (*cpi).rc.percent_blocks_with_motion).read() > 40
            && prev_avg > thresh_high_motion
            && new_avg_sad > thresh_high_motion
            && (&raw const (*cpi).rc.frame_number_encoded)
                .read()
                .wrapping_sub((&raw const (*cpi).rc.last_frame_low_source_sad).read())
                > 12
            && (&raw const (*cpi).rc.avg_frame_low_motion).read() < 60
            && src_width >= 1280
            && src_height >= 720
        {
            high_motion_screen = 1;
            if (&raw const (*seq_params).bit_depth).read() as u32 == 8 {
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
                let src_base =
                    (&raw const (*unscaled_src).c2rust_unnamed_4.c2rust_unnamed.y_buffer).read();
                let last_base = (&raw const (*unscaled_last_src)
                    .c2rust_unnamed_4
                    .c2rust_unnamed
                    .y_buffer)
                    .read();
                let border_px = ((&raw const (*cpi).oxcf.border_in_pixels).read() >> 4) << 4;
                for pts in 0..num_pts {
                    let (pos_col, pos_row) = core_impl::compute_scroll_pt_coords(
                        pts, src_width, src_height, sw_col, sw_row,
                    );
                    if pos_col >= 0
                        && pos_col < src_width - 64
                        && pos_row >= 0
                        && pos_row < src_height - 64
                    {
                        let sb = src_base.offset((pos_row * src_ystride + pos_col) as isize);
                        let lsb = last_base.offset((pos_row * last_src_ystride + pos_col) as isize);
                        let bw = block_size_wide[BLOCK_128X128 as usize] as i32;
                        let bh = block_size_high[BLOCK_128X128 as usize] as i32;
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
                        let row_norm = mi_size_high_log2[BLOCK_128X128 as usize] as i32 + 1;
                        let col_norm = 3 + (bw >> 5);
                        let ref_w = (s_w << 1) + bw;
                        let ref_h = (s_h << 1) + bh;
                        let hbuf = aom_malloc((ref_w as usize) * size_of::<i16>()) as *mut i16;
                        let vbuf = aom_malloc((ref_h as usize) * size_of::<i16>()) as *mut i16;
                        let src_hbuf = aom_malloc((bw as usize) * size_of::<i16>()) as *mut i16;
                        let src_vbuf = aom_malloc((bh as usize) * size_of::<i16>()) as *mut i16;
                        if hbuf.is_null()
                            || vbuf.is_null()
                            || src_hbuf.is_null()
                            || src_vbuf.is_null()
                        {
                            aom_free(hbuf.cast());
                            aom_free(vbuf.cast());
                            aom_free(src_hbuf.cast());
                            aom_free(src_vbuf.cast());
                            aom_internal_error(
                                (&raw const (*cm).error).read(),
                                AOM_CODEC_MEM_ERROR,
                                b"Failed to allocate hbuf, vbuf, src_hbuf, or src_vbuf\0"
                                    as *const u8
                                    as *const core::ffi::c_char,
                            );
                        }
                        aom_int_pro_row_c(
                            hbuf,
                            lsb.offset(-(s_w as isize)),
                            last_src_ystride,
                            ref_w,
                            bh,
                            row_norm,
                        );
                        aom_int_pro_col_c(
                            vbuf,
                            lsb.offset(-((s_h * last_src_ystride) as isize)),
                            last_src_ystride,
                            bw,
                            ref_h,
                            col_norm,
                        );
                        aom_int_pro_row_c(src_hbuf, sb, src_ystride, bw, bh, row_norm);
                        aom_int_pro_col_c(src_vbuf, sb, src_ystride, bw, bh, col_norm);
                        let mut best_sad_col = 0i32;
                        let mut best_sad_row = 0i32;
                        let mut best_mv_col = av1_vector_match(
                            hbuf,
                            src_hbuf,
                            mi_size_wide_log2[BLOCK_128X128 as usize] as i32,
                            s_w,
                            s_w,
                            1,
                            &raw mut best_sad_col,
                        );
                        let mut best_mv_row = av1_vector_match(
                            vbuf,
                            src_vbuf,
                            mi_size_high_log2[BLOCK_128X128 as usize] as i32,
                            s_h,
                            s_h,
                            1,
                            &raw mut best_sad_row,
                        );
                        let y_sad = if best_sad_col < best_sad_row {
                            best_mv_row = 0;
                            best_sad_col as u32
                        } else {
                            best_mv_col = 0;
                            best_sad_row as u32
                        };
                        aom_free(hbuf.cast());
                        aom_free(vbuf.cast());
                        aom_free(src_hbuf.cast());
                        aom_free(src_vbuf.cast());
                        let sad_thresh = if best_mv_col.wrapping_abs() > 150
                            || best_mv_row.wrapping_abs() > 150
                        {
                            300u32
                        } else {
                            150u32
                        };
                        if y_sad < sad_thresh
                            && (best_mv_col.wrapping_abs() > 16 || best_mv_row.wrapping_abs() > 16)
                        {
                            high_motion_screen = 0;
                            break;
                        }
                    }
                }
            }
        }
        (&raw mut (*cpi).rc.high_motion_content_screen_rtc).write(high_motion_screen);
        if num_sl > 1 || num_tl > 1 {
            let lc_base = (&raw const (*cpi).svc.layer_context).read();
            for sl in 0..num_sl {
                for tl in 1..num_tl {
                    let lc = lc_base.add((sl * num_tl + tl) as usize);
                    (&raw mut (*lc).rc.high_motion_content_screen_rtc).write(high_motion_screen);
                }
            }
        }
    }
    if num_sl > 1 {
        let lc_base = (&raw const (*cpi).svc.layer_context).read();
        let pct_motion = (&raw const (*cpi).rc.percent_blocks_with_motion).read();
        for sl in 0..num_sl {
            let lc = lc_base.add((sl * num_tl + tl_id) as usize);
            (&raw mut (*lc).rc.high_source_sad).write(high_source_sad);
            (&raw mut (*lc).rc.frame_source_sad).write(avg_sad);
            (&raw mut (*lc).rc.avg_source_sad).write(new_avg_sad);
            (&raw mut (*lc).rc.percent_blocks_with_motion).write(pct_motion);
            (&raw mut (*lc).rc.max_block_source_sad).write(max_block_sad);
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// `resize_width`/`resize_height`/`prev_width`/`prev_height` are positive.
unsafe fn resize_reset_rc_shim(
    cpi: *mut AV1_COMP,
    resize_width: i32,
    resize_height: i32,
    prev_width: i32,
    prev_height: i32,
) {
    let ppi = (&raw const (*cpi).ppi).read();
    let tot_scale_change =
        (resize_width * resize_height) as f64 / (prev_width * prev_height) as f64;
    (&raw mut (*cpi).svc.skip_mvsearch_last).write(0);
    (&raw mut (*cpi).svc.skip_mvsearch_gf).write(0);
    (&raw mut (*cpi).svc.skip_mvsearch_altref).write(0);
    let opt = (&raw const (*ppi).p_rc.optimal_buffer_level).read();
    (&raw mut (*ppi).p_rc.buffer_level).write(opt);
    (&raw mut (*ppi).p_rc.bits_off_target).write(opt);
    let target_bits =
        av1_calc_pframe_target_size_one_pass_cbr(cpi, INTER_FRAME as FRAME_UPDATE_TYPE);
    (&raw mut (*cpi).rc.this_frame_target).write(target_bits);
    let worst_q = (&raw const (*cpi).rc.worst_quality).read();
    let mut avg_qi = (&raw const (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize]).read();
    if tot_scale_change > 4.0f64 {
        avg_qi = worst_q;
    } else if tot_scale_change > 1.0f64 {
        avg_qi = (avg_qi + worst_q) >> 1;
    }
    (&raw mut (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize]).write(avg_qi);
    let cm = &raw const (*cpi).common;
    let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
    let (tl0_avg_qk, tl0_last_qk) = if num_tl > 1 {
        let lc0 = (&raw const (*cpi).svc.layer_context).read();
        (
            (&raw const (*lc0).p_rc.avg_frame_qindex[KEY_FRAME as usize]).read(),
            (&raw const (*lc0).p_rc.last_q[KEY_FRAME as usize]).read(),
        )
    } else {
        (0, 0)
    };
    let awq = core_impl::calc_active_worst_quality_no_stats_cbr(&core_impl::WorstQCbrInputs {
        is_intra_only: frame_is_intra_only(cm) != 0,
        rc_compute_spatial_var_sc_kf: (&raw const (*cpi).sf.rt_sf.rc_compute_spatial_var_sc_kf)
            .read(),
        svc_number_spatial_layers: (&raw const (*cpi).svc.number_spatial_layers).read(),
        svc_number_temporal_layers: num_tl,
        svc_temporal_layer_id: (&raw const (*cpi).svc.temporal_layer_id).read(),
        frame_spatial_variance: (&raw const (*cpi).rc.frame_spatial_variance).read(),
        buffer_level: opt,
        optimal_buffer_level: opt,
        maximum_buffer_size: (&raw const (*ppi).p_rc.maximum_buffer_size).read(),
        avg_frame_bandwidth: (&raw const (*cpi).rc.avg_frame_bandwidth).read(),
        last_encoded_size_keyframe: (&raw const (*cpi).rc.last_encoded_size_keyframe).read(),
        last_target_size_keyframe: (&raw const (*cpi).rc.last_target_size_keyframe).read(),
        best_quality: (&raw const (*cpi).rc.best_quality).read(),
        worst_quality: worst_q,
        avg_qindex_key: (&raw const (*ppi).p_rc.avg_frame_qindex[KEY_FRAME as usize]).read(),
        avg_qindex_inter: avg_qi,
        tl0_avg_qindex_key: tl0_avg_qk,
        tl0_last_q_key: tl0_last_qk,
        frames_since_key: (&raw const (*cpi).rc.frames_since_key).read(),
        frame_number: (&raw const (*cm).current_frame.frame_number).read(),
        aq_mode: (&raw const (*cpi).oxcf.q_cfg.aq_mode).read(),
        use_svc: (&raw const (*ppi).use_svc).read(),
        content: (&raw const (*cpi).oxcf.tune_cfg.content).read(),
    });
    let qindex = av1_rc_regulate_q(
        cpi,
        target_bits,
        (&raw const (*cpi).rc.best_quality).read(),
        awq,
        resize_width,
        resize_height,
    );
    let mut rcf = (&raw const (*ppi).p_rc.rate_correction_factors[INTER_NORMAL as usize]).read();
    let last_qi = (&raw const (*ppi).p_rc.last_q[INTER_FRAME as usize]).read();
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
    (&raw mut (*ppi).p_rc.rate_correction_factors[INTER_NORMAL as usize]).write(rcf);
    if num_tl > 1 {
        let sl = (&raw const (*cpi).svc.spatial_layer_id).read();
        let lc_base = (&raw const (*cpi).svc.layer_context).read();
        let rstate = (&raw const (*cpi).rc.resize_state).read();
        for tl in 0..num_tl {
            let lc = lc_base.add((sl * num_tl + tl) as usize);
            let lopt = (&raw const (*lc).p_rc.optimal_buffer_level).read();
            (&raw mut (*lc).rc.resize_state).write(rstate);
            (&raw mut (*lc).p_rc.buffer_level).write(lopt);
            (&raw mut (*lc).p_rc.bits_off_target).write(lopt);
            (&raw mut (*lc).p_rc.rate_correction_factors[INTER_NORMAL as usize]).write(rcf);
            (&raw mut (*lc).p_rc.avg_frame_qindex[INTER_FRAME as usize]).write(avg_qi);
        }
    }
}

// SAFETY: caller guarantees `cpi`, `frame_type`, and `frame_input` point to valid structures,
// `ppi` is valid, and (when `use_svc != 0`) `svc.layer_context` is allocated.
pub unsafe extern "C-unwind" fn av1_get_one_pass_rt_params(
    cpi: *mut AV1_COMP,
    frame_type: *mut FRAME_TYPE,
    frame_input: *const EncodeFrameInput,
    frame_flags: u32,
) {
    let ppi = (&raw const (*cpi).ppi).read();
    let sl = (&raw const (*cpi).svc.spatial_layer_id).read();
    let tl = (&raw const (*cpi).svc.temporal_layer_id).read();
    let num_sl = (&raw const (*cpi).svc.number_spatial_layers).read();
    let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
    let layer = (sl * num_tl + tl) as usize;

    let max_consec_ms = (&raw const (*cpi).oxcf.rc_cfg.max_consec_drop_ms).read();
    if max_consec_ms > 0 {
        let fr = (&raw const (*cpi).framerate).read();
        let fr_eff = if fr > 1.0f64 { fr.round() } else { fr };
        (&raw mut (*cpi).rc.max_consec_drop).write(
            crate::aom_dsp::aom_dsp_common::saturate_cast_double_to_int(
                (max_consec_ms as f64 * fr_eff / 1000.0f64).ceil(),
            ),
        );
    }

    let use_svc = (&raw const (*ppi).use_svc).read();
    if use_svc != 0 {
        av1_update_temporal_layer_framerate(cpi);
        av1_restore_layer_context(cpi);
    }

    let bias_recovery = if (&raw const (*ppi).rtc_ref.set_ref_frame_config).read() != 0
        && num_tl == 1
        && num_sl == 1
        && (&raw const (*ppi).rtc_ref.reference_was_previous_frame).read()
    {
        let min_dist = av1_svc_get_min_ref_dist(cpi);
        min_dist != i32::MAX && min_dist >= 4
    } else {
        false
    };
    (&raw mut (*ppi).rtc_ref.bias_recovery_frame).write(bias_recovery);

    let frame_number = (&raw const (*cpi).common.current_frame.frame_number).read();
    let is_key = core_impl::decide_key_frame(
        frame_number,
        frame_flags,
        use_svc,
        (&raw const (*cpi).oxcf.kf_cfg.auto_key).read(),
        (&raw const (*cpi).rc.frames_to_key).read(),
        sl,
        (&raw const (*cpi).oxcf.kf_cfg.key_freq_max).read(),
        (&raw const (*cpi).svc.current_superframe).read(),
    );
    let gf_idx = (&raw const (*cpi).gf_frame_index).read() as usize;
    let mut ft: FRAME_TYPE;
    if is_key {
        ft = KEY_FRAME as FRAME_TYPE;
        let forced =
            i32::from(frame_number != 0 && (&raw const (*cpi).rc.frames_to_key).read() == 0);
        (&raw mut (*ppi).p_rc.this_key_frame_forced).write(forced);
        (&raw mut (*cpi).rc.frames_to_key)
            .write((&raw const (*cpi).oxcf.kf_cfg.key_freq_max).read());
        (&raw mut (*ppi).p_rc.kf_boost).write(DEFAULT_KF_BOOST_RT);
        (&raw mut (*ppi).gf_group.update_type[gf_idx]).write(KF_UPDATE as FRAME_UPDATE_TYPE);
        (&raw mut (*ppi).gf_group.frame_type[gf_idx]).write(KEY_FRAME as FRAME_TYPE);
        (&raw mut (*ppi).gf_group.refbuf_state[gf_idx]).write(REFBUF_RESET as REFBUF_STATE);
        if use_svc != 0 {
            if frame_number > 0 {
                av1_svc_reset_temporal_layers(cpi, 1);
            }
            let lc = (&raw const (*cpi).svc.layer_context).read().add(layer);
            (&raw mut (*lc).is_key_frame).write(1);
        }
        (&raw mut (*cpi).rc.frame_number_encoded).write(0);
        (&raw mut (*ppi).rtc_ref.non_reference_frame).write(0);
        (&raw mut (*cpi).rc.static_since_last_scene_change).write(0);
    } else {
        ft = INTER_FRAME as FRAME_TYPE;
        (&raw mut (*ppi).gf_group.update_type[gf_idx]).write(LF_UPDATE as FRAME_UPDATE_TYPE);
        (&raw mut (*ppi).gf_group.frame_type[gf_idx]).write(INTER_FRAME as FRAME_TYPE);
        (&raw mut (*ppi).gf_group.refbuf_state[gf_idx]).write(REFBUF_UPDATE as REFBUF_STATE);
        if use_svc != 0 {
            let lc_base = (&raw const (*cpi).svc.layer_context).read();
            let is_kf_val = if sl == 0 {
                0
            } else {
                (&raw const (*lc_base.add(tl as usize)).is_key_frame).read()
            };
            (&raw mut (*lc_base.add(layer)).is_key_frame).write(is_kf_val);
        }
        if (&raw const (*ppi).rtc_ref.set_ref_frame_config).read() != 0 {
            let refs = (&raw const (*ppi).rtc_ref.reference).read();
            if refs.iter().all(|&r| r == 0) {
                ft = INTRA_ONLY_FRAME as FRAME_TYPE;
            }
        }
    }
    frame_type.write(ft);

    let width = (&raw const (*cpi).common.width).read();
    let height = (&raw const (*cpi).common.height).read();
    if (&raw const (*cpi).active_map.enabled).read() != 0
        && (&raw const (*cpi).rc.percent_blocks_inactive).read() == 100
    {
        (&raw mut (*cpi).rc.frame_source_sad).write(0);
        let cur_avg = (&raw const (*cpi).rc.avg_source_sad).read();
        (&raw mut (*cpi).rc.avg_source_sad).write(3u64.wrapping_mul(cur_avg) >> 2);
        (&raw mut (*cpi).rc.percent_blocks_with_motion).write(0);
        (&raw mut (*cpi).rc.high_source_sad).write(0);
    } else if (&raw const (*cpi).sf.rt_sf.check_scene_detection).read() != 0 && sl == 0 {
        if (&raw const (*cpi).rc.prev_coded_width).read() == width
            && (&raw const (*cpi).rc.prev_coded_height).read() == height
        {
            av1_rc_scene_detection_onepass_rt(cpi, frame_input);
        } else {
            aom_free((&raw const (*cpi).src_sad_blk_64x64).read().cast());
            (&raw mut (*cpi).src_sad_blk_64x64).write(ptr::null_mut());
            (&raw mut (*cpi).src_sad_blk_alloc_size).write(0);
        }
    }

    let seq_params = (&raw const (*cpi).common.seq_params).read();
    if (&raw const (*cpi).sf.rt_sf.rc_compute_spatial_var_sc_kf).read() != 0
        && (ft as i32 == KEY_FRAME as i32 || (&raw const (*cpi).rc.high_source_sad).read() != 0)
        && sl == 0
        && (&raw const (*seq_params).use_highbitdepth).read() == 0
        && (&raw const (*cpi).oxcf.rc_cfg.max_intra_bitrate_pct).read() > 0
    {
        let src = (&raw const (*frame_input).source).read();
        let mut src_y = (&raw const (*src).c2rust_unnamed_4.c2rust_unnamed.y_buffer).read();
        let src_ystride = (&raw const (*src).c2rust_unnamed_3.c2rust_unnamed.y_stride).read();
        let sb_size_by_mb =
            if (&raw const (*seq_params).sb_size).read() as i32 == BLOCK_128X128 as i32 {
                (&raw const (*seq_params).mib_size).read() >> 1
            } else {
                (&raw const (*seq_params).mib_size).read()
            };
        let sb_cols = ((&raw const (*cpi).common.mi_params.mi_cols).read() + sb_size_by_mb - 1)
            / sb_size_by_mb;
        let sb_rows = ((&raw const (*cpi).common.mi_params.mi_rows).read() + sb_size_by_mb - 1)
            / sb_size_by_mb;
        let vf64 = (&raw const (*ppi).fn_ptr[BLOCK_64X64 as usize].vf)
            .read()
            .expect("non-null function pointer");
        let mut avg_var = 0u64;
        let mut num_samples = 0i32;
        let mut num_zero = 0i32;
        (&raw mut (*cpi).rc.perc_spatial_flat_blocks).write(0);
        for _ in 0..sb_rows {
            for _ in 0..sb_cols {
                let mut sse = 0u32;
                let var = vf64(
                    src_y,
                    src_ystride,
                    (&raw const AV1_VAR_OFFS).cast::<u8>(),
                    0,
                    &raw mut sse,
                );
                avg_var = avg_var.wrapping_add(var as u64);
                num_samples += 1;
                if var == 0 {
                    num_zero += 1;
                }
                src_y = src_y.offset(64);
            }
            src_y = src_y.offset(((src_ystride << 6) - (sb_cols << 6)) as isize);
        }
        if num_samples > 0 {
            (&raw mut (*cpi).rc.perc_spatial_flat_blocks).write(100 * num_zero / num_samples);
            avg_var = avg_var.wrapping_div(num_samples as u64);
        }
        (&raw mut (*cpi).rc.frame_spatial_variance).write(avg_var >> 12);
    }

    let cfg_w = (&raw const (*cpi).oxcf.frm_dim_cfg.width).read();
    let cfg_h = (&raw const (*cpi).oxcf.frm_dim_cfg.height).read();
    if (&raw const (*cpi).oxcf.resize_cfg.resize_mode).read() as i32 == RESIZE_DYNAMIC as i32 {
        if num_sl == 1 && tl == 0 {
            // dynamic_resize_one_pass_cbr(cpi, 1)
            if (&raw const (*cpi).common.current_frame.frame_type).read() as i32 == KEY_FRAME as i32
            {
                (&raw mut (*cpi).rc.resize_avg_qp).write(0);
                (&raw mut (*cpi).rc.resize_count).write(0);
                (&raw mut (*cpi).rc.resize_buffer_underflow).write(0);
            } else {
                let min_w = 160 * 4 / 3;
                let min_h = 90 * 4 / 3;
                let down_size_on = width * height >= min_w * min_h;
                let fr = (&raw const (*cpi).framerate).read();
                if ((&raw const (*cpi).rc.frames_since_key).read() as f64) > fr
                    && (&raw const (*cpi).rc.high_source_sad).read() == 0
                {
                    let window = 60.max((3.0f64 * fr) as i32);
                    let avg_qp_acc = (&raw const (*cpi).rc.resize_avg_qp).read()
                        + (&raw const (*ppi).p_rc.last_q[INTER_FRAME as usize]).read();
                    (&raw mut (*cpi).rc.resize_avg_qp).write(avg_qp_acc);
                    let mut underflow = (&raw const (*cpi).rc.resize_buffer_underflow).read();
                    if (&raw const (*ppi).p_rc.buffer_level).read()
                        < (30i64 * (&raw const (*ppi).p_rc.optimal_buffer_level).read() / 100i64)
                            as i32 as i64
                    {
                        underflow += 1;
                        (&raw mut (*cpi).rc.resize_buffer_underflow).write(underflow);
                    }
                    let count = (&raw const (*cpi).rc.resize_count).read() + 1;
                    (&raw mut (*cpi).rc.resize_count).write(count);
                    if count >= window {
                        let (action, next_state) = core_impl::compute_dynamic_resize_step(
                            (&raw const (*cpi).rc.resize_state).read(),
                            1,
                            down_size_on,
                            avg_qp_acc,
                            count,
                            underflow,
                            (&raw const (*cpi).rc.worst_quality).read(),
                        );
                        (&raw mut (*cpi).rc.resize_state).write(next_state);
                        (&raw mut (*cpi).rc.resize_avg_qp).write(0);
                        (&raw mut (*cpi).rc.resize_count).write(0);
                        (&raw mut (*cpi).rc.resize_buffer_underflow).write(0);
                        if action as i32 != NO_RESIZE as i32 {
                            let (rw, rh) =
                                core_impl::compute_resize_dims_for_action(action, cfg_w, cfg_h);
                            resize_reset_rc_shim(cpi, rw, rh, width, height);
                        }
                    }
                }
            }
        }
        let (pw, ph) = core_impl::compute_resize_pending_dims(
            (&raw const (*cpi).rc.resize_state).read(),
            cfg_w,
            cfg_h,
        );
        (&raw mut (*cpi).resize_pending_params.width).write(pw);
        (&raw mut (*cpi).resize_pending_params.height).write(ph);
    } else if is_frame_resize_pending(cpi) != 0 {
        resize_reset_rc_shim(
            cpi,
            (&raw const (*cpi).resize_pending_params.width).read(),
            (&raw const (*cpi).resize_pending_params.height).read(),
            width,
            height,
        );
    }

    if (&raw const (*cpi).rc.rtc_external_ratectrl).read() == 0
        && (is_frame_resize_pending(cpi) != 0
            || (&raw const (*cpi).rc.high_source_sad).read() != 0
            || (&raw const (*cpi).rc.frames_till_gf_update_due).read() == 0)
        && tl == 0
        && sl == 0
    {
        set_baseline_gf_interval_shim(cpi, ft);
    }

    let rc_mode = (&raw const (*cpi).oxcf.rc_cfg.mode).read();
    let upd_type = (&raw const (*ppi).gf_group.update_type
        [(&raw const (*cpi).gf_frame_index).read() as usize])
        .read();
    let is_intra_ft = ft as i32 == KEY_FRAME as i32 || ft as i32 == INTRA_ONLY_FRAME as i32;
    let target = if rc_mode as u32 == AOM_CBR as u32 {
        if is_intra_ft {
            av1_calc_iframe_target_size_one_pass_cbr(cpi)
        } else {
            av1_calc_pframe_target_size_one_pass_cbr(cpi, upd_type)
        }
    } else if is_intra_ft {
        av1_calc_iframe_target_size_one_pass_vbr(cpi)
    } else {
        av1_calc_pframe_target_size_one_pass_vbr(cpi, upd_type)
    };

    if rc_mode as u32 == AOM_Q as u32 {
        (&raw mut (*cpi).rc.active_worst_quality)
            .write((&raw const (*cpi).oxcf.rc_cfg.cq_level).read());
    }
    av1_rc_set_frame_target(cpi, target, width, height);
    (&raw mut (*cpi).rc.base_frame_target).write(target);
    (&raw mut (*cpi).common.current_frame.frame_type).write(ft);

    if use_svc != 0
        && (&raw const (*cpi).svc.use_flexible_mode).read() == 0
        && (&raw const (*cpi).svc.ksvc_fixed_mode).read() != 0
        && num_sl > 1
        && (&raw const (*(&raw const (*cpi).svc.layer_context).read().add(layer)).is_key_frame)
            .read()
            == 0
    {
        let flags = (&raw const (*cpi).ext_flags.ref_frame_flags).read();
        (&raw mut (*cpi).ext_flags.ref_frame_flags).write(flags ^ AOM_GOLD_FLAG as i32);
    }
}

// SAFETY: caller guarantees `cpi` and `q` point to valid structures, `ppi` and
// `cpi->cyclic_refresh` are valid, and (when `number_temporal_layers > 1`)
// `svc.layer_context` is allocated.
pub unsafe extern "C-unwind" fn av1_encodedframe_overshoot_cbr(
    cpi: *mut AV1_COMP,
    q: *mut i32,
) -> i32 {
    let ppi = (&raw const (*cpi).ppi).read();
    let is_screen =
        (&raw const (*cpi).oxcf.tune_cfg.content).read() as u32 == AOM_CONTENT_SCREEN as u32;
    let cr = (&raw const (*cpi).cyclic_refresh).read();
    (&raw mut (*cr).counter_encode_maxq_scene_change).write(0);

    let sl = (&raw const (*cpi).svc.spatial_layer_id).read();
    let ref_flags = (&raw const (*cpi).ref_frame_flags).read();
    let inter_layer_pred_on = if sl > 0 {
        ((ref_flags & av1_ref_frame_flag_list[LAST_FRAME as usize] as i32) != 0
            && av1_check_ref_is_low_spatial_res_super_frame(cpi, LAST_FRAME as i32))
            || ((ref_flags & av1_ref_frame_flag_list[GOLDEN_FRAME as usize] as i32) != 0
                && av1_check_ref_is_low_spatial_res_super_frame(cpi, GOLDEN_FRAME as i32))
            || ((ref_flags & av1_ref_frame_flag_list[ALTREF_FRAME as usize] as i32) != 0
                && av1_check_ref_is_low_spatial_res_super_frame(cpi, ALTREF_FRAME as i32))
    } else {
        false
    };

    let new_q = core_impl::compute_overshoot_q(
        q.read(),
        (&raw const (*cpi).rc.worst_quality).read(),
        sl,
        inter_layer_pred_on,
        (&raw const (*cpi).sf.rt_sf.rc_compute_spatial_var_sc_kf).read(),
        (&raw const (*cpi).rc.frame_spatial_variance).read(),
        (&raw const (*cpi).rc.frame_source_sad).read(),
        (&raw const (*cpi).common.width).read(),
        (&raw const (*cpi).common.height).read(),
        (&raw const (*ppi).p_rc.buffer_level).read(),
        (&raw const (*ppi).p_rc.optimal_buffer_level).read(),
        (&raw const (*cpi).rc.avg_source_sad).read(),
        is_screen,
    );
    q.write(new_q);

    let opt = (&raw const (*ppi).p_rc.optimal_buffer_level).read();
    (&raw mut (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize]).write(new_q);
    (&raw mut (*ppi).p_rc.buffer_level).write(opt);
    (&raw mut (*ppi).p_rc.bits_off_target).write(opt);
    (&raw mut (*cpi).rc.rc_1_frame).write(0);
    (&raw mut (*cpi).rc.rc_2_frame).write(0);

    let target_size = (&raw const (*cpi).rc.avg_frame_bandwidth).read();
    let mbs = (&raw const (*cpi).common.mi_params.MBs).read();
    let target_bits_per_mb =
        ((target_size as u64) << BPER_MB_NORMBITS).wrapping_div(mbs as u64) as i32;
    let bit_depth = (&raw const (*(&raw const (*cpi).common.seq_params).read()).bit_depth).read();
    let q2 = qindex_to_q_safe(new_q, bit_depth);
    let enumerator =
        core_impl::get_bpmb_enumerator(INTER_NORMAL as i32 as FRAME_TYPE, i32::from(is_screen));
    let mut rcf = (&raw const (*ppi).p_rc.rate_correction_factors[INTER_NORMAL as usize]).read();
    let new_cf = target_bits_per_mb as f64 * q2 / enumerator as f64;
    if new_cf > rcf {
        rcf = ((new_cf + rcf) / 2.0f64).min(MAX_BPB_FACTOR as f64);
        (&raw mut (*ppi).p_rc.rate_correction_factors[INTER_NORMAL as usize]).write(rcf);
    }

    let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
    if num_tl > 1 && (sl == 0 || !inter_layer_pred_on) {
        let lc_base = (&raw const (*cpi).svc.layer_context).read();
        for tl in 0..num_tl {
            let lc = lc_base.add((sl * num_tl + tl) as usize);
            let lopt = (&raw const (*lc).p_rc.optimal_buffer_level).read();
            (&raw mut (*lc).p_rc.avg_frame_qindex[INTER_FRAME as usize]).write(new_q);
            (&raw mut (*lc).p_rc.buffer_level).write(lopt);
            (&raw mut (*lc).p_rc.bits_off_target).write(lopt);
            (&raw mut (*lc).rc.rc_1_frame).write(0);
            (&raw mut (*lc).rc.rc_2_frame).write(0);
            (&raw mut (*lc).p_rc.rate_correction_factors[INTER_NORMAL as usize]).write(rcf);
        }
    }
    1
}

// SAFETY: caller guarantees `cpi` and `size` point to valid structures, `ppi` is valid,
// and (when multi-layer SVC is enabled) `svc.layer_context` is allocated.
pub unsafe extern "C-unwind" fn av1_postencode_drop_cbr(
    cpi: *mut AV1_COMP,
    size: *mut usize,
) -> i32 {
    let ppi = (&raw const (*cpi).ppi).read();
    let frame_size = size.read() << 3;
    let worst_q = (&raw const (*cpi).rc.worst_quality).read();
    if !core_impl::should_postencode_drop_cbr(
        (&raw const (*cpi).rc.high_source_sad).read(),
        (&raw const (*ppi).p_rc.buffer_level).read(),
        (&raw const (*ppi).p_rc.optimal_buffer_level).read(),
        (&raw const (*cpi).rc.avg_frame_bandwidth).read(),
        frame_size,
        (&raw const (*cpi).common.quant_params.base_qindex).read(),
        worst_q,
    ) {
        return 0;
    }
    size.write(0);
    (&raw mut (*cpi).is_dropped_frame).write(true);
    restore_all_coding_context(cpi);
    av1_rc_postencode_update_drop_frame(cpi);
    let opt = (&raw const (*ppi).p_rc.optimal_buffer_level).read();
    (&raw mut (*cpi).rc.force_max_q).write(1);
    (&raw mut (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize]).write(worst_q);
    (&raw mut (*ppi).p_rc.buffer_level).write(opt);
    (&raw mut (*ppi).p_rc.bits_off_target).write(opt);
    (&raw mut (*cpi).rc.rc_1_frame).write(0);
    (&raw mut (*cpi).rc.rc_2_frame).write(0);

    let num_sl = (&raw const (*cpi).svc.number_spatial_layers).read();
    let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
    if num_sl > 1 || num_tl > 1 {
        let lc_base = (&raw const (*cpi).svc.layer_context).read();
        for sl in 0..num_sl {
            for tl in 0..num_tl {
                let lc = lc_base.add((sl * num_tl + tl) as usize);
                let lopt = (&raw const (*lc).p_rc.optimal_buffer_level).read();
                (&raw mut (*lc).rc.force_max_q).write(1);
                (&raw mut (*lc).p_rc.avg_frame_qindex[INTER_FRAME as usize]).write(worst_q);
                (&raw mut (*lc).p_rc.buffer_level).write(lopt);
                (&raw mut (*lc).p_rc.bits_off_target).write(lopt);
                (&raw mut (*lc).rc.rc_1_frame).write(0);
                (&raw mut (*lc).rc.rc_2_frame).write(0);
            }
        }
    }
    1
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
}
