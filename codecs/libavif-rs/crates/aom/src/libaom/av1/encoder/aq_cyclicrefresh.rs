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
    av1_compute_qdelta_by_rate, av1_estimate_bits_at_q, av1_rc_bits_per_mb,
};
use crate::av1::encoder::rd::av1_compute_rd_mult;
use crate::av1::encoder::segmentation::{
    av1_disable_segfeature, av1_disable_segmentation, av1_enable_segmentation,
};
use crate::av1::encoder::types::*;
use crate::types::*;

#[forbid(unsafe_code)]
mod core_impl {
    use core::mem::MaybeUninit;

    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
    use crate::av1::encoder::ratectrl::av1_convert_qindex_to_q;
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

    #[inline]
    pub(super) fn assert_seg_enabled(enabled: u8) {
        c_assert!(
            enabled != 0,
            c"cm->seg.enabled",
            c"upstream/aom/av1/encoder/aq_cyclicrefresh.c",
            166,
            c"av1_cyclic_reset_segment_skip"
        );
    }

    #[inline]
    pub(super) fn init_cyclic_refresh_struct(cr: &mut CYCLIC_REFRESH, map: *mut i8) {
        cr.map = map;
        cr.counter_encode_maxq_scene_change = 0;
        cr.percent_refresh_adjustment = 5;
        cr.rate_ratio_qdelta_adjustment = 0.25f64;
    }

    #[inline]
    pub(super) fn apply_update_parameters(cr: &mut CYCLIC_REFRESH, out: &UpdateParamsOutputs) {
        cr.percent_refresh_adjustment = out.percent_refresh_adjustment;
        cr.rate_ratio_qdelta_adjustment = out.rate_ratio_qdelta_adjustment;
        cr.skip_over4x4 = out.skip_over4x4;
        cr.apply_cyclic_refresh = out.apply_cyclic_refresh;
        if let Some(active) = &out.active_params {
            cr.percent_refresh = active.percent_refresh;
            cr.max_qdelta_perc = active.max_qdelta_perc;
            cr.time_for_refresh = active.time_for_refresh;
            cr.use_block_sad_scene_det = active.use_block_sad_scene_det;
            cr.motion_thresh = active.motion_thresh;
            cr.rate_boost_fac = active.rate_boost_fac;
            cr.rate_ratio_qdelta = active.rate_ratio_qdelta;
            if let Some((seg1, seg2)) = active.external_seg_blocks {
                cr.actual_num_seg1_blocks = seg1;
                cr.actual_num_seg2_blocks = seg2;
            }
        }
    }

    #[inline]
    pub(super) fn for_each_block_row_offset(
        mi_row: i32,
        mi_col: i32,
        mi_cols: i32,
        ymis: i32,
        step: usize,
        mut f: impl FnMut(usize),
    ) {
        let block_index = (mi_row * mi_cols + mi_col) as usize;
        let mi_stride = mi_cols as usize;
        let mut mi_y = 0usize;
        while mi_y < ymis as usize {
            f(block_index + mi_y * mi_stride);
            mi_y += step;
        }
    }

    #[inline]
    pub(super) fn apply_counter_delta(
        seg1: &mut i32,
        seg2: &mut i32,
        segment_id: i32,
        area: i32,
        sign: i32,
    ) {
        let (d1, d2) = segment_counter_delta(segment_id, area);
        if d1 != 0 {
            *seg1 += sign * d1;
        } else if d2 != 0 {
            *seg2 += sign * d2;
        }
    }

    #[inline]
    pub(super) fn is_resolution_change(
        rtc_external_ratectrl: i32,
        has_prev_frame: bool,
        num_spatial_layers: i32,
        temporal_layer_id: i32,
        width: i32,
        height: i32,
        prev_width: i32,
        prev_height: i32,
    ) -> bool {
        rtc_external_ratectrl == 0
            && has_prev_frame
            && num_spatial_layers == 1
            && (width != prev_width || height != prev_height)
            && temporal_layer_id == 0
    }

