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
use crate::av1::encoder::av1_quantize::av1_quantizer_to_qindex;
use crate::av1::encoder::encoder::av1_update_frame_size;
use crate::av1::encoder::encoder_alloc::alloc_mb_mode_info_buffers;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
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
    use super::{SVC_GOLDEN_FRAME, SVC_LAST2_FRAME, SVC_LAST3_FRAME, SVC_LAST_FRAME};
    use crate::aom_dsp::aom_dsp_common::saturate_cast_double_to_int;
    use crate::platform::c_assert;
    use crate::types::*;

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
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` whose `svc.layer_context`
// has at least `number_spatial_layers * number_temporal_layers` allocated entries and
// whose `common.error` has an active jump buffer when cyclic-refresh maps are allocated.
pub unsafe extern "C-unwind" fn av1_init_layer_context(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let svc = &raw mut (*cpi).svc;
    let mi_rows = (&raw const (*cm).mi_params.mi_rows).read();
    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let worst_allowed_q = (&raw const (*cpi).oxcf.rc_cfg.worst_allowed_q).read();
    let starting_buf_ms = (&raw const (*cpi).oxcf.rc_cfg.starting_buffer_level_ms).read();
    let aq_mode = (&raw const (*cpi).oxcf.q_cfg.aq_mode).read();

    (&raw mut (*svc).base_framerate).write(30.0f64);
    (&raw mut (*svc).current_superframe).write(0u32);
    (&raw mut (*svc).force_zero_mode_spatial_ref).write(1);
    (&raw mut (*svc).num_encoded_top_layer).write(0);
    (&raw mut (*svc).use_flexible_mode).write(0);
    (&raw mut (*svc).has_lower_quality_layer).write(0);

    let num_sl = (&raw const (*svc).number_spatial_layers).read();
    let num_tl = (&raw const (*svc).number_temporal_layers).read();
    let lc_base = (&raw const (*svc).layer_context).read();

    for sl in 0..num_sl {
        for tl in 0..num_tl {
            let lc = lc_base.add(core_impl::layer_index(sl, tl, num_tl));
            let worst_q = av1_quantizer_to_qindex((&raw const (*lc).max_q).read());
            let best_q = av1_quantizer_to_qindex((&raw const (*lc).min_q).read());
            let target_bw = (&raw const (*lc).layer_target_bitrate).read();
            let buf_level = starting_buf_ms * target_bw / 1000i64;

            (&raw mut (*lc).rc.ni_av_qi).write(worst_allowed_q);
            (&raw mut (*lc).p_rc.total_actual_bits).write(0);
            (&raw mut (*lc).rc.ni_tot_qi).write(0);
            (&raw mut (*lc).p_rc.tot_q).write(0.0f64);
            (&raw mut (*lc).p_rc.avg_q).write(0.0f64);
            (&raw mut (*lc).p_rc.ni_frames).write(0);
            (&raw mut (*lc).rc.decimation_count).write(0);
            (&raw mut (*lc).rc.decimation_factor).write(0);
            (&raw mut (*lc).rc.worst_quality).write(worst_q);
            (&raw mut (*lc).rc.best_quality).write(best_q);
            (&raw mut (*lc).rc.rtc_external_ratectrl).write(0);
            for i in 0..RATE_FACTOR_LEVELS as usize {
                (&raw mut (*lc).p_rc.rate_correction_factors[i]).write(1.0f64);
            }
            (&raw mut (*lc).target_bandwidth).write(target_bw);
            (&raw mut (*lc).p_rc.last_q[INTER_FRAME as usize]).write(worst_q);
            (&raw mut (*lc).p_rc.avg_frame_qindex[INTER_FRAME as usize]).write(worst_q);
            (&raw mut (*lc).p_rc.avg_frame_qindex[KEY_FRAME as usize]).write(worst_q);
            (&raw mut (*lc).p_rc.buffer_level).write(buf_level);
            (&raw mut (*lc).p_rc.bits_off_target).write(buf_level);

            if num_sl > 1 && tl == 0 && aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
                (&raw mut (*lc).sb_index).write(0);
                (&raw mut (*lc).actual_num_seg1_blocks).write(0);
                (&raw mut (*lc).actual_num_seg2_blocks).write(0);
                (&raw mut (*lc).counter_encode_maxq_scene_change).write(0);
                aom_free((&raw const (*lc).map).read().cast());
                let err = (&raw const (*cm).error).read();
                c_assert!(
                    (&raw const (*err).setjmp).read() != 0,
                    c"((cm)->error)->setjmp",
                    c"upstream/aom/av1/encoder/svc_layercontext.c",
                    77,
                    c"av1_init_layer_context"
                );
                let map = aom_calloc((mi_rows * mi_cols) as usize, size_of::<i8>()) as *mut i8;
                (&raw mut (*lc).map).write(map);
                if map.is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            err,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate lc->map at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/svc_layercontext.c\0" as *const u8
                                as *const core::ffi::c_char,
                            77,
                        );
                    } else {
                        aom_internal_error(
                            err,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate lc->map\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
            }
        }
        (&raw mut (*svc).downsample_filter_type[sl as usize]).write(BILINEAR);
        (&raw mut (*svc).downsample_filter_phase[sl as usize]).write(8);
        (&raw mut (*svc).last_layer_dropped[sl as usize]).write(false);
        (&raw mut (*svc).drop_spatial_layer[sl as usize]).write(false);
    }
    if num_sl == 3 {
        (&raw mut (*svc).downsample_filter_type[0]).write(EIGHTTAP_SMOOTH);
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` and `num_layers > 1`
// whenever reallocation is needed.
pub unsafe extern "C-unwind" fn av1_alloc_layer_context(
    cpi: *mut AV1_COMP,
    num_layers: i32,
) -> bool {
    let svc = &raw mut (*cpi).svc;
    let cur_ptr = (&raw const (*svc).layer_context).read();
    let cur_alloc = (&raw const (*svc).num_allocated_layers).read();
    if cur_ptr.is_null() || cur_alloc < num_layers {
        av1_free_svc_cyclic_refresh(cpi);
        c_assert!(
            num_layers > 1,
            c"num_layers > 1",
            c"upstream/aom/av1/encoder/svc_layercontext.c",
            94,
            c"av1_alloc_layer_context"
        );
        aom_free(cur_ptr.cast());
        (&raw mut (*svc).num_allocated_layers).write(0);
        let new_ptr =
            aom_calloc(num_layers as usize, size_of::<LAYER_CONTEXT>()) as *mut LAYER_CONTEXT;
        (&raw mut (*svc).layer_context).write(new_ptr);
        if new_ptr.is_null() {
            return false;
        }
        (&raw mut (*svc).num_allocated_layers).write(num_layers);
    }
    true
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// allocated `svc.layer_context`, and active `common.error` jump buffer when cyclic-refresh
// maps need allocation.
pub unsafe extern "C-unwind" fn av1_update_layer_context_change_config(
    cpi: *mut AV1_COMP,
    target_bandwidth: i64,
) {
    let ppi = (&raw const (*cpi).ppi).read();
    let cm = &raw mut (*cpi).common;
    let svc = &raw mut (*cpi).svc;
    let mi_rows = (&raw const (*cm).mi_params.mi_rows).read();
    let mi_cols = (&raw const (*cm).mi_params.mi_cols).read();
    let num_sl = (&raw const (*svc).number_spatial_layers).read();
    let num_tl = (&raw const (*svc).number_temporal_layers).read();
    let prev_num_sl = (&raw const (*svc).prev_number_spatial_layers).read();
    let lc_base = (&raw const (*svc).layer_context).read();

    let p_starting = (&raw const (*ppi).p_rc.starting_buffer_level).read();
    let p_optimal = (&raw const (*ppi).p_rc.optimal_buffer_level).read();
    let p_maximum = (&raw const (*ppi).p_rc.maximum_buffer_size).read();
    let cpi_framerate = (&raw const (*cpi).framerate).read();
    let rc_max_bw = (&raw const (*cpi).rc.max_frame_bandwidth).read();
    let rc_ext_rc = (&raw const (*cpi).rc.rtc_external_ratectrl).read();
    let rc_use_ext_qp = (&raw const (*cpi).rc.use_external_qp_one_pass).read() != 0;
    let rc_worst_q = (&raw const (*cpi).rc.worst_quality).read();
    let rc_best_q = (&raw const (*cpi).rc.best_quality).read();
    let aq_mode = (&raw const (*cpi).oxcf.q_cfg.aq_mode).read();

    let mut bitrate_alloc = 1.0f32;
    let mut layer = 0usize;
    for sl in 0..num_sl {
        for tl in 0..num_tl {
            layer = core_impl::layer_index(sl, tl, num_tl);
            let lc = lc_base.add(layer);
            let bw = (&raw const (*lc).layer_target_bitrate).read();
            (&raw mut (*lc).target_bandwidth).write(bw);
        }
        let spatial_layer_target = (&raw const (*lc_base.add(layer)).target_bandwidth).read();
        for tl in 0..num_tl {
            let lc = lc_base.add(core_impl::layer_index(sl, tl, num_tl));
            (&raw mut (*lc).spatial_layer_target_bandwidth).write(spatial_layer_target);
            let layer_bw = (&raw const (*lc).target_bandwidth).read();
            let layer_worst_q = av1_quantizer_to_qindex((&raw const (*lc).max_q).read());
            let layer_best_q = av1_quantizer_to_qindex((&raw const (*lc).min_q).read());
            let (next_alloc, upd) = core_impl::compute_layer_change_config(
                layer_bw,
                target_bandwidth,
                bitrate_alloc,
                p_starting,
                p_optimal,
                p_maximum,
                (&raw const (*lc).p_rc.bits_off_target).read(),
                (&raw const (*lc).p_rc.buffer_level).read(),
                cpi_framerate,
                (&raw const (*lc).framerate_factor).read(),
                layer_worst_q,
                layer_best_q,
                rc_use_ext_qp,
                rc_worst_q,
                rc_best_q,
            );
            bitrate_alloc = next_alloc;
            (&raw mut (*lc).p_rc.starting_buffer_level).write(upd.starting_buffer_level);
            (&raw mut (*lc).p_rc.optimal_buffer_level).write(upd.optimal_buffer_level);
            (&raw mut (*lc).p_rc.maximum_buffer_size).write(upd.maximum_buffer_size);
            (&raw mut (*lc).p_rc.bits_off_target).write(upd.bits_off_target);
            (&raw mut (*lc).p_rc.buffer_level).write(upd.buffer_level);
            (&raw mut (*lc).framerate).write(upd.framerate);
            (&raw mut (*lc).rc.avg_frame_bandwidth).write(upd.avg_frame_bandwidth);
            (&raw mut (*lc).rc.max_frame_bandwidth).write(rc_max_bw);
            (&raw mut (*lc).rc.rtc_external_ratectrl).write(rc_ext_rc);
            (&raw mut (*lc).rc.worst_quality).write(upd.worst_quality);
            (&raw mut (*lc).rc.best_quality).write(upd.best_quality);

            let cur_map = (&raw const (*lc).map).read();
            if num_sl > 1
                && tl == 0
                && aq_mode as i32 == CYCLIC_REFRESH_AQ as i32
                && (cur_map.is_null() || prev_num_sl != num_sl)
            {
                (&raw mut (*lc).sb_index).write(0);
                (&raw mut (*lc).actual_num_seg1_blocks).write(0);
                (&raw mut (*lc).actual_num_seg2_blocks).write(0);
                (&raw mut (*lc).counter_encode_maxq_scene_change).write(0);
                aom_free(cur_map.cast());
                let err = (&raw const (*cm).error).read();
                c_assert!(
                    (&raw const (*err).setjmp).read() != 0,
                    c"((cm)->error)->setjmp",
                    c"upstream/aom/av1/encoder/svc_layercontext.c",
                    167,
                    c"av1_update_layer_context_change_config"
                );
                let map = aom_calloc((mi_rows * mi_cols) as usize, size_of::<i8>()) as *mut i8;
                (&raw mut (*lc).map).write(map);
                if map.is_null() {
                    if cfg!(debug_assertions) {
                        aom_internal_error(
                            err,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate lc->map at %s:%d\0" as *const u8
                                as *const core::ffi::c_char,
                            b"upstream/aom/av1/encoder/svc_layercontext.c\0" as *const u8
                                as *const core::ffi::c_char,
                            167,
                        );
                    } else {
                        aom_internal_error(
                            err,
                            AOM_CODEC_MEM_ERROR,
                            b"Failed to allocate lc->map\0" as *const u8
                                as *const core::ffi::c_char,
                        );
                    }
                }
            }
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid
// `svc.layer_context` covering the current `(spatial_layer_id, temporal_layer_id)`.
pub unsafe extern "C-unwind" fn av1_update_temporal_layer_framerate(cpi: *mut AV1_COMP) {
    let svc = &raw const (*cpi).svc;
    let sl = (&raw const (*svc).spatial_layer_id).read();
    let tl = (&raw const (*svc).temporal_layer_id).read();
    let num_tl = (&raw const (*svc).number_temporal_layers).read();
    let lc_base = (&raw const (*svc).layer_context).read();
    let lc = lc_base.add(core_impl::layer_index(sl, tl, num_tl));

    let prev = if tl == 0 {
        None
    } else {
        let lc_prev = lc_base.add(core_impl::layer_index(sl, tl - 1, num_tl));
        Some((
            (&raw const (*lc_prev).framerate_factor).read(),
            (&raw const (*lc_prev).layer_target_bitrate).read(),
        ))
    };

    let (framerate, avg_frame_bandwidth, avg_frame_size) = core_impl::compute_temporal_layer_rates(
        (&raw const (*cpi).framerate).read(),
        (&raw const (*lc).framerate_factor).read(),
        (&raw const (*lc).target_bandwidth).read(),
        prev,
    );
    (&raw mut (*lc).framerate).write(framerate);
    (&raw mut (*lc).rc.avg_frame_bandwidth).write(avg_frame_bandwidth);
    (&raw mut (*lc).rc.max_frame_bandwidth)
        .write((&raw const (*cpi).rc.max_frame_bandwidth).read());
    (&raw mut (*lc).avg_frame_size).write(avg_frame_size);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// and `ref_frame` is in `1..=INTER_REFS_PER_FRAME`.
pub unsafe extern "C-unwind" fn av1_check_ref_is_low_spatial_res_super_frame(
    cpi: *mut AV1_COMP,
    ref_frame: i32,
) -> bool {
    let ppi = (&raw const (*cpi).ppi).read();
    core_impl::is_ref_low_spatial_res_super_frame(
        ref_frame,
        &(&raw const (*ppi).rtc_ref.ref_idx).read(),
        &(&raw const (*ppi).rtc_ref.buffer_time_index).read(),
        &(&raw const (*ppi).rtc_ref.buffer_spatial_layer).read(),
        (&raw const (*cpi).svc.current_superframe).read(),
        (&raw const (*cpi).svc.spatial_layer_id).read(),
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// `svc.layer_context`, and (when cyclic refresh is active with `number_spatial_layers > 1`)
// non-null `cpi->cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_restore_layer_context(cpi: *mut AV1_COMP) {
    let ppi = (&raw const (*cpi).ppi).read();
    let svc = &raw mut (*cpi).svc;
    let sl = (&raw const (*svc).spatial_layer_id).read();
    let tl = (&raw const (*svc).temporal_layer_id).read();
    let num_tl = (&raw const (*svc).number_temporal_layers).read();
    let lc = (&raw const (*svc).layer_context)
        .read()
        .add(core_impl::layer_index(sl, tl, num_tl));

    let old_frame_since_key = (&raw const (*cpi).rc.frames_since_key).read();
    let old_frame_to_key = (&raw const (*cpi).rc.frames_to_key).read();
    let frames_since_scene_change = (&raw const (*cpi).rc.frames_since_scene_change).read();
    let last_encoded_size_keyframe = (&raw const (*cpi).rc.last_encoded_size_keyframe).read();
    let last_target_size_keyframe = (&raw const (*cpi).rc.last_target_size_keyframe).read();
    let max_consec_drop = (&raw const (*cpi).rc.max_consec_drop).read();
    let postencode_drop = (&raw const (*cpi).rc.postencode_drop).read();
    let static_since_last_scene_change =
        (&raw const (*cpi).rc.static_since_last_scene_change).read();

    ptr::copy_nonoverlapping(&raw const (*lc).rc, &raw mut (*cpi).rc, 1);
    ptr::copy_nonoverlapping(&raw const (*lc).p_rc, &raw mut (*ppi).p_rc, 1);
    (&raw mut (*cpi).oxcf.rc_cfg.target_bandwidth)
        .write((&raw const (*lc).target_bandwidth).read());
    (&raw mut (*cpi).gf_frame_index).write(0u8);

    let mut max_mv = (&raw const (*lc).max_mv_magnitude).read();
    if max_mv == 0 {
        let w = (&raw const (*cpi).common.width).read();
        let h = (&raw const (*cpi).common.height).read();
        max_mv = w.max(h);
    }
    (&raw mut (*cpi).mv_search_params.max_mv_magnitude).write(max_mv);

    (&raw mut (*cpi).rc.frames_since_key).write(old_frame_since_key);
    (&raw mut (*cpi).rc.frames_to_key).write(old_frame_to_key);
    (&raw mut (*cpi).rc.frames_since_scene_change).write(frames_since_scene_change);
    (&raw mut (*cpi).rc.last_encoded_size_keyframe).write(last_encoded_size_keyframe);
    (&raw mut (*cpi).rc.last_target_size_keyframe).write(last_target_size_keyframe);
    (&raw mut (*cpi).rc.max_consec_drop).write(max_consec_drop);
    (&raw mut (*cpi).rc.postencode_drop).write(postencode_drop);
    (&raw mut (*cpi).rc.static_since_last_scene_change).write(static_since_last_scene_change);

    if (&raw const (*cpi).oxcf.q_cfg.aq_mode).read() as i32 == CYCLIC_REFRESH_AQ as i32
        && (&raw const (*svc).number_spatial_layers).read() > 1
        && tl == 0
    {
        let cr = (&raw const (*cpi).cyclic_refresh).read();
        let cr_map = (&raw const (*cr).map).read();
        let lc_map = (&raw const (*lc).map).read();
        (&raw mut (*cr).map).write(lc_map);
        (&raw mut (*lc).map).write(cr_map);
        (&raw mut (*cr).sb_index).write((&raw const (*lc).sb_index).read());
        (&raw mut (*cr).actual_num_seg1_blocks)
            .write((&raw const (*lc).actual_num_seg1_blocks).read());
        (&raw mut (*cr).actual_num_seg2_blocks)
            .write((&raw const (*lc).actual_num_seg2_blocks).read());
        (&raw mut (*cr).counter_encode_maxq_scene_change)
            .write((&raw const (*lc).counter_encode_maxq_scene_change).read());
    }

    (&raw mut (*svc).skip_mvsearch_last).write(0);
    (&raw mut (*svc).skip_mvsearch_gf).write(0);
    (&raw mut (*svc).skip_mvsearch_altref).write(0);
    if (&raw const (*ppi).rtc_ref.set_ref_frame_config).read() != 0
        && (&raw const (*svc).force_zero_mode_spatial_ref).read() != 0
        && (&raw const (*cpi).sf.rt_sf.use_nonrd_pick_mode).read() != 0
    {
        if av1_check_ref_is_low_spatial_res_super_frame(cpi, LAST_FRAME as i32) {
            (&raw mut (*svc).skip_mvsearch_last).write(1);
        }
        if av1_check_ref_is_low_spatial_res_super_frame(cpi, GOLDEN_FRAME as i32) {
            (&raw mut (*svc).skip_mvsearch_gf).write(1);
        }
        if av1_check_ref_is_low_spatial_res_super_frame(cpi, ALTREF_FRAME as i32) {
            (&raw mut (*svc).skip_mvsearch_altref).write(1);
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_svc_update_buffer_slot_refreshed(cpi: *mut AV1_COMP) {
    let ppi = (&raw const (*cpi).ppi).read();
    let current_frame = if (&raw const (*ppi).use_svc).read() != 0 {
        (&raw const (*cpi).svc.current_superframe).read()
    } else {
        (&raw const (*cpi).common.current_frame.frame_number).read()
    };
    let mut bti = (&raw const (*ppi).rtc_ref.buffer_time_index).read();
    let mut bsl = (&raw const (*ppi).rtc_ref.buffer_spatial_layer).read();
    core_impl::update_buffer_slot_refreshed(
        (&raw const (*cpi).common.current_frame.frame_type).read(),
        current_frame,
        (&raw const (*cpi).svc.spatial_layer_id).read() as u8,
        (&raw const (*ppi).rtc_ref.set_ref_frame_config).read(),
        &(&raw const (*ppi).rtc_ref.ref_idx).read(),
        &(&raw const (*ppi).rtc_ref.refresh).read(),
        &mut bti,
        &mut bsl,
    );
    (&raw mut (*ppi).rtc_ref.buffer_time_index).write(bti);
    (&raw mut (*ppi).rtc_ref.buffer_spatial_layer).write(bsl);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`,
// `svc.layer_context`, and (when cyclic refresh is active with `number_spatial_layers > 1`)
// non-null `cpi->cyclic_refresh`.
pub unsafe extern "C-unwind" fn av1_save_layer_context(cpi: *mut AV1_COMP) {
    let ppi = (&raw const (*cpi).ppi).read();
    let cm = &raw const (*cpi).common;
    let svc = &raw mut (*cpi).svc;
    let sl = (&raw const (*svc).spatial_layer_id).read();
    let tl = (&raw const (*svc).temporal_layer_id).read();
    let num_sl = (&raw const (*svc).number_spatial_layers).read();
    let num_tl = (&raw const (*svc).number_temporal_layers).read();
    let lc = (&raw const (*svc).layer_context)
        .read()
        .add(core_impl::layer_index(sl, tl, num_tl));

    ptr::copy_nonoverlapping(&raw const (*cpi).rc, &raw mut (*lc).rc, 1);
    ptr::copy_nonoverlapping(&raw const (*ppi).p_rc, &raw mut (*lc).p_rc, 1);
    (&raw mut (*lc).target_bandwidth)
        .write((&raw const (*cpi).oxcf.rc_cfg.target_bandwidth).read() as i32 as i64);
    (&raw mut (*lc).group_index).write((&raw const (*cpi).gf_frame_index).read());
    (&raw mut (*lc).max_mv_magnitude)
        .write((&raw const (*cpi).mv_search_params.max_mv_magnitude).read());
    if sl == 0 {
        (&raw mut (*svc).base_framerate).write((&raw const (*cpi).framerate).read());
    }

    if (&raw const (*cpi).oxcf.q_cfg.aq_mode).read() as i32 == CYCLIC_REFRESH_AQ as i32
        && num_sl > 1
        && tl == 0
    {
        let cr = (&raw const (*cpi).cyclic_refresh).read();
        let temp = (&raw const (*lc).map).read();
        (&raw mut (*lc).map).write((&raw const (*cr).map).read());
        (&raw mut (*cr).map).write(temp);
        (&raw mut (*lc).sb_index).write((&raw const (*cr).sb_index).read());
        (&raw mut (*lc).actual_num_seg1_blocks)
            .write((&raw const (*cr).actual_num_seg1_blocks).read());
        (&raw mut (*lc).actual_num_seg2_blocks)
            .write((&raw const (*cr).actual_num_seg2_blocks).read());
        (&raw mut (*lc).counter_encode_maxq_scene_change)
            .write((&raw const (*cr).counter_encode_maxq_scene_change).read());
    }

    if !(&raw const (*cpi).is_dropped_frame).read() {
        av1_svc_update_buffer_slot_refreshed(cpi);
        let mut sl_fb = (&raw const (*svc).spatial_layer_fb).read();
        let mut tl_fb = (&raw const (*svc).temporal_layer_fb).read();
        core_impl::update_layer_fb_slots(
            frame_is_intra_only(cm) != 0,
            (&raw const (*cm).current_frame.refresh_frame_flags).read(),
            sl,
            tl,
            &mut sl_fb,
            &mut tl_fb,
        );
        (&raw mut (*svc).spatial_layer_fb).write(sl_fb);
        (&raw mut (*svc).temporal_layer_fb).write(tl_fb);
    }

    if sl == num_sl - 1 {
        let next_sf = (&raw const (*svc).current_superframe)
            .read()
            .wrapping_add(1);
        (&raw mut (*svc).current_superframe).write(next_sf);
        for s in 0..num_sl as usize {
            (&raw mut (*svc).drop_spatial_layer[s]).write(false);
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_svc_primary_ref_frame(cpi: *const AV1_COMP) -> i32 {
    let ppi = (&raw const (*cpi).ppi).read();
    let cm = &raw const (*cpi).common;
    let num_sl = (&raw const (*cpi).svc.number_spatial_layers).read();
    let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
    let last_fb_idx = if num_sl > 1 || num_tl > 1 {
        get_ref_frame_map_idx(cm, LAST_FRAME as MV_REFERENCE_FRAME)
    } else {
        -1
    };
    core_impl::compute_primary_ref_frame(
        num_sl,
        num_tl,
        last_fb_idx,
        (&raw const (*ppi).rtc_ref.reference[0]).read(),
        (&raw const (*ppi).rtc_ref.set_ref_frame_config).read(),
        &(&raw const (*cpi).svc.spatial_layer_fb).read(),
        &(&raw const (*cpi).svc.temporal_layer_fb).read(),
        (&raw const (*cpi).svc.spatial_layer_id).read(),
        (&raw const (*cpi).svc.temporal_layer_id).read(),
        (&raw const (*cpi).ext_flags.ref_frame_flags).read(),
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` whose `svc.layer_context`,
// when non-null, has `svc.num_allocated_layers` valid entries.
pub unsafe extern "C-unwind" fn av1_free_svc_cyclic_refresh(cpi: *mut AV1_COMP) {
    let lc_base = (&raw const (*cpi).svc.layer_context).read();
    if lc_base.is_null() {
        return;
    }
    let num_layers = (&raw const (*cpi).svc.num_allocated_layers).read();
    for i in 0..num_layers as usize {
        let lc = lc_base.add(i);
        let map = (&raw const (*lc).map).read();
        if !map.is_null() {
            aom_free(map.cast());
            (&raw mut (*lc).map).write(ptr::null_mut());
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with allocated
// `svc.layer_context` covering all spatial/temporal layers.
pub unsafe extern "C-unwind" fn av1_svc_reset_temporal_layers(cpi: *mut AV1_COMP, is_key: i32) {
    let num_sl = (&raw const (*cpi).svc.number_spatial_layers).read();
    let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
    let lc_base = (&raw const (*cpi).svc.layer_context).read();
    if is_key != 0 {
        for sl in 0..num_sl {
            for tl in 0..num_tl {
                let lc = lc_base.add(core_impl::layer_index(sl, tl, num_tl));
                (&raw mut (*lc).frames_from_key_frame).write(0);
            }
        }
    }
    av1_update_temporal_layer_framerate(cpi);
    av1_restore_layer_context(cpi);
}

// SAFETY: caller guarantees `width_out` and `height_out` are either null or valid
// writable pointers to `i32`.
pub unsafe extern "C-unwind" fn av1_get_layer_resolution(
    width_org: i32,
    height_org: i32,
    num: i32,
    den: i32,
    width_out: *mut i32,
    height_out: *mut i32,
) {
    if width_out.is_null() || height_out.is_null() {
        return;
    }
    if let Some((w, h)) = core_impl::compute_layer_resolution(width_org, height_org, num, den) {
        width_out.write(w);
        height_out.write(h);
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with allocated
// `svc.layer_context` covering the current spatial/temporal layer (and `sl - 1` when `sl > 0`).
pub unsafe extern "C-unwind" fn av1_one_pass_cbr_svc_start_layer(cpi: *mut AV1_COMP) {
    let sl = (&raw const (*cpi).svc.spatial_layer_id).read();
    let tl = (&raw const (*cpi).svc.temporal_layer_id).read();
    let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
    let lc_base = (&raw const (*cpi).svc.layer_context).read();
    let lc = lc_base.add(core_impl::layer_index(sl, tl, num_tl));

    let has_lower = if sl > 0 {
        let lc_prev = lc_base.add(core_impl::layer_index(sl - 1, tl, num_tl));
        i32::from(
            (&raw const (*lc_prev).scaling_factor_den).read() == 1
                && (&raw const (*lc_prev).scaling_factor_num).read() == 1,
        )
    } else {
        0
    };
    (&raw mut (*cpi).svc.has_lower_quality_layer).write(has_lower);

    let (width, height) = core_impl::compute_layer_resolution(
        (&raw const (*cpi).oxcf.frm_dim_cfg.width).read(),
        (&raw const (*cpi).oxcf.frm_dim_cfg.height).read(),
        (&raw const (*lc).scaling_factor_num).read(),
        (&raw const (*lc).scaling_factor_den).read(),
    )
    .unwrap_or((0, 0));
    if width * height <= 320 * 240 {
        (&raw mut (*cpi).svc.downsample_filter_type[sl as usize]).write(EIGHTTAP_SMOOTH);
    }
    (&raw mut (*cpi).common.width).write(width);
    (&raw mut (*cpi).common.height).write(height);
    alloc_mb_mode_info_buffers(cpi);
    av1_update_frame_size(cpi);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`
// and an active `ppi->error` jump buffer for invalid layer counts.
pub unsafe extern "C-unwind" fn av1_set_svc_fixed_mode(cpi: *mut AV1_COMP) {
    let ppi = (&raw const (*cpi).ppi).read();
    let plan = match core_impl::compute_svc_fixed_mode(
        (&raw const (*cpi).svc.use_flexible_mode).read(),
        (&raw const (*cpi).svc.number_spatial_layers).read(),
        (&raw const (*cpi).svc.number_temporal_layers).read(),
        (&raw const (*cpi).svc.spatial_layer_id).read(),
        (&raw const (*cpi).svc.temporal_layer_id).read(),
        (&raw const (*cpi).svc.current_superframe).read(),
    ) {
        Ok(plan) => plan,
        Err(()) => {
            aom_internal_error(
                &raw mut (*ppi).error,
                AOM_CODEC_INVALID_PARAM,
                b"Invalid number of spatial/temporal layers for fixed SVC mode (max: 3)\0"
                    as *const u8 as *const core::ffi::c_char,
            );
            return;
        }
    };
    (&raw mut (*ppi).rtc_ref.set_ref_frame_config).write(1);
    (&raw mut (*ppi).rtc_ref.reference).write(plan.reference);
    (&raw mut (*ppi).rtc_ref.ref_idx).write(plan.ref_idx);
    (&raw mut (*ppi).rtc_ref.refresh).write(plan.refresh);
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with allocated
// `svc.layer_context` covering all `number_spatial_layers * number_temporal_layers` entries.
pub unsafe extern "C-unwind" fn av1_svc_check_reset_layer_rc_flag(cpi: *mut AV1_COMP) {
    let num_sl = (&raw const (*cpi).svc.number_spatial_layers).read();
    let num_tl = (&raw const (*cpi).svc.number_temporal_layers).read();
    let lc_base = (&raw const (*cpi).svc.layer_context).read();
    for sl in 0..num_sl {
        let top_lc = lc_base.add(core_impl::layer_index(sl, num_tl - 1, num_tl));
        let base_lc = lc_base.add(core_impl::layer_index(sl, 0, num_tl));
        let reset = core_impl::should_reset_spatial_layer_rc(
            (&raw const (*top_lc).rc.avg_frame_bandwidth).read(),
            (&raw const (*top_lc).rc.prev_avg_frame_bandwidth).read(),
            (&raw const (*base_lc).rc.avg_frame_bandwidth).read(),
            (&raw const (*base_lc).rc.prev_avg_frame_bandwidth).read(),
        );
        if reset {
            for tl in 0..num_tl {
                let lc = lc_base.add(core_impl::layer_index(sl, tl, num_tl));
                let opt = (&raw const (*lc).p_rc.optimal_buffer_level).read();
                (&raw mut (*lc).rc.rc_1_frame).write(0);
                (&raw mut (*lc).rc.rc_2_frame).write(0);
                (&raw mut (*lc).p_rc.bits_off_target).write(opt);
                (&raw mut (*lc).p_rc.buffer_level).write(opt);
            }
        }
    }
}

// SAFETY: caller guarantees `cpi` and `frame_input` point to valid structures, `ppi` is valid,
// and when `spatial_layer_id == 0 && current_superframe > 0` with `source_last_TL0` allocated,
// `svc.layer_context` has at least one entry.
pub unsafe extern "C-unwind" fn av1_svc_set_last_source(
    cpi: *mut AV1_COMP,
    frame_input: *mut EncodeFrameInput,
    prev_source: *mut YV12_BUFFER_CONFIG,
) {
    (&raw mut (*frame_input).last_source).write(prev_source);
    let alloc_sz = (&raw const (*cpi).svc.source_last_TL0.buffer_alloc_sz).read();
    if alloc_sz == 0 {
        return;
    }
    let ppi = (&raw const (*cpi).ppi).read();
    let use_svc = (&raw const (*ppi).use_svc).read();
    let sl = (&raw const (*cpi).svc.spatial_layer_id).read();
    let cur_sf = (&raw const (*cpi).svc.current_superframe).read();
    let (base_dropped, last_slot_time) = if use_svc != 0 && sl == 0 && cur_sf > 0 {
        let buffslot_last = (&raw const (*ppi).rtc_ref.ref_idx[0]).read() as usize;
        let lc0 = (&raw const (*cpi).svc.layer_context).read();
        (
            (&raw const (*lc0).rc.prev_frame_is_dropped).read(),
            (&raw const (*ppi).rtc_ref.buffer_time_index[buffslot_last]).read(),
        )
    } else if use_svc == 0
        && !((&raw const (*cpi).rc.prev_frame_is_dropped).read() != 0
            && (&raw const (*cpi).rc.frame_number_encoded).read() > 0)
        && sl == 0
        && cur_sf > 0
    {
        let buffslot_last = (&raw const (*ppi).rtc_ref.ref_idx[0]).read() as usize;
        let lc0 = (&raw const (*cpi).svc.layer_context).read();
        (
            (&raw const (*lc0).rc.prev_frame_is_dropped).read(),
            (&raw const (*ppi).rtc_ref.buffer_time_index[buffslot_last]).read(),
        )
    } else {
        (0, u32::MAX)
    };
    match core_impl::choose_last_source(
        alloc_sz,
        use_svc,
        (&raw const (*cpi).rc.prev_frame_is_dropped).read(),
        (&raw const (*cpi).rc.frame_number_encoded).read(),
        sl,
        cur_sf,
        base_dropped,
        last_slot_time,
    ) {
        core_impl::LastSourceChoice::KeepInitial => {}
        core_impl::LastSourceChoice::SourceLastTl0 => {
            (&raw mut (*frame_input).last_source).write(&raw mut (*cpi).svc.source_last_TL0);
        }
        core_impl::LastSourceChoice::Null => {
            (&raw mut (*frame_input).last_source).write(ptr::null_mut());
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_svc_get_min_ref_dist(cpi: *const AV1_COMP) -> i32 {
    let ppi = (&raw const (*cpi).ppi).read();
    let current_frame_num = if (&raw const (*ppi).use_svc).read() != 0 {
        (&raw const (*cpi).svc.current_superframe).read()
    } else {
        (&raw const (*cpi).common.current_frame.frame_number).read()
    };
    core_impl::compute_min_ref_dist(
        current_frame_num,
        &(&raw const (*ppi).rtc_ref.reference).read(),
        &(&raw const (*ppi).rtc_ref.ref_idx).read(),
        &(&raw const (*ppi).rtc_ref.buffer_time_index).read(),
    )
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with valid `ppi`.
pub unsafe extern "C-unwind" fn av1_svc_set_reference_was_previous(cpi: *mut AV1_COMP) {
    let ppi = (&raw const (*cpi).ppi).read();
    let current_frame = if (&raw const (*ppi).use_svc).read() != 0 {
        (&raw const (*cpi).svc.current_superframe).read()
    } else {
        (&raw const (*cpi).common.current_frame.frame_number).read()
    };
    let was_prev = core_impl::compute_reference_was_previous(
        current_frame,
        &(&raw const (*ppi).rtc_ref.reference).read(),
        &(&raw const (*ppi).rtc_ref.ref_idx).read(),
        &(&raw const (*ppi).rtc_ref.buffer_time_index).read(),
    );
    (&raw mut (*ppi).rtc_ref.reference_was_previous_frame).write(was_prev);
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
