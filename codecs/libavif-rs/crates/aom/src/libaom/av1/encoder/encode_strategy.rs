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

// Ported from upstream/aom/av1/encoder/encode_strategy.c.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::grain_table::aom_film_grain_table_lookup;
use crate::aom_scale::generic::yv12config::{
    aom_copy_metadata_to_frame_buffer, aom_realloc_frame_buffer,
};
use crate::aom_scale::generic::yv12extend::{
    aom_extend_frame_borders_c, aom_yv12_copy_u_c, aom_yv12_copy_v_c, aom_yv12_copy_y_c,
};
use crate::av1::common::av1_common_int::{av1_num_planes, get_ref_frame_buf};
use crate::av1::common::entropymode::av1_setup_past_independence;
use crate::av1::common::resize::av1_realloc_and_scale_if_required;
use crate::av1::encoder::aq_cyclicrefresh::av1_cyclic_refresh_update_parameters;
use crate::av1::encoder::encoder::{
    av1_apply_encoding_flags, av1_encode, av1_new_framerate, av1_set_frame_size,
    av1_set_mv_search_params, av1_set_screen_content_options, get_ref_frame_flags,
    has_no_stats_stage, init_ref_map_pair, is_one_pass_rt_params, is_stat_generation_stage,
    ref_frame_priority_order, ticks_to_timebase_units, use_rtc_reference_structure_one_layer,
};
use crate::av1::encoder::encoder_alloc::alloc_mb_mode_info_buffers;
use crate::av1::encoder::firstpass::av1_end_first_pass;
use crate::av1::encoder::gop_structure::av1_gop_is_second_arf;
use crate::av1::encoder::lookahead::{
    av1_lookahead_depth, av1_lookahead_peek, av1_lookahead_pop_sz,
};
use crate::av1::encoder::pass2_strategy::av1_get_second_pass_params;
use crate::av1::encoder::ratectrl::{
    av1_calc_iframe_target_size_one_pass_cbr, av1_calc_pframe_target_size_one_pass_cbr,
    av1_get_one_pass_rt_params, av1_rc_pick_q_and_bounds, av1_rc_set_frame_target,
    av1_set_rtc_reference_structure_one_layer,
};
use crate::av1::encoder::svc_layercontext::{av1_svc_primary_ref_frame, av1_svc_set_last_source};
use crate::av1::encoder::temporal_filter::{
    av1_check_show_filtered_frame, av1_estimate_noise_level, av1_is_temporal_filter_on,
    av1_temporal_filter, av1_tf_info_get_filtered_buf,
};
use crate::av1::encoder::tpl_model::{
    av1_init_tpl_stats, av1_setup_tpl_buffers, av1_tpl_preload_rc_estimate, av1_tpl_setup_stats,
};
use crate::av1::encoder::types::*;
use crate::types::*;
use ::core::marker::PhantomData;
use ::core::ptr;

pub const LOW_LEVEL_FRAMES_TR: i32 = 5;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RefBufMapData {
    pub map_idx: i32,
    pub disp_order: i32,
    pub pyr_level: i32,
    pub used: i32,
}

#[forbid(unsafe_code)]
mod core {
    use super::{RefBufMapData, LOW_LEVEL_FRAMES_TR};
    use crate::av1::common::av1_common_int::{is_intra_only_frame, is_sframe};
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct ExtRefreshFlags {
        pub update_pending: bool,
        pub last_frame: bool,
        pub golden_frame: bool,
        pub bwd_ref_frame: bool,
        pub alt2_ref_frame: bool,
        pub alt_ref_frame: bool,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct RtcRefSummary {
        pub set_ref_frame_config: bool,
        pub non_reference_frame: i32,
        pub ref_idx: [i32; 7],
        pub refresh: [i32; 8],
    }

    #[derive(Copy, Clone)]
    pub(super) struct BufferUpdateOutcome {
        pub refresh_frame: RefreshFrameInfo,
        pub is_src_frame_alt_ref: i32,
        pub gf_update_override: Option<FRAME_UPDATE_TYPE>,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct FrameSourcePlan {
        pub src_index: i32,
        pub flush: i32,
        pub pop_lookahead: i32,
        pub show_frame: i32,
    }

    #[derive(Copy, Clone, Debug, PartialEq)]
    pub(super) struct FramerateUpdate {
        pub new_framerate: f64,
        pub apply_framerate: f64,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) struct RefFramesInput {
        pub use_ext_ref_frame_map: bool,
        pub use_ducky_rcl: bool,
        pub ref_frame_list: [i8; 8],
        pub is_one_pass_rt: bool,
        pub parallel_intnl_arf_skip: Option<i32>,
        pub is_parallel_encode: bool,
        pub ref_idx_to_skip: i32,
        pub cur_update_type: FRAME_UPDATE_TYPE,
    }

    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    pub(super) enum PrimaryRefDecision {
        Fixed(i32),
        UseSvc,
    }

    #[inline]
    pub(super) fn ref_frame_map_idx(remapped_ref_idx: &[i32; 8], ref_frame: i32) -> i32 {
        if (LAST_FRAME as i32..=EXTREF_FRAME as i32).contains(&ref_frame) {
            remapped_ref_idx[(ref_frame - LAST_FRAME as i32) as usize]
        } else {
            INVALID_IDX
        }
    }

    #[inline]
    pub(super) fn is_frame_droppable(
        set_ref_frame_config: bool,
        non_reference_frame: i32,
        ext_flags: ExtRefreshFlags,
    ) -> i32 {
        if set_ref_frame_config {
            non_reference_frame
        } else if ext_flags.update_pending {
            let refreshes_any = ext_flags.alt_ref_frame
                || ext_flags.alt2_ref_frame
                || ext_flags.bwd_ref_frame
                || ext_flags.golden_frame
                || ext_flags.last_frame;
            i32::from(!refreshes_any)
        } else {
            0
        }
    }

    #[inline]
    pub(super) fn current_frame_ref_type(layer_depth: i32) -> i32 {
        match layer_depth {
            0 => 0,
            1 => 1,
            MAX_ARF_LAYERS | 7 => 4,
            _ => 7,
        }
    }

    #[inline]
    fn make_refresh_info(
        refresh_gf: bool,
        refresh_bwdref: bool,
        refresh_arf: bool,
    ) -> RefreshFrameInfo {
        RefreshFrameInfo {
            golden_frame: refresh_gf,
            bwd_ref_frame: refresh_bwdref,
            alt_ref_frame: refresh_arf,
        }
    }

    pub(super) fn configure_buffer_updates(
        type_0: FRAME_UPDATE_TYPE,
        refbuf_state: REFBUF_STATE,
        force_refresh_all: bool,
        ext_flags: ExtRefreshFlags,
        is_stat_gen: bool,
    ) -> BufferUpdateOutcome {
        let mut is_src_frame_alt_ref = 0;
        let mut refresh_frame = match type_0 as i32 {
            0 => make_refresh_info(true, true, true),
            1 => make_refresh_info(false, false, false),
            2 => make_refresh_info(true, false, false),
            4 => {
                is_src_frame_alt_ref = 1;
                if refbuf_state as i32 == REFBUF_RESET as i32 {
                    make_refresh_info(true, true, true)
                } else {
                    make_refresh_info(true, false, false)
                }
            }
            3 => {
                if refbuf_state as i32 == REFBUF_RESET as i32 {
                    make_refresh_info(true, true, true)
                } else {
                    make_refresh_info(false, false, true)
                }
            }
            5 => {
                is_src_frame_alt_ref = 1;
                make_refresh_info(false, false, false)
            }
            6 => make_refresh_info(false, true, false),
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/encode_strategy.c",
                    106,
                    c"av1_configure_buffer_updates"
                );
                make_refresh_info(false, false, false)
            }
        };

        let mut gf_update_override = None;
        if ext_flags.update_pending && !is_stat_gen {
            refresh_frame = make_refresh_info(
                ext_flags.golden_frame,
                ext_flags.bwd_ref_frame,
                ext_flags.alt_ref_frame,
            );
            if ext_flags.golden_frame {
                gf_update_override = Some(GF_UPDATE as i32 as FRAME_UPDATE_TYPE);
            }
            if ext_flags.alt_ref_frame {
                gf_update_override = Some(ARF_UPDATE as i32 as FRAME_UPDATE_TYPE);
            }
            if ext_flags.bwd_ref_frame {
                gf_update_override = Some(INTNL_ARF_UPDATE as i32 as FRAME_UPDATE_TYPE);
            }
        }

        if force_refresh_all {
            refresh_frame = make_refresh_info(true, true, true);
        }

        BufferUpdateOutcome {
            refresh_frame,
            is_src_frame_alt_ref,
            gf_update_override,
        }
    }

    #[inline]
    pub(super) fn additional_frame_flags(
        mut frame_flags: u32,
        is_intra_only: bool,
        is_sframe: bool,
        error_resilient_mode: bool,
    ) -> u32 {
        if is_intra_only {
            frame_flags |= FRAMEFLAGS_INTRAONLY as u32;
        }
        if is_sframe {
            frame_flags |= FRAMEFLAGS_SWITCH as u32;
        }
        if error_resilient_mode {
            frame_flags |= FRAMEFLAGS_ERROR_RESILIENT as u32;
        }
        frame_flags
    }

    #[inline]
    pub(super) fn apply_ext_overrides(
        features: &mut FeatureFlags,
        frame_params: &mut EncodeFrameParams,
        ext_flags: &mut ExternalFlags,
    ) {
        if ext_flags.use_s_frame {
            frame_params.frame_type = S_FRAME as i32 as FRAME_TYPE;
        }
        if ext_flags.refresh_frame_context_pending {
            features.refresh_frame_context =
                ext_flags.refresh_frame_context as REFRESH_FRAME_CONTEXT_MODE;
            ext_flags.refresh_frame_context_pending = false;
        }
        features.allow_ref_frame_mvs = ext_flags.use_ref_frame_mvs;
        let mut erm = i32::from(ext_flags.use_error_resilient);
        erm &= i32::from(frame_params.frame_type as i32 != KEY_FRAME as i32);
        erm |= i32::from(frame_params.frame_type as i32 == S_FRAME as i32);
        frame_params.error_resilient_mode = erm;
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn decide_primary_ref_frame(
        frame_type: FRAME_TYPE,
        error_resilient_mode: bool,
        use_primary_ref_none: bool,
        use_ducky_encode: bool,
        ducky_primary_ref_idx: i32,
        large_scale: bool,
        use_svc_or_rtc_config: bool,
        wanted_fb_by_context: i32,
        remapped_ref_idx: &[i32; 8],
    ) -> PrimaryRefDecision {
        let intra_only =
            frame_type as i32 == KEY_FRAME as i32 || frame_type as i32 == INTRA_ONLY_FRAME as i32;
        if intra_only || error_resilient_mode || use_primary_ref_none {
            return PrimaryRefDecision::Fixed(PRIMARY_REF_NONE);
        }
        if use_ducky_encode {
            for ref_frame in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
                if ref_frame_map_idx(remapped_ref_idx, ref_frame) == ducky_primary_ref_idx {
                    return PrimaryRefDecision::Fixed(ref_frame - LAST_FRAME as i32);
                }
            }
            return PrimaryRefDecision::Fixed(PRIMARY_REF_NONE);
        }
        if large_scale {
            return PrimaryRefDecision::Fixed(0);
        }
        if use_svc_or_rtc_config {
            return PrimaryRefDecision::UseSvc;
        }
        let mut primary_ref_frame = PRIMARY_REF_NONE;
        for ref_frame in LAST_FRAME as i32..=ALTREF_FRAME as i32 {
            if ref_frame_map_idx(remapped_ref_idx, ref_frame) == wanted_fb_by_context {
                primary_ref_frame = ref_frame - LAST_FRAME as i32;
            }
        }
        PrimaryRefDecision::Fixed(primary_ref_frame)
    }

