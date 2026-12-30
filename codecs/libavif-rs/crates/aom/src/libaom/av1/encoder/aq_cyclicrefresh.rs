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

// Ported from upstream/aom/av1/encoder/aq_cyclicrefresh.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::mem::{size_of, MaybeUninit};
use core::ptr;
use core::slice;

use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::av1::common::av1_common_int::frame_is_intra_only;
use crate::av1::common::blockd::{has_second_ref, is_inter_block};
use crate::av1::common::pred_common::av1_get_spatial_seg_pred;
use crate::av1::common::seg_common::{
    av1_clearall_segfeatures, av1_enable_segfeature, av1_set_segdata,
};
use crate::av1::encoder::encoder::{
    is_lossless_requested, is_one_pass_rt_lag_params, is_stat_consumption_stage,
};
use crate::av1::encoder::ratectrl::{
    av1_compute_qdelta_by_rate, av1_convert_qindex_to_q, av1_estimate_bits_at_q, av1_rc_bits_per_mb,
};
use crate::av1::encoder::rd::av1_compute_rd_mult;
use crate::av1::encoder::segmentation::{
    av1_disable_segfeature, av1_disable_segmentation, av1_enable_segmentation,
};
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod core_impl {
    use core::mem::MaybeUninit;

    use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    pub(super) fn segment_id_boosted(segment_id: i32) -> i32 {
        (segment_id == CR_SEGMENT_ID_BOOST1 || segment_id == CR_SEGMENT_ID_BOOST2) as i32
    }

    #[inline]
    pub(super) fn normalize_segment_id(segment_id: i32) -> i32 {
        if segment_id == CR_SEGMENT_ID_BOOST1 {
            CR_SEGMENT_ID_BOOST1
        } else if segment_id == CR_SEGMENT_ID_BOOST2 {
            CR_SEGMENT_ID_BOOST2
        } else {
            CR_SEGMENT_ID_BASE
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn candidate_refresh_aq(
        thresh_dist_sb: i64,
        thresh_rate_sb: i64,
        motion_thresh: i16,
        rate_boost_fac: i32,
        mv: MV,
        mv_as_int: u32,
        is_compound: bool,
        is_inter: bool,
        rate: i64,
        dist: i64,
        bsize: BLOCK_SIZE,
        noise_level: i32,
    ) -> i32 {
        let mt = motion_thresh as i32;
        if !is_compound
            && dist > thresh_dist_sb
            && (mv.row as i32 > mt
                || (mv.row as i32) < -mt
                || mv.col as i32 > mt
                || (mv.col as i32) < -mt
                || !is_inter)
        {
            CR_SEGMENT_ID_BASE
        } else if (is_compound && noise_level < kMedium as i32)
            || (bsize as i32 >= BLOCK_16X16 as i32
                && rate < thresh_rate_sb
                && is_inter
                && mv_as_int == 0
                && rate_boost_fac > 10)
        {
            CR_SEGMENT_ID_BOOST2
        } else {
            CR_SEGMENT_ID_BOOST1
        }
    }

    #[inline]
    pub(super) fn clamp_deltaq(raw_deltaq: i32, max_qdelta_perc: i32, q: i32) -> i32 {
        if -raw_deltaq > max_qdelta_perc * q / 100 {
            -max_qdelta_perc * q / 100
        } else {
            raw_deltaq
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn estimate_bits_at_q(
        mbs: i32,
        mi_rows: i32,
        mi_cols: i32,
        actual_num_seg1_blocks: i32,
        actual_num_seg2_blocks: i32,
        percent_refresh: i32,
        rtc_external_ratectrl: bool,
        bits_base: i32,
        bits_seg1: i32,
        bits_seg2: i32,
    ) -> i32 {
        let num4x4bl = mbs << 4;
        let (weight_segment1, weight_segment2) = if rtc_external_ratectrl {
            (
                (percent_refresh * mi_rows * mi_cols / 100) as f64 / num4x4bl as f64,
                0.0f64,
            )
        } else {
            (
                actual_num_seg1_blocks as f64 / num4x4bl as f64,
                actual_num_seg2_blocks as f64 / num4x4bl as f64,
            )
        };
        ((1.0f64 - weight_segment1 - weight_segment2) * bits_base as f64
            + weight_segment1 * bits_seg1 as f64
            + weight_segment2 * bits_seg2 as f64)
            .round() as i32
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rc_bits_per_mb(
        mbs: i32,
        mi_rows: i32,
        mi_cols: i32,
        target_num_seg_blocks: i32,
        actual_num_seg1_blocks: i32,
        actual_num_seg2_blocks: i32,
        percent_refresh: i32,
        rtc_external_ratectrl: bool,
        bits_base: i32,
        bits_boost: i32,
    ) -> i32 {
        let num4x4bl = mbs << 4;
        let weight_segment = if rtc_external_ratectrl {
            ((target_num_seg_blocks + percent_refresh * mi_rows * mi_cols / 100) >> 1) as f64
                / num4x4bl as f64
        } else {
            ((target_num_seg_blocks + actual_num_seg1_blocks + actual_num_seg2_blocks) >> 1) as f64
                / num4x4bl as f64
        };
        ((1.0f64 - weight_segment) * bits_base as f64 + weight_segment * bits_boost as f64).round()
            as i32
    }

    #[inline]
    pub(super) fn clipped_block_mi_dims(
        bsize: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        mi_rows: i32,
        mi_cols: i32,
    ) -> (i32, i32) {
        let bw = mi_size_wide[bsize as usize] as i32;
        let bh = mi_size_high[bsize as usize] as i32;
        let xmis = (mi_cols - mi_col).min(bw);
        let ymis = (mi_rows - mi_row).min(bh);
        (xmis, ymis)
    }

    #[inline]
    pub(super) fn fill_rect_uninit<T: Copy>(
        buf: &mut [MaybeUninit<T>],
        block_index: usize,
        mi_stride: usize,
        xmis: usize,
        ymis: usize,
        step: usize,
        val: T,
    ) {
        let mut mi_y = 0usize;
        while mi_y < ymis {
            let offset = block_index + mi_y * mi_stride;
            buf[offset..offset + xmis].fill(MaybeUninit::new(val));
            mi_y += step;
        }
    }

    #[inline]
    pub(super) fn segment_counter_delta(segment_id: i32, area: i32) -> (i32, i32) {
        let norm = normalize_segment_id(segment_id);
        if norm == CR_SEGMENT_ID_BOOST1 {
            (area, 0)
        } else if norm == CR_SEGMENT_ID_BOOST2 {
            (0, area)
        } else {
            (0, 0)
        }
    }

    #[inline]
    pub(super) fn compute_update_segment_state(
        cur_segment_id: u8,
        cur_map_val: i8,
        refresh_this_block: i32,
        skip: i32,
        time_for_refresh: i32,
    ) -> (u8, i8) {
        let mut segment_id = cur_segment_id;
        if segment_id_boosted(segment_id as i32) != 0 {
            segment_id = refresh_this_block as u8;
            if skip != 0 {
                segment_id = CR_SEGMENT_ID_BASE as u8;
            }
        }
        let mut new_map_value = cur_map_val as i32;
        if segment_id_boosted(segment_id as i32) != 0 {
            new_map_value = -time_for_refresh;
        } else if refresh_this_block != 0 {
            if cur_map_val as i32 == 1 {
                new_map_value = 0;
            }
        } else {
            new_map_value = 1;
        }
        (segment_id, new_map_value as i8)
    }

    #[inline]
    pub(super) fn compute_golden_update_interval(
        percent_refresh: i32,
        gf_length_lvl: i32,
        avg_frame_low_motion: i32,
    ) -> i32 {
        const GF_LENGTH_MULT: [i32; 2] = [8, 4];
        let mut interval = if percent_refresh > 0 {
            let candidate = GF_LENGTH_MULT[gf_length_lvl as usize] * (100 / percent_refresh);
            if candidate < 160 {
                candidate
            } else {
                160
            }
        } else {
            FIXED_GF_INTERVAL_RT
        };
        if avg_frame_low_motion != 0 && avg_frame_low_motion < 40 {
            interval = 16;
        }
        interval
    }

    pub(super) struct UpdateMapInputs {
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) mib_size: i32,
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) active_map_enabled: bool,
        pub(super) percent_refresh: i32,
        pub(super) sb_index: i32,
        pub(super) use_block_sad_scene_det: bool,
        pub(super) frames_since_key: i32,
        pub(super) counter_encode_maxq_scene_change: i32,
        pub(super) svc_spatial_layer_id: i32,
        pub(super) svc_number_spatial_layers: i32,
        pub(super) svc_number_temporal_layers: i32,
        pub(super) svc_temporal_layer_id: i32,
    }

    pub(super) struct UpdateMapOutputs {
        pub(super) sb_index: i32,
        pub(super) last_sb_index: i32,
        pub(super) target_num_seg_blocks: i32,
        pub(super) disable_segmentation: bool,
    }

    pub(super) fn update_map(
        in_p: &UpdateMapInputs,
        cr_map: &mut [i8],
        seg_map: &mut [MaybeUninit<u8>],
        active_map_4x4: Option<&[u8]>,
        src_sad_blk_64x64: Option<&[u64]>,
    ) -> UpdateMapOutputs {
        let mi_rows = in_p.mi_rows;
        let mi_cols = in_p.mi_cols;
        let mi_stride = mi_cols as usize;
        if !in_p.active_map_enabled {
            seg_map[..(mi_rows * mi_cols) as usize]
                .fill(MaybeUninit::new(CR_SEGMENT_ID_BASE as u8));
        }
        let sb_cols = (mi_cols + in_p.mib_size - 1) / in_p.mib_size;
        let sb_rows = (mi_rows + in_p.mib_size - 1) / in_p.mib_size;
        let sbs_in_frame = sb_cols * sb_rows;
        let block_count = in_p.percent_refresh * mi_rows * mi_cols / 100;
        let mut sb_index = in_p.sb_index;
        if sb_index >= sbs_in_frame {
            sb_index = 0;
        }
        c_assert!(
            sb_index < sbs_in_frame,
            c"cr->sb_index < sbs_in_frame",
            c"upstream/aom/av1/encoder/aq_cyclicrefresh.c",
            322,
            c"cyclic_refresh_update_map"
        );
        let mut i = sb_index;
        let last_sb_index = sb_index;
        let mut target_num_seg_blocks = 0i32;
        let mut sb_sad = 0u64;
        let mut thresh_sad_low = 0u64;
        let mut thresh_sad = i64::MAX as u64;
        let check_sad = in_p.use_block_sad_scene_det
            && in_p.frames_since_key > 30
            && in_p.counter_encode_maxq_scene_change > 30
            && in_p.svc_spatial_layer_id == in_p.svc_number_spatial_layers - 1;

        loop {
            let mut sum_map = 0i32;
            let sb_row_index = i / sb_cols;
            let sb_col_index = i - sb_row_index * sb_cols;
            let mi_row = sb_row_index * in_p.mib_size;
            let mi_col = sb_col_index * in_p.mib_size;
            c_assert!(
                mi_row >= 0 && mi_row < mi_rows,
                c"mi_row >= 0 && mi_row < mi_rows",
                c"upstream/aom/av1/encoder/aq_cyclicrefresh.c",
                333,
                c"cyclic_refresh_update_map"
            );
            c_assert!(
                mi_col >= 0 && mi_col < mi_cols,
                c"mi_col >= 0 && mi_col < mi_cols",
                c"upstream/aom/av1/encoder/aq_cyclicrefresh.c",
                334,
                c"cyclic_refresh_update_map"
            );
            let bl_index = (mi_row * mi_cols + mi_col) as usize;
            let xmis = (mi_cols - mi_col).min(in_p.mib_size);
            let ymis = (mi_rows - mi_row).min(in_p.mib_size);

            if check_sad {
                if let Some(sads) = src_sad_blk_64x64 {
                    sb_sad = sads[(sb_col_index + sb_cols * sb_row_index) as usize];
                    let scale = if in_p.width * in_p.height < 640 * 360 {
                        6
                    } else {
                        8
                    };
                    let scale_low = 2;
                    thresh_sad = (scale * 64 * 64) as u64;
                    thresh_sad_low = (scale_low * 64 * 64) as u64;
                    if in_p.svc_number_temporal_layers > 1 && in_p.svc_temporal_layer_id == 0 {
                        thresh_sad <<= 4;
                        thresh_sad_low <<= 2;
                    }
                }
            }

            let mut y = 0i32;
            while y < ymis {
                let mut x = 0i32;
                while x < xmis {
                    let bl_index2 = bl_index + (y as usize) * mi_stride + (x as usize);
                    let active_ok = match active_map_4x4 {
                        Some(am) => am[bl_index2] as i32 == AM_SEGMENT_ID_ACTIVE,
                        None => true,
                    };
                    if (cr_map[bl_index2] == 0 || sb_sad < thresh_sad_low) && active_ok {
                        sum_map += 4;
                    } else if cr_map[bl_index2] < 0 {
                        cr_map[bl_index2] += 1;
                    }
                    x += 2;
                }
                y += 2;
            }

            if sum_map >= (xmis * ymis >> 1) && sb_sad < thresh_sad {
                fill_rect_uninit(
                    seg_map,
                    bl_index,
                    mi_stride,
                    xmis as usize,
                    ymis as usize,
                    1,
                    CR_SEGMENT_ID_BOOST1 as u8,
                );
                target_num_seg_blocks += xmis * ymis;
            }

            i += 1;
            if i == sbs_in_frame {
                i = 0;
            }
            if !(target_num_seg_blocks < block_count && i != sb_index) {
                break;
            }
        }

        UpdateMapOutputs {
            sb_index: i,
            last_sb_index,
            target_num_seg_blocks,
            disable_segmentation: target_num_seg_blocks == 0 && !in_p.active_map_enabled,
        }
    }

    pub(super) struct UpdateParamsInputs {
        pub(super) best_quality: i32,
        pub(super) high_source_sad: i32,
        pub(super) content: aom_tune_content,
        pub(super) use_svc: i32,
        pub(super) frames_since_key: i32,
        pub(super) counter_encode_maxq_scene_change: i32,
        pub(super) frame_is_intra_only: bool,
        pub(super) bias_recovery_frame: bool,
        pub(super) speed: i32,
        pub(super) roi_enabled: u8,
        pub(super) lossless_requested: bool,
        pub(super) is_one_pass_rt_lag: bool,
        pub(super) refresh_alt_ref: bool,
        pub(super) is_src_frame_alt_ref: i32,
        pub(super) high_motion_content_screen_rtc: i32,
        pub(super) temporal_layer_id: i32,
        pub(super) number_temporal_layers: i32,
        pub(super) number_spatial_layers: i32,
        pub(super) prev_number_spatial_layers: i32,
        pub(super) layer_is_key_frame: i32,
        pub(super) avg_frame_qindex_inter: i32,
        pub(super) avg_frame_low_motion: i32,
        pub(super) active_map_enabled: bool,
        pub(super) percent_blocks_inactive: i32,
        pub(super) sb_size: BLOCK_SIZE,
        pub(super) rc_1_frame: i32,
        pub(super) rc_2_frame: i32,
        pub(super) width: i32,
        pub(super) height: i32,
        pub(super) avg_frame_bandwidth: i32,
        pub(super) rc_mode: aom_rc_mode,
        pub(super) refresh_golden_frame: bool,
        pub(super) rtc_external_ratectrl: i32,
        pub(super) mi_rows: i32,
        pub(super) mi_cols: i32,
        pub(super) cur_percent_refresh_adjustment: i32,
        pub(super) cur_rate_ratio_qdelta_adjustment: f64,
    }

    pub(super) struct UpdateParamsOutputs {
        pub(super) percent_refresh_adjustment: i32,
        pub(super) rate_ratio_qdelta_adjustment: f64,
        pub(super) skip_over4x4: i32,
        pub(super) apply_cyclic_refresh: i32,
        pub(super) active_params: Option<ActiveRefreshParams>,
    }

    pub(super) struct ActiveRefreshParams {
        pub(super) percent_refresh: i32,
        pub(super) max_qdelta_perc: i32,
        pub(super) time_for_refresh: i32,
        pub(super) use_block_sad_scene_det: i32,
        pub(super) motion_thresh: i16,
        pub(super) rate_boost_fac: i32,
        pub(super) rate_ratio_qdelta: f64,
        pub(super) external_seg_blocks: Option<(i32, i32)>,
    }

    pub(super) fn compute_update_parameters(p: &UpdateParamsInputs) -> UpdateParamsOutputs {
        let qp_thresh = if 16 > p.best_quality + 4 {
            16
        } else {
            p.best_quality + 4
        };
        let qp_max_thresh = (118 * MAXQ) >> 7;
        let scene_change_detected = p.high_source_sad != 0;
        let is_screen_content = p.content as u32 == AOM_CONTENT_SCREEN as u32;
        let frames_since_scene_change = if p.use_svc != 0 || !is_screen_content {
            p.frames_since_key
        } else if p.frames_since_key < p.counter_encode_maxq_scene_change {
            p.frames_since_key
        } else {
            p.counter_encode_maxq_scene_change
        };

        let mut percent_refresh_adjustment = p.cur_percent_refresh_adjustment;
        let mut rate_ratio_qdelta_adjustment = p.cur_rate_ratio_qdelta_adjustment;
        if p.frame_is_intra_only || scene_change_detected || p.bias_recovery_frame {
            percent_refresh_adjustment = 5;
            rate_ratio_qdelta_adjustment = 0.25f64;
        }
        let skip_over4x4 = if p.speed > 9 && p.roi_enabled == 0 {
            1
        } else {
            0
        };

        if p.frame_is_intra_only
            || p.lossless_requested
            || (p.is_one_pass_rt_lag && (p.refresh_alt_ref || p.is_src_frame_alt_ref != 0))
            || p.roi_enabled != 0
            || p.high_motion_content_screen_rtc != 0
            || scene_change_detected
            || p.temporal_layer_id > 0
            || p.prev_number_spatial_layers != p.number_spatial_layers
            || p.avg_frame_qindex_inter < qp_thresh
            || (p.number_spatial_layers > 1 && p.layer_is_key_frame != 0)
            || (frames_since_scene_change > 20 && p.avg_frame_qindex_inter > qp_max_thresh)
            || (p.avg_frame_low_motion != 0
                && p.avg_frame_low_motion < 30
                && frames_since_scene_change > 40)
            || p.bias_recovery_frame
        {
            return UpdateParamsOutputs {
                percent_refresh_adjustment,
                rate_ratio_qdelta_adjustment,
                skip_over4x4,
                apply_cyclic_refresh: 0,
                active_params: None,
            };
        }

        let mut apply_cyclic_refresh = 1;
        let mut percent_refresh = if p.number_temporal_layers > 2 {
            15
        } else {
            10 + percent_refresh_adjustment
        };
        if p.active_map_enabled {
            percent_refresh = percent_refresh * (100 - p.percent_blocks_inactive) / 100;
            if percent_refresh == 0 {
                apply_cyclic_refresh = 0;
            }
        }
        let mut max_qdelta_perc = 60;
        let time_for_refresh = 0;
        let use_block_sad_scene_det =
            if !is_screen_content && p.sb_size as i32 == BLOCK_64X64 as i32 {
                1
            } else {
                0
            };
        let mut motion_thresh = 32i16;
        let mut rate_boost_fac = if is_screen_content { 10 } else { 15 };
        let mut rate_ratio_qdelta = if percent_refresh > 0 {
            if p.use_svc != 0 || !is_screen_content {
                if frames_since_scene_change
                    < 4 * p.number_temporal_layers * (100 / percent_refresh)
                {
                    3.0f64 + rate_ratio_qdelta_adjustment
                } else {
                    2.25f64 + rate_ratio_qdelta_adjustment
                }
            } else {
                let raw_factor = (frames_since_scene_change / 10) as f64 * 0.1f64;
                let distance_from_sc_factor = if 0.75f64 < raw_factor {
                    0.75f64
                } else {
                    raw_factor
                };
                let mut ratio = 3.0f64 + rate_ratio_qdelta_adjustment - distance_from_sc_factor;
                if frames_since_scene_change < 10 && (p.rc_1_frame < 0 || p.rc_2_frame < 0) {
                    ratio -= 0.25f64;
                }
                ratio
            }
        } else {
            2.25f64 + rate_ratio_qdelta_adjustment
        };

        if p.width * p.height <= 352 * 288 {
            if p.number_temporal_layers > 1 {
                motion_thresh = 32;
                rate_boost_fac = 13;
            } else if p.avg_frame_bandwidth < 3000 {
                motion_thresh = 16;
                rate_boost_fac = 13;
            } else {
                max_qdelta_perc = 50;
                if rate_ratio_qdelta <= 2.0f64 {
                    rate_ratio_qdelta = 2.0f64;
                }
            }
        }

        if p.rc_mode as u32 == AOM_VBR as u32 {
            percent_refresh = 10;
            rate_ratio_qdelta = 1.5f64;
            rate_boost_fac = 10;
            if p.refresh_golden_frame {
                percent_refresh = 0;
                rate_ratio_qdelta = 1.0f64;
            }
        }

        let external_seg_blocks = if p.rtc_external_ratectrl != 0 {
            Some((percent_refresh * p.mi_rows * p.mi_cols / 100, 0))
        } else {
            None
        };

        UpdateParamsOutputs {
            percent_refresh_adjustment,
            rate_ratio_qdelta_adjustment,
            skip_over4x4,
            apply_cyclic_refresh,
            active_params: Some(ActiveRefreshParams {
                percent_refresh,
                max_qdelta_perc,
                time_for_refresh,
                use_block_sad_scene_det,
                motion_thresh,
                rate_boost_fac,
                rate_ratio_qdelta,
                external_seg_blocks,
            }),
        }
    }

    #[inline]
    pub(super) fn setup_thresholds(
        sb64_target_rate: i32,
        q: f64,
        speed: i32,
        width: i32,
        height: i32,
    ) -> (i64, i64) {
        if speed <= 7 || width * height < 640 * 360 {
            (i64::MAX, 0)
        } else {
            (((sb64_target_rate as i64) << 8) << 2, ((q * q) as i64) << 2)
        }
    }

    #[inline]
    pub(super) fn boost2_rate_factor(rate_boost_fac: i32, rate_ratio_qdelta: f64) -> f64 {
        let scaled = 0.1f64 * rate_boost_fac as f64 * rate_ratio_qdelta;
        if 4.0f64 < scaled {
            4.0f64
        } else {
            scaled
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn should_disable_lf_cdef(
        active_map_enabled: bool,
        percent_blocks_inactive: i32,
        thresh_active_maps_skip_lf_cdef: i32,
        frames_since_key: i32,
        percent_refresh: i32,
        counter_encode_maxq_scene_change: i32,
        frame_source_sad: u64,
        qindex: i32,
        worst_quality: i32,
        skip_lf_screen: i32,
        high_source_sad: i32,
    ) -> i32 {
        if active_map_enabled && percent_blocks_inactive > thresh_active_maps_skip_lf_cdef {
            return 1;
        }
        if frames_since_key > 30
            && percent_refresh > 0
            && counter_encode_maxq_scene_change > 300 / percent_refresh
            && frame_source_sad < 1000u64
            && qindex < 7 * (worst_quality >> 3)
        {
            return 1;
        }
        if skip_lf_screen > 1
            && high_source_sad == 0
            && frame_source_sad < 50000u64
            && qindex < worst_quality
        {
            return 1;
        }
        0
    }
}

#[inline]
pub(crate) extern "C-unwind" fn cyclic_refresh_segment_id_boosted(segment_id: i32) -> i32 {
    core_impl::segment_id_boosted(segment_id)
}

// SAFETY: caller guarantees `mi_rows * mi_cols` fits in a non-negative `i32` / `usize`.
// Returns null on allocation failure without leaking.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_alloc(
    mi_rows: i32,
    mi_cols: i32,
) -> *mut CYCLIC_REFRESH {
    let cr = aom_calloc(1, size_of::<CYCLIC_REFRESH>()) as *mut CYCLIC_REFRESH;
    if cr.is_null() {
        return ptr::null_mut();
    }
    let map = aom_calloc((mi_rows * mi_cols) as usize, size_of::<i8>()) as *mut i8;
    (&raw mut (*cr).map).write(map);
    (&raw mut (*cr).counter_encode_maxq_scene_change).write(0);
    (&raw mut (*cr).percent_refresh_adjustment).write(5);
    (&raw mut (*cr).rate_ratio_qdelta_adjustment).write(0.25f64);
    if map.is_null() {
        av1_cyclic_refresh_free(cr);
        return ptr::null_mut();
    }
    cr
}

// SAFETY: caller guarantees `cr` is either null or was allocated by `av1_cyclic_refresh_alloc`
// and is owned exclusively by this teardown call.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_free(cr: *mut CYCLIC_REFRESH) {
    if !cr.is_null() {
        aom_free((&raw const (*cr).map).read().cast());
        aom_free(cr.cast());
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with initialized
// `common`, `rc`, and non-null `cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_estimate_bits_at_q(
    cpi: *const AV1_COMP,
    correction_factor: f64,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let cr = (&raw const (*cpi).cyclic_refresh).read();
    let base_qindex = (&raw const (*cm).quant_params.base_qindex).read();
    let delta1 = (&raw const (*cr).qindex_delta[1]).read();
    let delta2 = (&raw const (*cr).qindex_delta[2]).read();
    let bits_base = av1_estimate_bits_at_q(cpi, base_qindex, correction_factor);
    let bits_seg1 = av1_estimate_bits_at_q(cpi, base_qindex + delta1, correction_factor);
    let bits_seg2 = av1_estimate_bits_at_q(cpi, base_qindex + delta2, correction_factor);
    core_impl::estimate_bits_at_q(
        (&raw const (*cm).mi_params.MBs).read(),
        (&raw const (*cm).mi_params.mi_rows).read(),
        (&raw const (*cm).mi_params.mi_cols).read(),
        (&raw const (*cr).actual_num_seg1_blocks).read(),
        (&raw const (*cr).actual_num_seg2_blocks).read(),
        (&raw const (*cr).percent_refresh).read(),
        (&raw const (*cpi).rc.rtc_external_ratectrl).read() != 0,
        bits_base,
        bits_seg1,
        bits_seg2,
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with initialized
// `common`, `rc`, `sf`, and non-null `cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_rc_bits_per_mb(
    cpi: *const AV1_COMP,
    i: i32,
    correction_factor: f64,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let cr = (&raw const (*cpi).cyclic_refresh).read();
    let frame_type = (&raw const (*cm).current_frame.frame_type).read();
    let rate_factor = (&raw const (*cr).rate_ratio_qdelta).read();
    let raw_deltaq = av1_compute_qdelta_by_rate(cpi, frame_type, i, rate_factor);
    let deltaq = core_impl::clamp_deltaq(raw_deltaq, (&raw const (*cr).max_qdelta_perc).read(), i);
    let accurate_estimate = (&raw const (*cpi).sf.hl_sf.accurate_bit_estimate).read();
    let bits_base = av1_rc_bits_per_mb(cpi, frame_type, i, correction_factor, accurate_estimate);
    let bits_boost = av1_rc_bits_per_mb(
        cpi,
        frame_type,
        i + deltaq,
        correction_factor,
        accurate_estimate,
    );
    core_impl::rc_bits_per_mb(
        (&raw const (*cm).mi_params.MBs).read(),
        (&raw const (*cm).mi_params.mi_rows).read(),
        (&raw const (*cm).mi_params.mi_cols).read(),
        (&raw const (*cr).target_num_seg_blocks).read(),
        (&raw const (*cr).actual_num_seg1_blocks).read(),
        (&raw const (*cr).actual_num_seg2_blocks).read(),
        (&raw const (*cr).percent_refresh).read(),
        (&raw const (*cpi).rc.rtc_external_ratectrl).read() != 0,
        bits_base,
        bits_boost,
    )
}

// SAFETY: caller guarantees `cpi` and `x` point to valid structures, `cm->seg.enabled != 0`,
// `xd->mi[0]` points to a valid `MB_MODE_INFO`, `cr->map`, `cpi->enc_seg.map`, and
// `cm->cur_frame->seg_map` each cover `mi_rows * mi_cols` entries, and no other thread
// concurrently accesses the `[mi_row..mi_row + ymis) x [mi_col..mi_col + xmis)` rectangle
// of those maps.
pub unsafe extern "C-unwind" fn av1_cyclic_reset_segment_skip(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    dry_run: RUN_TYPE,
) {
    let mut cdf_num: i32 = 0;
    let cm = &raw const (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = (*xd).mi.read();
    let prev_segment_id = (*mbmi).segment_id() as i32;
    let cr = (&raw const (*cpi).cyclic_refresh).read();
    let mi_rows = (&raw const (*cm).mi_params.mi_rows).read();
    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let (xmis, ymis) = core_impl::clipped_block_mi_dims(bsize, mi_row, mi_col, mi_rows, mi_cols);
    c_assert!(
        (&raw const (*cm).seg.enabled).read() != 0,
        c"cm->seg.enabled",
        c"upstream/aom/av1/encoder/aq_cyclicrefresh.c",
        166,
        c"av1_cyclic_reset_segment_skip"
    );
    let skip_over4x4 = (&raw const (*cr).skip_over4x4).read();
    if skip_over4x4 == 0 && (&raw const (*cpi).roi.reference_enabled).read() == 0 {
        let new_seg = av1_get_spatial_seg_pred(cm, xd, &raw mut cdf_num, skip_over4x4) as u8;
        (*mbmi).set_segment_id(new_seg);
        if prev_segment_id != new_seg as i32 {
            let block_index = (mi_row * mi_cols + mi_col) as usize;
            let mi_stride = mi_cols as usize;
            let row_len = xmis as usize;
            let cr_map_ptr = (&raw const (*cr).map).read().cast::<MaybeUninit<i8>>();
            let enc_map_ptr = (&raw const (*cpi).enc_seg.map)
                .read()
                .cast::<MaybeUninit<u8>>();
            let cur_frame = (&raw const (*cm).cur_frame).read();
            let cur_map_ptr = (&raw const (*cur_frame).seg_map)
                .read()
                .cast::<MaybeUninit<u8>>();
            // Slice strictly each row segment belonging to this block so concurrent
            // tile/row-MT workers updating disjoint blocks never form overlapping `&mut` slices.
            for mi_y in 0..ymis as usize {
                let offset = block_index + mi_y * mi_stride;
                slice::from_raw_parts_mut(cr_map_ptr.add(offset), row_len)
                    .fill(MaybeUninit::new(0i8));
                slice::from_raw_parts_mut(enc_map_ptr.add(offset), row_len)
                    .fill(MaybeUninit::new(new_seg));
                slice::from_raw_parts_mut(cur_map_ptr.add(offset), row_len)
                    .fill(MaybeUninit::new(new_seg));
            }
        }
    }
    if dry_run == 0 {
        let (d1, d2) = core_impl::segment_counter_delta(prev_segment_id, xmis * ymis);
        if d1 != 0 {
            let cur = (&raw const (*x).actual_num_seg1_blocks).read();
            (&raw mut (*x).actual_num_seg1_blocks).write(cur - d1);
        } else if d2 != 0 {
            let cur = (&raw const (*x).actual_num_seg2_blocks).read();
            (&raw mut (*x).actual_num_seg2_blocks).write(cur - d2);
        }
    }
}

// SAFETY: caller guarantees `cpi` and `x` point to valid structures, `xd->mi[0]` points to
// an initialized `MB_MODE_INFO`, `cr->map`, `cpi->enc_seg.map`, and
// `cm->cur_frame->seg_map` each cover `mi_rows * mi_cols` entries, and no other thread
// concurrently accesses the `[mi_row..mi_row + ymis) x [mi_col..mi_col + xmis)` rectangle
// of those maps.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_update_segment(
    cpi: *const AV1_COMP,
    x: *mut MACROBLOCK,
    mi_row: i32,
    mi_col: i32,
    bsize: BLOCK_SIZE,
    rate: i64,
    dist: i64,
    skip: i32,
    dry_run: RUN_TYPE,
) {
    let cm = &raw const (*cpi).common;
    let xd = &raw mut (*x).e_mbd;
    let mbmi = (*xd).mi.read();
    let cr = (&raw const (*cpi).cyclic_refresh).read();
    let mi_rows = (&raw const (*cm).mi_params.mi_rows).read();
    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let (xmis, ymis) = core_impl::clipped_block_mi_dims(bsize, mi_row, mi_col, mi_rows, mi_cols);
    let block_index = (mi_row * mi_cols + mi_col) as usize;
    let noise_level = if (&raw const (*cpi).noise_estimate.enabled).read() != 0 {
        (&raw const (*cpi).noise_estimate.level).read() as i32
    } else {
        0
    };
    let refresh_this_block = core_impl::candidate_refresh_aq(
        (&raw const (*cr).thresh_dist_sb).read(),
        (&raw const (*cr).thresh_rate_sb).read(),
        (&raw const (*cr).motion_thresh).read(),
        (&raw const (*cr).rate_boost_fac).read(),
        (&raw const (*mbmi).mv[0].as_mv).read(),
        (&raw const (*mbmi).mv[0].as_int).read(),
        has_second_ref(mbmi) != 0,
        is_inter_block(mbmi) != 0,
        rate,
        dist,
        bsize,
        noise_level,
    );
    let sh = if (&raw const (*cr).skip_over4x4).read() != 0 {
        2usize
    } else {
        1usize
    };
    let cr_map_ptr = (&raw const (*cr).map).read();
    let cur_map_val = cr_map_ptr.add(block_index).read();
    let (segment_id, new_map_val) = core_impl::compute_update_segment_state(
        (*mbmi).segment_id(),
        cur_map_val,
        refresh_this_block,
        skip,
        (&raw const (*cr).time_for_refresh).read(),
    );
    (*mbmi).set_segment_id(segment_id);

    let mi_stride = mi_cols as usize;
    let row_len = xmis as usize;
    let cr_map_uninit = cr_map_ptr.cast::<MaybeUninit<i8>>();
    let enc_map_ptr = (&raw const (*cpi).enc_seg.map)
        .read()
        .cast::<MaybeUninit<u8>>();
    let cur_frame = (&raw const (*cm).cur_frame).read();
    let cur_map_ptr = (&raw const (*cur_frame).seg_map)
        .read()
        .cast::<MaybeUninit<u8>>();
    // Slice strictly each row segment belonging to this block so concurrent
    // tile/row-MT workers updating disjoint blocks never form overlapping `&mut` slices.
    let mut mi_y = 0usize;
    while mi_y < ymis as usize {
        let offset = block_index + mi_y * mi_stride;
        slice::from_raw_parts_mut(cr_map_uninit.add(offset), row_len)
            .fill(MaybeUninit::new(new_map_val));
        slice::from_raw_parts_mut(enc_map_ptr.add(offset), row_len)
            .fill(MaybeUninit::new(segment_id));
        slice::from_raw_parts_mut(cur_map_ptr.add(offset), row_len)
            .fill(MaybeUninit::new(segment_id));
        mi_y += sh;
    }

    if dry_run == 0 {
        let (d1, d2) = core_impl::segment_counter_delta(segment_id as i32, xmis * ymis);
        if d1 != 0 {
            let cur = (&raw const (*x).actual_num_seg1_blocks).read();
            (&raw mut (*x).actual_num_seg1_blocks).write(cur + d1);
        } else if d2 != 0 {
            let cur = (&raw const (*x).actual_num_seg2_blocks).read();
            (&raw mut (*x).actual_num_seg2_blocks).write(cur + d2);
        }
    }
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK`.
pub unsafe extern "C-unwind" fn av1_init_cyclic_refresh_counters(x: *mut MACROBLOCK) {
    (&raw mut (*x).actual_num_seg1_blocks).write(0);
    (&raw mut (*x).actual_num_seg2_blocks).write(0);
}

// SAFETY: caller guarantees `cyclic_refresh` and `x` point to valid initialized structs.
pub unsafe extern "C-unwind" fn av1_accumulate_cyclic_refresh_counters(
    cyclic_refresh: *mut CYCLIC_REFRESH,
    x: *const MACROBLOCK,
) {
    let s1 = (&raw const (*cyclic_refresh).actual_num_seg1_blocks).read()
        + (&raw const (*x).actual_num_seg1_blocks).read();
    let s2 = (&raw const (*cyclic_refresh).actual_num_seg2_blocks).read()
        + (&raw const (*x).actual_num_seg2_blocks).read();
    (&raw mut (*cyclic_refresh).actual_num_seg1_blocks).write(s1);
    (&raw mut (*cyclic_refresh).actual_num_seg2_blocks).write(s2);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// `cyclic_refresh` pointers and `sf.rt_sf.gf_length_lvl` in `0..=1`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_set_golden_update(cpi: *mut AV1_COMP) {
    let ppi = (&raw const (*cpi).ppi).read();
    let cr = (&raw const (*cpi).cyclic_refresh).read();
    let interval = core_impl::compute_golden_update_interval(
        (&raw const (*cr).percent_refresh).read(),
        (&raw const (*cpi).sf.rt_sf.gf_length_lvl).read(),
        (&raw const (*cpi).rc.avg_frame_low_motion).read(),
    );
    (&raw mut (*ppi).p_rc.baseline_gf_interval).write(interval);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// `common.seq_params`, `cyclic_refresh`, and (when `svc.number_spatial_layers > 1`)
// `svc.layer_context` covering `svc.temporal_layer_id`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_update_parameters(cpi: *mut AV1_COMP) {
    let ppi = (&raw const (*cpi).ppi).read();
    let cm = &raw const (*cpi).common;
    let cr = (&raw const (*cpi).cyclic_refresh).read();
    let seq_params = (&raw const (*cm).seq_params).read();
    let num_sl = (&raw const (*cpi).svc.number_spatial_layers).read();
    let tl_id = (&raw const (*cpi).svc.temporal_layer_id).read();
    let layer_is_key_frame = if num_sl > 1 {
        let lc_ptr = (&raw const (*cpi).svc.layer_context).read();
        (&raw const (*lc_ptr.offset(tl_id as isize)).is_key_frame).read()
    } else {
        0
    };
    let inputs = core_impl::UpdateParamsInputs {
        best_quality: (&raw const (*cpi).rc.best_quality).read(),
        high_source_sad: (&raw const (*cpi).rc.high_source_sad).read(),
        content: (&raw const (*cpi).oxcf.tune_cfg.content).read(),
        use_svc: (&raw const (*ppi).use_svc).read(),
        frames_since_key: (&raw const (*cpi).rc.frames_since_key).read(),
        counter_encode_maxq_scene_change: (&raw const (*cr).counter_encode_maxq_scene_change)
            .read(),
        frame_is_intra_only: frame_is_intra_only(cm) != 0,
        bias_recovery_frame: (&raw const (*ppi).rtc_ref.bias_recovery_frame).read(),
        speed: (&raw const (*cpi).oxcf.speed).read(),
        roi_enabled: (&raw const (*cpi).roi.enabled).read(),
        lossless_requested: is_lossless_requested(&raw const (*cpi).oxcf.rc_cfg) != 0,
        is_one_pass_rt_lag: is_one_pass_rt_lag_params(cpi) != 0,
        refresh_alt_ref: (&raw const (*cpi).refresh_frame.alt_ref_frame).read(),
        is_src_frame_alt_ref: (&raw const (*cpi).rc.is_src_frame_alt_ref).read(),
        high_motion_content_screen_rtc: (&raw const (*cpi).rc.high_motion_content_screen_rtc)
            .read(),
        temporal_layer_id: tl_id,
        number_temporal_layers: (&raw const (*cpi).svc.number_temporal_layers).read(),
        number_spatial_layers: num_sl,
        prev_number_spatial_layers: (&raw const (*cpi).svc.prev_number_spatial_layers).read(),
        layer_is_key_frame,
        avg_frame_qindex_inter: (&raw const (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize])
            .read(),
        avg_frame_low_motion: (&raw const (*cpi).rc.avg_frame_low_motion).read(),
        active_map_enabled: (&raw const (*cpi).active_map.enabled).read() != 0,
        percent_blocks_inactive: (&raw const (*cpi).rc.percent_blocks_inactive).read(),
        sb_size: (&raw const (*seq_params).sb_size).read(),
        rc_1_frame: (&raw const (*cpi).rc.rc_1_frame).read(),
        rc_2_frame: (&raw const (*cpi).rc.rc_2_frame).read(),
        width: (&raw const (*cm).width).read(),
        height: (&raw const (*cm).height).read(),
        avg_frame_bandwidth: (&raw const (*cpi).rc.avg_frame_bandwidth).read(),
        rc_mode: (&raw const (*cpi).oxcf.rc_cfg.mode).read(),
        refresh_golden_frame: (&raw const (*cpi).refresh_frame.golden_frame).read(),
        rtc_external_ratectrl: (&raw const (*cpi).rc.rtc_external_ratectrl).read(),
        mi_rows: (&raw const (*cm).mi_params.mi_rows).read(),
        mi_cols: (&raw const (*cm).mi_params.mi_cols).read(),
        cur_percent_refresh_adjustment: (&raw const (*cr).percent_refresh_adjustment).read(),
        cur_rate_ratio_qdelta_adjustment: (&raw const (*cr).rate_ratio_qdelta_adjustment).read(),
    };
    let out = core_impl::compute_update_parameters(&inputs);
    (&raw mut (*cr).percent_refresh_adjustment).write(out.percent_refresh_adjustment);
    (&raw mut (*cr).rate_ratio_qdelta_adjustment).write(out.rate_ratio_qdelta_adjustment);
    (&raw mut (*cr).skip_over4x4).write(out.skip_over4x4);
    (&raw mut (*cr).apply_cyclic_refresh).write(out.apply_cyclic_refresh);
    if let Some(active) = out.active_params {
        (&raw mut (*cr).percent_refresh).write(active.percent_refresh);
        (&raw mut (*cr).max_qdelta_perc).write(active.max_qdelta_perc);
        (&raw mut (*cr).time_for_refresh).write(active.time_for_refresh);
        (&raw mut (*cr).use_block_sad_scene_det).write(active.use_block_sad_scene_det);
        (&raw mut (*cr).motion_thresh).write(active.motion_thresh);
        (&raw mut (*cr).rate_boost_fac).write(active.rate_boost_fac);
        (&raw mut (*cr).rate_ratio_qdelta).write(active.rate_ratio_qdelta);
        if let Some((seg1, seg2)) = active.external_seg_blocks {
            (&raw mut (*cr).actual_num_seg1_blocks).write(seg1);
            (&raw mut (*cr).actual_num_seg2_blocks).write(seg2);
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// `common.seq_params`, `cyclic_refresh`, `cr->map`, `cpi->enc_seg.map`, and
// optional `active_map.map` / `src_sad_blk_64x64` buffers matching the frame dimensions.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_setup(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let ppi = (&raw const (*cpi).ppi).read();
    let cr = (&raw const (*cpi).cyclic_refresh).read();
    let seg = &raw mut (*cm).seg;
    let scene_change_detected = (&raw const (*cpi).rc.high_source_sad).read() != 0;
    let gf_idx = (&raw const (*cpi).gf_frame_index).read() as usize;
    let boost_index = (15).min((&raw const (*ppi).p_rc.gfu_boost).read() / 100);
    let layer_depth = (&raw const (*ppi).gf_group.layer_depth[gf_idx])
        .read()
        .min(6);
    let frame_type = (&raw const (*cm).current_frame.frame_type).read();
    let mi_rows = (&raw const (*cm).mi_params.mi_rows).read();
    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let total_mi = (mi_rows * mi_cols) as usize;
    let width = (&raw const (*cm).width).read();
    let height = (&raw const (*cm).height).read();

    let prev_frame = (&raw const (*cm).prev_frame).read();
    let resolution_change = (&raw const (*cpi).rc.rtc_external_ratectrl).read() == 0
        && !prev_frame.is_null()
        && (&raw const (*cpi).svc.number_spatial_layers).read() == 1
        && (width != (&raw const (*prev_frame).width).read()
            || height != (&raw const (*prev_frame).height).read());
    if resolution_change && (&raw const (*cpi).svc.temporal_layer_id).read() == 0 {
        slice::from_raw_parts_mut(
            (&raw const (*cr).map).read().cast::<MaybeUninit<i8>>(),
            total_mi,
        )
        .fill(MaybeUninit::new(0));
        (&raw mut (*cr).sb_index).write(0);
        (&raw mut (*cr).last_sb_index).write(0);
        (&raw mut (*cpi).refresh_frame.golden_frame).write(true);
        (&raw mut (*cr).apply_cyclic_refresh).write(0);
        (&raw mut (*cr).counter_encode_maxq_scene_change).write(0);
        (&raw mut (*cr).percent_refresh_adjustment).write(5);
        (&raw mut (*cr).rate_ratio_qdelta_adjustment).write(0.25f64);
    }

    if (&raw const (*cr).apply_cyclic_refresh).read() == 0 {
        if (&raw const (*cpi).active_map.enabled).read() == 0
            || (&raw const (*cpi).rc.percent_blocks_inactive).read() == 100
        {
            slice::from_raw_parts_mut(
                (&raw const (*cpi).enc_seg.map)
                    .read()
                    .cast::<MaybeUninit<u8>>(),
                total_mi,
            )
            .fill(MaybeUninit::new(0));
            av1_disable_segmentation(seg);
        }
        if frame_is_intra_only(cm) != 0
            || scene_change_detected
            || (&raw const (*ppi).rtc_ref.bias_recovery_frame).read()
        {
            (&raw mut (*cr).sb_index).write(0);
            (&raw mut (*cr).last_sb_index).write(0);
            (&raw mut (*cr).counter_encode_maxq_scene_change).write(0);
            (&raw mut (*cr).actual_num_seg1_blocks).write(0);
            (&raw mut (*cr).actual_num_seg2_blocks).write(0);
        }
        return;
    }

    let counter = (&raw const (*cr).counter_encode_maxq_scene_change).read() + 1;
    (&raw mut (*cr).counter_encode_maxq_scene_change).write(counter);
    let seq_params = (&raw const (*cm).seq_params).read();
    let bit_depth = (&raw const (*seq_params).bit_depth).read();
    let base_qindex = (&raw const (*cm).quant_params.base_qindex).read();
    let y_dc_delta_q = (&raw const (*cm).quant_params.y_dc_delta_q).read();
    let q = av1_convert_qindex_to_q(base_qindex, bit_depth);
    let (thresh_rate_sb, thresh_dist_sb) = core_impl::setup_thresholds(
        (&raw const (*cpi).rc.sb64_target_rate).read(),
        q,
        (&raw const (*cpi).oxcf.speed).read(),
        width,
        height,
    );
    (&raw mut (*cr).thresh_rate_sb).write(thresh_rate_sb);
    (&raw mut (*cr).thresh_dist_sb).write(thresh_dist_sb);

    av1_enable_segmentation(seg);
    let active_map_enabled = (&raw const (*cpi).active_map.enabled).read() != 0;
    if !active_map_enabled {
        av1_clearall_segfeatures(seg);
    }
    av1_disable_segfeature(seg, CR_SEGMENT_ID_BASE, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);
    av1_enable_segfeature(seg, CR_SEGMENT_ID_BOOST1, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);
    av1_enable_segfeature(seg, CR_SEGMENT_ID_BOOST2, SEG_LVL_ALT_Q as SEG_LVL_FEATURES);

    let max_qdelta_perc = (&raw const (*cr).max_qdelta_perc).read();
    let rate_ratio_qdelta = (&raw const (*cr).rate_ratio_qdelta).read();
    let raw_delta1 = av1_compute_qdelta_by_rate(cpi, frame_type, base_qindex, rate_ratio_qdelta);
    let qindex_delta1 = core_impl::clamp_deltaq(raw_delta1, max_qdelta_perc, base_qindex);
    (&raw mut (*cr).qindex_delta[1]).write(qindex_delta1);
    let qindex2 = clamp(base_qindex + y_dc_delta_q + qindex_delta1, 0, MAXQ);
    let rdmult = av1_compute_rd_mult(
        qindex2,
        bit_depth,
        (&raw const (*ppi).gf_group.update_type[gf_idx]).read(),
        layer_depth,
        boost_index,
        frame_type,
        (&raw const (*cpi).oxcf.q_cfg.use_fixed_qp_offsets).read(),
        is_stat_consumption_stage(cpi),
        (&raw const (*cpi).oxcf.tune_cfg.tuning).read(),
        (&raw const (*cpi).oxcf.mode).read(),
    );
    (&raw mut (*cr).rdmult).write(rdmult);
    av1_set_segdata(
        seg,
        CR_SEGMENT_ID_BOOST1,
        SEG_LVL_ALT_Q as SEG_LVL_FEATURES,
        qindex_delta1,
    );

    let rate_factor2 =
        core_impl::boost2_rate_factor((&raw const (*cr).rate_boost_fac).read(), rate_ratio_qdelta);
    let raw_delta2 = av1_compute_qdelta_by_rate(cpi, frame_type, base_qindex, rate_factor2);
    let qindex_delta2 = core_impl::clamp_deltaq(raw_delta2, max_qdelta_perc, base_qindex);
    (&raw mut (*cr).qindex_delta[2]).write(qindex_delta2);
    av1_set_segdata(
        seg,
        CR_SEGMENT_ID_BOOST2,
        SEG_LVL_ALT_Q as SEG_LVL_FEATURES,
        qindex_delta2,
    );

    let mib_size = (&raw const (*seq_params).mib_size).read();
    let sb_cols = (mi_cols + mib_size - 1) / mib_size;
    let sb_rows = (mi_rows + mib_size - 1) / mib_size;
    let map_inputs = core_impl::UpdateMapInputs {
        mi_rows,
        mi_cols,
        mib_size,
        width,
        height,
        active_map_enabled,
        percent_refresh: (&raw const (*cr).percent_refresh).read(),
        sb_index: (&raw const (*cr).sb_index).read(),
        use_block_sad_scene_det: (&raw const (*cr).use_block_sad_scene_det).read() != 0,
        frames_since_key: (&raw const (*cpi).rc.frames_since_key).read(),
        counter_encode_maxq_scene_change: counter,
        svc_spatial_layer_id: (&raw const (*cpi).svc.spatial_layer_id).read(),
        svc_number_spatial_layers: (&raw const (*cpi).svc.number_spatial_layers).read(),
        svc_number_temporal_layers: (&raw const (*cpi).svc.number_temporal_layers).read(),
        svc_temporal_layer_id: (&raw const (*cpi).svc.temporal_layer_id).read(),
    };
    let cr_map = slice::from_raw_parts_mut((&raw const (*cr).map).read(), total_mi);
    let seg_map = slice::from_raw_parts_mut(
        (&raw const (*cpi).enc_seg.map)
            .read()
            .cast::<MaybeUninit<u8>>(),
        total_mi,
    );
    let active_map_4x4 = if active_map_enabled {
        Some(slice::from_raw_parts(
            (&raw const (*cpi).active_map.map).read(),
            total_mi,
        ))
    } else {
        None
    };
    let sad_ptr = (&raw const (*cpi).src_sad_blk_64x64).read();
    let src_sad = if !sad_ptr.is_null() {
        Some(slice::from_raw_parts(sad_ptr, (sb_cols * sb_rows) as usize))
    } else {
        None
    };
    let map_out = core_impl::update_map(&map_inputs, cr_map, seg_map, active_map_4x4, src_sad);
    (&raw mut (*cr).sb_index).write(map_out.sb_index);
    (&raw mut (*cr).last_sb_index).write(map_out.last_sb_index);
    (&raw mut (*cr).target_num_seg_blocks).write(map_out.target_num_seg_blocks);
    if map_out.disable_segmentation {
        av1_disable_segmentation(seg);
    }
}

// SAFETY: caller guarantees `cr` points to an initialized `CYCLIC_REFRESH`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_get_rdmult(cr: *const CYCLIC_REFRESH) -> i32 {
    (&raw const (*cr).rdmult).read()
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_disable_lf_cdef(cpi: *mut AV1_COMP) -> i32 {
    let cr = (&raw const (*cpi).cyclic_refresh).read();
    core_impl::should_disable_lf_cdef(
        (&raw const (*cpi).active_map.enabled).read() != 0,
        (&raw const (*cpi).rc.percent_blocks_inactive).read(),
        (&raw const (*cpi).sf.rt_sf.thresh_active_maps_skip_lf_cdef).read(),
        (&raw const (*cpi).rc.frames_since_key).read(),
        (&raw const (*cr).percent_refresh).read(),
        (&raw const (*cr).counter_encode_maxq_scene_change).read(),
        (&raw const (*cpi).rc.frame_source_sad).read(),
        (&raw const (*cpi).common.quant_params.base_qindex).read(),
        (&raw const (*cpi).rc.worst_quality).read(),
        (&raw const (*cpi).sf.rt_sf.skip_lf_screen).read(),
        (&raw const (*cpi).rc.high_source_sad).read(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyclic_refresh_core_decisions_and_map_update() {
        assert_eq!(cyclic_refresh_segment_id_boosted(CR_SEGMENT_ID_BASE), 0);
        assert_eq!(cyclic_refresh_segment_id_boosted(CR_SEGMENT_ID_BOOST1), 1);
        assert_eq!(cyclic_refresh_segment_id_boosted(CR_SEGMENT_ID_BOOST2), 1);

        assert_eq!(core_impl::clamp_deltaq(-50, 40, 100), -40);
        assert_eq!(core_impl::clamp_deltaq(-20, 40, 100), -20);
        assert_eq!(core_impl::compute_golden_update_interval(10, 0, 0), 80);
        assert_eq!(core_impl::compute_golden_update_interval(10, 1, 20), 16);
        assert_eq!(
            core_impl::compute_golden_update_interval(0, 0, 0),
            FIXED_GF_INTERVAL_RT
        );

        let mut cr_map = vec![0i8; 64];
        let mut seg_map = vec![MaybeUninit::<u8>::uninit(); 64];
        let in_p = core_impl::UpdateMapInputs {
            mi_rows: 8,
            mi_cols: 8,
            mib_size: 4,
            width: 32,
            height: 32,
            active_map_enabled: false,
            percent_refresh: 25,
            sb_index: 0,
            use_block_sad_scene_det: false,
            frames_since_key: 10,
            counter_encode_maxq_scene_change: 5,
            svc_spatial_layer_id: 0,
            svc_number_spatial_layers: 1,
            svc_number_temporal_layers: 1,
            svc_temporal_layer_id: 0,
        };
        let out = core_impl::update_map(&in_p, &mut cr_map, &mut seg_map, None, None);
        assert_eq!(out.target_num_seg_blocks, 16);
        assert_eq!(out.sb_index, 1);
        assert!(!out.disable_segmentation);
    }

    #[test]
    fn cyclic_refresh_alloc_and_free_roundtrip() {
        unsafe {
            let cr = av1_cyclic_refresh_alloc(8, 8);
            assert!(!cr.is_null());
            assert_eq!((&raw const (*cr).percent_refresh_adjustment).read(), 5);
            assert_eq!((&raw const (*cr).rate_ratio_qdelta_adjustment).read(), 0.25);
            assert_eq!(av1_cyclic_refresh_get_rdmult(cr), 0);
            av1_cyclic_refresh_free(cr);
            av1_cyclic_refresh_free(ptr::null_mut());
        }
    }

    #[test]
    fn concurrent_disjoint_blocks_update_and_reset_under_miri() {
        #[derive(Clone, Copy)]
        struct SendCpi(*const AV1_COMP);
        unsafe impl Send for SendCpi {}
        unsafe impl Sync for SendCpi {}

        struct SendMb(*mut MACROBLOCK);
        unsafe impl Send for SendMb {}

        unsafe {
            let mi_rows = 8i32;
            let mi_cols = 8i32;
            let total = (mi_rows * mi_cols) as usize;

            let mut cr = Box::new(MaybeUninit::<CYCLIC_REFRESH>::zeroed().assume_init());
            let mut cr_map = vec![0i8; total];
            let mut enc_map = vec![0u8; total];
            let mut cur_map = vec![0u8; total];

            cr.map = cr_map.as_mut_ptr();
            cr.thresh_dist_sb = i64::MAX;
            cr.thresh_rate_sb = i64::MAX;
            cr.motion_thresh = 32;
            cr.rate_boost_fac = 15;
            cr.time_for_refresh = 2;
            cr.skip_over4x4 = 0;

            let mut cur_frame = Box::new(MaybeUninit::<RefCntBuffer>::zeroed().assume_init());
            cur_frame.seg_map = cur_map.as_mut_ptr();

            let mut cpi = Box::new(MaybeUninit::<AV1_COMP>::zeroed().assume_init());
            cpi.common.mi_params.mi_rows = mi_rows;
            cpi.common.mi_params.mi_cols = mi_cols;
            cpi.common.seg.enabled = 1;
            cpi.common.cur_frame = &raw mut *cur_frame;
            cpi.cyclic_refresh = &raw mut *cr;
            cpi.enc_seg.map = enc_map.as_mut_ptr();

            // Allocate two independent worker MACROBLOCKs operating on adjacent disjoint
            // 16x16 (4x4 MI) blocks sharing the exact same MI rows [0..4): cols [0..4) vs [4..8).
            let mut x0 = Box::new(MaybeUninit::<MACROBLOCK>::zeroed().assume_init());
            let mut x1 = Box::new(MaybeUninit::<MACROBLOCK>::zeroed().assume_init());
            let mut mi0 = MaybeUninit::<MB_MODE_INFO>::zeroed().assume_init();
            let mut mi1 = MaybeUninit::<MB_MODE_INFO>::zeroed().assume_init();
            mi0.set_segment_id(CR_SEGMENT_ID_BOOST1 as u8);
            mi0.ref_frame[0] = LAST_FRAME as MV_REFERENCE_FRAME;
            mi0.ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
            mi1.set_segment_id(CR_SEGMENT_ID_BOOST1 as u8);
            mi1.ref_frame[0] = LAST_FRAME as MV_REFERENCE_FRAME;
            mi1.ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
            let mut mi0_ptr: *mut MB_MODE_INFO = &raw mut mi0;
            let mut mi1_ptr: *mut MB_MODE_INFO = &raw mut mi1;
            x0.e_mbd.mi = &raw mut mi0_ptr;
            x1.e_mbd.mi = &raw mut mi1_ptr;

            let shared_cpi = SendCpi(&raw const *cpi);
            let mb0 = SendMb(&raw mut *x0);
            let mb1 = SendMb(&raw mut *x1);

            std::thread::scope(|s| {
                let h0 = s.spawn(move || {
                    let c = shared_cpi;
                    let mb = mb0;
                    av1_cyclic_refresh_update_segment(
                        c.0,
                        mb.0,
                        0,
                        0,
                        BLOCK_16X16,
                        100,
                        50,
                        0,
                        0 as RUN_TYPE,
                    );
                    av1_cyclic_reset_segment_skip(c.0, mb.0, 0, 0, BLOCK_16X16, 0 as RUN_TYPE);
                });
                let h1 = s.spawn(move || {
                    let c = shared_cpi;
                    let mb = mb1;
                    av1_cyclic_refresh_update_segment(
                        c.0,
                        mb.0,
                        0,
                        4,
                        BLOCK_16X16,
                        100,
                        50,
                        0,
                        0 as RUN_TYPE,
                    );
                    av1_cyclic_reset_segment_skip(c.0, mb.0, 0, 4, BLOCK_16X16, 0 as RUN_TYPE);
                });
                h0.join().unwrap();
                h1.join().unwrap();
            });

            // Both disjoint rectangles updated and then reset back to base segment cleanly.
            for r in 0..4usize {
                for c in 0..8usize {
                    let idx = r * mi_cols as usize + c;
                    assert_eq!(cr_map[idx], 0);
                    assert_eq!(enc_map[idx], CR_SEGMENT_ID_BASE as u8);
                    assert_eq!(cur_map[idx], CR_SEGMENT_ID_BASE as u8);
                }
            }
            assert_eq!(x0.actual_num_seg2_blocks, 0);
            assert_eq!(x1.actual_num_seg2_blocks, 0);
        }
    }

    #[cfg(all(not(miri), feature = "encode", feature = "decode"))]
    #[test]
    fn multiframe_realtime_4thread_cyclic_refresh_roundtrip() {
        use crate::{
            DecodeConfig, Decoder, EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame,
            Packet, PixelFormat, RateControlMode, Usage,
        };

        let width = 256usize;
        let height = 256usize;
        let num_frames = 8usize;

        let mut cfg = EncodeConfig::default_for(Usage::Realtime).expect("default realtime");
        cfg.set_size(width as u32, height as u32)
            .set_end_usage(RateControlMode::Cbr)
            .set_target_bitrate(320)
            .set_lag_in_frames(0)
            .set_limit(num_frames as u32)
            .set_threads(4);

        let mut enc = Encoder::open(&cfg).expect("open 4-thread realtime encoder");
        enc.set_control(EncoderControl::CpuUsed(8))
            .expect("set cpu-used");
        enc.set_control(EncoderControl::AqMode(CYCLIC_REFRESH_AQ as u32))
            .expect("set aq-mode=3");
        enc.set_control(EncoderControl::TileColumns(1))
            .expect("set tile-columns");
        enc.set_control(EncoderControl::TileRows(1))
            .expect("set tile-rows");
        enc.set_control(EncoderControl::RowMt(true))
            .expect("set row-mt");

        let mut packets_out: Vec<Vec<u8>> = Vec::new();
        for f in 0..num_frames {
            let mut y = vec![0u8; width * height];
            let cw = width / 2;
            let ch = height / 2;
            let mut u = vec![128u8; cw * ch];
            let mut v = vec![128u8; cw * ch];
            for row in 0..height {
                for col in 0..width {
                    let xx = col + f * 3;
                    let yy = row + f * 2;
                    let checker = (((xx / 16) + (yy / 16)) & 1) as u8 * 72;
                    let tex = ((xx.wrapping_mul(5) ^ yy.wrapping_mul(3)) & 0x3f) as u8;
                    y[row * width + col] = 40u8.wrapping_add(checker).wrapping_add(tex);
                }
            }
            for row in 0..ch {
                for col in 0..cw {
                    let idx = row * cw + col;
                    u[idx] = 96u8.wrapping_add((((col + f * 2) * 3) & 0x3f) as u8);
                    v[idx] = 160u8.wrapping_sub((((row + f * 2) * 3) & 0x3f) as u8);
                }
            }
            let frame = Frame::from_u8(
                width as u32,
                height as u32,
                PixelFormat::I420,
                [&y, &u, &v],
                [width, cw, cw],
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
        let mut decoded = 0usize;
        for data in &packets_out {
            dec.decode(data).expect("decode packet");
            while let Some(pic) = dec.next_picture().expect("next picture") {
                assert_eq!(pic.width(), width as u32);
                assert_eq!(pic.height(), height as u32);
                decoded += 1;
            }
        }
        assert_eq!(
            decoded, num_frames,
            "all 8 4-thread realtime aq-mode=3 frames must emit and decode"
        );
    }
}
