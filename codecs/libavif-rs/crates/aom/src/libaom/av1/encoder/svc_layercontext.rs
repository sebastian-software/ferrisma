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

// Ported from upstream/aom/av1/encoder/svc_layercontext.c.
// C ABI, ownership, pointer validity, and bounds follow the original headers.

use core::mem::size_of;
use core::ptr;

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_mem::aom_mem::{aom_calloc, aom_free};
use crate::av1::common::av1_common_int::{frame_is_intra_only, get_ref_frame_map_idx};
use crate::av1::encoder::encoder::av1_update_frame_size;
use crate::av1::encoder::encoder_alloc::alloc_mb_mode_info_buffers;
use crate::av1::encoder::types::*;
use crate::types::*;

pub const SVC_GOLDEN_FRAME: u32 = 3;
pub const SVC_LAST_FRAME: u32 = 0;
pub const SVC_LAST2_FRAME: u32 = 1;
pub const SVC_LAST3_FRAME: u32 = 2;
pub const SVC_ALTREF_FRAME: u32 = 6;
pub const SVC_ALTREF2_FRAME: u32 = 5;
pub const SVC_BWDREF_FRAME: u32 = 4;

#[forbid(unsafe_code)]
mod core_impl {
    use core::ffi::CStr;

    use super::{SVC_GOLDEN_FRAME, SVC_LAST2_FRAME, SVC_LAST3_FRAME, SVC_LAST_FRAME};
    use crate::aom_dsp::aom_dsp_common::saturate_cast_double_to_int;
    use crate::av1::encoder::av1_quantize::av1_quantizer_to_qindex;
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) const SOURCE_FILE: &CStr = c"upstream/aom/av1/encoder/svc_layercontext.c";

    #[inline]
    pub(super) fn layer_index(sl: i32, tl: i32, num_tl: i32) -> usize {
        (sl * num_tl + tl) as usize
    }

    #[derive(Clone, Copy, Debug)]
    pub(super) struct LayerChangeConfigUpdate {
        pub(super) starting_buffer_level: i64,
        pub(super) optimal_buffer_level: i64,
        pub(super) maximum_buffer_size: i64,
        pub(super) bits_off_target: i64,
        pub(super) buffer_level: i64,
        pub(super) framerate: f64,
        pub(super) avg_frame_bandwidth: i32,
        pub(super) worst_quality: i32,
        pub(super) best_quality: i32,
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_layer_change_config(
        layer_target_bandwidth: i64,
        total_target_bandwidth: i64,
        prev_bitrate_alloc: f32,
        p_starting: i64,
        p_optimal: i64,
        p_maximum: i64,
        cur_bits_off_target: i64,
        cur_buffer_level: i64,
        cpi_framerate: f64,
        framerate_factor: i32,
        layer_worst_q: i32,
        layer_best_q: i32,
        use_external_qp_one_pass: bool,
        rc_worst_quality: i32,
        rc_best_quality: i32,
    ) -> (f32, LayerChangeConfigUpdate) {
        let bitrate_alloc = if total_target_bandwidth != 0 {
            layer_target_bandwidth as f32 / total_target_bandwidth as f32
        } else {
            prev_bitrate_alloc
        };
        let starting_buffer_level = (p_starting as f32 * bitrate_alloc) as i64;
        let optimal_buffer_level = (p_optimal as f32 * bitrate_alloc) as i64;
        let maximum_buffer_size = (p_maximum as f32 * bitrate_alloc) as i64;
        let bits_off_target = if cur_bits_off_target < maximum_buffer_size {
            cur_bits_off_target
        } else {
            maximum_buffer_size
        };
        let buffer_level = if cur_buffer_level < maximum_buffer_size {
            cur_buffer_level
        } else {
            maximum_buffer_size
        };
        let framerate = cpi_framerate / framerate_factor as f64;
        let avg_frame_bandwidth = (layer_target_bandwidth as f64 / framerate).round() as i32;
        let (worst_quality, best_quality) = if use_external_qp_one_pass {
            (rc_worst_quality, rc_best_quality)
        } else {
            (layer_worst_q, layer_best_q)
        };
        (
            bitrate_alloc,
            LayerChangeConfigUpdate {
                starting_buffer_level,
                optimal_buffer_level,
                maximum_buffer_size,
                bits_off_target,
                buffer_level,
                framerate,
                avg_frame_bandwidth,
                worst_quality,
                best_quality,
            },
        )
    }

    #[inline]
    pub(super) fn compute_temporal_layer_rates(
        cpi_framerate: f64,
        framerate_factor: i32,
        target_bandwidth: i64,
        prev_layer: Option<(i32, i64)>,
    ) -> (f64, i32, i32) {
        let framerate = cpi_framerate / framerate_factor as f64;
        let avg_frame_bandwidth =
            saturate_cast_double_to_int((target_bandwidth as f64 / framerate).round());
        let avg_frame_size = match prev_layer {
            None => avg_frame_bandwidth,
            Some((prev_fr_factor, prev_target_bw)) => {
                let prev_fr = cpi_framerate / prev_fr_factor as f64;
                if framerate > prev_fr {
                    ((target_bandwidth - prev_target_bw) as f64 / (framerate - prev_fr)).round()
                        as i32
                } else {
                    (target_bandwidth as f64 / framerate).round() as i32
                }
            }
        };
        (framerate, avg_frame_bandwidth, avg_frame_size)
    }

    #[inline]
    pub(super) fn is_ref_low_spatial_res_super_frame(
        ref_frame: i32,
        ref_idx: &[i32; INTER_REFS_PER_FRAME as usize],
        buffer_time_index: &[u32; REF_FRAMES as usize],
        buffer_spatial_layer: &[u8; REF_FRAMES as usize],
        current_superframe: u32,
        spatial_layer_id: i32,
    ) -> bool {
        let slot = ref_idx[(ref_frame - 1) as usize] as usize;
        buffer_time_index[slot] == current_superframe
            && buffer_spatial_layer[slot] as i32 <= spatial_layer_id - 1
    }

    pub(super) fn update_buffer_slot_refreshed(
        frame_type: FRAME_TYPE,
        current_frame: u32,
        spatial_layer_id: u8,
        set_ref_frame_config: i32,
        ref_idx: &[i32; INTER_REFS_PER_FRAME as usize],
        refresh: &[i32; REF_FRAMES as usize],
        buffer_time_index: &mut [u32; REF_FRAMES as usize],
        buffer_spatial_layer: &mut [u8; REF_FRAMES as usize],
    ) {
        if frame_type as i32 == KEY_FRAME as i32 {
            for i in 0..REF_FRAMES as usize {
                buffer_time_index[i] = current_frame;
                buffer_spatial_layer[i] = spatial_layer_id;
            }
        } else if set_ref_frame_config != 0 {
            for &map_idx in ref_idx.iter() {
                let slot = map_idx as usize;
                if refresh[slot] != 0 {
                    buffer_time_index[slot] = current_frame;
                    buffer_spatial_layer[slot] = spatial_layer_id;
                }
            }
        }
    }

    #[inline]
    pub(super) fn update_layer_fb_slots(
        is_intra_only: bool,
        refresh_frame_flags: i32,
        spatial_layer_id: i32,
        temporal_layer_id: i32,
        spatial_layer_fb: &mut [i32; REF_FRAMES as usize],
        temporal_layer_fb: &mut [i32; REF_FRAMES as usize],
    ) {
        for i in 0..REF_FRAMES as usize {
            if is_intra_only || (refresh_frame_flags & (1 << i)) != 0 {
                spatial_layer_fb[i] = spatial_layer_id;
                temporal_layer_fb[i] = temporal_layer_id;
            }
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compute_primary_ref_frame(
        num_sl: i32,
        num_tl: i32,
        last_fb_idx: i32,
        rtc_ref_reference_0: i32,
        rtc_ref_set_config: i32,
        spatial_layer_fb: &[i32; REF_FRAMES as usize],
        temporal_layer_fb: &[i32; REF_FRAMES as usize],
        spatial_layer_id: i32,
        temporal_layer_id: i32,
        ext_ref_frame_flags: i32,
    ) -> i32 {
        let mut primary_ref_frame = PRIMARY_REF_NONE;
        if num_sl > 1 || num_tl > 1 {
            let slot = last_fb_idx as usize;
            if rtc_ref_reference_0 == 1
                && spatial_layer_fb[slot] == spatial_layer_id
                && (temporal_layer_fb[slot] < temporal_layer_id || temporal_layer_fb[slot] == 0)
            {
                primary_ref_frame = 0;
            }
        } else if rtc_ref_set_config != 0 {
            if (ext_ref_frame_flags & AOM_LAST_FLAG as i32) != 0 {
                primary_ref_frame = 0;
            } else if (ext_ref_frame_flags & AOM_GOLD_FLAG as i32) != 0 {
                primary_ref_frame = GOLDEN_FRAME as i32 - LAST_FRAME as i32;
            } else if (ext_ref_frame_flags & AOM_ALT_FLAG as i32) != 0 {
                primary_ref_frame = ALTREF_FRAME as i32 - LAST_FRAME as i32;
            }
        }
        primary_ref_frame
    }

    #[inline]
    pub(super) fn compute_layer_resolution(
        width_org: i32,
        height_org: i32,
        num: i32,
        den: i32,
    ) -> Option<(i32, i32)> {
        if den == 0 {
            return None;
        }
        if den == 1 && num == 1 {
            return Some((width_org, height_org));
        }
        let mut w = width_org * num / den;
        let mut h = height_org * num / den;
        w += w % 2;
        h += h % 2;
        Some((w, h))
    }

    pub(super) struct FixedSvcPlan {
        pub(super) reference: [i32; INTER_REFS_PER_FRAME as usize],
        pub(super) ref_idx: [i32; INTER_REFS_PER_FRAME as usize],
        pub(super) refresh: [i32; REF_FRAMES as usize],
    }

    pub(super) fn compute_svc_fixed_mode(
        use_flexible_mode: i32,
        num_sl: i32,
        num_tl: i32,
        sl: i32,
        tl: i32,
        current_superframe: u32,
    ) -> Result<FixedSvcPlan, ()> {
        c_assert!(
            use_flexible_mode == 0,
            c"svc->use_flexible_mode == 0",
            c"upstream/aom/av1/encoder/svc_layercontext.c",
            479,
            c"av1_set_svc_fixed_mode"
        );
        c_assert!(
            num_sl >= 1 && num_tl >= 1,
            c"svc->number_spatial_layers >= 1 && svc->number_temporal_layers >= 1",
            c"upstream/aom/av1/encoder/svc_layercontext.c",
            480,
            c"av1_set_svc_fixed_mode"
        );
        if num_sl > 3 || num_tl > 3 {
            return Err(());
        }
        let superframe_cnt = current_superframe as i32;
        let mut reference = [0i32; INTER_REFS_PER_FRAME as usize];
        let mut ref_idx = [0i32; INTER_REFS_PER_FRAME as usize];
        let mut refresh = [0i32; REF_FRAMES as usize];
        for (i, slot) in ref_idx.iter_mut().enumerate() {
            *slot = i as i32;
        }
        reference[SVC_LAST_FRAME as usize] = 1;
        if sl > 0 {
            reference[SVC_GOLDEN_FRAME as usize] = 1;
        }

        if tl == 0 {
            if sl == 0 {
                ref_idx.fill(0);
                refresh[0] = 1;
            } else if sl == 1 {
                ref_idx.fill(0);
                ref_idx[SVC_LAST_FRAME as usize] = 1;
                refresh[1] = 1;
            } else if sl == 2 {
                ref_idx.fill(1);
                ref_idx[SVC_LAST_FRAME as usize] = 2;
                refresh[2] = 1;
            }
        } else if tl == 2 && (superframe_cnt - 1) % 4 == 0 {
            if sl == 0 {
                ref_idx.fill(0);
                if sl < num_sl - 1 {
                    ref_idx[SVC_GOLDEN_FRAME as usize] = 3;
                    refresh[3] = 1;
                }
            } else if sl == 1 {
                ref_idx.fill(3);
                ref_idx[SVC_LAST_FRAME as usize] = 1;
                if sl < num_sl - 1 {
                    ref_idx[SVC_LAST2_FRAME as usize] = 4;
                    refresh[4] = 1;
                }
            } else if sl == 2 {
                ref_idx.fill(4);
                ref_idx[SVC_LAST_FRAME as usize] = 2;
            }
        } else if tl == 1 {
            if sl == 0 {
                ref_idx.fill(0);
                if tl < num_tl - 1 || sl < num_sl - 1 {
                    ref_idx[SVC_GOLDEN_FRAME as usize] = 5;
                    refresh[5] = 1;
                }
            } else if sl == 1 {
                ref_idx.fill(5);
                ref_idx[SVC_LAST_FRAME as usize] = 1;
                if tl < num_tl - 1 || sl < num_sl - 1 {
                    ref_idx[SVC_LAST3_FRAME as usize] = 6;
                    refresh[6] = 1;
                }
            } else if sl == 2 {
                ref_idx.fill(6);
                ref_idx[SVC_LAST_FRAME as usize] = 2;
                if tl < num_tl - 1 {
                    ref_idx[SVC_LAST3_FRAME as usize] = 7;
                    refresh[7] = 1;
                }
            }
        } else if tl == 2 && (superframe_cnt - 3) % 4 == 0 {
            if sl == 0 {
                ref_idx.fill(0);
                ref_idx[SVC_LAST_FRAME as usize] = 5;
                if sl < num_sl - 1 {
                    ref_idx[SVC_GOLDEN_FRAME as usize] = 3;
                    refresh[3] = 1;
                }
            } else if sl == 1 {
                ref_idx.fill(0);
                ref_idx[SVC_LAST_FRAME as usize] = 6;
                ref_idx[SVC_GOLDEN_FRAME as usize] = 3;
                if sl < num_sl - 1 {
                    ref_idx[SVC_LAST2_FRAME as usize] = 4;
                    refresh[4] = 1;
                }
            } else if sl == 2 {
                ref_idx.fill(0);
                ref_idx[SVC_LAST_FRAME as usize] = 7;
                ref_idx[SVC_GOLDEN_FRAME as usize] = 4;
            }
        }

        Ok(FixedSvcPlan {
            reference,
            ref_idx,
            refresh,
        })
    }

    #[inline]
    pub(super) fn should_reset_spatial_layer_rc(
        top_avg_bw: i32,
        top_prev_avg_bw: i32,
        base_avg_bw: i32,
        base_prev_avg_bw: i32,
    ) -> bool {
        let (avg_bw, prev_avg_bw) = if top_avg_bw == 0 || top_prev_avg_bw == 0 {
            (base_avg_bw, base_prev_avg_bw)
        } else {
            (top_avg_bw, top_prev_avg_bw)
        };
        avg_bw / 3 > (prev_avg_bw >> 1) || avg_bw < (prev_avg_bw >> 1)
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum LastSourceChoice {
        KeepInitial,
        SourceLastTl0,
        Null,
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn choose_last_source(
        source_last_tl0_alloc_sz: usize,
        use_svc: i32,
        rc_prev_frame_is_dropped: i32,
        rc_frame_number_encoded: u32,
        spatial_layer_id: i32,
        current_superframe: u32,
        base_prev_frame_is_dropped: i32,
        last_slot_time_index: u32,
    ) -> LastSourceChoice {
        if source_last_tl0_alloc_sz == 0 {
            return LastSourceChoice::KeepInitial;
        }
        if use_svc == 0 && rc_prev_frame_is_dropped != 0 && rc_frame_number_encoded > 0 {
            return LastSourceChoice::SourceLastTl0;
        }
        if spatial_layer_id == 0 {
            if current_superframe > 0
                && (base_prev_frame_is_dropped != 0
                    || last_slot_time_index < current_superframe.wrapping_sub(1))
            {
                return LastSourceChoice::SourceLastTl0;
            }
        } else if spatial_layer_id > 0 {
            return if current_superframe > 0 {
                LastSourceChoice::SourceLastTl0
            } else {
                LastSourceChoice::Null
            };
        }
        LastSourceChoice::KeepInitial
    }

    #[inline]
    pub(super) fn compute_min_ref_dist(
        current_frame_num: u32,
        reference: &[i32; INTER_REFS_PER_FRAME as usize],
        ref_idx: &[i32; INTER_REFS_PER_FRAME as usize],
        buffer_time_index: &[u32; REF_FRAMES as usize],
    ) -> i32 {
        let mut min_dist = i32::MAX;
        for i in 0..INTER_REFS_PER_FRAME as usize {
            if reference[i] != 0 {
                let slot = ref_idx[i] as usize;
                let dist = 1u32
                    .wrapping_add(current_frame_num)
                    .wrapping_sub(buffer_time_index[slot]) as i32;
                if dist < min_dist {
                    min_dist = dist;
                }
            }
        }
        min_dist
    }

    #[inline]
    pub(super) fn compute_reference_was_previous(
        current_frame: u32,
        reference: &[i32; INTER_REFS_PER_FRAME as usize],
        ref_idx: &[i32; INTER_REFS_PER_FRAME as usize],
        buffer_time_index: &[u32; REF_FRAMES as usize],
    ) -> bool {
        if current_frame == 0 {
            return true;
        }
        let prev = current_frame.wrapping_sub(1);
        for i in 0..INTER_REFS_PER_FRAME as usize {
            if reference[i] != 0 {
                let slot = ref_idx[i] as usize;
                if buffer_time_index[slot] == prev {
                    return true;
                }
            }
        }
        false
    }

    #[inline]
    pub(super) fn alloc_lc_map_checked(
        lc: &mut LAYER_CONTEXT,
        setjmp: i32,
        map_len: usize,
        line: i32,
        func: &'static CStr,
        mut free_ptr: impl FnMut(*mut i8),
        mut alloc_map: impl FnMut(usize) -> *mut i8,
        mut report_err: impl FnMut(&'static CStr, Option<i32>),
    ) {
        lc.sb_index = 0;
        lc.actual_num_seg1_blocks = 0;
        lc.actual_num_seg2_blocks = 0;
        lc.counter_encode_maxq_scene_change = 0;
        let old = core::mem::replace(&mut lc.map, core::ptr::null_mut());
        free_ptr(old);
        c_assert!(
            setjmp != 0,
            c"((cm)->error)->setjmp",
            SOURCE_FILE,
            line as u32,
            func
        );
        let map = alloc_map(map_len);
        lc.map = map;
        if map.is_null() {
            if cfg!(debug_assertions) {
                report_err(c"Failed to allocate lc->map at %s:%d", Some(line));
            } else {
                report_err(c"Failed to allocate lc->map", None);
            }
        }
    }

    pub(super) fn init_layer_context(
        svc: &mut SVC,
        lcs: &mut [LAYER_CONTEXT],
        mp: &CommonModeInfoParams,
        oxcf: &AV1EncoderConfig,
        setjmp: i32,
        mut free_ptr: impl FnMut(*mut i8),
        mut alloc_map: impl FnMut(usize) -> *mut i8,
        mut report_err: impl FnMut(&'static CStr, Option<i32>),
    ) {
        let (mi_rows, mi_cols, worst_allowed_q, starting_buf_ms, aq_mode) = (
            mp.mi_rows,
            mp.mi_cols,
            oxcf.rc_cfg.worst_allowed_q,
            oxcf.rc_cfg.starting_buffer_level_ms,
            oxcf.q_cfg.aq_mode,
        );
        svc.base_framerate = 30.0f64;
        svc.current_superframe = 0;
        svc.force_zero_mode_spatial_ref = 1;
        svc.num_encoded_top_layer = 0;
        svc.use_flexible_mode = 0;
        svc.has_lower_quality_layer = 0;
        let num_sl = svc.number_spatial_layers;
        let num_tl = svc.number_temporal_layers;
        let map_len = (mi_rows * mi_cols) as usize;
        for sl in 0..num_sl {
            for tl in 0..num_tl {
                let lc = &mut lcs[layer_index(sl, tl, num_tl)];
                let worst_q = av1_quantizer_to_qindex(lc.max_q);
                let best_q = av1_quantizer_to_qindex(lc.min_q);
                let target_bw = lc.layer_target_bitrate;
                let buf_level = starting_buf_ms * target_bw / 1000i64;
                lc.rc.ni_av_qi = worst_allowed_q;
                lc.p_rc.total_actual_bits = 0;
                lc.rc.ni_tot_qi = 0;
                lc.p_rc.tot_q = 0.0f64;
                lc.p_rc.avg_q = 0.0f64;
                lc.p_rc.ni_frames = 0;
                lc.rc.decimation_count = 0;
                lc.rc.decimation_factor = 0;
                lc.rc.worst_quality = worst_q;
                lc.rc.best_quality = best_q;
                lc.rc.rtc_external_ratectrl = 0;
                lc.p_rc.rate_correction_factors.fill(1.0f64);
                lc.target_bandwidth = target_bw;
                lc.p_rc.last_q[INTER_FRAME as usize] = worst_q;
                lc.p_rc.avg_frame_qindex[INTER_FRAME as usize] = worst_q;
                lc.p_rc.avg_frame_qindex[KEY_FRAME as usize] = worst_q;
                lc.p_rc.buffer_level = buf_level;
                lc.p_rc.bits_off_target = buf_level;
                if num_sl > 1 && tl == 0 && aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
                    alloc_lc_map_checked(
                        lc,
                        setjmp,
                        map_len,
                        77,
                        c"av1_init_layer_context",
                        &mut free_ptr,
                        &mut alloc_map,
                        &mut report_err,
                    );
                }
            }
            svc.downsample_filter_type[sl as usize] = BILINEAR;
            svc.downsample_filter_phase[sl as usize] = 8;
            svc.last_layer_dropped[sl as usize] = false;
            svc.drop_spatial_layer[sl as usize] = false;
        }
        if num_sl == 3 {
            svc.downsample_filter_type[0] = EIGHTTAP_SMOOTH;
        }
    }

    #[inline]
    pub(super) fn assert_alloc_num_layers(num_layers: i32) {
        c_assert!(
            num_layers > 1,
            c"num_layers > 1",
            SOURCE_FILE,
            94,
            c"av1_alloc_layer_context"
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_layer_context_change_config(
        lcs: &mut [LAYER_CONTEXT],
        svc: &SVC,
        mp: &CommonModeInfoParams,
        rc: &RATE_CONTROL,
        oxcf: &AV1EncoderConfig,
        target_bandwidth: i64,
        p_buf: (i64, i64, i64),
        cpi_framerate: f64,
        setjmp: i32,
        mut free_ptr: impl FnMut(*mut i8),
        mut alloc_map: impl FnMut(usize) -> *mut i8,
        mut report_err: impl FnMut(&'static CStr, Option<i32>),
    ) {
        let (num_sl, num_tl, prev_num_sl) = (
            svc.number_spatial_layers,
            svc.number_temporal_layers,
            svc.prev_number_spatial_layers,
        );
        let (mi_rows, mi_cols, (p_starting, p_optimal, p_maximum)) =
            (mp.mi_rows, mp.mi_cols, p_buf);
        let (rc_max_bw, rc_ext_rc, rc_use_ext_qp, rc_worst_q, rc_best_q, aq_mode) = (
            rc.max_frame_bandwidth,
            rc.rtc_external_ratectrl,
            rc.use_external_qp_one_pass != 0,
            rc.worst_quality,
            rc.best_quality,
            oxcf.q_cfg.aq_mode,
        );
        let mut bitrate_alloc = 1.0f32;
        let map_len = (mi_rows * mi_cols) as usize;
        for sl in 0..num_sl {
            let mut layer = 0usize;
            for tl in 0..num_tl {
                layer = layer_index(sl, tl, num_tl);
                lcs[layer].target_bandwidth = lcs[layer].layer_target_bitrate;
            }
            let spatial_layer_target = lcs[layer].target_bandwidth;
            for tl in 0..num_tl {
                let lc = &mut lcs[layer_index(sl, tl, num_tl)];
                lc.spatial_layer_target_bandwidth = spatial_layer_target;
                let (next_alloc, upd) = compute_layer_change_config(
                    lc.target_bandwidth,
                    target_bandwidth,
                    bitrate_alloc,
                    p_starting,
                    p_optimal,
                    p_maximum,
                    lc.p_rc.bits_off_target,
                    lc.p_rc.buffer_level,
                    cpi_framerate,
                    lc.framerate_factor,
                    av1_quantizer_to_qindex(lc.max_q),
                    av1_quantizer_to_qindex(lc.min_q),
                    rc_use_ext_qp,
                    rc_worst_q,
                    rc_best_q,
                );
                bitrate_alloc = next_alloc;
                lc.p_rc.starting_buffer_level = upd.starting_buffer_level;
                lc.p_rc.optimal_buffer_level = upd.optimal_buffer_level;
                lc.p_rc.maximum_buffer_size = upd.maximum_buffer_size;
                lc.p_rc.bits_off_target = upd.bits_off_target;
                lc.p_rc.buffer_level = upd.buffer_level;
                lc.framerate = upd.framerate;
                lc.rc.avg_frame_bandwidth = upd.avg_frame_bandwidth;
                lc.rc.max_frame_bandwidth = rc_max_bw;
                lc.rc.rtc_external_ratectrl = rc_ext_rc;
                lc.rc.worst_quality = upd.worst_quality;
                lc.rc.best_quality = upd.best_quality;
                if num_sl > 1
                    && tl == 0
                    && aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
                    && (lc.map.is_null() || prev_num_sl != num_sl)
                {
                    alloc_lc_map_checked(
                        lc,
                        setjmp,
                        map_len,
                        167,
                        c"av1_update_layer_context_change_config",
                        &mut free_ptr,
                        &mut alloc_map,
                        &mut report_err,
                    );
                }
            }
        }
    }

    #[inline]
    pub(super) fn update_temporal_layer_framerate(
        lcs: &mut [LAYER_CONTEXT],
        sl: i32,
        tl: i32,
        num_tl: i32,
        cpi_framerate: f64,
        rc_max_bw: i32,
    ) {
        let prev = if tl == 0 {
            None
        } else {
            let p = &lcs[layer_index(sl, tl - 1, num_tl)];
            Some((p.framerate_factor, p.layer_target_bitrate))
        };
        let lc = &mut lcs[layer_index(sl, tl, num_tl)];
        let (fr, avg_bw, avg_sz) = compute_temporal_layer_rates(
            cpi_framerate,
            lc.framerate_factor,
            lc.target_bandwidth,
            prev,
        );
        lc.framerate = fr;
        lc.rc.avg_frame_bandwidth = avg_bw;
        lc.rc.max_frame_bandwidth = rc_max_bw;
        lc.avg_frame_size = avg_sz;
    }

    #[inline]
    pub(super) fn restore_rc_preserving_frame_counters(dst: &mut RATE_CONTROL, src: &RATE_CONTROL) {
        let (fsk, ftk, fssc, lesk, ltsk, mcd, ped, sslsc) = (
            dst.frames_since_key,
            dst.frames_to_key,
            dst.frames_since_scene_change,
            dst.last_encoded_size_keyframe,
            dst.last_target_size_keyframe,
            dst.max_consec_drop,
            dst.postencode_drop,
            dst.static_since_last_scene_change,
        );
        *dst = *src;
        dst.frames_since_key = fsk;
        dst.frames_to_key = ftk;
        dst.frames_since_scene_change = fssc;
        dst.last_encoded_size_keyframe = lesk;
        dst.last_target_size_keyframe = ltsk;
        dst.max_consec_drop = mcd;
        dst.postencode_drop = ped;
        dst.static_since_last_scene_change = sslsc;
    }

    #[inline]
    pub(super) fn swap_cr_and_lc_state(
        cr: &mut CYCLIC_REFRESH,
        lc: &mut LAYER_CONTEXT,
        to_cr: bool,
    ) {
        core::mem::swap(&mut cr.map, &mut lc.map);
        if to_cr {
            cr.sb_index = lc.sb_index;
            cr.actual_num_seg1_blocks = lc.actual_num_seg1_blocks;
            cr.actual_num_seg2_blocks = lc.actual_num_seg2_blocks;
            cr.counter_encode_maxq_scene_change = lc.counter_encode_maxq_scene_change;
        } else {
            lc.sb_index = cr.sb_index;
            lc.actual_num_seg1_blocks = cr.actual_num_seg1_blocks;
            lc.actual_num_seg2_blocks = cr.actual_num_seg2_blocks;
            lc.counter_encode_maxq_scene_change = cr.counter_encode_maxq_scene_change;
        }
    }

    #[inline]
    pub(super) fn update_skip_mvsearch_flags(
        svc: &mut SVC,
        set_ref_frame_config: i32,
        use_nonrd_pick_mode: i32,
        mut is_low_res: impl FnMut(i32) -> bool,
    ) {
        svc.skip_mvsearch_last = 0;
        svc.skip_mvsearch_gf = 0;
        svc.skip_mvsearch_altref = 0;
        if set_ref_frame_config != 0
            && svc.force_zero_mode_spatial_ref != 0
            && use_nonrd_pick_mode != 0
        {
            if is_low_res(LAST_FRAME as i32) {
                svc.skip_mvsearch_last = 1;
            }
            if is_low_res(GOLDEN_FRAME as i32) {
                svc.skip_mvsearch_gf = 1;
            }
            if is_low_res(ALTREF_FRAME as i32) {
                svc.skip_mvsearch_altref = 1;
            }
        }
    }

    #[inline]
    pub(super) fn check_reset_layer_rc_flags(lcs: &mut [LAYER_CONTEXT], num_sl: i32, num_tl: i32) {
        for sl in 0..num_sl {
            let top = &lcs[layer_index(sl, num_tl - 1, num_tl)];
            let base = &lcs[layer_index(sl, 0, num_tl)];
            if should_reset_spatial_layer_rc(
                top.rc.avg_frame_bandwidth,
                top.rc.prev_avg_frame_bandwidth,
                base.rc.avg_frame_bandwidth,
                base.rc.prev_avg_frame_bandwidth,
            ) {
                for tl in 0..num_tl {
                    let lc = &mut lcs[layer_index(sl, tl, num_tl)];
                    let opt = lc.p_rc.optimal_buffer_level;
                    lc.rc.rc_1_frame = 0;
                    lc.rc.rc_2_frame = 0;
                    lc.p_rc.bits_off_target = opt;
                    lc.p_rc.buffer_level = opt;
                }
            }
        }
    }

    #[inline]
    pub(super) fn reset_key_layer_counters(lcs: &mut [LAYER_CONTEXT], num_sl: i32, num_tl: i32) {
        for sl in 0..num_sl {
            for tl in 0..num_tl {
                lcs[layer_index(sl, tl, num_tl)].frames_from_key_frame = 0;
            }
        }
    }

    #[inline]
    pub(super) fn start_layer_dims(
        svc: &mut SVC,
        lcs: &[LAYER_CONTEXT],
        frm_w: i32,
        frm_h: i32,
    ) -> (i32, i32) {
        let (sl, tl, num_tl) = (
            svc.spatial_layer_id,
            svc.temporal_layer_id,
            svc.number_temporal_layers,
        );
        let lc = &lcs[layer_index(sl, tl, num_tl)];
        svc.has_lower_quality_layer = if sl > 0 {
            let prev = &lcs[layer_index(sl - 1, tl, num_tl)];
            i32::from(prev.scaling_factor_den == 1 && prev.scaling_factor_num == 1)
        } else {
            0
        };
        let (w, h) =
            compute_layer_resolution(frm_w, frm_h, lc.scaling_factor_num, lc.scaling_factor_den)
                .unwrap_or((0, 0));
        if w * h <= 320 * 240 {
            svc.downsample_filter_type[sl as usize] = EIGHTTAP_SMOOTH;
        }
        (w, h)
    }

    #[inline]
    pub(super) fn needs_base_last_slot_info(
        use_svc: i32,
        rc_prev_dropped: i32,
        rc_frame_encoded: u32,
        sl: i32,
        cur_sf: u32,
    ) -> bool {
        sl == 0 && cur_sf > 0 && (use_svc != 0 || !(rc_prev_dropped != 0 && rc_frame_encoded > 0))
    }

    pub(super) fn restore_layer_context_core(
        muts: (
            &mut SVC,
            &mut RATE_CONTROL,
            &mut AV1EncoderConfig,
            &mut u8,
            &mut MotionVectorSearchParams,
        ),
        sf: &SPEED_FEATURES,
        dims: (i32, i32),
        lc: &mut LAYER_CONTEXT,
        cr: Option<&mut CYCLIC_REFRESH>,
        rtc: (i32, &[i32; 7], &[u32; 8], &[u8; 8]),
    ) {
        let ((svc, rc, oxcf, gf_frame_index, mv_search_params), (width, height)) = (muts, dims);
        let (set_cfg, ref_idx, bti, bsl) = rtc;
        let (sl, tl, num_sl) = (
            svc.spatial_layer_id,
            svc.temporal_layer_id,
            svc.number_spatial_layers,
        );
        restore_rc_preserving_frame_counters(rc, &lc.rc);
        oxcf.rc_cfg.target_bandwidth = lc.target_bandwidth;
        *gf_frame_index = 0;
        mv_search_params.max_mv_magnitude = if lc.max_mv_magnitude == 0 {
            width.max(height)
        } else {
            lc.max_mv_magnitude
        };
        if oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 && num_sl > 1 && tl == 0 {
            if let Some(cr) = cr {
                swap_cr_and_lc_state(cr, lc, true);
            }
        }
        let cur_sf = svc.current_superframe;
        update_skip_mvsearch_flags(svc, set_cfg, sf.rt_sf.use_nonrd_pick_mode, |rf| {
            is_ref_low_spatial_res_super_frame(rf, ref_idx, bti, bsl, cur_sf, sl)
        });
    }

    pub(super) fn save_layer_context_core(
        svc: &mut SVC,
        refs: (&RATE_CONTROL, &AV1EncoderConfig),
        meta: (u8, i32, f64, bool, bool, i32),
        lc: &mut LAYER_CONTEXT,
        cr: Option<&mut CYCLIC_REFRESH>,
    ) {
        let (
            (rc, oxcf),
            (
                gf_frame_index,
                max_mv_magnitude,
                framerate,
                is_dropped,
                frame_is_intra,
                refresh_frame_flags,
            ),
        ) = (refs, meta);
        let (sl, tl, num_sl) = (
            svc.spatial_layer_id,
            svc.temporal_layer_id,
            svc.number_spatial_layers,
        );
        lc.rc = *rc;
        lc.target_bandwidth = oxcf.rc_cfg.target_bandwidth as i32 as i64;
        lc.group_index = gf_frame_index;
        lc.max_mv_magnitude = max_mv_magnitude;
        if sl == 0 {
            svc.base_framerate = framerate;
        }
        if oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 && num_sl > 1 && tl == 0 {
            if let Some(cr) = cr {
                swap_cr_and_lc_state(cr, lc, false);
            }
        }
        if !is_dropped {
            update_layer_fb_slots(
                frame_is_intra,
                refresh_frame_flags,
                sl,
                tl,
                &mut svc.spatial_layer_fb,
                &mut svc.temporal_layer_fb,
            );
        }
        if sl == num_sl - 1 {
            svc.current_superframe = svc.current_superframe.wrapping_add(1);
            svc.drop_spatial_layer[..num_sl as usize].fill(false);
        }
    }

    #[inline]
    pub(super) fn free_cyclic_refresh_maps(
        lcs: &mut [LAYER_CONTEXT],
        mut free: impl FnMut(*mut i8),
    ) {
        for lc in lcs {
            let m = core::mem::replace(&mut lc.map, core::ptr::null_mut());
            if !m.is_null() {
                free(m);
            }
        }
    }

    #[inline]
    pub(super) fn current_frame_idx(use_svc: i32, cur_sf: u32, frame_num: u32) -> u32 {
        if use_svc != 0 {
            cur_sf
        } else {
            frame_num
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` whose `svc.layer_context`
// has at least `number_spatial_layers * number_temporal_layers` allocated entries and
// whose `common.error` has an active jump buffer when cyclic-refresh maps are allocated.
pub unsafe extern "C-unwind" fn av1_init_layer_context(cpi: *mut AV1_COMP) {
    let (cm, err) = (&raw mut (*cpi).common, (*cpi).common.error);
    let n = ((*cpi).svc.number_spatial_layers * (*cpi).svc.number_temporal_layers) as usize;
    let lcs = if n == 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut((*cpi).svc.layer_context, n)
    };
    let on_err = |m: &core::ffi::CStr, l: Option<i32>| match l {
        Some(l) => aom_internal_error(
            err,
            AOM_CODEC_MEM_ERROR,
            m.as_ptr(),
            core_impl::SOURCE_FILE.as_ptr(),
            l,
        ),
        None => aom_internal_error(err, AOM_CODEC_MEM_ERROR, m.as_ptr()),
    };
    core_impl::init_layer_context(
        &mut (*cpi).svc,
        lcs,
        &(*cm).mi_params,
        &(*cpi).oxcf,
        (*err).setjmp,
        |p| aom_free(p.cast()),
        |k| aom_calloc(k, 1).cast(),
        on_err,
    );
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` and `num_layers > 1`
// whenever reallocation is needed.
pub unsafe extern "C-unwind" fn av1_alloc_layer_context(cpi: *mut AV1_COMP, n: i32) -> bool {
    let svc = &raw mut (*cpi).svc;
    if (*svc).layer_context.is_null() || (*svc).num_allocated_layers < n {
        av1_free_svc_cyclic_refresh(cpi);
        core_impl::assert_alloc_num_layers(n);
        let old = core::mem::replace(&mut (*svc).layer_context, ptr::null_mut());
        (*svc).num_allocated_layers = 0;
        aom_free(old.cast());
        let p = aom_calloc(n as usize, size_of::<LAYER_CONTEXT>()) as *mut LAYER_CONTEXT;
        (*svc).layer_context = p;
        if p.is_null() {
            return false;
        }
        (*svc).num_allocated_layers = n;
    }
    true
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// allocated `svc.layer_context`, and active `common.error` jump buffer when cyclic-refresh
// maps need allocation.
pub unsafe extern "C-unwind" fn av1_update_layer_context_change_config(
    cpi: *mut AV1_COMP,
    bw: i64,
) {
    let (ppi, cm, svc) = ((*cpi).ppi, &raw mut (*cpi).common, &(*cpi).svc);
    let (err, n) = (
        (*cm).error,
        (svc.number_spatial_layers * svc.number_temporal_layers) as usize,
    );
    let lcs = if n == 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(svc.layer_context, n)
    };
    let pb = (
        (&raw const (*ppi).p_rc.starting_buffer_level).read(),
        (&raw const (*ppi).p_rc.optimal_buffer_level).read(),
        (&raw const (*ppi).p_rc.maximum_buffer_size).read(),
    );
    let on_err = |m: &core::ffi::CStr, l: Option<i32>| match l {
        Some(l) => aom_internal_error(
            err,
            AOM_CODEC_MEM_ERROR,
            m.as_ptr(),
            core_impl::SOURCE_FILE.as_ptr(),
            l,
        ),
        None => aom_internal_error(err, AOM_CODEC_MEM_ERROR, m.as_ptr()),
    };
    core_impl::update_layer_context_change_config(
        lcs,
        svc,
        &(*cm).mi_params,
        &(*cpi).rc,
        &(*cpi).oxcf,
        bw,
        pb,
        (*cpi).framerate,
        (*err).setjmp,
        |p| aom_free(p.cast()),
        |k| aom_calloc(k, 1).cast(),
        on_err,
    );
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid
// `svc.layer_context` covering the current `(spatial_layer_id, temporal_layer_id)`.
pub unsafe extern "C-unwind" fn av1_update_temporal_layer_framerate(cpi: *mut AV1_COMP) {
    let s = &(*cpi).svc;
    let lcs = core::slice::from_raw_parts_mut(
        s.layer_context,
        (s.number_spatial_layers * s.number_temporal_layers) as usize,
    );
    core_impl::update_temporal_layer_framerate(
        lcs,
        s.spatial_layer_id,
        s.temporal_layer_id,
        s.number_temporal_layers,
        (*cpi).framerate,
        (*cpi).rc.max_frame_bandwidth,
    );
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// and `ref_frame` is in `1..=INTER_REFS_PER_FRAME`.
pub unsafe extern "C-unwind" fn av1_check_ref_is_low_spatial_res_super_frame(
    cpi: *mut AV1_COMP,
    rf: i32,
) -> bool {
    let ppi = (&raw const (*cpi).ppi).read();
    let (ri, bti, bsl) = (
        (&raw const (*ppi).rtc_ref.ref_idx).read(),
        (&raw const (*ppi).rtc_ref.buffer_time_index).read(),
        (&raw const (*ppi).rtc_ref.buffer_spatial_layer).read(),
    );
    core_impl::is_ref_low_spatial_res_super_frame(
        rf,
        &ri,
        &bti,
        &bsl,
        (*cpi).svc.current_superframe,
        (*cpi).svc.spatial_layer_id,
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// `svc.layer_context`, and (when cyclic refresh is active with `number_spatial_layers > 1`)
// non-null `cpi->cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_restore_layer_context(cpi: *mut AV1_COMP) {
    let (ppi, s) = ((*cpi).ppi, &(*cpi).svc);
    let idx = core_impl::layer_index(
        s.spatial_layer_id,
        s.temporal_layer_id,
        s.number_temporal_layers,
    );
    let lc = &mut *s.layer_context.add(idx);
    ptr::copy_nonoverlapping(&raw const lc.p_rc, &raw mut (*ppi).p_rc, 1);
    let cr = (!(*cpi).cyclic_refresh.is_null()).then(|| &mut *(*cpi).cyclic_refresh);
    let rr = &raw const (*ppi).rtc_ref;
    let (cfg, ri) = (
        (&raw const (*rr).set_ref_frame_config).read(),
        (&raw const (*rr).ref_idx).read(),
    );
    let (bti, bsl) = (
        (&raw const (*rr).buffer_time_index).read(),
        (&raw const (*rr).buffer_spatial_layer).read(),
    );
    let m = (
        &mut (*cpi).svc,
        &mut (*cpi).rc,
        &mut (*cpi).oxcf,
        &mut (*cpi).gf_frame_index,
        &mut (*cpi).mv_search_params,
    );
    core_impl::restore_layer_context_core(
        m,
        &(*cpi).sf,
        ((*cpi).common.width, (*cpi).common.height),
        lc,
        cr,
        (cfg, &ri, &bti, &bsl),
    );
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_svc_update_buffer_slot_refreshed(cpi: *mut AV1_COMP) {
    let (ppi, cf) = ((*cpi).ppi, &(*cpi).common.current_frame);
    let cur = core_impl::current_frame_idx(
        (&raw const (*ppi).use_svc).read(),
        (*cpi).svc.current_superframe,
        cf.frame_number,
    );
    let rr = &raw mut (*ppi).rtc_ref;
    let (mut bti, mut bsl) = (
        (&raw const (*rr).buffer_time_index).read(),
        (&raw const (*rr).buffer_spatial_layer).read(),
    );
    let (cfg, ri, rf) = (
        (&raw const (*rr).set_ref_frame_config).read(),
        (&raw const (*rr).ref_idx).read(),
        (&raw const (*rr).refresh).read(),
    );
    core_impl::update_buffer_slot_refreshed(
        cf.frame_type,
        cur,
        (*cpi).svc.spatial_layer_id as u8,
        cfg,
        &ri,
        &rf,
        &mut bti,
        &mut bsl,
    );
    (&raw mut (*rr).buffer_time_index).write(bti);
    (&raw mut (*rr).buffer_spatial_layer).write(bsl);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// `svc.layer_context`, and (when cyclic refresh is active with `number_spatial_layers > 1`)
// non-null `cpi->cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_save_layer_context(cpi: *mut AV1_COMP) {
    if !(*cpi).is_dropped_frame {
        av1_svc_update_buffer_slot_refreshed(cpi);
    }
    let (ppi, cm, s) = ((*cpi).ppi, &raw const (*cpi).common, &(*cpi).svc);
    let idx = core_impl::layer_index(
        s.spatial_layer_id,
        s.temporal_layer_id,
        s.number_temporal_layers,
    );
    let lc = &mut *s.layer_context.add(idx);
    ptr::copy_nonoverlapping(&raw const (*ppi).p_rc, &raw mut lc.p_rc, 1);
    let cr = (!(*cpi).cyclic_refresh.is_null()).then(|| &mut *(*cpi).cyclic_refresh);
    let meta = (
        (*cpi).gf_frame_index,
        (*cpi).mv_search_params.max_mv_magnitude,
        (*cpi).framerate,
        (*cpi).is_dropped_frame,
        frame_is_intra_only(cm) != 0,
        (*cm).current_frame.refresh_frame_flags,
    );
    core_impl::save_layer_context_core(&mut (*cpi).svc, (&(*cpi).rc, &(*cpi).oxcf), meta, lc, cr);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_svc_primary_ref_frame(cpi: *const AV1_COMP) -> i32 {
    let (ppi, cm, s) = ((*cpi).ppi, &raw const (*cpi).common, &(*cpi).svc);
    let lfb = if s.number_spatial_layers > 1 || s.number_temporal_layers > 1 {
        get_ref_frame_map_idx(cm, LAST_FRAME as MV_REFERENCE_FRAME)
    } else {
        -1
    };
    let (r0, cfg) = (
        (&raw const (*ppi).rtc_ref.reference[0]).read(),
        (&raw const (*ppi).rtc_ref.set_ref_frame_config).read(),
    );
    core_impl::compute_primary_ref_frame(
        s.number_spatial_layers,
        s.number_temporal_layers,
        lfb,
        r0,
        cfg,
        &s.spatial_layer_fb,
        &s.temporal_layer_fb,
        s.spatial_layer_id,
        s.temporal_layer_id,
        (*cpi).ext_flags.ref_frame_flags,
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` whose `svc.layer_context`,
// when non-null, has `svc.num_allocated_layers` valid entries.
pub unsafe extern "C-unwind" fn av1_free_svc_cyclic_refresh(cpi: *mut AV1_COMP) {
    let lc = (*cpi).svc.layer_context;
    if !lc.is_null() {
        core_impl::free_cyclic_refresh_maps(
            core::slice::from_raw_parts_mut(lc, (*cpi).svc.num_allocated_layers as usize),
            |m| aom_free(m.cast()),
        );
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with allocated
// `svc.layer_context` covering all spatial/temporal layers.
pub unsafe extern "C-unwind" fn av1_svc_reset_temporal_layers(cpi: *mut AV1_COMP, is_key: i32) {
    if is_key != 0 {
        let (sl, tl) = (
            (*cpi).svc.number_spatial_layers,
            (*cpi).svc.number_temporal_layers,
        );
        core_impl::reset_key_layer_counters(
            core::slice::from_raw_parts_mut((*cpi).svc.layer_context, (sl * tl) as usize),
            sl,
            tl,
        );
    }
    av1_update_temporal_layer_framerate(cpi);
    av1_restore_layer_context(cpi);
}

// SAFETY: caller guarantees `width_out` and `height_out` are either null or valid
// writable pointers to `i32`.
pub unsafe extern "C-unwind" fn av1_get_layer_resolution(
    wo: i32,
    ho: i32,
    num: i32,
    den: i32,
    wout: *mut i32,
    hout: *mut i32,
) {
    if !wout.is_null() && !hout.is_null() {
        if let Some((w, h)) = core_impl::compute_layer_resolution(wo, ho, num, den) {
            (wout.write(w), hout.write(h));
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with allocated
// `svc.layer_context` covering the current spatial/temporal layer (and `sl - 1` when `sl > 0`).
pub unsafe extern "C-unwind" fn av1_one_pass_cbr_svc_start_layer(cpi: *mut AV1_COMP) {
    let n = ((*cpi).svc.number_spatial_layers * (*cpi).svc.number_temporal_layers) as usize;
    let lcs = core::slice::from_raw_parts((*cpi).svc.layer_context, n);
    ((*cpi).common.width, (*cpi).common.height) = core_impl::start_layer_dims(
        &mut (*cpi).svc,
        lcs,
        (*cpi).oxcf.frm_dim_cfg.width,
        (*cpi).oxcf.frm_dim_cfg.height,
    );
    alloc_mb_mode_info_buffers(cpi);
    av1_update_frame_size(cpi);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`
// and an active `ppi->error` jump buffer for invalid layer counts.
pub unsafe extern "C-unwind" fn av1_set_svc_fixed_mode(cpi: *mut AV1_COMP) {
    let (ppi, s) = ((*cpi).ppi, &(*cpi).svc);
    match core_impl::compute_svc_fixed_mode(
        s.use_flexible_mode,
        s.number_spatial_layers,
        s.number_temporal_layers,
        s.spatial_layer_id,
        s.temporal_layer_id,
        s.current_superframe,
    ) {
        Ok(p) => {
            let r = &raw mut (*ppi).rtc_ref;
            (
                (&raw mut (*r).set_ref_frame_config).write(1),
                (&raw mut (*r).reference).write(p.reference),
                (&raw mut (*r).ref_idx).write(p.ref_idx),
                (&raw mut (*r).refresh).write(p.refresh),
            );
        }
        Err(()) => aom_internal_error(
            &raw mut (*ppi).error,
            AOM_CODEC_INVALID_PARAM,
            c"Invalid number of spatial/temporal layers for fixed SVC mode (max: 3)".as_ptr(),
        ),
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with allocated
// `svc.layer_context` covering all `number_spatial_layers * number_temporal_layers` entries.
pub unsafe extern "C-unwind" fn av1_svc_check_reset_layer_rc_flag(cpi: *mut AV1_COMP) {
    let (sl, tl) = (
        (*cpi).svc.number_spatial_layers,
        (*cpi).svc.number_temporal_layers,
    );
    core_impl::check_reset_layer_rc_flags(
        core::slice::from_raw_parts_mut((*cpi).svc.layer_context, (sl * tl) as usize),
        sl,
        tl,
    );
}

// SAFETY: caller guarantees `cpi` and `frame_input` point to valid structures, `ppi` is valid,
// and when `spatial_layer_id == 0 && current_superframe > 0` with `source_last_TL0` allocated,
// `svc.layer_context` has at least one entry.
pub unsafe extern "C-unwind" fn av1_svc_set_last_source(
    cpi: *mut AV1_COMP,
    fi: *mut EncodeFrameInput,
    prev: *mut YV12_BUFFER_CONFIG,
) {
    (*fi).last_source = prev;
    let sz = (*cpi).svc.source_last_TL0.buffer_alloc_sz;
    if sz == 0 {
        return;
    }
    let (ppi, us) = ((*cpi).ppi, (&raw const (*(*cpi).ppi).use_svc).read());
    let (sl, sf, dr, en) = (
        (*cpi).svc.spatial_layer_id,
        (*cpi).svc.current_superframe,
        (*cpi).rc.prev_frame_is_dropped,
        (*cpi).rc.frame_number_encoded,
    );
    let (bd, lst) = if core_impl::needs_base_last_slot_info(us, dr, en, sl, sf) {
        let slot = (&raw const (*ppi).rtc_ref.ref_idx[0]).read() as usize;
        (
            (*(*cpi).svc.layer_context).rc.prev_frame_is_dropped,
            (&raw const (*ppi).rtc_ref.buffer_time_index[slot]).read(),
        )
    } else {
        (0, u32::MAX)
    };
    match core_impl::choose_last_source(sz, us, dr, en, sl, sf, bd, lst) {
        core_impl::LastSourceChoice::KeepInitial => {}
        core_impl::LastSourceChoice::SourceLastTl0 => {
            (*fi).last_source = &raw mut (*cpi).svc.source_last_TL0
        }
        core_impl::LastSourceChoice::Null => (*fi).last_source = ptr::null_mut(),
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_svc_get_min_ref_dist(cpi: *const AV1_COMP) -> i32 {
    let ppi = (*cpi).ppi;
    let cur = core_impl::current_frame_idx(
        (&raw const (*ppi).use_svc).read(),
        (*cpi).svc.current_superframe,
        (*cpi).common.current_frame.frame_number,
    );
    let (rf, ri, bti) = (
        (&raw const (*ppi).rtc_ref.reference).read(),
        (&raw const (*ppi).rtc_ref.ref_idx).read(),
        (&raw const (*ppi).rtc_ref.buffer_time_index).read(),
    );
    core_impl::compute_min_ref_dist(cur, &rf, &ri, &bti)
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_svc_set_reference_was_previous(cpi: *mut AV1_COMP) {
    let ppi = (*cpi).ppi;
    let cur = core_impl::current_frame_idx(
        (&raw const (*ppi).use_svc).read(),
        (*cpi).svc.current_superframe,
        (*cpi).common.current_frame.frame_number,
    );
    let (rf, ri, bti) = (
        (&raw const (*ppi).rtc_ref.reference).read(),
        (&raw const (*ppi).rtc_ref.ref_idx).read(),
        (&raw const (*ppi).rtc_ref.buffer_time_index).read(),
    );
    (&raw mut (*ppi).rtc_ref.reference_was_previous_frame).write(
        core_impl::compute_reference_was_previous(cur, &rf, &ri, &bti),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_resolution_rounds_odd_up_and_handles_zero_den() {
        assert_eq!(
            core_impl::compute_layer_resolution(640, 360, 1, 1),
            Some((640, 360))
        );
        assert_eq!(
            core_impl::compute_layer_resolution(640, 360, 1, 2),
            Some((320, 180))
        );
        assert_eq!(
            core_impl::compute_layer_resolution(101, 51, 1, 2),
            Some((50, 26))
        );
        assert_eq!(core_impl::compute_layer_resolution(640, 360, 1, 0), None);
    }

    #[test]
    fn fixed_svc_mode_patterns_and_validation() {
        assert!(core_impl::compute_svc_fixed_mode(0, 4, 1, 0, 0, 0).is_err());
        let p0 = core_impl::compute_svc_fixed_mode(0, 2, 3, 0, 0, 0).unwrap();
        assert_eq!(p0.reference[SVC_LAST_FRAME as usize], 1);
        assert_eq!(p0.reference[SVC_GOLDEN_FRAME as usize], 0);
        assert_eq!(p0.refresh[0], 1);

        let p1 = core_impl::compute_svc_fixed_mode(0, 3, 3, 1, 2, 3).unwrap();
        assert_eq!(p1.ref_idx[SVC_LAST_FRAME as usize], 6);
        assert_eq!(p1.ref_idx[SVC_GOLDEN_FRAME as usize], 3);
        assert_eq!(p1.ref_idx[SVC_LAST2_FRAME as usize], 4);
        assert_eq!(p1.refresh[4], 1);
    }

    #[test]
    fn min_ref_dist_and_previous_frame_detection() {
        let mut reference = [0i32; INTER_REFS_PER_FRAME as usize];
        let mut ref_idx = [0i32; INTER_REFS_PER_FRAME as usize];
        let mut bti = [0u32; REF_FRAMES as usize];
        reference[0] = 1;
        reference[3] = 1;
        ref_idx[0] = 2;
        ref_idx[3] = 5;
        bti[2] = 9;
        bti[5] = 4;
        assert_eq!(
            core_impl::compute_min_ref_dist(10, &reference, &ref_idx, &bti),
            2
        );
        assert!(core_impl::compute_reference_was_previous(
            10, &reference, &ref_idx, &bti
        ));
        assert!(!core_impl::compute_reference_was_previous(
            12, &reference, &ref_idx, &bti
        ));
    }

    #[test]
    fn layer_resolution_shim_handles_null_outputs() {
        unsafe {
            let mut w = -1;
            let mut h = -1;
            av1_get_layer_resolution(640, 360, 1, 2, &raw mut w, &raw mut h);
            assert_eq!((w, h), (320, 180));
            av1_get_layer_resolution(640, 360, 1, 2, ptr::null_mut(), &raw mut h);
            assert_eq!(h, 180);
        }
    }
}