    pub(super) fn compute_adjusted_framerate(
        time_stamps: &mut TimeStamps,
        ts_start: i64,
        ts_end: i64,
        cur_framerate: f64,
        is_rt_or_svc_spatial: bool,
        frame_parallel_level: i32,
    ) -> Option<FramerateUpdate> {
        if is_rt_or_svc_spatial {
            let this_duration = ts_end - ts_start;
            if this_duration > 0 {
                let new_framerate = 10000000.0_f64 / this_duration as f64;
                time_stamps.prev_ts_start = ts_start;
                time_stamps.prev_ts_end = ts_end;
                return Some(FramerateUpdate {
                    new_framerate,
                    apply_framerate: new_framerate,
                });
            }
        }

        let this_duration;
        let mut step = 0_i32;
        if ts_start == time_stamps.first_ts_start {
            this_duration = ts_end - ts_start;
            step = 1;
        } else {
            let last_duration = time_stamps.prev_ts_end - time_stamps.prev_ts_start;
            this_duration = ts_end - time_stamps.prev_ts_end;
            if last_duration != 0 {
                step = ((this_duration - last_duration) * 10 / last_duration) as i32;
            }
        }

        let mut update = None;
        if this_duration != 0 {
            if step != 0 {
                let new_framerate = 10000000.0_f64 / this_duration as f64;
                update = Some(FramerateUpdate {
                    new_framerate,
                    apply_framerate: new_framerate,
                });
            } else {
                let elapsed = (ts_end - time_stamps.first_ts_start) as f64;
                let interval = if elapsed < 10000000.0_f64 {
                    elapsed
                } else {
                    10000000.0_f64
                };
                let mut avg_duration = 10000000.0_f64 / cur_framerate;
                avg_duration *= interval - avg_duration + this_duration as f64;
                avg_duration /= interval;
                let new_framerate = 10000000.0_f64 / avg_duration;
                let apply_framerate = if frame_parallel_level > 0 {
                    cur_framerate
                } else {
                    new_framerate
                };
                update = Some(FramerateUpdate {
                    new_framerate,
                    apply_framerate,
                });
            }
        }

        time_stamps.prev_ts_start = ts_start;
        time_stamps.prev_ts_end = ts_end;
        update
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn plan_frame_source(
        arf_src_offset: i32,
        forced_kf_pending: bool,
        rc_mode_is_q: bool,
        is_stat_gen: bool,
        mut flush: i32,
        enable_keyframe_filtering: i32,
        update_type: FRAME_UPDATE_TYPE,
        lookahead_sz_and_pop: Option<(i32, i32)>,
        gf_src_offset: i32,
    ) -> FrameSourcePlan {
        let mut src_index = arf_src_offset;
        if src_index != 0 && forced_kf_pending && !rc_mode_is_q && !is_stat_gen {
            src_index = 0;
            flush = 1;
        }
        let mut pop_lookahead = i32::from(src_index == 0);
        if pop_lookahead != 0
            && enable_keyframe_filtering > 1
            && update_type as i32 == ARF_UPDATE as i32
            && !is_stat_gen
        {
            if let Some((sz, pop_sz)) = lookahead_sz_and_pop {
                if sz != 0 && (flush != 0 || sz == pop_sz) {
                    pop_lookahead = 0;
                }
            }
        }
        if is_stat_gen {
            pop_lookahead = 1;
            src_index = 0;
        }
        let show_frame = pop_lookahead;
        if gf_src_offset != 0 && !is_stat_gen {
            src_index = gf_src_offset;
        }
        FrameSourcePlan {
            src_index,
            flush,
            pop_lookahead,
            show_frame,
        }
    }

    #[inline]
    pub(super) fn allow_show_existing(
        frame_number: u32,
        lookahead_flags: Option<aom_enc_frame_flags_t>,
        error_resilient_mode: bool,
        enable_sframe: bool,
        frames_to_key: i32,
        frame_flags: u32,
    ) -> i32 {
        if frame_number == 0 {
            return 0;
        }
        let Some(flags) = lookahead_flags else {
            return 1;
        };
        let is_error_resilient = error_resilient_mode
            || (flags & AOM_EFLAG_ERROR_RESILIENT as aom_enc_frame_flags_t) != 0;
        let is_s_frame =
            enable_sframe || (flags & AOM_EFLAG_SET_S_FRAME as aom_enc_frame_flags_t) != 0;
        let is_key_frame = frames_to_key == 0 || (frame_flags & FRAMEFLAGS_KEY as u32) != 0;
        i32::from(!(is_error_resilient || is_s_frame) || is_key_frame)
    }

    #[inline]
    pub(super) fn update_frame_flags(
        mut frame_flags: u32,
        show_existing: bool,
        refresh_frame: RefreshFrameInfo,
        frame_type: FRAME_TYPE,
    ) -> u32 {
        if show_existing {
            frame_flags &= !(FRAMEFLAGS_GOLDEN as u32);
            frame_flags &= !(FRAMEFLAGS_BWDREF as u32);
            frame_flags &= !(FRAMEFLAGS_ALTREF as u32);
            frame_flags &= !(FRAMEFLAGS_KEY as u32);
            return frame_flags;
        }
        if refresh_frame.golden_frame {
            frame_flags |= FRAMEFLAGS_GOLDEN as u32;
        } else {
            frame_flags &= !(FRAMEFLAGS_GOLDEN as u32);
        }
        if refresh_frame.alt_ref_frame {
            frame_flags |= FRAMEFLAGS_ALTREF as u32;
        } else {
            frame_flags &= !(FRAMEFLAGS_ALTREF as u32);
        }
        if refresh_frame.bwd_ref_frame {
            frame_flags |= FRAMEFLAGS_BWDREF as u32;
        } else {
            frame_flags &= !(FRAMEFLAGS_BWDREF as u32);
        }
        if frame_type as i32 == KEY_FRAME as i32 {
            frame_flags |= FRAMEFLAGS_KEY as u32;
        } else {
            frame_flags &= !(FRAMEFLAGS_KEY as u32);
        }
        frame_flags
    }

    #[inline]
    pub(super) fn get_refresh_ref_frame_map(refresh_frame_flags: i32) -> i32 {
        for ref_map_index in 0..REF_FRAMES as i32 {
            if (refresh_frame_flags >> ref_map_index) & 1 != 0 {
                return ref_map_index;
            }
        }
        INVALID_IDX
    }

    #[inline]
    pub(super) fn get_free_ref_map_index(ref_map_pairs: &[RefFrameMapPair; 8]) -> i32 {
        for (idx, pair) in ref_map_pairs.iter().enumerate() {
            if pair.disp_order == -1 {
                return idx as i32;
            }
        }
        INVALID_IDX
    }

    pub(super) fn get_refresh_idx(
        ref_frame_map_pairs: &[RefFrameMapPair; 8],
        update_arf: bool,
        skip_frame_refresh: &[i32; 8],
        enable_refresh_skip: bool,
        cur_frame_disp: i32,
    ) -> i32 {
        let mut arf_count = 0_i32;
        let mut oldest_arf_order = i32::MAX;
        let mut oldest_arf_idx = -1_i32;
        let mut oldest_frame_order = i32::MAX;
        let mut oldest_idx = -1_i32;

        for (map_idx, &ref_pair) in ref_frame_map_pairs.iter().enumerate() {
            if ref_pair.disp_order == -1 {
                continue;
            }
            let frame_order = ref_pair.disp_order;
            let reference_frame_level = ref_pair.pyr_level;
            if frame_order > cur_frame_disp - 3 {
                continue;
            }
            if enable_refresh_skip {
                let mut skip_frame = false;
                for &frame_to_skip in skip_frame_refresh {
                    if frame_to_skip == INVALID_IDX {
                        break;
                    }
                    if frame_order == frame_to_skip {
                        skip_frame = true;
                        break;
                    }
                }
                if skip_frame {
                    continue;
                }
            }
            if reference_frame_level == 1 {
                if frame_order < oldest_arf_order {
                    oldest_arf_order = frame_order;
                    oldest_arf_idx = map_idx as i32;
                }
                arf_count += 1;
            } else if frame_order < oldest_frame_order {
                oldest_frame_order = frame_order;
                oldest_idx = map_idx as i32;
            }
        }

        if update_arf && arf_count > 2 {
            return oldest_arf_idx;
        }
        if oldest_idx >= 0 {
            return oldest_idx;
        }
        if oldest_arf_idx >= 0 {
            return oldest_arf_idx;
        }
        if oldest_idx == -1 {
            c_assert!(
                arf_count > 2 && enable_refresh_skip,
                c"arf_count > 2 && enable_refresh_skip",
                c"upstream/aom/av1/encoder/encode_strategy.c",
                586,
                c"get_refresh_idx"
            );
            return oldest_arf_idx;
        }
        c_assert!(
            false,
            c"0 && \"No valid refresh index found\"",
            c"upstream/aom/av1/encoder/encode_strategy.c",
            589,
            c"get_refresh_idx"
        );
        -1
    }

    #[inline]
    pub(super) fn calc_refresh_idx_for_intnl_arf(
        ref_frame_map_pairs: &[RefFrameMapPair; 8],
        skip_frame_refresh: &[i32; 8],
        enable_refresh_skip: bool,
        cur_frame_disp: i32,
    ) -> i32 {
        let free_fb_index = get_free_ref_map_index(ref_frame_map_pairs);
        if free_fb_index != INVALID_IDX {
            free_fb_index
        } else {
            get_refresh_idx(
                ref_frame_map_pairs,
                false,
                skip_frame_refresh,
                enable_refresh_skip,
                cur_frame_disp,
            )
        }
    }

    #[inline]
    fn get_new_fb_map_idx_rc(new_fb_map_idx: i32) -> i32 {
        if new_fb_map_idx == INVALID_IDX {
            0
        } else {
            1 << new_fb_map_idx
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn get_refresh_frame_flags(
        refbuf_state: REFBUF_STATE,
        frame_type: FRAME_TYPE,
        show_existing_frame: bool,
        rtc_ref: &RtcRefSummary,
        ext_flags: ExtRefreshFlags,
        use_ducky_rcl: bool,
        ducky_update_ref_idx: i32,
        use_rtc_one_layer: bool,
        remapped_ref_idx: &[i32; 8],
        frame_update_type: FRAME_UPDATE_TYPE,
        ref_frame_map_pairs: &[RefFrameMapPair; 8],
        skip_frame_refresh: &[i32; 8],
        enable_refresh_skip: bool,
        cur_disp_order: i32,
    ) -> i32 {
        if refbuf_state as i32 == REFBUF_RESET as i32 {
            return SELECT_ALL_BUF_SLOTS;
        }
        if frame_type as i32 == S_FRAME as i32 {
            return SELECT_ALL_BUF_SLOTS;
        }
        if show_existing_frame {
            return 0;
        }
        if is_frame_droppable(
            rtc_ref.set_ref_frame_config,
            rtc_ref.non_reference_frame,
            ext_flags,
        ) != 0
        {
            return 0;
        }
        if use_ducky_rcl {
            return get_new_fb_map_idx_rc(ducky_update_ref_idx);
        }

        let mut refresh_mask = 0_i32;
        if ext_flags.update_pending {
            if rtc_ref.set_ref_frame_config || use_rtc_one_layer {
                for &ref_frame_map_idx in &rtc_ref.ref_idx {
                    refresh_mask |=
                        rtc_ref.refresh[ref_frame_map_idx as usize] << ref_frame_map_idx;
                }
                return refresh_mask;
            }
            let idx = ref_frame_map_idx(remapped_ref_idx, LAST_FRAME as i32);
            if idx != INVALID_IDX {
                refresh_mask |= i32::from(ext_flags.last_frame) << idx;
            }
            let idx = ref_frame_map_idx(remapped_ref_idx, EXTREF_FRAME as i32);
            if idx != INVALID_IDX {
                refresh_mask |= i32::from(ext_flags.bwd_ref_frame) << idx;
            }
            let idx = ref_frame_map_idx(remapped_ref_idx, ALTREF2_FRAME as i32);
            if idx != INVALID_IDX {
                refresh_mask |= i32::from(ext_flags.alt2_ref_frame) << idx;
            }
            if frame_update_type as i32 == OVERLAY_UPDATE as i32 {
                let idx = ref_frame_map_idx(remapped_ref_idx, ALTREF_FRAME as i32);
                if idx != INVALID_IDX {
                    refresh_mask |= i32::from(ext_flags.golden_frame) << idx;
                }
            } else {
                let idx = ref_frame_map_idx(remapped_ref_idx, GOLDEN_FRAME as i32);
                if idx != INVALID_IDX {
                    refresh_mask |= i32::from(ext_flags.golden_frame) << idx;
                }
                let idx = ref_frame_map_idx(remapped_ref_idx, ALTREF_FRAME as i32);
                if idx != INVALID_IDX {
                    refresh_mask |= i32::from(ext_flags.alt_ref_frame) << idx;
                }
            }
            return refresh_mask;
        }

        let free_fb_index = get_free_ref_map_index(ref_frame_map_pairs);
        if frame_update_type as i32 == OVERLAY_UPDATE as i32
            || frame_update_type as i32 == INTNL_OVERLAY_UPDATE as i32
        {
            return refresh_mask;
        }
        if free_fb_index != INVALID_IDX {
            return 1 << free_fb_index;
        }

        let update_arf = frame_update_type as i32 == ARF_UPDATE as i32;
        let refresh_idx = get_refresh_idx(
            ref_frame_map_pairs,
            update_arf,
            skip_frame_refresh,
            enable_refresh_skip,
            cur_disp_order,
        );
        1 << refresh_idx
    }

    #[inline]
    fn is_in_ref_map(map: &[RefBufMapData], disp_order: i32) -> bool {
        map.iter().any(|entry| entry.disp_order == disp_order)
    }

    #[inline]
    fn add_ref_to_slot(entry: &mut RefBufMapData, remapped_ref_idx: &mut [i32; 8], frame: i32) {
        remapped_ref_idx[(frame - LAST_FRAME as i32) as usize] = entry.map_idx;
        entry.used = 1;
    }

    fn set_unmapped_ref(
        buffer_map: &mut [RefBufMapData],
        n_min_level_refs: i32,
        min_level: i32,
        cur_frame_disp: i32,
    ) {
        if buffer_map.len() as i32 <= ALTREF_FRAME as i32 {
            return;
        }
        let mut max_dist = 0_i32;
        let mut unmapped_idx: Option<usize> = None;
        for (i, entry) in buffer_map.iter().enumerate() {
            if entry.used != 0 {
                continue;
            }
            if entry.pyr_level != min_level || n_min_level_refs >= LOW_LEVEL_FRAMES_TR {
                let dist = cur_frame_disp.wrapping_sub(entry.disp_order).wrapping_abs();
                if dist > max_dist {
                    max_dist = dist;
                    unmapped_idx = Some(i);
                }
            }
        }
        c_assert!(
            unmapped_idx.is_some(),
            c"unmapped_idx >= 0 && \"Unmapped reference not found\"",
            c"upstream/aom/av1/encoder/encode_strategy.c",
            1005,
            c"set_unmapped_ref"
        );
        if let Some(idx) = unmapped_idx {
            buffer_map[idx].used = 1;
        }
    }

    pub(super) fn get_ref_frames(
        ref_frame_map_pairs: &[RefFrameMapPair; 8],
        cur_frame_disp: i32,
        input: &RefFramesInput,
    ) -> [i32; 8] {
        let mut remapped_ref_idx = [INVALID_IDX; 8];

        if input.use_ext_ref_frame_map {
            for rf in LAST_FRAME as i32..REF_FRAMES as i32 {
                let val = i32::from(input.ref_frame_list[rf as usize]);
                if val != INVALID_IDX {
                    remapped_ref_idx[(rf - LAST_FRAME as i32) as usize] = val;
                }
            }
            for slot in &mut remapped_ref_idx {
                if *slot == INVALID_IDX {
                    *slot = 0;
                }
            }
            return remapped_ref_idx;
        }

        if input.use_ducky_rcl {
            for rf in LAST_FRAME as i32..REF_FRAMES as i32 {
                let val = i32::from(input.ref_frame_list[rf as usize]);
                if val != INVALID_IDX {
                    remapped_ref_idx[(rf - LAST_FRAME as i32) as usize] = val;
                }
            }
            const REF_FRAME_TYPE_ORDER: [i32; 7] = [
                GOLDEN_FRAME as i32,
                ALTREF_FRAME as i32,
                LAST_FRAME as i32,
                BWDREF_FRAME as i32,
                ALTREF2_FRAME as i32,
                LAST2_FRAME as i32,
                LAST3_FRAME as i32,
            ];
            let mut valid_rf_idx = 0_i32;
            for &rf in &REF_FRAME_TYPE_ORDER {
                let slot = remapped_ref_idx[(rf - LAST_FRAME as i32) as usize];
                if slot != INVALID_IDX {
                    valid_rf_idx = slot;
                    break;
                }
            }
            for slot in &mut remapped_ref_idx {
                if *slot == INVALID_IDX {
                    *slot = valid_rf_idx;
                }
            }
            return remapped_ref_idx;
        }

        let mut buffer_map = [RefBufMapData {
            map_idx: 0,
            disp_order: 0,
            pyr_level: 0,
            used: 0,
        }; 8];
        let mut n_bufs = 0_usize;
        let mut min_level = MAX_ARF_LAYERS;
        let mut skip_ref_unmapping = false;

        for (map_idx, &ref_pair) in ref_frame_map_pairs.iter().enumerate() {
            if ref_pair.disp_order == -1 {
                continue;
            }
            let frame_order = ref_pair.disp_order;
            if is_in_ref_map(&buffer_map[..n_bufs], frame_order) {
                continue;
            }
            let reference_frame_level = ref_pair.pyr_level;
            if reference_frame_level < min_level {
                min_level = reference_frame_level;
            }
            buffer_map[n_bufs] = RefBufMapData {
                map_idx: map_idx as i32,
                disp_order: frame_order,
                pyr_level: reference_frame_level,
                used: 0,
            };
            n_bufs += 1;
        }

        // `disp_order` values are deduplicated above, so ascending sort by
        // `disp_order` yields the exact unique order as `qsort`.
        buffer_map[..n_bufs].sort_by_key(|entry| entry.disp_order);

        let mut n_min_level_refs = 0_i32;
        let mut closest_past_ref = -1_i32;
        let mut golden_idx = -1_i32;
        let mut altref_idx = -1_i32;

        for i in (0..n_bufs).rev() {
            if buffer_map[i].pyr_level == min_level {
                n_min_level_refs += 1;
                if buffer_map[i].disp_order < cur_frame_disp
                    && golden_idx == -1
                    && remapped_ref_idx[(GOLDEN_FRAME as i32 - LAST_FRAME as i32) as usize]
                        == INVALID_IDX
                {
                    golden_idx = i as i32;
                } else if buffer_map[i].disp_order > cur_frame_disp
                    && altref_idx == -1
                    && remapped_ref_idx[(ALTREF_FRAME as i32 - LAST_FRAME as i32) as usize]
                        == INVALID_IDX
                {
                    altref_idx = i as i32;
                }
            } else if buffer_map[i].disp_order == cur_frame_disp {
                add_ref_to_slot(
                    &mut buffer_map[i],
                    &mut remapped_ref_idx,
                    BWDREF_FRAME as i32,
                );
            }

            if !input.is_one_pass_rt {
                if let Some(skip_frame_as_ref) = input.parallel_intnl_arf_skip {
                    c_assert!(
                        input.cur_update_type as i32 == INTNL_ARF_UPDATE as i32,
                        c"gf_group->update_type[gf_index] == INTNL_ARF_UPDATE",
                        c"upstream/aom/av1/encoder/encode_strategy.c",
                        1133,
                        c"av1_get_ref_frames"
                    );
                    c_assert!(
                        !input.is_parallel_encode || input.ref_idx_to_skip != -1,
                        c"IMPLIES(is_parallel_encode, cpi->ref_idx_to_skip != INVALID_IDX)",
                        c"upstream/aom/av1/encoder/encode_strategy.c",
                        1141,
                        c"av1_get_ref_frames"
                    );
                    c_assert!(
                        input.is_parallel_encode || skip_frame_as_ref != -1,
                        c"IMPLIES(!is_parallel_encode, gf_group->skip_frame_as_ref[gf_index] != INVALID_IDX)",
                        c"upstream/aom/av1/encoder/encode_strategy.c",
                        1143,
                        c"av1_get_ref_frames"
                    );
                    buffer_map[i].used = if input.is_parallel_encode {
                        i32::from(buffer_map[i].map_idx == input.ref_idx_to_skip)
                    } else {
                        i32::from(buffer_map[i].disp_order == skip_frame_as_ref)
                    };
                    if buffer_map[i].used != 0 {
                        skip_ref_unmapping = true;
                    }
                }
            }

            if buffer_map[i].disp_order < cur_frame_disp && closest_past_ref < 0 {
                closest_past_ref = i as i32;
            }
        }

        if n_min_level_refs < n_bufs as i32 {
            if golden_idx > -1 {
                add_ref_to_slot(
                    &mut buffer_map[golden_idx as usize],
                    &mut remapped_ref_idx,
                    GOLDEN_FRAME as i32,
                );
            }
            if altref_idx > -1 {
                add_ref_to_slot(
                    &mut buffer_map[altref_idx as usize],
                    &mut remapped_ref_idx,
                    ALTREF_FRAME as i32,
                );
            }
        }

        if !skip_ref_unmapping {
            set_unmapped_ref(
                &mut buffer_map[..n_bufs],
                n_min_level_refs,
                min_level,
                cur_frame_disp,
            );
        }

        // Fill LAST..GOLDEN with closest unused past references.
        for frame in LAST_FRAME as i32..GOLDEN_FRAME as i32 {
            if remapped_ref_idx[(frame - LAST_FRAME as i32) as usize] != INVALID_IDX {
                continue;
            }
            let mut next_buf_max = -1_i32;
            let mut next_disp_order = i32::MIN;
            for buf_map_idx in (0..n_bufs).rev() {
                if buffer_map[buf_map_idx].used == 0
                    && buffer_map[buf_map_idx].disp_order < cur_frame_disp
                    && buffer_map[buf_map_idx].disp_order > next_disp_order
                {
                    next_disp_order = buffer_map[buf_map_idx].disp_order;
                    next_buf_max = buf_map_idx as i32;
                }
            }
            if next_buf_max < 0 || buffer_map[next_buf_max as usize].used != 0 {
                break;
            }
            add_ref_to_slot(
                &mut buffer_map[next_buf_max as usize],
                &mut remapped_ref_idx,
                frame,
            );
        }

        // Fill BWDREF..REF_FRAMES with closest unused future references.
        for frame in BWDREF_FRAME as i32..REF_FRAMES as i32 {
            if remapped_ref_idx[(frame - LAST_FRAME as i32) as usize] != INVALID_IDX {
                continue;
            }
            let mut next_buf_max = -1_i32;
            let mut next_disp_order = i32::MAX;
            for buf_map_idx in (0..n_bufs).rev() {
                if buffer_map[buf_map_idx].used == 0
                    && buffer_map[buf_map_idx].disp_order > cur_frame_disp
                    && buffer_map[buf_map_idx].disp_order < next_disp_order
                {
                    next_disp_order = buffer_map[buf_map_idx].disp_order;
                    next_buf_max = buf_map_idx as i32;
                }
            }
            if next_buf_max < 0 || buffer_map[next_buf_max as usize].used != 0 {
                break;
            }
            add_ref_to_slot(
                &mut buffer_map[next_buf_max as usize],
                &mut remapped_ref_idx,
                frame,
            );
        }

        // Fill remaining slots with unused past references.
        let mut buf_map_idx = closest_past_ref;
        for frame in LAST_FRAME as i32..REF_FRAMES as i32 {
            if remapped_ref_idx[(frame - LAST_FRAME as i32) as usize] != INVALID_IDX {
                continue;
            }
            while buf_map_idx >= 0 {
                if buffer_map[buf_map_idx as usize].used == 0 {
                    break;
                }
                buf_map_idx -= 1;
            }
            if buf_map_idx < 0 || buffer_map[buf_map_idx as usize].used != 0 {
                break;
            }
            add_ref_to_slot(
                &mut buffer_map[buf_map_idx as usize],
                &mut remapped_ref_idx,
                frame,
            );
        }

        // Fill remaining slots with unused future references.
        buf_map_idx = n_bufs as i32 - 1;
        for frame in (LAST_FRAME as i32..=ALTREF_FRAME as i32).rev() {
            if remapped_ref_idx[(frame - LAST_FRAME as i32) as usize] != INVALID_IDX {
                continue;
            }
            while buf_map_idx > closest_past_ref {
                if buffer_map[buf_map_idx as usize].used == 0 {
                    break;
                }
                buf_map_idx -= 1;
            }
            if buf_map_idx < 0 || buffer_map[buf_map_idx as usize].used != 0 {
                break;
            }
            add_ref_to_slot(
                &mut buffer_map[buf_map_idx as usize],
                &mut remapped_ref_idx,
                frame,
            );
        }

        for slot in &mut remapped_ref_idx {
            if *slot == INVALID_IDX {
                *slot = 0;
            }
        }
        remapped_ref_idx
    }

    #[inline]
    pub(super) fn initial_apply_filtering(
        temporal_filter_on: bool,
        is_stat_gen: bool,
        update_type: FRAME_UPDATE_TYPE,
        is_second_arf: bool,
    ) -> bool {
        if !temporal_filter_on || is_stat_gen {
            return false;
        }
        update_type as i32 == KF_UPDATE as i32
            || update_type as i32 == ARF_UPDATE as i32
            || is_second_arf
    }

    #[inline]
    pub(super) fn should_set_mv_params(
        frame_type: FRAME_TYPE,
        update_type: FRAME_UPDATE_TYPE,
    ) -> bool {
        frame_type as i32 == KEY_FRAME as i32
            || update_type as i32 == ARF_UPDATE as i32
            || update_type as i32 == GF_UPDATE as i32
    }

    #[inline]
    pub(super) fn should_allow_tpl(
        lag_in_frames: i32,
        enable_tpl_model: bool,
        gf_group_size: i32,
        frame_type: FRAME_TYPE,
        update_type: FRAME_UPDATE_TYPE,
        use_ducky_rcl: bool,
    ) -> bool {
        let mut allow_tpl = lag_in_frames > 1 && enable_tpl_model;
        if gf_group_size > MAX_TPL_FRAME_IDX + REF_FRAMES as i32 + 1 {
            allow_tpl = false;
        }
        if frame_type as i32 != KEY_FRAME as i32 {
            let frame_type_allow_tpl =
                update_type as i32 == ARF_UPDATE as i32 || update_type as i32 == GF_UPDATE as i32;
            allow_tpl = allow_tpl && (frame_type_allow_tpl || use_ducky_rcl);
        }
        allow_tpl
    }

    #[inline]
    pub(super) fn clamp_no_stats_pyr_heights(gf_cfg: &mut GFConfig) {
        gf_cfg.gf_max_pyr_height = gf_cfg.gf_max_pyr_height.min(1);
        gf_cfg.gf_min_pyr_height = gf_cfg.gf_min_pyr_height.min(gf_cfg.gf_max_pyr_height);
    }

    #[inline]
    pub(super) fn compute_show_existing_frame(
        update_type: FRAME_UPDATE_TYPE,
        refbuf_state: REFBUF_STATE,
        show_existing_alt_ref: i32,
        allow_show_existing: i32,
    ) -> i32 {
        let base = if update_type as i32 == OVERLAY_UPDATE as i32
            && refbuf_state as i32 == REFBUF_RESET as i32
        {
            1
        } else {
            i32::from(
                (show_existing_alt_ref != 0 && update_type as i32 == OVERLAY_UPDATE as i32)
                    || update_type as i32 == INTNL_OVERLAY_UPDATE as i32,
            )
        };
        base & allow_show_existing
    }

    pub(super) fn check_overlay_source_dropped(
        gf_frame_index: usize,
        update_types: &[FRAME_UPDATE_TYPE],
        display_idxs: &[i32],
        is_frame_dropped: &[bool],
    ) -> bool {
        let cur_update = update_types[gf_frame_index];
        let cur_disp_idx = display_idxs[gf_frame_index];
        for idx in 0..gf_frame_index {
            if cur_disp_idx == display_idxs[idx] {
                c_assert!(
                    cur_update as i32 != OVERLAY_UPDATE as i32
                        || update_types[idx] as i32 == ARF_UPDATE as i32,
                    c"IMPLIES( gf_group->update_type[cpi->gf_frame_index] == OVERLAY_UPDATE, gf_group->update_type[idx] == ARF_UPDATE)",
                    c"upstream/aom/av1/encoder/encode_strategy.c",
                    1418,
                    c"av1_encode_strategy"
                );
                c_assert!(
                    cur_update as i32 != INTNL_OVERLAY_UPDATE as i32
                        || update_types[idx] as i32 == INTNL_ARF_UPDATE as i32,
                    c"IMPLIES(gf_group->update_type[cpi->gf_frame_index] == INTNL_OVERLAY_UPDATE, gf_group->update_type[idx] == INTNL_ARF_UPDATE)",
                    c"upstream/aom/av1/encoder/encode_strategy.c",
                    1421,
                    c"av1_encode_strategy"
                );
                return is_frame_dropped[idx];
            }
        }
        false
    }

    #[inline]
    pub(super) fn resolve_non_rt_frame_type(
        cur_frame_type: FRAME_TYPE,
        frame_number: u32,
        key_freq_max: i32,
        frame_flags: u32,
        frame_update_type: FRAME_UPDATE_TYPE,
        is_stat_gen: bool,
    ) -> FRAME_TYPE {
        let kf_requested =
            frame_number == 0 || key_freq_max == 0 || (frame_flags & FRAMEFLAGS_KEY as u32) != 0;
        if kf_requested
            && frame_update_type as i32 != OVERLAY_UPDATE as i32
            && frame_update_type as i32 != INTNL_OVERLAY_UPDATE as i32
        {
            KEY_FRAME as i32 as FRAME_TYPE
        } else if is_stat_gen {
            INTER_FRAME as i32 as FRAME_TYPE
        } else {
            cur_frame_type
        }
    }

    #[inline]
    pub(super) fn force_refresh_all_flag(
        frame_type: FRAME_TYPE,
        show_frame: i32,
        show_existing_frame: i32,
    ) -> i32 {
        i32::from(
            ((frame_type as i32 == KEY_FRAME as i32 && show_frame != 0)
                || frame_type as i32 == S_FRAME as i32)
                && show_existing_frame == 0,
        )
    }

    #[inline]
    pub(super) fn find_existing_fb_idx_to_show(
        slot_display_orders: &[Option<i32>; 8],
        cur_frame_disp: i32,
    ) -> i32 {
        let mut found = INVALID_IDX;
        for (frame, order) in slot_display_orders.iter().enumerate() {
            if *order == Some(cur_frame_disp) {
                found = frame as i32;
            }
        }
        found
    }

    #[inline]
    pub(super) fn zero_frame_input() -> EncodeFrameInput {
        EncodeFrameInput {
            source: ::core::ptr::null_mut(),
            last_source: ::core::ptr::null_mut(),
            ts_duration: 0,
        }
    }

    #[inline]
    pub(super) fn zero_frame_params() -> EncodeFrameParams {
        EncodeFrameParams {
            error_resilient_mode: 0,
            frame_type: 0,
            primary_ref_frame: 0,
            order_offset: 0,
            show_frame: 0,
            refresh_frame_flags: 0,
            show_existing_frame: 0,
            existing_fb_idx_to_show: 0,
            ref_frame_flags: 0,
            remapped_ref_idx: [0; 8],
            refresh_frame: RefreshFrameInfo {
                golden_frame: false,
                bwd_ref_frame: false,
                alt_ref_frame: false,
            },
            speed: 0,
        }
    }

    #[inline]
    pub(super) fn read_ext_refresh_flags(flags: &ExtRefreshFrameFlagsInfo) -> ExtRefreshFlags {
        ExtRefreshFlags {
            update_pending: flags.update_pending,
            last_frame: flags.last_frame,
            golden_frame: flags.golden_frame,
            bwd_ref_frame: flags.bwd_ref_frame,
            alt2_ref_frame: flags.alt2_ref_frame,
            alt_ref_frame: flags.alt_ref_frame,
        }
    }

    #[derive(Copy, Clone)]
    pub(super) struct PpiSnap {
        pub gf_size: i32,
        pub gf_update_type: FRAME_UPDATE_TYPE,
        pub gf_refbuf_state: REFBUF_STATE,
        pub gf_layer_depth: i32,
        pub gf_primary_ref_idx: i32,
        pub gf_frame_parallel_level: i32,
        pub gf_arf_src_offset: u8,
        pub gf_src_offset: i32,
        pub gf_frame_type: FRAME_TYPE,
        pub gf_is_frame_non_ref: bool,
        pub gf_update_ref_idx: i32,
        pub gf_skip_frame_refresh: [i32; 8],
        pub gf_use_ext_ref_frame_map: i32,
        pub gf_ref_frame_list: [i8; 8],
        pub gf_skip_frame_as_ref: i32,
        pub prev_fp_level: i32,
        pub prev_update_type: FRAME_UPDATE_TYPE,
        pub seq_bit_depth: aom_bit_depth_t,
        pub seq_ss_x: i32,
        pub seq_ss_y: i32,
        pub seq_hbd: i32,
        pub seq_fg_present: u8,
        pub rtc_ref: RtcRefSummary,
        pub use_svc: i32,
        pub b_calculate_psnr: i32,
        pub show_existing_alt_ref: i32,
        pub first_pass_done: i32,
        pub tpl_pool0_null: bool,
        pub fb_of_context_type: [i32; 8],
    }

    #[inline]
    pub(super) fn configure_buffer_updates_apply(
        cpi: &mut AV1_COMP,
        type_0: FRAME_UPDATE_TYPE,
        refbuf_state: REFBUF_STATE,
        force_refresh_all: bool,
        is_stat_gen: bool,
    ) -> (RefreshFrameInfo, Option<FRAME_UPDATE_TYPE>) {
        let ext_flags = read_ext_refresh_flags(&cpi.ext_flags.refresh_frame);
        let outcome = configure_buffer_updates(
            type_0,
            refbuf_state,
            force_refresh_all,
            ext_flags,
            is_stat_gen,
        );
        cpi.rc.is_src_frame_alt_ref = outcome.is_src_frame_alt_ref;
        (outcome.refresh_frame, outcome.gf_update_override)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn get_refresh_frame_flags_from(
        cpi: &AV1_COMP,
        refbuf_state: REFBUF_STATE,
        rtc_ref: &RtcRefSummary,
        update_ref_idx: i32,
        skip_frame_refresh: &[i32; 8],
        frame_params: &EncodeFrameParams,
        frame_update_type: FRAME_UPDATE_TYPE,
        cur_disp_order: i32,
        pairs: &[RefFrameMapPair; 8],
        use_rtc_one_layer: bool,
        enable_refresh_skip: bool,
    ) -> i32 {
        let ext_flags = read_ext_refresh_flags(&cpi.ext_flags.refresh_frame);
        let use_ducky_rcl = cpi.use_ducky_encode != 0
            && cpi.ducky_encode_info.frame_info.gop_mode as i32 == DUCKY_ENCODE_GOP_MODE_RCL as i32;
        get_refresh_frame_flags(
            refbuf_state,
            frame_params.frame_type,
            frame_params.show_existing_frame != 0,
            rtc_ref,
            ext_flags,
            use_ducky_rcl,
            update_ref_idx,
            use_rtc_one_layer,
            &cpi.common.remapped_ref_idx,
            frame_update_type,
            pairs,
            skip_frame_refresh,
            enable_refresh_skip,
            cur_disp_order,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn get_refresh_frame_flags_from_raw(
        cpi: &AV1_COMP,
        refbuf_state: REFBUF_STATE,
        rt: &RTC_REF,
        update_ref_idx: i32,
        skip_frame_refresh: &[i32; 8],
        frame_params: &EncodeFrameParams,
        frame_update_type: FRAME_UPDATE_TYPE,
        cur_disp_order: i32,
        pairs: &[RefFrameMapPair; 8],
        use_rtc_one_layer: bool,
        enable_refresh_skip: bool,
    ) -> i32 {
        let rtc_ref = RtcRefSummary {
            set_ref_frame_config: rt.set_ref_frame_config != 0,
            non_reference_frame: rt.non_reference_frame,
            ref_idx: rt.ref_idx,
            refresh: rt.refresh,
        };
        get_refresh_frame_flags_from(
            cpi,
            refbuf_state,
            &rtc_ref,
            update_ref_idx,
            skip_frame_refresh,
            frame_params,
            frame_update_type,
            cur_disp_order,
            pairs,
            use_rtc_one_layer,
            enable_refresh_skip,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn get_ref_frames_from(
        pairs: &[RefFrameMapPair; 8],
        cur_frame_disp: i32,
        cpi: &AV1_COMP,
        gf_index: i32,
        gf_fp_level: i32,
        prev_fp_level: i32,
        prev_update_type: FRAME_UPDATE_TYPE,
        gf_skip_as_ref: i32,
        gf_use_ext_map: i32,
        gf_ref_list: [i8; 8],
        gf_update_type: FRAME_UPDATE_TYPE,
        is_parallel_encode: bool,
        is_one_pass_rt: bool,
    ) -> [i32; 8] {
        let parallel_intnl_arf_skip = if !is_one_pass_rt
            && gf_index > 0
            && gf_fp_level == 2
            && prev_fp_level == 1
            && prev_update_type as i32 == INTNL_ARF_UPDATE as i32
        {
            Some(gf_skip_as_ref)
        } else {
            None
        };
        let input = RefFramesInput {
            use_ext_ref_frame_map: gf_use_ext_map != 0,
            use_ducky_rcl: cpi.use_ducky_encode != 0
                && cpi.ducky_encode_info.frame_info.gop_mode as i32
                    == DUCKY_ENCODE_GOP_MODE_RCL as i32,
            ref_frame_list: gf_ref_list,
            is_one_pass_rt,
            parallel_intnl_arf_skip,
            is_parallel_encode,
            ref_idx_to_skip: cpi.ref_idx_to_skip,
            cur_update_type: gf_update_type,
        };
        get_ref_frames(pairs, cur_frame_disp, &input)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_ppi_snap(
        gf_size: i32,
        gf_update_type: FRAME_UPDATE_TYPE,
        gf_refbuf_state: REFBUF_STATE,
        gf_layer_depth: i32,
        gf_primary_ref_idx: i32,
        gf_frame_parallel_level: i32,
        gf_arf_src_offset: u8,
        gf_src_offset: i32,
        gf_frame_type: FRAME_TYPE,
        gf_is_frame_non_ref: bool,
        gf_update_ref_idx: i32,
        gf_skip_frame_refresh: [i32; 8],
        gf_use_ext_ref_frame_map: i32,
        gf_ref_frame_list: [i8; 8],
        gf_skip_frame_as_ref: i32,
        prev_fp_level: i32,
        prev_update_type: FRAME_UPDATE_TYPE,
        sq: &SequenceHeader,
        rt: &RTC_REF,
        use_svc: i32,
        b_calculate_psnr: i32,
        show_existing_alt_ref: i32,
        first_pass_done: i32,
        tpl_pool0_null: bool,
        fb_of_context_type: [i32; 8],
    ) -> PpiSnap {
        PpiSnap {
            gf_size,
            gf_update_type,
            gf_refbuf_state,
            gf_layer_depth,
            gf_primary_ref_idx,
            gf_frame_parallel_level,
            gf_arf_src_offset,
            gf_src_offset,
            gf_frame_type,
            gf_is_frame_non_ref,
            gf_update_ref_idx,
            gf_skip_frame_refresh,
            gf_use_ext_ref_frame_map,
            gf_ref_frame_list,
            gf_skip_frame_as_ref,
            prev_fp_level,
            prev_update_type,
            seq_bit_depth: sq.bit_depth,
            seq_ss_x: sq.subsampling_x,
            seq_ss_y: sq.subsampling_y,
            seq_hbd: sq.use_highbitdepth as i32,
            seq_fg_present: sq.film_grain_params_present,
            rtc_ref: RtcRefSummary {
                set_ref_frame_config: rt.set_ref_frame_config != 0,
                non_reference_frame: rt.non_reference_frame,
                ref_idx: rt.ref_idx,
                refresh: rt.refresh,
            },
            use_svc,
            b_calculate_psnr,
            show_existing_alt_ref,
            first_pass_done,
            tpl_pool0_null,
            fb_of_context_type,
        }
    }

    #[derive(Copy, Clone, Debug)]
    pub(super) struct SourceMeta {
        pub ts_start: i64,
        pub ts_end: i64,
        pub flags: aom_enc_frame_flags_t,
        pub has_last_source: bool,
    }

    #[inline]
    pub(super) fn is_lossless_rc(rc: &RateControlCfg) -> bool {
        rc.best_allowed_q == 0 && rc.worst_allowed_q == 0
    }

    #[inline]
    pub(super) fn is_one_pass_rt_lag(oxcf: &AV1EncoderConfig) -> bool {
        oxcf.pass as u32 == AOM_RC_ONE_PASS as u32
            && oxcf.gf_cfg.lag_in_frames > 0
            && oxcf.mode as i32 == REALTIME as i32
    }

    #[inline]
    fn is_show_existing_enc(cm: &AV1_COMMON) -> bool {
        cm.show_existing_frame != 0
            && (!cm.features.error_resilient_mode
                || cm.current_frame.frame_type as i32 == KEY_FRAME as i32)
    }

    #[inline]
    fn is_psnr_enabled(cpi: &AV1_COMP, b_calculate_psnr: i32, is_stat_gen: bool) -> bool {
        b_calculate_psnr != 0 && !is_stat_gen && cpi.common.show_frame != 0 && !cpi.is_dropped_frame
    }

    pub(super) enum RunOp {
        SetFirstPassDone,
        SyncSecondPassPpiToCpi,
        SetShowExistingAltRef(i32),
        ClearGfSrcOffset,
        SetGfBitAllocation(i32),
        SetGfUpdateType(FRAME_UPDATE_TYPE),
        PeekLastSource(i32),
        ApplyEncodingFlags(aom_enc_frame_flags_t),
        SetCurFrameFgPresent(u8),
        SetRtcRefOneLayer(i32),
        InternalMemError(&'static ::core::ffi::CStr),
    }

    pub(super) enum QueryOp {
        PpiSnap,
        OverlaySourceDropped,
        LookaheadDepth,
        LookaheadPopSz,
        LookaheadPeekFlags(i32),
        LookaheadReadCtx,
        HasNoStatsStage,
        IsOnePassRtParams,
        IsStatGenerationStage,
        IsForcedKeyframePending(i32),
        PeekSource(i32),
        FilmGrainLookup(i64, i64),
        TicksToTimebase(i64),
        InitRefMapPair,
        UseRtcRefStructureOneLayer,
        CollectRefFramesAndFlags(i32),
        SvcPrimaryRefFrame,
        SlotDisplayOrders,
        IsTemporalFilterOn,
        GopIsSecondArf,
        TfGetFilteredBuf,
    }

    pub(super) enum QueryOut {
        PpiSnap(PpiSnap),
        Int(i32),
        I64(i64),
        Bool(bool),
        OptFlags(Option<aom_enc_frame_flags_t>),
        OptSzPair(Option<(i32, i32)>),
        OptSource(Option<SourceMeta>),
        RefPairs([RefFrameMapPair; 8]),
        RefFlags { has_refs: bool, flags: i32 },
        SlotOrders([Option<i32>; 8]),
    }

    #[inline]
    pub(super) fn ppi_snap(
        env: &mut super::env::StrategyEnv<'_>,
        fp: &mut EncodeFrameParams,
    ) -> PpiSnap {
        match env.query(QueryOp::PpiSnap, fp) {
            QueryOut::PpiSnap(s) => s,
            _ => unreachable!(),
        }
    }

    #[inline]
    pub(super) fn q_int(
        env: &mut super::env::StrategyEnv<'_>,
        op: QueryOp,
        fp: &mut EncodeFrameParams,
    ) -> i32 {
        match env.query(op, fp) {
            QueryOut::Int(v) => v,
            _ => unreachable!(),
        }
    }

    #[inline]
    pub(super) fn q_bool(
        env: &mut super::env::StrategyEnv<'_>,
        op: QueryOp,
        fp: &mut EncodeFrameParams,
    ) -> bool {
        match env.query(op, fp) {
            QueryOut::Bool(v) => v,
            _ => unreachable!(),
        }
    }

    fn choose_primary_ref_frame(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
    ) -> i32 {
        let p = ppi_snap(env, frame_params);
        let decision = {
            let cpi = env.state();
            let current_ref_type = current_frame_ref_type(p.gf_layer_depth);
            let wanted_fb_by_context = p.fb_of_context_type[current_ref_type as usize];
            decide_primary_ref_frame(
                frame_params.frame_type,
                frame_params.error_resilient_mode != 0,
                cpi.ext_flags.use_primary_ref_none,
                cpi.use_ducky_encode != 0,
                p.gf_primary_ref_idx,
                cpi.common.tiles.large_scale != 0,
                p.use_svc != 0 || p.rtc_ref.set_ref_frame_config,
                wanted_fb_by_context,
                &cpi.common.remapped_ref_idx,
            )
        };
        match decision {
            PrimaryRefDecision::Fixed(idx) => idx,
            PrimaryRefDecision::UseSvc => q_int(env, QueryOp::SvcPrimaryRefFrame, frame_params),
        }
    }

    pub(super) fn adjust_frame_rate(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        ts_start: i64,
        ts_end: i64,
    ) -> Option<f64> {
        let is_one_pass_rt = q_bool(env, QueryOp::IsOnePassRtParams, frame_params);
        let p = ppi_snap(env, frame_params);
        {
            let cpi = env.state_mut();
            let is_rt_or_svc_spatial = is_one_pass_rt
                || (p.use_svc != 0
                    && p.rtc_ref.set_ref_frame_config
                    && cpi.svc.number_spatial_layers > 1);
            let mut time_stamps = cpi.time_stamps;
            let update = compute_adjusted_framerate(
                &mut time_stamps,
                ts_start,
                ts_end,
                cpi.framerate,
                is_rt_or_svc_spatial,
                p.gf_frame_parallel_level,
            );
            cpi.time_stamps = time_stamps;
            if let Some(update) = update {
                cpi.new_framerate = update.new_framerate;
                Some(update.apply_framerate)
            } else {
                None
            }
        }
    }

    fn allow_show_existing_env(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        frame_flags: u32,
    ) -> i32 {
        let frame_number = env.state().common.current_frame.frame_number;
        if frame_number == 0 {
            return 0;
        }
        let lookahead_flags = match env.query(QueryOp::LookaheadPeekFlags(0), frame_params) {
            QueryOut::OptFlags(v) => v,
            _ => unreachable!(),
        };
        let cpi = env.state();
        allow_show_existing(
            frame_number,
            lookahead_flags,
            cpi.oxcf.tool_cfg.error_resilient_mode,
            cpi.oxcf.kf_cfg.enable_sframe,
            cpi.rc.frames_to_key,
            frame_flags,
        )
    }

    fn choose_frame_source(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        flush: &mut i32,
        pop_lookahead: &mut i32,
    ) -> Option<SourceMeta> {
        let p = ppi_snap(env, frame_params);
        let (
            arf_src_offset,
            rc_mode_is_q,
            enable_kf_filtering,
            update_type,
            gf_src_offset,
            frame_number,
        ) = {
            let cpi = env.state();
            (
                i32::from(p.gf_arf_src_offset),
                cpi.oxcf.rc_cfg.mode as u32 == AOM_Q as u32,
                cpi.oxcf.kf_cfg.enable_keyframe_filtering,
                p.gf_update_type,
                p.gf_src_offset,
                cpi.common.current_frame.frame_number,
            )
        };
        let is_stat_gen = q_bool(env, QueryOp::IsStatGenerationStage, frame_params);
        let forced_kf_pending = if arf_src_offset != 0 {
            q_int(
                env,
                QueryOp::IsForcedKeyframePending(arf_src_offset),
                frame_params,
            ) != -1
        } else {
            false
        };
        let lookahead_sz_and_pop = match env.query(QueryOp::LookaheadReadCtx, frame_params) {
            QueryOut::OptSzPair(v) => v,
            _ => unreachable!(),
        };
        let plan = plan_frame_source(
            arf_src_offset,
            forced_kf_pending,
            rc_mode_is_q,
            is_stat_gen,
            *flush,
            enable_kf_filtering,
            update_type,
            lookahead_sz_and_pop,
            gf_src_offset,
        );
        *flush = plan.flush;
        *pop_lookahead = plan.pop_lookahead;
        frame_params.show_frame = plan.show_frame;
        env.clear_last_source();
        if plan.show_frame != 0 {
            if frame_number > 0 {
                env.run(RunOp::PeekLastSource(plan.src_index - 1), frame_params);
            }
            match env.query(QueryOp::PeekSource(plan.src_index), frame_params) {
                QueryOut::OptSource(v) => v,
                _ => unreachable!(),
            }
        } else {
            let source = match env.query(QueryOp::PeekSource(plan.src_index), frame_params) {
                QueryOut::OptSource(v) => v,
                _ => unreachable!(),
            };
            if source.is_some() {
                env.state_mut().common.showable_frame = 1;
            }
            source
        }
    }

    /// Whether this frame is temporally filtered, before the noise level is known.
    pub(super) fn wants_filtering(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        update_type: FRAME_UPDATE_TYPE,
        is_second_arf: bool,
    ) -> bool {
        let is_stat_gen = q_bool(env, QueryOp::IsStatGenerationStage, frame_params);
        let temporal_filter_on = q_bool(env, QueryOp::IsTemporalFilterOn, frame_params);
        if !initial_apply_filtering(temporal_filter_on, is_stat_gen, update_type, is_second_arf) {
            return false;
        }
        let cpi = env.state();
        if frame_params.frame_type as i32 == KEY_FRAME as i32 {
            cpi.oxcf.kf_cfg.enable_keyframe_filtering != 0
                && frame_params.show_existing_frame == 0
                && !is_lossless_rc(&cpi.oxcf.rc_cfg)
        } else {
            !is_second_arf || cpi.sf.hl_sf.second_alt_ref_filtering != 0
        }
    }

    /// Whether the TPL statistics are needed for the GF group that starts with this frame.
    pub(super) fn wants_tpl(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        update_type: FRAME_UPDATE_TYPE,
    ) -> (bool, i32) {
        let p_now = ppi_snap(env, frame_params);
        {
            let cpi = env.state();
            let use_ducky_rcl = cpi.use_ducky_encode != 0
                && cpi.ducky_encode_info.frame_info.gop_mode as i32
                    == DUCKY_ENCODE_GOP_MODE_RCL as i32;
            (
                should_allow_tpl(
                    cpi.oxcf.gf_cfg.lag_in_frames,
                    cpi.oxcf.algo_cfg.enable_tpl_model,
                    p_now.gf_size,
                    frame_params.frame_type,
                    update_type,
                    use_ducky_rcl,
                ),
                cpi.skip_tpl_setup_stats,
            )
        }
    }

    /// Scaler arguments when the PSNR of a filtered frame is measured on the saved source.
    pub(super) fn psnr_scaling(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        filtered: bool,
    ) -> Option<(InterpFilter, i32, bool)> {
        if !filtered {
            return None;
        }
        let p = ppi_snap(env, frame_params);
        let is_stat_gen = q_bool(env, QueryOp::IsStatGenerationStage, frame_params);
        let cpi = env.state();
        is_psnr_enabled(cpi, p.b_calculate_psnr, is_stat_gen).then_some((
            cpi.common.features.interp_filter,
            cpi.oxcf.border_in_pixels,
            cpi.alloc_pyramid,
        ))
    }

    /// First-pass statistics are finished once after the last source.
    pub(super) fn first_pass_ends(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        flush: i32,
    ) -> bool {
        let p = ppi_snap(env, frame_params);
        flush != 0
            && env.state().oxcf.pass as u32 == AOM_RC_FIRST_PASS as u32
            && p.first_pass_done == 0
    }

    /// Resets the per-frame state. Returns whether the TPL buffers have to be set up.
    pub(super) fn reset_frame_state(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
    ) -> bool {
        let p0 = ppi_snap(env, frame_params);
        let cpi = env.state_mut();
        cpi.cb_delta_rdmult_enabled = 0;
        cpi.skip_tpl_setup_stats = 0;
        cpi.oxcf.pass as u32 != AOM_RC_FIRST_PASS as u32 && p0.tpl_pool0_null
    }

    /// Decides whether an existing frame is shown and picks the source of this frame.
    pub(super) fn select_source(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        frame_flags: u32,
        is_stat_gen: bool,
        flush: &mut i32,
        pop_lookahead: &mut i32,
    ) -> Option<SourceMeta> {
        if !is_stat_gen {
            let allow_se = allow_show_existing_env(env, frame_params, frame_flags);
            let p = ppi_snap(env, frame_params);
            let update_type = p.gf_update_type;
            frame_params.show_existing_frame = compute_show_existing_frame(
                update_type,
                p.gf_refbuf_state,
                p.show_existing_alt_ref,
                allow_se,
            );

            if env.state().oxcf.rc_cfg.drop_frames_water_mark != 0
                && (update_type as i32 == OVERLAY_UPDATE as i32
                    || update_type as i32 == INTNL_OVERLAY_UPDATE as i32)
                && q_bool(env, QueryOp::OverlaySourceDropped, frame_params)
            {
                frame_params.show_existing_frame = 0;
                let cpi = env.state_mut();
                c_assert!(
                    !cpi.is_dropped_frame,
                    c"!cpi->is_dropped_frame",
                    c"upstream/aom/av1/encoder/encode_strategy.c",
                    1426,
                    c"av1_encode_strategy"
                );
                cpi.is_dropped_frame = true;
            }
            if update_type as i32 == OVERLAY_UPDATE as i32 {
                env.run(RunOp::SetShowExistingAltRef(0), frame_params);
            }
        } else {
            frame_params.show_existing_frame = 0;
        }

        if frame_params.show_existing_frame != 0 {
            *pop_lookahead = 1;
            frame_params.show_frame = 1;
            env.clear_last_source();
            match env.query(QueryOp::PeekSource(0), frame_params) {
                QueryOut::OptSource(v) => v,
                _ => unreachable!(),
            }
        } else {
            choose_frame_source(env, frame_params, flush, pop_lookahead)
        }
    }

    /// Writes the film grain flag and the presentation time of a new frame. Returns `false`
    /// when the time does not fit.
    pub(super) fn set_grain_and_time(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        time_stamp: i64,
        time_end: i64,
        seq_fg_present: u8,
    ) -> bool {
        if frame_params.show_existing_frame == 0 {
            let has_fg_table = !env.state().film_grain_table.is_null();
            let fg_present = if has_fg_table {
                q_int(
                    env,
                    QueryOp::FilmGrainLookup(time_stamp, time_end),
                    frame_params,
                ) as u8
            } else {
                seq_fg_present
            };
            env.run(RunOp::SetCurFrameFgPresent(fg_present), frame_params);
            let pts64 = match env.query(QueryOp::TicksToTimebase(time_stamp), frame_params) {
                QueryOut::I64(v) => v,
                _ => unreachable!(),
            };
            if pts64 < 0 || pts64 > u32::MAX as i64 {
                return false;
            }
            env.state_mut().common.frame_presentation_time = pts64 as u32;
        }
        true
    }

    /// Settles the frame type. Returns the PPI state of this frame.
    pub(super) fn settle_frame_type(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        frame_flags: u32,
        use_one_pass_rt_params: bool,
        is_stat_gen: bool,
        no_stats: bool,
    ) -> PpiSnap {
        let p_mid = ppi_snap(env, frame_params);
        let frame_update_type = p_mid.gf_update_type;
        if frame_params.show_existing_frame != 0
            && frame_params.frame_type as i32 != KEY_FRAME as i32
        {
            frame_params.frame_type = INTER_FRAME as i32 as FRAME_TYPE;
        }
        frame_params.speed = env.state().oxcf.speed;

        if !use_one_pass_rt_params && (is_stat_gen || no_stats) {
            let cpi = env.state();
            frame_params.frame_type = resolve_non_rt_frame_type(
                frame_params.frame_type,
                cpi.common.current_frame.frame_number,
                cpi.oxcf.kf_cfg.key_freq_max,
                frame_flags,
                frame_update_type,
                is_stat_gen,
            );
        }
        p_mid
    }

    /// Chooses references and refresh flags. Returns whether the screen content options have to
    /// be set, or `None` when an inter frame has no reference.
    pub(super) fn choose_references(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        p_mid: &PpiSnap,
        is_stat_gen: bool,
    ) -> Option<bool> {
        let frame_update_type = p_mid.gf_update_type;
        if !is_stat_gen {
            let cpi = env.state_mut();
            apply_ext_overrides(&mut cpi.common.features, frame_params, &mut cpi.ext_flags);
        }

        let force_refresh_all = force_refresh_all_flag(
            frame_params.frame_type,
            frame_params.show_frame,
            frame_params.show_existing_frame,
        );
        let (rf_info, gf_upd_override) = configure_buffer_updates_apply(
            env.state_mut(),
            frame_update_type,
            p_mid.gf_refbuf_state,
            force_refresh_all != 0,
            is_stat_gen,
        );
        frame_params.refresh_frame = rf_info;
        if let Some(ut) = gf_upd_override {
            env.run(RunOp::SetGfUpdateType(ut), frame_params);
        }

        if !is_stat_gen {
            let ref_frame_map_pairs = match env.query(QueryOp::InitRefMapPair, frame_params) {
                QueryOut::RefPairs(p) => p,
                _ => unreachable!(),
            };
            let is_one_pass_rt = q_bool(env, QueryOp::IsOnePassRtParams, frame_params);
            let use_rtc_one_layer = q_bool(env, QueryOp::UseRtcRefStructureOneLayer, frame_params);
            let p_ref = ppi_snap(env, frame_params);
            let (order_offset, cur_frame_disp, ext_ref_frame_flags, is_frame_non_ref) = {
                let cpi = env.state_mut();
                let gf_idx = cpi.gf_frame_index as i32;
                let order_offset = i32::from(p_ref.gf_arf_src_offset);
                let cur_frame_disp = cpi
                    .common
                    .current_frame
                    .frame_number
                    .wrapping_add(order_offset as u32) as i32;
                if p_ref.gf_frame_parallel_level == 0 {
                    if !cpi.ext_flags.refresh_frame.update_pending {
                        cpi.common.remapped_ref_idx = get_ref_frames_from(
                            &ref_frame_map_pairs,
                            cur_frame_disp,
                            cpi,
                            gf_idx,
                            p_ref.gf_frame_parallel_level,
                            p_ref.prev_fp_level,
                            p_ref.prev_update_type,
                            p_ref.gf_skip_frame_as_ref,
                            p_ref.gf_use_ext_ref_frame_map,
                            p_ref.gf_ref_frame_list,
                            p_ref.gf_update_type,
                            true,
                            is_one_pass_rt,
                        );
                    } else if p_ref.rtc_ref.set_ref_frame_config || use_rtc_one_layer {
                        for i in 0..INTER_REFS_PER_FRAME as usize {
                            cpi.common.remapped_ref_idx[i] = p_ref.rtc_ref.ref_idx[i];
                        }
                    }
                }
                (
                    order_offset,
                    cur_frame_disp,
                    cpi.ext_flags.ref_frame_flags,
                    p_ref.gf_is_frame_non_ref,
                )
            };

            let (has_ref_frames, ref_flags) = match env.query(
                QueryOp::CollectRefFramesAndFlags(ext_ref_frame_flags),
                frame_params,
            ) {
                QueryOut::RefFlags { has_refs, flags } => (has_refs, flags),
                _ => unreachable!(),
            };
            if !has_ref_frames
                && (frame_params.frame_type as i32 == INTER_FRAME as i32
                    || frame_params.frame_type as i32 == S_FRAME as i32)
            {
                return None;
            }
            frame_params.ref_frame_flags = ref_flags;

            frame_params.primary_ref_frame = if is_frame_non_ref {
                PRIMARY_REF_NONE
            } else {
                choose_primary_ref_frame(env, frame_params)
            };
            frame_params.order_offset = order_offset;

            {
                let cpi = env.state();
                if !cpi.refresh_idx_available {
                    frame_params.refresh_frame_flags = get_refresh_frame_flags_from(
                        cpi,
                        p_ref.gf_refbuf_state,
                        &p_ref.rtc_ref,
                        p_ref.gf_update_ref_idx,
                        &p_ref.gf_skip_frame_refresh,
                        &frame_params,
                        frame_update_type,
                        cur_frame_disp,
                        &ref_frame_map_pairs,
                        use_rtc_one_layer,
                        !is_one_pass_rt,
                    );
                } else {
                    c_assert!(
                        cpi.ref_refresh_index != -1,
                        c"cpi->ref_refresh_index != INVALID_IDX",
                        c"upstream/aom/av1/encoder/encode_strategy.c",
                        1680,
                        c"av1_encode_strategy"
                    );
                    frame_params.refresh_frame_flags = 1 << cpi.ref_refresh_index;
                }
                if is_frame_non_ref {
                    frame_params.refresh_frame_flags = 0;
                }
            }

            frame_params.existing_fb_idx_to_show = if frame_params.show_existing_frame != 0 {
                let slot_orders = match env.query(QueryOp::SlotDisplayOrders, frame_params) {
                    QueryOut::SlotOrders(o) => o,
                    _ => unreachable!(),
                };
                find_existing_fb_idx_to_show(&slot_orders, cur_frame_disp)
            } else {
                INVALID_IDX
            };
        }

        let cpi = env.state_mut();
        frame_params.remapped_ref_idx = cpi.common.remapped_ref_idx;
        cpi.td.mb.delta_qindex = 0;
        cpi.td.mb.rdmult_delta_qindex = 0;
        if frame_params.show_existing_frame == 0 {
            cpi.common.quant_params.using_qmatrix = cpi.oxcf.q_cfg.using_qm;
        }
        let is_intra_frame = frame_params.frame_type as i32 == KEY_FRAME as i32
            || frame_params.frame_type as i32 == INTRA_ONLY_FRAME as i32;
        Some(
            !is_stat_gen
                && (cpi.oxcf.pass as u32 == AOM_RC_ONE_PASS as u32
                    || cpi.oxcf.pass as u32 >= AOM_RC_SECOND_PASS as u32)
                && is_intra_frame,
        )
    }

    /// Updates the frame flags after encoding. Returns whether the source is kept for the next
    /// temporal layer.
    pub(super) fn finish_frame(
        env: &mut super::env::StrategyEnv<'_>,
        frame_params: &mut EncodeFrameParams,
        size: &mut usize,
        frame_flags: &mut u32,
    ) -> bool {
        let is_stat_gen_end = q_bool(env, QueryOp::IsStatGenerationStage, frame_params);
        let p_end = ppi_snap(env, frame_params);
        {
            let cpi = env.state_mut();
            if is_psnr_enabled(cpi, p_end.b_calculate_psnr, is_stat_gen_end)
                && cpi.sf.rt_sf.use_rtc_tf != 0
            {
                c_assert!(
                    cpi.orig_source.buffer_alloc_sz > 0,
                    c"cpi->orig_source.buffer_alloc_sz > 0",
                    c"upstream/aom/av1/encoder/encode_strategy.c",
                    1748,
                    c"av1_encode_strategy"
                );
                cpi.source = &raw mut cpi.orig_source;
            }
            if !is_stat_gen_end {
                let updated = update_frame_flags(
                    *frame_flags,
                    is_show_existing_enc(&cpi.common),
                    cpi.refresh_frame,
                    cpi.common.current_frame.frame_type,
                );
                *frame_flags = additional_frame_flags(
                    updated,
                    is_intra_only_frame(&cpi.common),
                    is_sframe(&cpi.common),
                    cpi.common.features.error_resilient_mode,
                );
            }
        }

        *size = env.frame_size();
        if *size > 0 {
            let cpi = env.state_mut();
            cpi.droppable = is_frame_droppable(
                p_end.rtc_ref.set_ref_frame_config,
                p_end.rtc_ref.non_reference_frame,
                read_ext_refresh_flags(&cpi.ext_flags.refresh_frame),
            );
            (p_end.use_svc != 0 || cpi.oxcf.rc_cfg.drop_frames_water_mark > 0)
                && cpi.svc.spatial_layer_id == cpi.svc.number_spatial_layers - 1
                && cpi.svc.temporal_layer_id == 0
        } else {
            false
        }
    }

    pub(super) fn find_forced_kf(
        up_to_index: i32,
        mut peek_flags: impl FnMut(i32) -> Option<aom_enc_frame_flags_t>,
    ) -> i32 {
        for i in 0..=up_to_index {
            match peek_flags(i) {
                None => return -1,
                Some(f) if f == AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t => return i,
                Some(_) => {}
            }
        }
        -1
    }
}

mod env {
    use super::*;

    struct Scratch {
        source: *mut lookahead_entry,
        last_source: *mut lookahead_entry,
        saved_source_buf: *mut YV12_BUFFER_CONFIG,
        tf_buf: *mut YV12_BUFFER_CONFIG,
        frame_diff: FRAME_DIFF,
        frame_input: EncodeFrameInput,
        frame_size: usize,
    }

    impl Scratch {
        #[inline]
        fn zero() -> Self {
            Self {
                source: ptr::null_mut(),
                last_source: ptr::null_mut(),
                saved_source_buf: ptr::null_mut(),
                tf_buf: ptr::null_mut(),
                frame_diff: FRAME_DIFF { sum: 0, sse: 0 },
                frame_input: core::zero_frame_input(),
                frame_size: 0,
            }
        }
    }

    #[derive(Copy, Clone)]
    pub(super) struct SPtrs {
        cpi: *mut AV1_COMP,
        dest: *mut u8,
        dest_size: usize,
        tr: *const aom_rational64_t,
    }

    pub(super) fn sp_cpi(cpi: *mut AV1_COMP) -> SPtrs {
        SPtrs {
            cpi,
            dest: ptr::null_mut(),
            dest_size: 0,
            tr: ptr::null(),
        }
    }

    pub(super) fn sp_all(
        cpi: *mut AV1_COMP,
        dest: *mut u8,
        dest_size: usize,
        tr: *const aom_rational64_t,
    ) -> SPtrs {
        SPtrs {
            cpi,
            dest,
            dest_size,
            tr,
        }
    }

    #[inline(always)]
    fn es_nn<T>(p: *mut T) -> *mut T {
        if p.is_null() {
            fail_strat("es null");
        }
        p
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) fn es_brw<'a>(e: &'a mut StrategyEnv<'_>, req: B) -> BO<'a> {
        use ::core::slice::from_raw_parts as sl;
        use BO as O;
        const GF_N: usize = MAX_STATIC_GF_GROUP_LENGTH as usize;
        let (c, st) = (e.p.cpi, &mut e.st);
        match req {
            B::G0(u)
            | B::G1(u)
            | B::G1b(u)
            | B::G2(u)
            | B::G3(u)
            | B::G4(u)
            | B::G5(u)
            | B::G6(u)
            | B::GD0(u)
            | B::GD1(u)
            | B::GD2(u)
            | B::ClrGfSrc(u)
            | B::SetGfBit(u, _)
            | B::SetGfUt(u, _)
            | B::Gop2Arf(u)
            | B::TfBuf(u)
                if u >= GF_N =>
            {
                fail_strat("gf index OOB")
            }
            B::Slot(i) if i >= REF_FRAMES as usize => fail_strat("slot OOB"),
            B::Ent(true) if st.last_source.is_null() => fail_strat("null last_source"),
            B::Ent(false) if st.source.is_null() => fail_strat("null source"),
            B::Ticks(_) if e.p.tr.is_null() => fail_strat("null timestamp ratio"),
            _ => {}
        }
        let chk = |ok: bool| {
            if !ok {
                fail_strat("es_brw null");
            }
        };
        // SAFETY: `StrategyEnv::new` guarantees valid `cpi` (disjoint/exclusive to this worker)
        // and valid `(*cpi).ppi`; `ppi` and `gf_group` are only accessed via disjoint leaf fields,
        // never whole-struct `&*ppi` or `&(*ppi).gf_group`; every index and nullable ptr is checked.
        unsafe {
            let (p, cm) = ((*c).ppi, &raw mut (*c).common);
            let g = &raw const (*p).gf_group;
            let stg = (*c).compressor_stage;
            let la = (*p).lookahead;
            // Every entry of the reference map that a lookup can reach must lie inside the map.
            let map_ok = || {
                let idx = &(*cm).remapped_ref_idx;
                chk(idx.iter().all(|i| (-1..REF_FRAMES).contains(i)));
            };
            match req {
                B::CpiRo => O::CpiRo(&*c),
                B::CpiMut => O::CpiMut(&mut *c),
                B::P0 => O::P0(&(*p).seq_params, &(*p).rtc_ref),
                B::P0b => O::I2((*p).use_svc, (*p).b_calculate_psnr),
                B::P1 => O::I2((*p).show_existing_alt_ref, (*p).twopass.first_pass_done),
                B::P2 => O::Bool((*p).tpl_data.tpl_stats_pool[0].is_null()),
                B::P2b => O::Fb((*p).fb_of_context_type),
                B::G0(u) => O::G0((*g).size, (*g).update_type[u], (*g).refbuf_state[u]),
                B::G1(u) => O::I2((*g).layer_depth[u], (*g).primary_ref_idx[u]),
                B::G1b(u) => O::I1((*g).src_offset[u]),
                B::G2(u) => O::G2((*g).frame_parallel_level[u], (*g).arf_src_offset[u]),
                B::G3(u) => O::G3((*g).frame_type[u], (*g).is_frame_non_ref[u]),
                B::G4(u) => O::I2((*g).update_ref_idx[u], (*g).skip_frame_as_ref[u]),
                B::G5(u) => O::G5((*g).use_ext_ref_frame_map[u], (*g).ref_frame_list[u]),
                B::G6(u) => O::G6((*g).skip_frame_refresh[u], (*g).display_idx[u]),
                B::GD0(u) => O::U8S(sl((&raw const (*g).update_type).cast(), u + 1)),
                B::GD1(u) => O::I32S(sl((&raw const (*g).display_idx).cast(), u + 1)),
                B::GD2(u) => O::BS(sl((&raw const (*g).is_frame_dropped).cast(), u + 1)),
                B::Rcf => O::Rcf((*p).p_rc.rate_correction_factors, (*p).mv_stats),
                B::SetFpDone => O::S((*p).twopass.first_pass_done = 1),
                B::SetShowAlt(v) => O::S((*p).show_existing_alt_ref = v),
                B::ClrGfSrc(u) => O::S((*p).gf_group.src_offset[u] = 0),
                B::SetGfBit(u, t) => O::S((*p).gf_group.bit_allocation[u] = t),
                B::SetGfUt(u, v) => O::S((*p).gf_group.update_type[u] = v),
                B::SetCurFg(v) => O::S((*es_nn((*cm).cur_frame)).film_grain_params_present = v),
                B::La => O::La((*p).lookahead.as_ref()),
                B::Ent(l) => O::Ent(&mut *if l { st.last_source } else { st.source }),
                B::PeekLast(i) => O::S(st.last_source = av1_lookahead_peek(es_nn(la), i, stg)),
                B::PeekSrc(i) => O::S(st.source = av1_lookahead_peek(es_nn(la), i, stg)),
                B::PeekFlags(i) => O::Flags(
                    av1_lookahead_peek(es_nn(la), i, stg)
                        .as_ref()
                        .map(|e| e.flags),
                ),
                B::LaDepth => O::I1(av1_lookahead_depth(es_nn(la), stg)),
                B::LaPopSz => O::I1(av1_lookahead_pop_sz(es_nn(la), stg)),
                B::ForcedKf(o) => O::I1(is_forced_keyframe_pending(es_nn(la), o, stg)),
                B::Pred(0) => O::Bool(has_no_stats_stage(c) != 0),
                B::Pred(1) => O::Bool(is_one_pass_rt_params(c) != 0),
                B::Pred(2) => O::Bool(is_stat_generation_stage(c) != 0),
                B::Pred(3) => O::Bool(use_rtc_reference_structure_one_layer(c) != 0),
                B::Pred(_) => O::Bool(av1_is_temporal_filter_on(&raw const (*c).oxcf) != 0),
                B::ApplyFlags(f) => O::S(av1_apply_encoding_flags(c, f)),
                B::Rtc1(f) => O::S(av1_set_rtc_reference_structure_one_layer(c, f)),
                B::MemErr(m) => O::S(aom_internal_error(
                    es_nn((*cm).error),
                    AOM_CODEC_MEM_ERROR,
                    c"%s".as_ptr(),
                    m.as_ptr(),
                )),
                B::FgLk(s, en) => {
                    let fgp = &raw mut (*cm).film_grain_params;
                    let tab = es_nn((*c).film_grain_table);
                    O::I1(aom_film_grain_table_lookup(tab, s, en, 0, fgp))
                }
                B::Ticks(ts) => O::I64(ticks_to_timebase_units(e.p.tr, ts)),
                B::InitRp => {
                    chk(usize::from((*c).gf_frame_index) < GF_N);
                    let mut rp = [RefFrameMapPair {
                        pyr_level: 0,
                        disp_order: 0,
                    }; 8];
                    init_ref_map_pair(c, rp.as_mut_ptr());
                    O::Rp(rp)
                }
                B::RefFlags(ef) => {
                    map_ok();
                    let (mut bufs, mut any) = ([ptr::null(); 7], false);
                    for i in 0..7 {
                        let r = get_ref_frame_buf(cm, ref_frame_priority_order[i]);
                        if !r.is_null() {
                            (bufs[i], any) = (&raw const (*r).buf, true);
                        }
                    }
                    let rt = is_one_pass_rt_params(c);
                    let fl = get_ref_frame_flags(&raw const (*c).sf, rt, bufs.as_mut_ptr(), ef);
                    O::RefFlags(any, fl)
                }
                B::SvcPrim => O::I1(av1_svc_primary_ref_frame(c)),
                B::Gop2Arf(gi) => O::Bool(av1_gop_is_second_arf(g, gi as i32) != 0),
                B::TfBuf(gi) => {
                    let d = &raw mut st.frame_diff;
                    st.tf_buf = av1_tf_info_get_filtered_buf(&raw mut (*p).tf_info, gi as i32, d);
                    O::Bool(!st.tf_buf.is_null())
                }
                B::Slot(i) => O::Slot((*cm).ref_frame_map[i].as_ref()),
            }
        }
    }

    #[cfg_attr(not(debug_assertions), inline(always))]
    /// Calls that depend on encoder state set up by earlier calls.
    ///
    /// # Safety
    ///
    /// `e` must belong to an opened compressor, and the state named here must hold:
    /// - `EndFp`: a first pass is running and this is its end.
    /// - `AllocMbmi`: `common.width` and `height` are the size of this frame. The callee allocates
    ///   again when the mode info is too small for it.
    /// - `SetupTpl`: the TPL buffers are not allocated yet.
    /// - `SecondPass`: the look-ahead or second-pass statistics are set up, and the state shared
    ///   with `ppi` was copied to `cpi` (`SyncSecondPassPpiToCpi`).
    /// - `BindInput`: the source bound by `PeekSource` stays queued until this frame is encoded; the
    ///   SVC layer indices are valid.
    /// - `NewFps`, `CbrTarget`, `Target`, `PickQ`: rate control, the GF group and, with SVC, the layer
    ///   contexts are set up for this frame.
    /// - `OnePassRt`, `ScOpts`, `EstN`: `BindInput` bound the source of this frame.
    /// - `CycRef`: `cyclic_refresh` is allocated and the frame target is set.
    /// - `PastIndep`: `cur_frame`, `fc` and the default contexts can be written.
    /// - `FrameSz`: the size was accepted by the configuration. It may be larger than any earlier
    ///   frame; the callee then replaces the buffers that are sized by the frame, so nothing may
    ///   borrow them.
    /// - `MvSearch`: the frame size and the speed features are set.
    /// - `TplPre`, `TplSet`, `InitTpl`: the TPL buffers exist; for the first two a GF group starts
    ///   here and its sources are in the look-ahead.
    /// - `Ra2`: nobody else uses the buffer of the second ARF, and the format is that of the sequence.
    /// - `TfArf2`: `Ra2` succeeded for this frame and the offset lies in the look-ahead.
    /// - `CsA`, `ExtArf2`: `TfArf2` has filled the second ARF.
    /// - `CsT`: `TfGetFilteredBuf` found a buffer for this frame.
    /// - `CopyMeta`: the saved and the bound source are live pictures. They may be the same one or
    ///   share their metadata; the callee returns early then.
    /// - `Rasr`: a source was saved and is still live. It may have another size than this frame;
    ///   the callee scales it into `scaled_source` then.
    /// - `Enc`: source, references and `fp` are settled for this frame, `p.dest` can take the output.
    /// - `CopyTl0`: `unscaled_source` is the live source of the encoded frame.
    pub(super) unsafe fn ffi(e: &mut StrategyEnv<'_>, call: F<'_>) -> FO {
        let (c, st) = (e.p.cpi, &mut e.st);
        // SAFETY: the caller guarantees the state named above for this request; all other pointers
        // come from the constructor contract.
        let (p, cm) = ((*c).ppi, &raw mut (*c).common);
        let (fi, fd) = (&raw mut st.frame_input, &raw mut st.frame_diff);
        let a2 = &raw mut (*p).tf_info.tf_buf_second_arf;
        let mut o = FO {
            vb: false,
            vi: 0,
            y: 0.0,
        };
        match call {
            F::EndFp => av1_end_first_pass(c),
            F::AllocMbmi => alloc_mb_mode_info_buffers(c),
            F::SetupTpl => {
                let (dim, lag) = ((*c).oxcf.frm_dim_cfg, (*c).oxcf.gf_cfg.lag_in_frames);
                av1_setup_tpl_buffers(p, &raw mut (*cm).mi_params, dim.width, dim.height, 0, lag);
            }
            F::SecondPass(fp, f) => av1_get_second_pass_params(c, fp, f),
            F::BindInput(svc) => {
                let si = &raw mut (*es_nn(st.source)).img;
                let li = if st.last_source.is_null() {
                    ptr::null_mut()
                } else {
                    &raw mut (*st.last_source).img
                };
                st.frame_input.source = si;
                st.frame_input.ts_duration = (*st.source).ts_end - (*st.source).ts_start;
                (*c).unfiltered_source = si;
                if svc {
                    av1_svc_set_last_source(c, fi, li)
                } else {
                    st.frame_input.last_source = li
                }
            }
            F::NewFps(fps) => av1_new_framerate(c, fps),
            F::OnePassRt(fp, f) => av1_get_one_pass_rt_params(c, &raw mut fp.frame_type, fi, f),
            F::CbrTarget(ut) if ut as i32 == KF_UPDATE as i32 => {
                o.vi = av1_calc_iframe_target_size_one_pass_cbr(c)
            }
            F::CbrTarget(ut) => o.vi = av1_calc_pframe_target_size_one_pass_cbr(c, ut),
            F::Target(target, w, h) => av1_rc_set_frame_target(c, target, w, h),
            F::CycRef => av1_cyclic_refresh_update_parameters(c),
            F::ScOpts => av1_set_screen_content_options(c, &raw mut (*cm).features),
            F::PastIndep => av1_setup_past_independence(cm),
            F::FrameSz(w, h) => av1_set_frame_size(c, w, h),
            F::TfArf2(off, gi) => av1_temporal_filter(c, off, gi, fd, a2),
            F::ExtArf2 => {
                aom_extend_frame_borders_c(a2, av1_num_planes(cm));
                st.frame_input.source = a2;
            }
            F::MvSearch => av1_set_mv_search_params(c),
            F::TplPre(fp) => av1_tpl_preload_rc_estimate(c, fp),
            F::TplSet(fp) => _ = av1_tpl_setup_stats(c, 0, fp),
            F::InitTpl => av1_init_tpl_stats(&raw mut (*p).tpl_data),
            F::Rasr(f, bp, ap) => {
                let (src, ss) = (es_nn(st.saved_source_buf), &raw mut (*c).scaled_source);
                (*c).source =
                    av1_realloc_and_scale_if_required(cm, src, ss, f, 0, false, true, bp, ap);
                (*c).unscaled_source = src;
            }
            F::CopyTl0 => {
                let (us, tl0) = (
                    es_nn((*c).unscaled_source).cast_const(),
                    &raw mut (*c).svc.source_last_TL0,
                );
                if (*us).c2rust_unnamed.widths[0] == (*tl0).c2rust_unnamed.widths[0]
                    && (*us).c2rust_unnamed_0.heights[0] == (*tl0).c2rust_unnamed_0.heights[0]
                {
                    aom_yv12_copy_y_c(us, tl0, 1);
                    aom_yv12_copy_u_c(us, tl0, 1);
                    aom_yv12_copy_v_c(us, tl0, 1);
                }
            }
            F::Enc(fp) => {
                let (dst, n) = (e.p.dest, e.p.dest_size);
                o.vi = av1_encode(c, dst, n, fi, fp, &raw mut st.frame_size);
            }
            F::EstN(bd) => {
                const NT: i32 = NOISE_ESTIMATION_EDGE_THRESHOLD;
                let src = es_nn((*fi).source);
                av1_estimate_noise_level(src, &raw mut o.y, AOM_PLANE_Y, AOM_PLANE_Y, bd, NT);
            }
            F::PickQ(w, h, gi) => {
                let (mut b, mut t) = (0i32, 0i32);
                o.vi = av1_rc_pick_q_and_bounds(c, w, h, gi, &raw mut b, &raw mut t);
            }
            F::CsA(q0, bd, ov, s2) => o.vi = av1_check_show_filtered_frame(a2, fd, q0, bd, ov, s2),
            F::CsT(q0, bd, ov, s2) => {
                o.vi = av1_check_show_filtered_frame(es_nn(st.tf_buf), fd, q0, bd, ov, s2);
            }
            F::Ra2((w, h, sx, sy, hbd, bp, ba, ap)) => {
                let (z, zv) = (ptr::null_mut(), ptr::null_mut());
                o.vi = aom_realloc_frame_buffer(a2, w, h, sx, sy, hbd, bp, ba, z, None, zv, ap, 0);
            }
            F::CopyMeta => {
                let meta = (*es_nn(st.saved_source_buf)).metadata;
                o.vb =
                    !meta.is_null() && aom_copy_metadata_to_frame_buffer((*fi).source, meta) != 0;
            }
        }
        o
    }

    /// Lifetime-bound boundary around `AV1_COMP` (exclusive to the calling
    /// frame/FPMT worker) and its shared `AV1_PRIMARY` (accessed strictly via
    /// disjoint leaf-field raw pointers, never whole-struct `&*ppi`/`&mut *ppi`).
    pub(super) struct StrategyEnv<'a> {
        p: SPtrs,
        st: Scratch,
        _marker: PhantomData<&'a mut AV1_COMP>,
    }

    #[cold]
    #[inline(never)]
    pub(super) fn fail_strat(msg: &str) -> ! {
        panic!("encode_strategy: {msg}")
    }

    pub(super) enum B {
        CpiRo,
        CpiMut,
        P0,
        P0b,
        P1,
        P2,
        P2b,
        G0(usize),
        G1(usize),
        G1b(usize),
        G2(usize),
        G3(usize),
        G4(usize),
        G5(usize),
        G6(usize),
        GD0(usize),
        GD1(usize),
        GD2(usize),
        Rcf,
        SetFpDone,
        SetShowAlt(i32),
        ClrGfSrc(usize),
        SetGfBit(usize, i32),
        SetGfUt(usize, FRAME_UPDATE_TYPE),
        SetCurFg(u8),
        La,
        Ent(bool),
        Slot(usize),
        PeekLast(i32),
        PeekSrc(i32),
        PeekFlags(i32),
        LaDepth,
        LaPopSz,
        ForcedKf(i32),
        Pred(u8),
        ApplyFlags(aom_enc_frame_flags_t),
        Rtc1(i32),
        MemErr(&'static ::core::ffi::CStr),
        FgLk(i64, i64),
        Ticks(i64),
        InitRp,
        RefFlags(i32),
        SvcPrim,
        Gop2Arf(usize),
        TfBuf(usize),
    }

    pub(super) enum BO<'a> {
        S(()),
        CpiRo(&'a AV1_COMP),
        CpiMut(&'a mut AV1_COMP),
        P0(&'a SequenceHeader, &'a RTC_REF),
        Fb([i32; 8]),
        G0(i32, u8, REFBUF_STATE),
        I1(i32),
        G2(i32, u8),
        G3(u8, bool),
        G5(i32, [i8; 8]),
        G6([i32; 8], i32),
        U8S(&'a [FRAME_UPDATE_TYPE]),
        I32S(&'a [i32]),
        BS(&'a [bool]),
        Rcf([f64; 4], MV_STATS),
        La(Option<&'a lookahead_ctx>),
        Ent(&'a mut lookahead_entry),
        Slot(Option<&'a RefCntBuffer>),
        I2(i32, i32),
        Bool(bool),
        I64(i64),
        Flags(Option<aom_enc_frame_flags_t>),
        Rp([RefFrameMapPair; 8]),
        RefFlags(bool, i32),
    }

    /// Requests whose callee relies on encoder state that an interpreter can't check cheaply
    /// and completely. They are only reachable through [`StrategyEnv::ffi`].
    pub(super) enum F<'b> {
        EndFp,
        AllocMbmi,
        SetupTpl,
        SecondPass(&'b mut EncodeFrameParams, u32),
        BindInput(bool),
        NewFps(f64),
        OnePassRt(&'b mut EncodeFrameParams, u32),
        CbrTarget(FRAME_UPDATE_TYPE),
        Target(i32, i32, i32),
        CycRef,
        ScOpts,
        PastIndep,
        FrameSz(i32, i32),
        TfArf2(i32, i32),
        ExtArf2,
        MvSearch,
        TplPre(&'b mut EncodeFrameParams),
        TplSet(&'b mut EncodeFrameParams),
        InitTpl,
        Rasr(InterpFilter, i32, bool),
        CopyTl0,
        Enc(&'b mut EncodeFrameParams),
        EstN(i32),
        PickQ(i32, i32, i32),
        CsA(i32, u32, i32, i32),
        CsT(i32, u32, i32, i32),
        Ra2((i32, i32, i32, i32, i32, i32, i32, bool)),
        CopyMeta,
    }

    pub(super) struct FO {
        pub(super) vb: bool,
        pub(super) vi: i32,
        pub(super) y: f64,
    }

    impl StrategyEnv<'_> {
        // SAFETY: `p.cpi` (exclusively owned by this frame/FPMT worker, or read-only when
        // only read methods are invoked), `(*p.cpi).ppi` (valid shared primary), and non-null
        // `p.dest` (`p.dest_size` bytes) / `p.tr` must remain valid for `'a`. Every non-null
        // pointer inside `*p.cpi`, `*(*p.cpi).ppi` and their frame buffers must point to live
        // storage of the size that the encoder allocates for the current configuration, and
        // `common.seq_params`, `common.error` and `common.fc` must be set. `common.error.jmp` and
        // `ppi.error.jmp` must be armed while their `setjmp` is nonzero.
        #[inline]
        pub(super) unsafe fn new(p: SPtrs) -> Self {
            Self {
                p,
                st: Scratch::zero(),
                _marker: PhantomData,
            }
        }

        #[inline(always)]
        fn flag(&mut self, req: B) -> bool {
            let BO::Bool(v) = es_brw(self, req) else {
                unreachable!()
            };
            v
        }

        #[inline(always)]
        fn int(&mut self, req: B) -> i32 {
            let BO::I1(v) = es_brw(self, req) else {
                unreachable!()
            };
            v
        }

        #[inline]
        pub(super) fn frame_size(&self) -> usize {
            self.st.frame_size
        }

        #[inline]
        pub(super) fn clear_last_source(&mut self) {
            self.st.last_source = ptr::null_mut();
        }

        #[inline]
        pub(super) fn save_source_buf(&mut self) {
            self.st.saved_source_buf = self.st.frame_input.source;
        }

        #[inline]
        pub(super) fn state(&mut self) -> &AV1_COMP {
            let BO::CpiRo(c) = es_brw(self, B::CpiRo) else {
                unreachable!()
            };
            c
        }

        #[inline]
        pub(super) fn state_mut(&mut self) -> &mut AV1_COMP {
            let BO::CpiMut(c) = es_brw(self, B::CpiMut) else {
                unreachable!()
            };
            c
        }

        #[inline]
        fn checked_gu(&mut self) -> usize {
            let gu = self.state().gf_frame_index as usize;
            if gu >= MAX_STATIC_GF_GROUP_LENGTH as usize {
                fail_strat("gf_frame_index OOB");
            }
            gu
        }

        fn build_snap(&mut self, gu: usize) -> core::PpiSnap {
            let pi = gu.saturating_sub(1);
            let BO::G0(gs, ut, rbs) = es_brw(self, B::G0(gu)) else {
                unreachable!()
            };
            let BO::I2(ld, pri) = es_brw(self, B::G1(gu)) else {
                unreachable!()
            };
            let BO::I1(so) = es_brw(self, B::G1b(gu)) else {
                unreachable!()
            };
            let BO::G2(fpl, aso) = es_brw(self, B::G2(gu)) else {
                unreachable!()
            };
            let BO::G3(ft, nr) = es_brw(self, B::G3(gu)) else {
                unreachable!()
            };
            let BO::I2(uri, sfar) = es_brw(self, B::G4(gu)) else {
                unreachable!()
            };
            let BO::G5(uerm, rfl) = es_brw(self, B::G5(gu)) else {
                unreachable!()
            };
            let BO::G6(sfr, _) = es_brw(self, B::G6(gu)) else {
                unreachable!()
            };
            let BO::G0(_, put, _) = es_brw(self, B::G0(pi)) else {
                unreachable!()
            };
            let BO::G2(pfpl, _) = es_brw(self, B::G2(pi)) else {
                unreachable!()
            };
            let BO::I2(usvc, psnr) = es_brw(self, B::P0b) else {
                unreachable!()
            };
            let BO::I2(sea, fpd) = es_brw(self, B::P1) else {
                unreachable!()
            };
            let BO::Bool(t0) = es_brw(self, B::P2) else {
                unreachable!()
            };
            let BO::Fb(fb) = es_brw(self, B::P2b) else {
                unreachable!()
            };
            let BO::P0(sp, rr) = es_brw(self, B::P0) else {
                unreachable!()
            };
            core::build_ppi_snap(
                gs, ut, rbs, ld, pri, fpl, aso, so, ft, nr, uri, sfr, uerm, rfl, sfar, pfpl, put,
                sp, rr, usvc, psnr, sea, fpd, t0, fb,
            )
        }

        #[inline]
        pub(super) fn run(&mut self, op: core::RunOp, fp: &mut EncodeFrameParams) {
            use super::core::RunOp as R;
            match op {
                R::SetFirstPassDone => _ = es_brw(self, B::SetFpDone),
                R::SyncSecondPassPpiToCpi => {
                    let gu = self.checked_gu();
                    let BO::G2(fpl, _) = es_brw(self, B::G2(gu)) else {
                        unreachable!()
                    };
                    let BO::Rcf(rcf, mvs) = es_brw(self, B::Rcf) else {
                        unreachable!()
                    };
                    let c = self.state_mut();
                    if fpl > 0 {
                        c.rc.frame_level_rate_correction_factors = rcf;
                    }
                    c.mv_stats = mvs;
                }
                R::SetShowExistingAltRef(v) => _ = es_brw(self, B::SetShowAlt(v)),
                R::ClearGfSrcOffset => {
                    let gu = self.checked_gu();
                    es_brw(self, B::ClrGfSrc(gu));
                }
                R::SetGfBitAllocation(t) => {
                    let gu = self.checked_gu();
                    es_brw(self, B::SetGfBit(gu, t));
                }
                R::SetGfUpdateType(ut) => {
                    let gu = self.checked_gu();
                    es_brw(self, B::SetGfUt(gu, ut));
                }
                R::PeekLastSource(i) => _ = es_brw(self, B::PeekLast(i)),
                R::ApplyEncodingFlags(f) => _ = es_brw(self, B::ApplyFlags(f)),
                R::SetCurFrameFgPresent(v) => _ = es_brw(self, B::SetCurFg(v)),
                R::SetRtcRefOneLayer(f) => _ = es_brw(self, B::Rtc1(f)),
                R::InternalMemError(m) => _ = es_brw(self, B::MemErr(m)),
            }
        }

        #[inline]
        pub(super) fn query(
            &mut self,
            op: core::QueryOp,
            fp: &mut EncodeFrameParams,
        ) -> core::QueryOut {
            use super::core::{QueryOp as Q, QueryOut as Out};
            match op {
                Q::PpiSnap => {
                    let gu = self.checked_gu();
                    Out::PpiSnap(self.build_snap(gu))
                }
                Q::OverlaySourceDropped => {
                    let gu = self.checked_gu();
                    let ut: Vec<_> = {
                        let BO::U8S(s) = es_brw(self, B::GD0(gu)) else {
                            unreachable!()
                        };
                        s.to_vec()
                    };
                    let di: Vec<_> = {
                        let BO::I32S(s) = es_brw(self, B::GD1(gu)) else {
                            unreachable!()
                        };
                        s.to_vec()
                    };
                    let BO::BS(dr) = es_brw(self, B::GD2(gu)) else {
                        unreachable!()
                    };
                    Out::Bool(core::check_overlay_source_dropped(gu, &ut, &di, dr))
                }
                Q::LookaheadDepth => Out::Int(self.int(B::LaDepth)),
                Q::LookaheadPopSz => Out::Int(self.int(B::LaPopSz)),
                Q::LookaheadPeekFlags(i) => {
                    let BO::Flags(f) = es_brw(self, B::PeekFlags(i)) else {
                        unreachable!()
                    };
                    Out::OptFlags(f)
                }
                Q::LookaheadReadCtx => {
                    let s = self.state().compressor_stage as usize;
                    let BO::La(la) = es_brw(self, B::La) else {
                        unreachable!()
                    };
                    Out::OptSzPair(la.map(|l| (l.read_ctxs[s].sz, l.read_ctxs[s].pop_sz)))
                }
                Q::HasNoStatsStage => Out::Bool(self.flag(B::Pred(0))),
                Q::IsOnePassRtParams => Out::Bool(self.flag(B::Pred(1))),
                Q::IsStatGenerationStage => Out::Bool(self.flag(B::Pred(2))),
                Q::IsForcedKeyframePending(o) => Out::Int(self.int(B::ForcedKf(o))),
                Q::PeekSource(i) => {
                    es_brw(self, B::PeekSrc(i));
                    let has_last = !self.st.last_source.is_null();
                    Out::OptSource((!self.st.source.is_null()).then(|| {
                        let BO::Ent(s) = es_brw(self, B::Ent(false)) else {
                            unreachable!()
                        };
                        core::SourceMeta {
                            ts_start: s.ts_start,
                            ts_end: s.ts_end,
                            flags: s.flags,
                            has_last_source: has_last,
                        }
                    }))
                }
                Q::FilmGrainLookup(s, en) => Out::Int(self.int(B::FgLk(s, en))),
                Q::TicksToTimebase(ts) => {
                    let BO::I64(v) = es_brw(self, B::Ticks(ts)) else {
                        unreachable!()
                    };
                    Out::I64(v)
                }
                Q::InitRefMapPair => {
                    let BO::Rp(rp) = es_brw(self, B::InitRp) else {
                        unreachable!()
                    };
                    Out::RefPairs(rp)
                }
                Q::UseRtcRefStructureOneLayer => Out::Bool(self.flag(B::Pred(3))),
                Q::CollectRefFramesAndFlags(ef) => {
                    let BO::RefFlags(has_refs, flags) = es_brw(self, B::RefFlags(ef)) else {
                        unreachable!()
                    };
                    Out::RefFlags { has_refs, flags }
                }
                Q::SvcPrimaryRefFrame => Out::Int(self.int(B::SvcPrim)),
                Q::SlotDisplayOrders => Out::SlotOrders(::core::array::from_fn(|i| {
                    let BO::Slot(s) = es_brw(self, B::Slot(i)) else {
                        unreachable!()
                    };
                    s.map(|f| f.display_order_hint as i32)
                })),
                Q::IsTemporalFilterOn => Out::Bool(self.flag(B::Pred(4))),
                Q::GopIsSecondArf => {
                    let gi = self.checked_gu();
                    Out::Bool(self.flag(B::Gop2Arf(gi)))
                }
                Q::TfGetFilteredBuf => {
                    let gi = self.checked_gu();
                    self.st.frame_diff = FRAME_DIFF { sum: 0, sse: 0 };
                    let ok = self.flag(B::TfBuf(gi));
                    if ok {
                        self.st.frame_input.source = self.st.tf_buf;
                    }
                    Out::Bool(ok)
                }
            }
        }

        pub(super) fn configure_buf_updates(
            &mut self,
            type_0: FRAME_UPDATE_TYPE,
            refbuf_state: REFBUF_STATE,
            force_refresh_all: bool,
        ) -> RefreshFrameInfo {
            let sg = self.flag(B::Pred(2));
            let (info, ut) = core::configure_buffer_updates_apply(
                self.state_mut(),
                type_0,
                refbuf_state,
                force_refresh_all,
                sg,
            );
            if let Some(u) = ut {
                let gu = self.checked_gu();
                es_brw(self, B::SetGfUt(gu, u));
            }
            info
        }

        pub(super) fn calc_intnl_arf(
            &mut self,
            pairs: &[RefFrameMapPair; 8],
            gf_index: i32,
        ) -> i32 {
            let idx = usize::try_from(gf_index).unwrap_or(usize::MAX);
            if idx >= MAX_STATIC_GF_GROUP_LENGTH as usize {
                fail_strat("calc_refresh_idx_for_intnl_arf: gf_index OOB");
            }
            let rt = self.flag(B::Pred(1));
            let BO::G6(skip_ref, disp_idx) = es_brw(self, B::G6(idx)) else {
                unreachable!()
            };
            core::calc_refresh_idx_for_intnl_arf(pairs, &skip_ref, !rt, disp_idx)
        }

        #[allow(clippy::too_many_arguments)]
        pub(super) fn refresh_frame_flags(
            &mut self,
            fp: &EncodeFrameParams,
            ut: FRAME_UPDATE_TYPE,
            gf_index: i32,
            cur_disp_order: i32,
            pairs: &[RefFrameMapPair; 8],
        ) -> i32 {
            let idx = usize::try_from(gf_index).unwrap_or(usize::MAX);
            if idx >= MAX_STATIC_GF_GROUP_LENGTH as usize {
                fail_strat("get_refresh_frame_flags: gf_index OOB");
            }
            let (rtc, rt) = (self.flag(B::Pred(3)), self.flag(B::Pred(1)));
            let BO::G0(_, _, rbs) = es_brw(self, B::G0(idx)) else {
                unreachable!()
            };
            let BO::I2(upd_idx, _) = es_brw(self, B::G4(idx)) else {
                unreachable!()
            };
            let BO::G6(skip_ref, _) = es_brw(self, B::G6(idx)) else {
                unreachable!()
            };
            let rtc_copy = {
                let BO::P0(_, rr) = es_brw(self, B::P0) else {
                    unreachable!()
                };
                *rr
            };
            core::get_refresh_frame_flags_from_raw(
                self.state(),
                rbs,
                &rtc_copy,
                upd_idx,
                &skip_ref,
                fp,
                ut,
                cur_disp_order,
                pairs,
                rtc,
                !rt,
            )
        }

        pub(super) fn ref_frames(
            &mut self,
            pairs: &[RefFrameMapPair; 8],
            cur_disp: i32,
            gf_index: i32,
            is_par: bool,
        ) -> [i32; 8] {
            let idx = usize::try_from(gf_index).unwrap_or(usize::MAX);
            if idx >= MAX_STATIC_GF_GROUP_LENGTH as usize {
                fail_strat("get_ref_frames: gf_index OOB");
            }
            let rt = self.flag(B::Pred(1));
            let s = self.build_snap(idx);
            core::get_ref_frames_from(
                pairs,
                cur_disp,
                self.state(),
                gf_index,
                s.gf_frame_parallel_level,
                s.prev_fp_level,
                s.prev_update_type,
                s.gf_skip_frame_as_ref,
                s.gf_use_ext_ref_frame_map,
                s.gf_ref_frame_list,
                s.gf_update_type,
                is_par,
                rt,
            )
        }
    }
}

use env::{sp_all, sp_cpi, StrategyEnv as SE};

// SAFETY: `rtc_ref` and `ext_refresh_frame_flags` must point to valid,
// initialized `RTC_REF` and `ExtRefreshFrameFlagsInfo` structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_frame_droppable(
    r: *const RTC_REF,
    e: *const ExtRefreshFrameFlagsInfo,
) -> i32 {
    let (s, n, x) = (
        (*r).set_ref_frame_config != 0,
        (*r).non_reference_frame,
        core::read_ext_refresh_flags(&*e),
    );
    core::is_frame_droppable(s, n, x)
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid and initialized with
// `(*cpi).gf_frame_index` in bounds of `gf_group.layer_depth`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_current_frame_ref_type(cpi: *const AV1_COMP) -> i32 {
    core::current_frame_ref_type((*(*cpi).ppi).gf_group.layer_depth[(*cpi).gf_frame_index as usize])
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `refresh_frame` must be valid and writable
// (`refresh_frame` may be uninitialized on entry as all fields are written).
pub unsafe extern "C-unwind" fn av1_configure_buffer_updates(
    c: *mut AV1_COMP,
    rf: *mut RefreshFrameInfo,
    ty: FRAME_UPDATE_TYPE,
    st: REFBUF_STATE,
    all: i32,
) {
    ptr::write(
        rf,
        SE::new(sp_cpi(c)).configure_buf_updates(ty, st, all != 0),
    );
}

// SAFETY: `lookahead` must be a valid pointer to `lookahead_ctx` (or null if
// `up_to_index < 0` or handled by `av1_lookahead_peek`).
pub unsafe extern "C-unwind" fn is_forced_keyframe_pending(
    la: *mut lookahead_ctx,
    idx: i32,
    stg: COMPRESSOR_STAGE,
) -> i32 {
    core::find_forced_kf(idx, |i| {
        av1_lookahead_peek(la, i, stg).as_ref().map(|e| e.flags)
    })
}

pub extern "C-unwind" fn av1_get_refresh_ref_frame_map(refresh_frame_flags: i32) -> i32 {
    core::get_refresh_ref_frame_map(refresh_frame_flags)
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid, `ref_frame_map_pairs` must
// point to `REF_FRAMES` (8) initialized `RefFrameMapPair` entries, and
// `gf_index` must be in bounds of `gf_group`.
pub unsafe extern "C-unwind" fn av1_calc_refresh_idx_for_intnl_arf(
    c: *mut AV1_COMP,
    p: *mut RefFrameMapPair,
    gi: i32,
) -> i32 {
    SE::new(sp_cpi(c)).calc_intnl_arf(&*(p as *const [RefFrameMapPair; 8]), gi)
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `frame_params` must be valid and
// initialized; `ref_frame_map_pairs` must point to 8 initialized
// `RefFrameMapPair` entries; `gf_index` must be in bounds of `gf_group`.
pub unsafe extern "C-unwind" fn av1_get_refresh_frame_flags(
    c: *const AV1_COMP,
    fp: *const EncodeFrameParams,
    ut: FRAME_UPDATE_TYPE,
    gi: i32,
    cd: i32,
    p: *mut RefFrameMapPair,
) -> i32 {
    let q = &*(p as *const [RefFrameMapPair; 8]);
    SE::new(sp_cpi(c.cast_mut())).refresh_frame_flags(&*fp, ut, gi, cd, q)
}

// SAFETY: `ref_frame_map_pairs` must point to 8 initialized `RefFrameMapPair`
// entries, `cpi` and `(*cpi).ppi` must be valid with `gf_index` in bounds of
// `gf_group`, and `remapped_ref_idx` must point to 8 writable `i32` slots.
pub unsafe extern "C-unwind" fn av1_get_ref_frames(
    p: *mut RefFrameMapPair,
    cd: i32,
    c: *const AV1_COMP,
    gi: i32,
    par: i32,
    out: *mut i32,
) {
    let q = &*(p as *const [RefFrameMapPair; 8]);
    let m = SE::new(sp_cpi(c.cast_mut())).ref_frames(q, cd, gi, par != 0);
    ptr::copy_nonoverlapping(m.as_ptr(), out, 8);
}

// SAFETY: `cpi`, `(*cpi).ppi`, `size`, `dest` (writable for `dest_size` bytes),
// `frame_flags`, `time_stamp`, `time_end`, `timestamp_ratio`, and
// `pop_lookahead` must be valid for the call.
pub unsafe extern "C-unwind" fn av1_encode_strategy(
    c: *mut AV1_COMP,
    sz: *mut usize,
    d: *mut u8,
    ds: usize,
    fl: *mut u32,
    ts: *mut i64,
    te: *mut i64,
    tr: *const aom_rational64_t,
    pl: *mut i32,
    mut flush: i32,
) -> i32 {
    use core::{
        adjust_frame_rate, choose_references, clamp_no_stats_pyr_heights, finish_frame,
        first_pass_ends, is_lossless_rc, is_one_pass_rt_lag, ppi_snap, psnr_scaling, q_bool, q_int,
        reset_frame_state, select_source, set_grain_and_time, settle_frame_type,
        should_set_mv_params, wants_filtering, wants_tpl, zero_frame_params, QueryOp, QueryOut,
        RunOp,
    };
    use env::F;
    let env = &mut SE::new(sp_all(c, d, ds, tr));
    let (size, frame_flags) = (&mut *sz, &mut *fl);
    let (time_stamp, time_end, pop_lookahead) = (&mut *ts, &mut *te, &mut *pl);
    let frame_params = &mut zero_frame_params();

    if flush == 0
        && q_int(env, QueryOp::LookaheadDepth, frame_params)
            < q_int(env, QueryOp::LookaheadPopSz, frame_params)
    {
        return -1;
    }
    if matches!(
        env.query(QueryOp::LookaheadPeekFlags(0), frame_params),
        QueryOut::OptFlags(None)
    ) {
        if first_pass_ends(env, frame_params, flush) {
            // SAFETY: a first pass is running; nothing is encoded after it ends.
            unsafe {
                env::ffi(env, F::EndFp);
            }
            env.run(RunOp::SetFirstPassDone, frame_params);
        }
        return -1;
    }

    if q_bool(env, QueryOp::HasNoStatsStage, frame_params) {
        let cpi = env.state_mut();
        if !is_one_pass_rt_lag(&cpi.oxcf) {
            clamp_no_stats_pyr_heights(&mut cpi.oxcf.gf_cfg);
        }
    }

    // SAFETY: the caller passes an opened compressor, whose frame size is set.
    unsafe {
        env::ffi(env, F::AllocMbmi);
    }
    if reset_frame_state(env, frame_params) {
        // SAFETY: `tpl_pool0_null` holds, so the buffers were not set up before.
        unsafe {
            env::ffi(env, F::SetupTpl);
        }
    }

    env.state_mut().twopass_frame.this_frame = ::core::ptr::null();
    let use_one_pass_rt_params = q_bool(env, QueryOp::IsOnePassRtParams, frame_params);
    let is_stat_gen = q_bool(env, QueryOp::IsStatGenerationStage, frame_params);
    if !use_one_pass_rt_params && !is_stat_gen {
        env.run(RunOp::SyncSecondPassPpiToCpi, frame_params);
        // SAFETY: this is the encoding stage with look-ahead or second-pass statistics, which the
        // caller provides; the state shared with `ppi` was copied just above.
        unsafe {
            env::ffi(env, F::SecondPass(frame_params, *frame_flags));
        }
    }

    let source_meta = select_source(
        env,
        frame_params,
        *frame_flags,
        is_stat_gen,
        &mut flush,
        pop_lookahead,
    );
    let Some(source_meta) = source_meta else {
        if first_pass_ends(env, frame_params, flush) {
            // SAFETY: a first pass is running; nothing is encoded after it ends.
            unsafe {
                env::ffi(env, F::EndFp);
            }
            env.run(RunOp::SetFirstPassDone, frame_params);
        }
        return -1;
    };

    env.run(RunOp::ClearGfSrcOffset, frame_params);
    let p_after_src = ppi_snap(env, frame_params);
    let use_svc_last_source = (p_after_src.use_svc != 0
        || env.state().rc.prev_frame_is_dropped != 0)
        && source_meta.has_last_source;
    // SAFETY: `select_source` bound a look-ahead entry, which stays queued until this frame is done.
    unsafe {
        env::ffi(env, F::BindInput(use_svc_last_source));
    }

    *time_stamp = source_meta.ts_start;
    *time_end = source_meta.ts_end;
    {
        let cpi = env.state_mut();
        if source_meta.ts_start < cpi.time_stamps.first_ts_start {
            cpi.time_stamps.first_ts_start = source_meta.ts_start;
            cpi.time_stamps.prev_ts_end = source_meta.ts_start;
        }
    }

    env.run(RunOp::ApplyEncodingFlags(source_meta.flags), frame_params);
    *frame_flags = if source_meta.flags & AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t != 0 {
        FRAMEFLAGS_KEY as u32
    } else {
        0
    };
    if frame_params.show_frame != 0 {
        let (start, end) = (source_meta.ts_start, source_meta.ts_end);
        if let Some(fps) = adjust_frame_rate(env, frame_params, start, end) {
            // SAFETY: the rate control state was set up when the compressor was opened.
            unsafe {
                env::ffi(env, F::NewFps(fps));
            }
        }
    }
    let seq_fg_present = p_after_src.seq_fg_present;
    if !set_grain_and_time(env, frame_params, *time_stamp, *time_end, seq_fg_present) {
        return AOM_CODEC_ERROR as i32;
    }

    if use_one_pass_rt_params {
        // SAFETY: `BindInput` bound the source of this frame.
        unsafe {
            env::ffi(env, F::OnePassRt(frame_params, *frame_flags));
        }
        if q_bool(env, QueryOp::UseRtcRefStructureOneLayer, frame_params) {
            let is_first = i32::from(env.state().gf_frame_index == 0);
            env.run(RunOp::SetRtcRefOneLayer(is_first), frame_params);
        }
    } else {
        let update_type = ppi_snap(env, frame_params).gf_update_type;
        let cpi = env.state();
        if is_one_pass_rt_lag(&cpi.oxcf) && cpi.oxcf.rc_cfg.mode as u32 == AOM_CBR as u32 {
            let (w, h) = (cpi.common.width, cpi.common.height);
            // SAFETY: the GF group and the rate control state of this frame are set, and with SVC the
            // layer contexts exist.
            let target = unsafe { env::ffi(env, F::CbrTarget(update_type)).vi };
            // SAFETY: as above.
            unsafe {
                env::ffi(env, F::Target(target, w, h));
            }
            env.run(RunOp::SetGfBitAllocation(target), frame_params);
            env.state_mut().rc.base_frame_target = target;
        }
    }

    let is_stat_gen = q_bool(env, QueryOp::IsStatGenerationStage, frame_params);
    let no_stats = q_bool(env, QueryOp::HasNoStatsStage, frame_params);
    let p_mid = settle_frame_type(
        env,
        frame_params,
        *frame_flags,
        use_one_pass_rt_params,
        is_stat_gen,
        no_stats,
    );
    if no_stats && env.state().oxcf.q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
        // SAFETY: cyclic refresh is on, so its state is allocated, and the frame target is set.
        unsafe {
            env::ffi(env, F::CycRef);
        }
    } else if is_stat_gen {
        let cpi = env.state_mut();
        cpi.td.mb.e_mbd.lossless[0] = i32::from(is_lossless_rc(&cpi.oxcf.rc_cfg));
    }

    let Some(set_sc_options) = choose_references(env, frame_params, &p_mid, is_stat_gen) else {
        return AOM_CODEC_ERROR as i32;
    };
    if set_sc_options {
        // SAFETY: `BindInput` made the source of this intra frame `unfiltered_source`.
        unsafe {
            env::ffi(env, F::ScOpts);
        }
    }

    let direct_rt = {
        let no_stats_now = q_bool(env, QueryOp::HasNoStatsStage, frame_params);
        let cpi = env.state();
        no_stats_now
            && cpi.oxcf.mode as i32 == REALTIME as i32
            && cpi.oxcf.gf_cfg.lag_in_frames == 0
    };
    let mut apply_filtering = false;
    if !direct_rt {
        let p = ppi_snap(env, frame_params);
        let (gi, update_type) = (env.state().gf_frame_index as i32, p.gf_update_type);
        let is_second_arf = q_bool(env, QueryOp::GopIsSecondArf, frame_params);
        let is_stat_gen = q_bool(env, QueryOp::IsStatGenerationStage, frame_params);
        apply_filtering = wants_filtering(env, frame_params, update_type, is_second_arf);
        if apply_filtering && frame_params.frame_type as i32 == KEY_FRAME as i32 {
            // SAFETY: `BindInput` bound the source, whose luma plane has the depth of the sequence.
            let noise = unsafe { env::ffi(env, F::EstN(p.seq_bit_depth as i32)).y };
            apply_filtering = noise > 0.0_f64;
            if apply_filtering {
                // SAFETY: `cur_frame` and the contexts exist since the compressor was opened.
                unsafe {
                    env::ffi(env, F::PastIndep);
                }
            }
        }

        env.save_source_buf();
        let cm = &mut env.state_mut().common;
        cm.current_frame.frame_type = frame_params.frame_type;
        let (cm_w, cm_h) = (cm.width, cm.height);
        // SAFETY: the size is the current one, and `env` lends no frame-sized buffer here.
        unsafe {
            env::ffi(env, F::FrameSz(cm_w, cm_h));
        }

        if apply_filtering {
            let (frm_w, frm_h, enable_overlay) = {
                let cpi = env.state();
                (
                    cpi.oxcf.frm_dim_cfg.width,
                    cpi.oxcf.frm_dim_cfg.height,
                    i32::from(cpi.oxcf.algo_cfg.enable_overlay),
                )
            };
            let bd = p.seq_bit_depth;
            // SAFETY: the rate control state and the GF group of this frame are set.
            let q_index = unsafe { env::ffi(env, F::PickQ(frm_w, frm_h, gi)).vi };
            if update_type as i32 == KF_UPDATE as i32 || update_type as i32 == ARF_UPDATE as i32 {
                let mut show_existing_alt_ref = 0;
                if q_bool(env, QueryOp::TfGetFilteredBuf, frame_params) {
                    // SAFETY: `TfGetFilteredBuf` bound the filtered buffer and its difference.
                    show_existing_alt_ref =
                        unsafe { env::ffi(env, F::CsT(q_index, bd, enable_overlay, 0)).vi };
                    let cpi = env.state_mut();
                    if show_existing_alt_ref != 0 {
                        cpi.common.showable_frame |= 1;
                    } else {
                        cpi.common.showable_frame = 0;
                    }
                }
                if p.gf_frame_type as i32 != KEY_FRAME as i32 {
                    env.run(
                        RunOp::SetShowExistingAltRef(show_existing_alt_ref),
                        frame_params,
                    );
                }
            }
            if is_second_arf {
                let (border, align, alloc_pyr) = {
                    let cpi = env.state();
                    (
                        cpi.oxcf.border_in_pixels,
                        cpi.common.features.byte_alignment,
                        cpi.alloc_pyramid,
                    )
                };
                let dims = (
                    frm_w, frm_h, p.seq_ss_x, p.seq_ss_y, p.seq_hbd, border, align, alloc_pyr,
                );
                // SAFETY: the buffer is only used for the second ARF, and this is the next one.
                if unsafe { env::ffi(env, F::Ra2(dims)).vi } != 0 {
                    env.run(
                        RunOp::InternalMemError(c"Failed to allocate tf_buf_second_arf"),
                        frame_params,
                    );
                }
                // SAFETY: the buffer was allocated just above in the format of the sequence; the
                // source offset comes from the GF group, whose frames are in the look-ahead.
                unsafe { env::ffi(env, F::TfArf2(i32::from(p.gf_arf_src_offset), gi)) };
                // SAFETY: `TfArf2` filled the buffer and the difference.
                if unsafe { env::ffi(env, F::CsA(q_index, bd, 1, 1)).vi } != 0 {
                    // SAFETY: as above.
                    unsafe { env::ffi(env, F::ExtArf2) };
                }
                env.state_mut().common.showable_frame |= 1;
            }
            // SAFETY: the saved source is the look-ahead entry, which is still queued; the other
            // one is the filtered picture, or the same entry when filtering was skipped.
            if unsafe { env::ffi(env, F::CopyMeta).vb } {
                env.run(
                    RunOp::InternalMemError(
                        c"Failed to copy source metadata to the temporal filtered frame",
                    ),
                    frame_params,
                );
            }
        }

        env.state_mut().common.show_frame = frame_params.show_frame;
        if should_set_mv_params(frame_params.frame_type, update_type) {
            // SAFETY: `FrameSz` set the frame size and the speed features are applied.
            unsafe {
                env::ffi(env, F::MvSearch);
            }
        }

        if gi == 0 && !is_stat_gen {
            let (allow_tpl, skip_tpl) = wants_tpl(env, frame_params, update_type);
            if !allow_tpl {
                // SAFETY: the TPL buffers were set up above or for an earlier frame.
                unsafe {
                    env::ffi(env, F::InitTpl);
                }
            } else if skip_tpl == 0 {
                // SAFETY: the GF group starts here and its sources are in the look-ahead.
                unsafe {
                    env::ffi(env, F::TplPre(frame_params));
                }
                // SAFETY: as above, and the rate control estimate is loaded.
                unsafe {
                    env::ffi(env, F::TplSet(frame_params));
                }
            }
        }
    }
    // SAFETY: the source, the references and the frame parameters are settled, which is all that
    // `av1_encode` needs besides the opened compressor.
    let encode_res = unsafe { env::ffi(env, F::Enc(frame_params)).vi };
    if encode_res != AOM_CODEC_OK as i32 {
        return AOM_CODEC_ERROR as i32;
    }
    if let Some((filter, border, alloc_pyr)) = psnr_scaling(env, frame_params, apply_filtering) {
        // SAFETY: filtering ran, so the unfiltered source was saved, and it is still queued.
        unsafe {
            env::ffi(env, F::Rasr(filter, border, alloc_pyr));
        }
    }

    if finish_frame(env, frame_params, size, frame_flags) {
        // SAFETY: `av1_encode` left `unscaled_source` at the source of this frame.
        unsafe {
            env::ffi(env, F::CopyTl0);
        }
    }

    AOM_CODEC_OK as i32
}

#[cfg(test)]
mod tests {
    use super::av1_get_refresh_ref_frame_map;
    use super::core::*;
    use crate::av1::encoder::types::*;
    use crate::types::*;

    fn empty_ext_flags() -> ExtRefreshFlags {
        ExtRefreshFlags {
            update_pending: false,
            last_frame: false,
            golden_frame: false,
            bwd_ref_frame: false,
            alt2_ref_frame: false,
            alt_ref_frame: false,
        }
    }

    #[test]
    fn droppable_and_ref_type_rules() {
        let mut ext = empty_ext_flags();
        assert_eq!(is_frame_droppable(false, 1, ext), 0);
        assert_eq!(is_frame_droppable(true, 1, ext), 1);
        assert_eq!(is_frame_droppable(true, 0, ext), 0);

        ext.update_pending = true;
        assert_eq!(is_frame_droppable(false, 0, ext), 1);
        ext.golden_frame = true;
        assert_eq!(is_frame_droppable(false, 0, ext), 0);

        assert_eq!(current_frame_ref_type(0), 0);
        assert_eq!(current_frame_ref_type(1), 1);
        assert_eq!(current_frame_ref_type(MAX_ARF_LAYERS), 4);
        assert_eq!(current_frame_ref_type(7), 4);
        assert_eq!(current_frame_ref_type(3), 7);
    }

    #[test]
    fn buffer_updates_and_ext_override_precedence() {
        let out = configure_buffer_updates(
            OVERLAY_UPDATE as FRAME_UPDATE_TYPE,
            REFBUF_UPDATE as REFBUF_STATE,
            false,
            empty_ext_flags(),
            false,
        );
        assert_eq!(out.is_src_frame_alt_ref, 1);
        assert!(out.refresh_frame.golden_frame);
        assert!(!out.refresh_frame.bwd_ref_frame);
        assert!(!out.refresh_frame.alt_ref_frame);
        assert_eq!(out.gf_update_override, None);

        let ext = ExtRefreshFlags {
            update_pending: true,
            last_frame: false,
            golden_frame: true,
            bwd_ref_frame: true,
            alt2_ref_frame: false,
            alt_ref_frame: true,
        };
        let out = configure_buffer_updates(
            LF_UPDATE as FRAME_UPDATE_TYPE,
            REFBUF_UPDATE as REFBUF_STATE,
            false,
            ext,
            false,
        );
        assert_eq!(
            out.gf_update_override,
            Some(INTNL_ARF_UPDATE as FRAME_UPDATE_TYPE)
        );
        assert!(out.refresh_frame.golden_frame);
        assert!(out.refresh_frame.bwd_ref_frame);
        assert!(out.refresh_frame.alt_ref_frame);
    }

    #[test]
    fn refresh_idx_and_ref_frames_mapping() {
        let pairs = [
            RefFrameMapPair {
                pyr_level: 1,
                disp_order: 0,
            },
            RefFrameMapPair {
                pyr_level: 1,
                disp_order: 16,
            },
            RefFrameMapPair {
                pyr_level: 2,
                disp_order: 8,
            },
            RefFrameMapPair {
                pyr_level: 3,
                disp_order: 4,
            },
            RefFrameMapPair {
                pyr_level: 4,
                disp_order: 2,
            },
            RefFrameMapPair {
                pyr_level: 4,
                disp_order: 6,
            },
            RefFrameMapPair {
                pyr_level: 4,
                disp_order: 10,
            },
            RefFrameMapPair {
                pyr_level: 4,
                disp_order: 12,
            },
        ];
        assert_eq!(get_free_ref_map_index(&pairs), INVALID_IDX);
        let skip = [INVALID_IDX; 8];
        let idx = get_refresh_idx(&pairs, false, &skip, false, 10);
        assert_eq!(idx, 4); // oldest non-level-1 frame (disp_order 2)
        assert_eq!(av1_get_refresh_ref_frame_map(1 << 4), 4);
        assert_eq!(av1_get_refresh_ref_frame_map(0), INVALID_IDX);

        let input = RefFramesInput {
            use_ext_ref_frame_map: false,
            use_ducky_rcl: false,
            ref_frame_list: [INVALID_IDX as i8; 8],
            is_one_pass_rt: false,
            parallel_intnl_arf_skip: None,
            is_parallel_encode: false,
            ref_idx_to_skip: INVALID_IDX,
            cur_update_type: LF_UPDATE as FRAME_UPDATE_TYPE,
        };
        let mapped = get_ref_frames(&pairs, 7, &input);
        assert_eq!(mapped[(GOLDEN_FRAME - LAST_FRAME) as usize], 0);
        assert_eq!(mapped[(ALTREF_FRAME - LAST_FRAME) as usize], 1);
        assert_eq!(mapped[(LAST_FRAME - LAST_FRAME) as usize], 5);
        assert_eq!(mapped[(BWDREF_FRAME - LAST_FRAME) as usize], 2);
    }

    #[test]
    fn framerate_and_flags_logic() {
        let mut ts = TimeStamps {
            first_ts_start: 0,
            prev_ts_start: 0,
            prev_ts_end: 0,
        };
        let upd = compute_adjusted_framerate(&mut ts, 0, 333333, 30.0, false, 0).unwrap();
        assert!((upd.new_framerate - 10000000.0 / 333333.0).abs() < 1e-9);
        assert_eq!(ts.prev_ts_end, 333333);

        let upd2 = compute_adjusted_framerate(&mut ts, 333333, 666666, 30.0, false, 1).unwrap();
        assert_eq!(upd2.apply_framerate, 30.0);

        let flags = update_frame_flags(
            FRAMEFLAGS_KEY as u32,
            false,
            RefreshFrameInfo {
                golden_frame: true,
                bwd_ref_frame: false,
                alt_ref_frame: true,
            },
            INTER_FRAME as FRAME_TYPE,
        );
        assert_eq!(flags, (FRAMEFLAGS_GOLDEN | FRAMEFLAGS_ALTREF) as u32);
        let flags = additional_frame_flags(flags, true, true, true);
        assert_ne!(flags & FRAMEFLAGS_INTRAONLY as u32, 0);
        assert_ne!(flags & FRAMEFLAGS_SWITCH as u32, 0);
        assert_ne!(flags & FRAMEFLAGS_ERROR_RESILIENT as u32, 0);
    }

    #[test]
    fn fpmt_concurrent_ppi_snap_and_clear_gf_src_offset() {
        use super::env::StrategyEnv;
        use std::sync::{Arc, Barrier};
        use std::thread;

        #[derive(Copy, Clone)]
        struct SendPtr<T>(*mut T);
        // SAFETY: Test-only wrapper used to share disjoint `AV1_PRIMARY` leaf slots
        // and thread-exclusive `AV1_COMP` allocations across two FPMT worker threads.
        unsafe impl<T> Send for SendPtr<T> {}

        // SAFETY: Zero-initialized `AV1_PRIMARY` and `AV1_COMP` are valid C-layout POD structs.
        let ppi_ptr: *mut AV1_PRIMARY = unsafe {
            let layout = std::alloc::Layout::new::<AV1_PRIMARY>();
            let p = std::alloc::alloc_zeroed(layout).cast::<AV1_PRIMARY>();
            assert!(!p.is_null());
            (*p).gf_group.size = 4;
            (*p).gf_group.update_type[0] = ARF_UPDATE as FRAME_UPDATE_TYPE;
            (*p).gf_group.src_offset[0] = 3;
            (*p).gf_group.src_offset[1] = 5;
            p
        };
        let alloc_cpi = |gf_idx: u8| -> *mut AV1_COMP {
            // SAFETY: Zero-initialized `AV1_COMP` is a valid C-layout POD struct.
            unsafe {
                let layout = std::alloc::Layout::new::<AV1_COMP>();
                let c = std::alloc::alloc_zeroed(layout).cast::<AV1_COMP>();
                assert!(!c.is_null());
                (*c).ppi = ppi_ptr;
                (*c).gf_frame_index = gf_idx;
                c
            }
        };
        let cpi0 = SendPtr(alloc_cpi(0));
        let cpi1 = SendPtr(alloc_cpi(1));
        let barrier = Arc::new(Barrier::new(2));
        let b1 = Arc::clone(&barrier);

        let t0 = thread::spawn(move || {
            let c0 = cpi0;
            // SAFETY: `c0.0` is exclusively owned by this thread; `(*c0.0).ppi` is live
            // until after both threads join and is accessed only via disjoint leaf fields.
            let mut env = unsafe { StrategyEnv::new(super::sp_cpi(c0.0)) };
            // SAFETY: Zero-initialized `EncodeFrameParams` is valid for test queries.
            let mut fp: EncodeFrameParams = unsafe { core::mem::zeroed() };
            barrier.wait();
            for _ in 0..16 {
                let QueryOut::PpiSnap(snap) = env.query(QueryOp::PpiSnap, &mut fp) else {
                    unreachable!()
                };
                assert_eq!(snap.gf_size, 4);
                assert_eq!(snap.gf_src_offset, 3);
                let QueryOut::Bool(dropped) = env.query(QueryOp::OverlaySourceDropped, &mut fp)
                else {
                    unreachable!()
                };
                assert!(!dropped);
            }
        });

        let t1 = thread::spawn(move || {
            let c1 = cpi1;
            // SAFETY: `c1.0` is exclusively owned by this thread; `ClearGfSrcOffset`
            // writes only `(*ppi).gf_group.src_offset[1]`, disjoint from thread 0's reads.
            let mut env = unsafe { StrategyEnv::new(super::sp_cpi(c1.0)) };
            // SAFETY: Zero-initialized `EncodeFrameParams` is valid for `ClearGfSrcOffset`.
            let mut fp: EncodeFrameParams = unsafe { core::mem::zeroed() };
            b1.wait();
            for _ in 0..16 {
                env.run(RunOp::ClearGfSrcOffset, &mut fp);
            }
        });

        t0.join().unwrap();
        t1.join().unwrap();

        // SAFETY: Both threads joined; deallocate the heap-allocated test structs.
        unsafe {
            assert_eq!((*ppi_ptr).gf_group.src_offset[1], 0);
            std::alloc::dealloc(cpi0.0.cast(), std::alloc::Layout::new::<AV1_COMP>());
            std::alloc::dealloc(cpi1.0.cast(), std::alloc::Layout::new::<AV1_COMP>());
            std::alloc::dealloc(ppi_ptr.cast(), std::alloc::Layout::new::<AV1_PRIMARY>());
        }
    }

    #[test]
    #[should_panic(expected = "encode_strategy: gf index OOB")]
    fn es_brw_gd0_oob_panics() {
        // Blocker #5 Rule A direct interpreter probe under `overflow-checks = false`.
        // SAFETY: Zeroed POD structs live until unwind.
        unsafe {
            let ppi: Box<AV1_PRIMARY> = {
                let l = std::alloc::Layout::new::<AV1_PRIMARY>();
                Box::from_raw(std::alloc::alloc_zeroed(l).cast())
            };
            let mut cpi: Box<AV1_COMP> = {
                let l = std::alloc::Layout::new::<AV1_COMP>();
                Box::from_raw(std::alloc::alloc_zeroed(l).cast())
            };
            cpi.ppi = (&raw const *ppi).cast_mut();
            let mut env = super::env::StrategyEnv::new(super::sp_cpi(&raw mut *cpi));
            let _ = super::env::es_brw(&mut env, super::env::B::GD0(usize::MAX));
        }
    }
}

#[cfg(test)]
mod bad_arguments {
    use super::env::{es_brw, B};
    use super::*;
    use crate::av1::encoder::encodeframe_utils::Arena;

    fn fx(a: &Arena) -> env::StrategyEnv<'_> {
        let (c, y) = (a.zeroed::<AV1_COMP>(1), a.zeroed::<YV12_BUFFER_CONFIG>(1));
        // SAFETY: arena allocations, valid when zeroed.
        unsafe {
            let p = a.zeroed::<AV1_PRIMARY>(1);
            (*c).ppi = p;
            (*c).common.seq_params = &raw mut (*p).seq_params;
            (*y).c2rust_unnamed.widths = [64, 32];
            (*y).c2rust_unnamed_0.heights = [64, 32];
            (*y).c2rust_unnamed_1.c2rust_unnamed.y_crop_width = 64;
            (*y).c2rust_unnamed_2.c2rust_unnamed.y_crop_height = 64;
            (*y).c2rust_unnamed_3.strides = [64, 32];
            (*y).c2rust_unnamed_4.buffers[0] = a.zeroed(4096);
            (*c).unscaled_source = y;
            env::StrategyEnv::new(env::sp_cpi(c))
        }
    }

    /// Each request is sent straight to the interpreter: the check must be there, not in the caller.
    macro_rules! rejects {
        ($($name:ident, $msg:literal, $body:expr;)*) => {$(
            #[test]
            #[should_panic(expected = $msg)]
            #[allow(unused_unsafe)] // Only some bodies dereference raw pointers.
            fn $name() {
                let a = Arena::default();
                // SAFETY: the arena outlives the environment built over it.
                unsafe { ($body)(&a) };
            }
        )*};
    }

    rejects! {
        ref_slot_past_map, "slot OOB", |a| {
            es_brw(&mut fx(a), B::Slot(8));
        };
        depth_without_lookahead, "es null", |a| {
            es_brw(&mut fx(a), B::LaDepth);
        };
        peek_without_lookahead, "es null", |a| {
            es_brw(&mut fx(a), B::PeekSrc(0));
        };
        entry_before_peek, "null source", |a| {
            es_brw(&mut fx(a), B::Ent(false));
        };
        reference_past_map, "es_brw null", |a| {
            let mut e = fx(a);
            e.state_mut().common.remapped_ref_idx[0] = 8;
            es_brw(&mut e, B::RefFlags(0));
        };
        grain_lookup_without_table, "es null", |a| {
            es_brw(&mut fx(a), B::FgLk(0, 1));
        };
        ticks_without_ratio, "null timestamp ratio", |a| {
            es_brw(&mut fx(a), B::Ticks(0));
        };
        second_arf_past_group, "gf index OOB", |a| {
            es_brw(&mut fx(a), B::Gop2Arf(250));
        };
        filtered_buf_past_group, "gf index OOB", |a| {
            es_brw(&mut fx(a), B::TfBuf(usize::MAX));
        };
    }
}