    #[inline]
    pub(super) fn reset_on_resolution_change(cr: &mut CYCLIC_REFRESH) {
        cr.sb_index = 0;
        cr.last_sb_index = 0;
        cr.apply_cyclic_refresh = 0;
        cr.counter_encode_maxq_scene_change = 0;
        cr.percent_refresh_adjustment = 5;
        cr.rate_ratio_qdelta_adjustment = 0.25f64;
    }

    #[inline]
    pub(super) fn reset_when_disabled(cr: &mut CYCLIC_REFRESH) {
        cr.sb_index = 0;
        cr.last_sb_index = 0;
        cr.counter_encode_maxq_scene_change = 0;
        cr.actual_num_seg1_blocks = 0;
        cr.actual_num_seg2_blocks = 0;
    }

    #[inline]
    pub(super) fn apply_setup_map_outputs(cr: &mut CYCLIC_REFRESH, map_out: &UpdateMapOutputs) {
        cr.sb_index = map_out.sb_index;
        cr.last_sb_index = map_out.last_sb_index;
        cr.target_num_seg_blocks = map_out.target_num_seg_blocks;
    }

    #[inline]
    pub(super) fn setup_sb_grid_len(mi_rows: i32, mi_cols: i32, mib_size: i32) -> usize {
        let sb_cols = (mi_cols + mib_size - 1) / mib_size;
        let sb_rows = (mi_rows + mib_size - 1) / mib_size;
        (sb_cols * sb_rows) as usize
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_parameters_from_state(
        cr: &mut CYCLIC_REFRESH,
        oxcf: &AV1EncoderConfig,
        rc: &RATE_CONTROL,
        svc: &SVC,
        rf: &RefreshFrameInfo,
        am: &ActiveMap,
        mp: &CommonModeInfoParams,
        sq: &SequenceHeader,
        flags: (u8, i32, bool, bool, bool, bool, i32, i32, i32, i32),
    ) {
        let (roi_en, use_svc, intra, br, ll, lag, lk, avq, width, height) = flags;
        let inputs = UpdateParamsInputs {
            best_quality: rc.best_quality,
            high_source_sad: rc.high_source_sad,
            content: oxcf.tune_cfg.content,
            use_svc,
            frames_since_key: rc.frames_since_key,
            counter_encode_maxq_scene_change: cr.counter_encode_maxq_scene_change,
            frame_is_intra_only: intra,
            bias_recovery_frame: br,
            speed: oxcf.speed,
            roi_enabled: roi_en,
            lossless_requested: ll,
            is_one_pass_rt_lag: lag,
            refresh_alt_ref: rf.alt_ref_frame,
            is_src_frame_alt_ref: rc.is_src_frame_alt_ref,
            high_motion_content_screen_rtc: rc.high_motion_content_screen_rtc,
            temporal_layer_id: svc.temporal_layer_id,
            number_temporal_layers: svc.number_temporal_layers,
            number_spatial_layers: svc.number_spatial_layers,
            prev_number_spatial_layers: svc.prev_number_spatial_layers,
            layer_is_key_frame: lk,
            avg_frame_qindex_inter: avq,
            avg_frame_low_motion: rc.avg_frame_low_motion,
            active_map_enabled: am.enabled != 0,
            percent_blocks_inactive: rc.percent_blocks_inactive,
            sb_size: sq.sb_size,
            rc_1_frame: rc.rc_1_frame,
            rc_2_frame: rc.rc_2_frame,
            width,
            height,
            avg_frame_bandwidth: rc.avg_frame_bandwidth,
            rc_mode: oxcf.rc_cfg.mode,
            refresh_golden_frame: rf.golden_frame,
            rtc_external_ratectrl: rc.rtc_external_ratectrl,
            mi_rows: mp.mi_rows,
            mi_cols: mp.mi_cols,
            cur_percent_refresh_adjustment: cr.percent_refresh_adjustment,
            cur_rate_ratio_qdelta_adjustment: cr.rate_ratio_qdelta_adjustment,
        };
        let out = compute_update_parameters(&inputs);
        apply_update_parameters(cr, &out);
    }

    #[derive(Clone, Copy)]
    pub(super) enum SegOp {
        Disable,
        EnableAndInit { clear_all: bool },
        SetAltQ(i32, i32),
    }

    #[inline]
    pub(super) fn setup_cyclic_refresh_core(
        muts: (&mut CYCLIC_REFRESH, &mut RefreshFrameInfo),
        refs: (
            &AV1EncoderConfig,
            &RATE_CONTROL,
            &SVC,
            &CommonModeInfoParams,
            &CommonQuantParams,
            &SequenceHeader,
        ),
        frame: (bool, i32, i32, Option<(i32, i32)>, bool, bool),
        maps: (
            &mut [i8],
            &mut [MaybeUninit<u8>],
            Option<&[u8]>,
            Option<&[u64]>,
        ),
        mut seg_op: impl FnMut(SegOp),
        mut qdelta_by_rate: impl FnMut(i32, f64) -> i32,
        mut compute_rdmult: impl FnMut(i32) -> i32,
    ) {
        let ((cr, refresh_frame), (oxcf, rc, svc, mp, qp, sq)) = (muts, refs);
        let (active_map_enabled, width, height, prev_dims, frame_is_intra, bias_recovery_frame) =
            frame;
        let (cr_map, enc_seg_map, active_map, src_sad_blk) = maps;
        let (mi_rows, mi_cols, mib_size, base_q, y_dc_delta_q, bit_depth) = (
            mp.mi_rows,
            mp.mi_cols,
            sq.mib_size,
            qp.base_qindex,
            qp.y_dc_delta_q,
            sq.bit_depth,
        );
        if let Some((pw, ph)) = prev_dims {
            if is_resolution_change(
                rc.rtc_external_ratectrl,
                true,
                svc.number_spatial_layers,
                svc.temporal_layer_id,
                width,
                height,
                pw,
                ph,
            ) {
                cr_map.fill(0);
                refresh_frame.golden_frame = true;
                reset_on_resolution_change(cr);
            }
        }
        if cr.apply_cyclic_refresh == 0 {
            if !active_map_enabled || rc.percent_blocks_inactive == 100 {
                enc_seg_map.fill(MaybeUninit::new(0));
                seg_op(SegOp::Disable);
            }
            if frame_is_intra || rc.high_source_sad != 0 || bias_recovery_frame {
                reset_when_disabled(cr);
            }
            return;
        }
        cr.counter_encode_maxq_scene_change += 1;
        let q = av1_convert_qindex_to_q(base_q, bit_depth);
        (cr.thresh_rate_sb, cr.thresh_dist_sb) =
            setup_thresholds(rc.sb64_target_rate, q, oxcf.speed, width, height);
        seg_op(SegOp::EnableAndInit {
            clear_all: !active_map_enabled,
        });
        let (max_perc, rate_ratio) = (cr.max_qdelta_perc, cr.rate_ratio_qdelta);
        let qd1 = clamp_deltaq(qdelta_by_rate(base_q, rate_ratio), max_perc, base_q);
        cr.qindex_delta[1] = qd1;
        cr.rdmult = compute_rdmult(clamp(base_q + y_dc_delta_q + qd1, 0, MAXQ));
        seg_op(SegOp::SetAltQ(CR_SEGMENT_ID_BOOST1, qd1));
        let rf2 = boost2_rate_factor(cr.rate_boost_fac, rate_ratio);
        let qd2 = clamp_deltaq(qdelta_by_rate(base_q, rf2), max_perc, base_q);
        cr.qindex_delta[2] = qd2;
        seg_op(SegOp::SetAltQ(CR_SEGMENT_ID_BOOST2, qd2));
        let map_inputs = UpdateMapInputs {
            mi_rows,
            mi_cols,
            mib_size,
            width,
            height,
            active_map_enabled,
            percent_refresh: cr.percent_refresh,
            sb_index: cr.sb_index,
            use_block_sad_scene_det: cr.use_block_sad_scene_det != 0,
            frames_since_key: rc.frames_since_key,
            counter_encode_maxq_scene_change: cr.counter_encode_maxq_scene_change,
            svc_spatial_layer_id: svc.spatial_layer_id,
            svc_number_spatial_layers: svc.number_spatial_layers,
            svc_number_temporal_layers: svc.number_temporal_layers,
            svc_temporal_layer_id: svc.temporal_layer_id,
        };
        let map_out = update_map(&map_inputs, cr_map, enc_seg_map, active_map, src_sad_blk);
        apply_setup_map_outputs(cr, &map_out);
        if map_out.disable_segmentation {
            seg_op(SegOp::Disable);
        }
    }

    #[inline]
    pub(super) fn disable_lf_cdef_from_state(
        rc: &RATE_CONTROL,
        sf: &SPEED_FEATURES,
        active_map: &ActiveMap,
        cr: &CYCLIC_REFRESH,
        base_qindex: i32,
    ) -> i32 {
        should_disable_lf_cdef(
            active_map.enabled != 0,
            rc.percent_blocks_inactive,
            sf.rt_sf.thresh_active_maps_skip_lf_cdef,
            rc.frames_since_key,
            cr.percent_refresh,
            cr.counter_encode_maxq_scene_change,
            rc.frame_source_sad,
            base_qindex,
            rc.worst_quality,
            sf.rt_sf.skip_lf_screen,
            rc.high_source_sad,
        )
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
    core_impl::init_cyclic_refresh_struct(&mut *cr, map);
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
        let map = core::mem::replace(&mut (*cr).map, ptr::null_mut());
        aom_free(map.cast());
        aom_free(cr.cast());
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with initialized
// `common`, `rc`, and non-null `cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_estimate_bits_at_q(
    cpi: *const AV1_COMP,
    cf: f64,
) -> i32 {
    let (cm, cr) = (
        &raw const (*cpi).common,
        (&raw const (*cpi).cyclic_refresh).read(),
    );
    let bq = (&raw const (*cm).quant_params.base_qindex).read();
    let (b0, b1, b2) = (
        av1_estimate_bits_at_q(cpi, bq, cf),
        av1_estimate_bits_at_q(cpi, bq + (&raw const (*cr).qindex_delta[1]).read(), cf),
        av1_estimate_bits_at_q(cpi, bq + (&raw const (*cr).qindex_delta[2]).read(), cf),
    );
    let mp = &(*cm).mi_params;
    let ext = (&raw const (*cpi).rc.rtc_external_ratectrl).read() != 0;
    core_impl::estimate_bits_at_q(
        mp.MBs,
        mp.mi_rows,
        mp.mi_cols,
        (*cr).actual_num_seg1_blocks,
        (*cr).actual_num_seg2_blocks,
        (*cr).percent_refresh,
        ext,
        b0,
        b1,
        b2,
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with initialized
// `common`, `rc`, `sf`, and non-null `cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_rc_bits_per_mb(
    cpi: *const AV1_COMP,
    i: i32,
    cf: f64,
) -> i32 {
    let (cm, cr) = (
        &raw const (*cpi).common,
        (&raw const (*cpi).cyclic_refresh).read(),
    );
    let (ft, acc) = (
        (&raw const (*cm).current_frame.frame_type).read(),
        (&raw const (*cpi).sf.hl_sf.accurate_bit_estimate).read(),
    );
    let dq = core_impl::clamp_deltaq(
        av1_compute_qdelta_by_rate(cpi, ft, i, (*cr).rate_ratio_qdelta),
        (*cr).max_qdelta_perc,
        i,
    );
    let (b0, bb, mp) = (
        av1_rc_bits_per_mb(cpi, ft, i, cf, acc),
        av1_rc_bits_per_mb(cpi, ft, i + dq, cf, acc),
        &(*cm).mi_params,
    );
    let ext = (&raw const (*cpi).rc.rtc_external_ratectrl).read() != 0;
    core_impl::rc_bits_per_mb(
        mp.MBs,
        mp.mi_rows,
        mp.mi_cols,
        (*cr).target_num_seg_blocks,
        (*cr).actual_num_seg1_blocks,
        (*cr).actual_num_seg2_blocks,
        (*cr).percent_refresh,
        ext,
        b0,
        bb,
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
    mr: i32,
    mc: i32,
    bs: BLOCK_SIZE,
    dr: RUN_TYPE,
) {
    let (mut cn, cm, xd) = (0i32, &raw const (*cpi).common, &raw mut (*x).e_mbd);
    let (mbmi, cr) = ((*xd).mi.read(), (&raw const (*cpi).cyclic_refresh).read());
    let (ps, mrs, mcs) = (
        (*mbmi).segment_id() as i32,
        (&raw const (*cm).mi_params.mi_rows).read(),
        (&raw const (*cm).mi_params.mi_cols).read(),
    );
    let (xm, ym) = core_impl::clipped_block_mi_dims(bs, mr, mc, mrs, mcs);
    core_impl::assert_seg_enabled((&raw const (*cm).seg.enabled).read());
    let so = (&raw const (*cr).skip_over4x4).read();
    if so == 0 && (&raw const (*cpi).roi.reference_enabled).read() == 0 {
        let ns = av1_get_spatial_seg_pred(cm, xd, &raw mut cn, so) as u8;
        (*mbmi).set_segment_id(ns);
        if ps != ns as i32 {
            let (n, m0) = (
                xm as usize,
                (&raw const (*cr).map).read().cast::<MaybeUninit<i8>>(),
            );
            let m1 = (&raw const (*cpi).enc_seg.map)
                .read()
                .cast::<MaybeUninit<u8>>();
            let m2 = (&raw const (*(&raw const (*cm).cur_frame).read()).seg_map)
                .read()
                .cast::<MaybeUninit<u8>>();
            core_impl::for_each_block_row_offset(mr, mc, mcs, ym, 1, |o| {
                slice::from_raw_parts_mut(m0.add(o), n).fill(MaybeUninit::new(0i8));
                slice::from_raw_parts_mut(m1.add(o), n).fill(MaybeUninit::new(ns));
                slice::from_raw_parts_mut(m2.add(o), n).fill(MaybeUninit::new(ns));
            });
        }
    }
    if dr == 0 {
        core_impl::apply_counter_delta(
            &mut (*x).actual_num_seg1_blocks,
            &mut (*x).actual_num_seg2_blocks,
            ps,
            xm * ym,
            -1,
        );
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
    mr: i32,
    mc: i32,
    bs: BLOCK_SIZE,
    rate: i64,
    dist: i64,
    skip: i32,
    dr: RUN_TYPE,
) {
    let (cm, mbmi, cr) = (
        &raw const (*cpi).common,
        (*x).e_mbd.mi.read(),
        (&raw const (*cpi).cyclic_refresh).read(),
    );
    let (mrs, mcs) = (
        (&raw const (*cm).mi_params.mi_rows).read(),
        (&raw const (*cm).mi_params.mi_cols).read(),
    );
    let (xm, ym) = core_impl::clipped_block_mi_dims(bs, mr, mc, mrs, mcs);
    let nl = if (&raw const (*cpi).noise_estimate.enabled).read() != 0 {
        (&raw const (*cpi).noise_estimate.level).read() as i32
    } else {
        0
    };
    let (td, tr, mt, rb) = (
        (&raw const (*cr).thresh_dist_sb).read(),
        (&raw const (*cr).thresh_rate_sb).read(),
        (&raw const (*cr).motion_thresh).read(),
        (&raw const (*cr).rate_boost_fac).read(),
    );
    let (mv0, mvi, s2, inter) = (
        (&raw const (*mbmi).mv[0].as_mv).read(),
        (&raw const (*mbmi).mv[0].as_int).read(),
        has_second_ref(mbmi) != 0,
        is_inter_block(mbmi) != 0,
    );
    let rtb =
        core_impl::candidate_refresh_aq(td, tr, mt, rb, mv0, mvi, s2, inter, rate, dist, bs, nl);
    let (sh, mp) = (
        if (&raw const (*cr).skip_over4x4).read() != 0 {
            2
        } else {
            1
        },
        (&raw const (*cr).map).read(),
    );
    let (sid, mv) = core_impl::compute_update_segment_state(
        (*mbmi).segment_id(),
        mp.add((mr * mcs + mc) as usize).read(),
        rtb,
        skip,
        (&raw const (*cr).time_for_refresh).read(),
    );
    (*mbmi).set_segment_id(sid);
    let (n, m0) = (xm as usize, mp.cast::<MaybeUninit<i8>>());
    let m1 = (&raw const (*cpi).enc_seg.map)
        .read()
        .cast::<MaybeUninit<u8>>();
    let m2 = (&raw const (*(&raw const (*cm).cur_frame).read()).seg_map)
        .read()
        .cast::<MaybeUninit<u8>>();
    core_impl::for_each_block_row_offset(mr, mc, mcs, ym, sh, |o| {
        slice::from_raw_parts_mut(m0.add(o), n).fill(MaybeUninit::new(mv));
        slice::from_raw_parts_mut(m1.add(o), n).fill(MaybeUninit::new(sid));
        slice::from_raw_parts_mut(m2.add(o), n).fill(MaybeUninit::new(sid));
    });
    if dr == 0 {
        core_impl::apply_counter_delta(
            &mut (*x).actual_num_seg1_blocks,
            &mut (*x).actual_num_seg2_blocks,
            sid as i32,
            xm * ym,
            1,
        );
    }
}

// SAFETY: caller guarantees `x` points to a valid `MACROBLOCK`.
pub unsafe extern "C-unwind" fn av1_init_cyclic_refresh_counters(x: *mut MACROBLOCK) {
    (
        (&raw mut (*x).actual_num_seg1_blocks).write(0),
        (&raw mut (*x).actual_num_seg2_blocks).write(0),
    );
}

// SAFETY: caller guarantees `cyclic_refresh` and `x` point to valid initialized structs.
pub unsafe extern "C-unwind" fn av1_accumulate_cyclic_refresh_counters(
    cr: *mut CYCLIC_REFRESH,
    x: *const MACROBLOCK,
) {
    (*cr).actual_num_seg1_blocks += (&raw const (*x).actual_num_seg1_blocks).read();
    (*cr).actual_num_seg2_blocks += (&raw const (*x).actual_num_seg2_blocks).read();
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi` and
// `cyclic_refresh` pointers and `sf.rt_sf.gf_length_lvl` in `0..=1`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_set_golden_update(cpi: *mut AV1_COMP) {
    let (ppi, cr) = (
        (&raw const (*cpi).ppi).read(),
        (&raw const (*cpi).cyclic_refresh).read(),
    );
    let iv = core_impl::compute_golden_update_interval(
        (*cr).percent_refresh,
        (*cpi).sf.rt_sf.gf_length_lvl,
        (*cpi).rc.avg_frame_low_motion,
    );
    (&raw mut (*ppi).p_rc.baseline_gf_interval).write(iv);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// `common.seq_params`, `cyclic_refresh`, and (when `svc.number_spatial_layers > 1`)
// `svc.layer_context` covering `svc.temporal_layer_id`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_update_parameters(cpi: *mut AV1_COMP) {
    let (ppi, cm, cr) = ((*cpi).ppi, &raw const (*cpi).common, (*cpi).cyclic_refresh);
    let lk = if (*cpi).svc.number_spatial_layers > 1 {
        (*(*cpi)
            .svc
            .layer_context
            .offset((*cpi).svc.temporal_layer_id as isize))
        .is_key_frame
    } else {
        0
    };
    let (us, br, avq) = (
        (&raw const (*ppi).use_svc).read(),
        (&raw const (*ppi).rtc_ref.bias_recovery_frame).read(),
        (&raw const (*ppi).p_rc.avg_frame_qindex[INTER_FRAME as usize]).read(),
    );
    let (io, ll, lag) = (
        frame_is_intra_only(cm) != 0,
        is_lossless_requested(&raw const (*cpi).oxcf.rc_cfg) != 0,
        is_one_pass_rt_lag_params(cpi) != 0,
    );
    let fl = (
        (*cpi).roi.enabled,
        us,
        io,
        br,
        ll,
        lag,
        lk,
        avq,
        (*cm).width,
        (*cm).height,
    );
    core_impl::update_parameters_from_state(
        &mut *cr,
        &(*cpi).oxcf,
        &(*cpi).rc,
        &(*cpi).svc,
        &(*cpi).refresh_frame,
        &(*cpi).active_map,
        &(*cm).mi_params,
        &*(*cm).seq_params,
        fl,
    );
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// `common.seq_params`, `cyclic_refresh`, `cr->map`, `cpi->enc_seg.map`, and
// optional `active_map.map` / `src_sad_blk_64x64` buffers matching the frame dimensions.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_setup(cpi: *mut AV1_COMP) {
    use core_impl::SegOp as S;
    let (cm, ppi, cr) = (&raw mut (*cpi).common, (*cpi).ppi, (*cpi).cyclic_refresh);
    let (seg, sq, mp) = (&raw mut (*cm).seg, &*(*cm).seq_params, &(*cm).mi_params);
    let (gf, n) = (
        (*cpi).gf_frame_index as usize,
        (mp.mi_rows * mp.mi_cols) as usize,
    );
    let (ae, sp, prev) = (
        (*cpi).active_map.enabled != 0,
        (*cpi).src_sad_blk_64x64,
        (*cm).prev_frame,
    );
    let pd = (!prev.is_null()).then(|| ((*prev).width, (*prev).height));
    let ut = (&raw const (*ppi).gf_group.update_type[gf]).read();
    let ld = (&raw const (*ppi).gf_group.layer_depth[gf]).read().min(6);
    let gb = 15.min((&raw const (*ppi).p_rc.gfu_boost).read() / 100);
    let br = (&raw const (*ppi).rtc_ref.bias_recovery_frame).read();
    let (ft, ox, sc) = (
        (*cm).current_frame.frame_type,
        &(*cpi).oxcf,
        is_stat_consumption_stage(cpi),
    );
    let sad_n = core_impl::setup_sb_grid_len(mp.mi_rows, mp.mi_cols, sq.mib_size);
    let am = ae.then(|| slice::from_raw_parts((*cpi).active_map.map, n));
    let ss = (!sp.is_null()).then(|| slice::from_raw_parts(sp, sad_n));
    let (m0, m1) = (
        slice::from_raw_parts_mut((*cr).map, n),
        slice::from_raw_parts_mut((*cpi).enc_seg.map.cast(), n),
    );
    let fr = (
        ae,
        (*cm).width,
        (*cm).height,
        pd,
        frame_is_intra_only(cm) != 0,
        br,
    );
    let fa = SEG_LVL_ALT_Q as SEG_LVL_FEATURES;
    let sop = |op| match op {
        S::Disable => av1_disable_segmentation(seg),
        S::EnableAndInit { clear_all } => {
            av1_enable_segmentation(seg);
            if clear_all {
                av1_clearall_segfeatures(seg);
            }
            av1_disable_segfeature(seg, CR_SEGMENT_ID_BASE, fa);
            av1_enable_segfeature(seg, CR_SEGMENT_ID_BOOST1, fa);
            av1_enable_segfeature(seg, CR_SEGMENT_ID_BOOST2, fa);
        }
        S::SetAltQ(s, qd) => av1_set_segdata(seg, s, fa, qd),
    };
    let refs = (ox, &(*cpi).rc, &(*cpi).svc, mp, &(*cm).quant_params, sq);
    let cp: *const AV1_COMP = cpi;
    let qd = |bq, rr| av1_compute_qdelta_by_rate(cp, ft, bq, rr);
    let rdm = |q| {
        av1_compute_rd_mult(
            q,
            sq.bit_depth,
            ut,
            ld,
            gb,
            ft,
            ox.q_cfg.use_fixed_qp_offsets,
            sc,
            ox.tune_cfg.tuning,
            ox.mode,
        )
    };
    core_impl::setup_cyclic_refresh_core(
        (&mut *cr, &mut (*cpi).refresh_frame),
        refs,
        fr,
        (m0, m1, am, ss),
        sop,
        qd,
        rdm,
    );
}

// SAFETY: caller guarantees `cr` points to an initialized `CYCLIC_REFRESH`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_get_rdmult(cr: *const CYCLIC_REFRESH) -> i32 {
    (&raw const (*cr).rdmult).read()
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_cyclic_refresh_disable_lf_cdef(cpi: *mut AV1_COMP) -> i32 {
    core_impl::disable_lf_cdef_from_state(
        &(*cpi).rc,
        &(*cpi).sf,
        &(*cpi).active_map,
        &*(*cpi).cyclic_refresh,
        (*cpi).common.quant_params.base_qindex,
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
