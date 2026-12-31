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
use crate::av1::common::av1_common_int::{
    av1_num_planes, frame_is_intra_only, frame_is_sframe, get_ref_frame_buf,
};
use crate::av1::common::entropymode::av1_setup_past_independence;
use crate::av1::common::resize::av1_realloc_and_scale_if_required;
use crate::av1::encoder::aq_cyclicrefresh::av1_cyclic_refresh_update_parameters;
use crate::av1::encoder::encoder::{
    av1_apply_encoding_flags, av1_encode, av1_new_framerate, av1_set_frame_size,
    av1_set_mv_search_params, av1_set_screen_content_options, encode_show_existing_frame,
    get_frame_update_type, get_ref_frame_flags, has_no_stats_stage, init_ref_map_pair,
    is_lossless_requested, is_one_pass_rt_lag_params, is_one_pass_rt_params, is_psnr_calc_enabled,
    is_stat_generation_stage, ref_frame_priority_order, ticks_to_timebase_units,
    use_rtc_reference_structure_one_layer,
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
use crate::platform::c_assert;
use crate::types::*;
use ::core::ffi::c_char;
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
}

// SAFETY: `ptr` must point to an initialized `ExtRefreshFrameFlagsInfo`.
#[inline]
unsafe fn read_ext_refresh_flags(ptr: *const ExtRefreshFrameFlagsInfo) -> core::ExtRefreshFlags {
    core::ExtRefreshFlags {
        update_pending: (*ptr).update_pending,
        last_frame: (*ptr).last_frame,
        golden_frame: (*ptr).golden_frame,
        bwd_ref_frame: (*ptr).bwd_ref_frame,
        alt2_ref_frame: (*ptr).alt2_ref_frame,
        alt_ref_frame: (*ptr).alt_ref_frame,
    }
}

// SAFETY: `ptr` must point to an initialized `RTC_REF`.
#[inline]
unsafe fn read_rtc_ref_summary(ptr: *const RTC_REF) -> core::RtcRefSummary {
    core::RtcRefSummary {
        set_ref_frame_config: (*ptr).set_ref_frame_config != 0,
        non_reference_frame: (*ptr).non_reference_frame,
        ref_idx: (*ptr).ref_idx,
        refresh: (*ptr).refresh,
    }
}

// SAFETY: `rtc_ref` and `ext_refresh_frame_flags` must point to valid,
// initialized `RTC_REF` and `ExtRefreshFrameFlagsInfo` structs.
#[inline]
pub(crate) unsafe extern "C-unwind" fn is_frame_droppable(
    rtc_ref: *const RTC_REF,
    ext_refresh_frame_flags: *const ExtRefreshFrameFlagsInfo,
) -> i32 {
    core::is_frame_droppable(
        (*rtc_ref).set_ref_frame_config != 0,
        (*rtc_ref).non_reference_frame,
        read_ext_refresh_flags(ext_refresh_frame_flags),
    )
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid and initialized with
// `(*cpi).gf_frame_index` in bounds of `gf_group.layer_depth`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn get_current_frame_ref_type(cpi: *const AV1_COMP) -> i32 {
    let layer_depth = (*(*cpi).ppi).gf_group.layer_depth[(*cpi).gf_frame_index as usize];
    core::current_frame_ref_type(layer_depth)
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `refresh_frame` must be valid and writable
// (`refresh_frame` may be uninitialized on entry as all fields are written).
pub unsafe extern "C-unwind" fn av1_configure_buffer_updates(
    cpi: *mut AV1_COMP,
    refresh_frame: *mut RefreshFrameInfo,
    type_0: FRAME_UPDATE_TYPE,
    refbuf_state: REFBUF_STATE,
    force_refresh_all: i32,
) {
    let ext_flags = read_ext_refresh_flags(&raw const (*cpi).ext_flags.refresh_frame);
    let is_stat_gen = is_stat_generation_stage(cpi) != 0;
    let outcome = core::configure_buffer_updates(
        type_0,
        refbuf_state,
        force_refresh_all != 0,
        ext_flags,
        is_stat_gen,
    );
    (*cpi).rc.is_src_frame_alt_ref = outcome.is_src_frame_alt_ref;
    ptr::write(refresh_frame, outcome.refresh_frame);
    if let Some(update_type) = outcome.gf_update_override {
        let gf_idx = (*cpi).gf_frame_index as usize;
        (*(*cpi).ppi).gf_group.update_type[gf_idx] = update_type;
    }
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `frame_params` must be valid and
// initialized with `(*cpi).gf_frame_index` in bounds of `gf_group`.
unsafe fn choose_primary_ref_frame(
    cpi: *mut AV1_COMP,
    frame_params: *const EncodeFrameParams,
) -> i32 {
    let cm = &raw const (*cpi).common;
    let ppi = (*cpi).ppi;
    let gf_idx = (*cpi).gf_frame_index as usize;
    let current_ref_type = get_current_frame_ref_type(cpi);
    let wanted_fb_by_context = (*ppi).fb_of_context_type[current_ref_type as usize];
    match core::decide_primary_ref_frame(
        (*frame_params).frame_type,
        (*frame_params).error_resilient_mode != 0,
        (*cpi).ext_flags.use_primary_ref_none,
        (*cpi).use_ducky_encode != 0,
        (*ppi).gf_group.primary_ref_idx[gf_idx],
        (*cm).tiles.large_scale != 0,
        (*ppi).use_svc != 0 || (*ppi).rtc_ref.set_ref_frame_config != 0,
        wanted_fb_by_context,
        &(*cm).remapped_ref_idx,
    ) {
        core::PrimaryRefDecision::Fixed(idx) => idx,
        core::PrimaryRefDecision::UseSvc => av1_svc_primary_ref_frame(cpi),
    }
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid and initialized with
// `(*cpi).gf_frame_index` in bounds of `gf_group.frame_parallel_level`.
unsafe fn adjust_frame_rate(cpi: *mut AV1_COMP, ts_start: i64, ts_end: i64) {
    let ppi = (*cpi).ppi;
    let is_rt_or_svc_spatial = is_one_pass_rt_params(cpi) != 0
        || ((*ppi).use_svc != 0
            && (*ppi).rtc_ref.set_ref_frame_config != 0
            && (*cpi).svc.number_spatial_layers > 1);
    let frame_parallel_level = (*ppi).gf_group.frame_parallel_level[(*cpi).gf_frame_index as usize];
    let mut time_stamps = (*cpi).time_stamps;
    let update = core::compute_adjusted_framerate(
        &mut time_stamps,
        ts_start,
        ts_end,
        (*cpi).framerate,
        is_rt_or_svc_spatial,
        frame_parallel_level,
    );
    (*cpi).time_stamps = time_stamps;
    if let Some(update) = update {
        (*cpi).new_framerate = update.new_framerate;
        av1_new_framerate(cpi, update.apply_framerate);
    }
}

// SAFETY: `lookahead` must be a valid pointer to `lookahead_ctx` (or null if
// `up_to_index < 0` or handled by `av1_lookahead_peek`).
pub unsafe extern "C-unwind" fn is_forced_keyframe_pending(
    lookahead: *mut lookahead_ctx,
    up_to_index: i32,
    compressor_stage: COMPRESSOR_STAGE,
) -> i32 {
    for i in 0..=up_to_index {
        let e = av1_lookahead_peek(lookahead, i, compressor_stage);
        if e.is_null() {
            return -1;
        }
        if (*e).flags == AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t {
            return i;
        }
    }
    -1
}

// SAFETY: `cpi`, `(*cpi).ppi`, `flush`, `pop_lookahead`, `last_source`, and
// `show_frame` must be valid writable pointers; `(*cpi).gf_frame_index` must
// be in bounds of `gf_group`.
unsafe fn choose_frame_source(
    cpi: *mut AV1_COMP,
    flush: *mut i32,
    pop_lookahead: *mut i32,
    last_source: *mut *mut lookahead_entry,
    show_frame: *mut i32,
) -> *mut lookahead_entry {
    let cm = &raw mut (*cpi).common;
    let ppi = (*cpi).ppi;
    let gf_group = &raw const (*ppi).gf_group;
    let gf_idx = (*cpi).gf_frame_index as usize;
    let arf_src_offset = i32::from((*gf_group).arf_src_offset[gf_idx]);
    let is_stat_gen = is_stat_generation_stage(cpi) != 0;
    let forced_kf_pending = if arf_src_offset != 0 {
        is_forced_keyframe_pending((*ppi).lookahead, arf_src_offset, (*cpi).compressor_stage) != -1
    } else {
        false
    };
    let lookahead = (*ppi).lookahead;
    let lookahead_sz_and_pop = if !lookahead.is_null() {
        let rctx = &raw const (*lookahead).read_ctxs[(*cpi).compressor_stage as usize];
        Some(((*rctx).sz, (*rctx).pop_sz))
    } else {
        None
    };

    let plan = core::plan_frame_source(
        arf_src_offset,
        forced_kf_pending,
        (*cpi).oxcf.rc_cfg.mode as u32 == AOM_Q as u32,
        is_stat_gen,
        *flush,
        (*cpi).oxcf.kf_cfg.enable_keyframe_filtering,
        (*gf_group).update_type[gf_idx],
        lookahead_sz_and_pop,
        (*gf_group).src_offset[gf_idx],
    );

    *flush = plan.flush;
    *pop_lookahead = plan.pop_lookahead;
    *show_frame = plan.show_frame;

    if plan.show_frame != 0 {
        if (*cm).current_frame.frame_number > 0 {
            *last_source =
                av1_lookahead_peek(lookahead, plan.src_index - 1, (*cpi).compressor_stage);
        }
        av1_lookahead_peek(lookahead, plan.src_index, (*cpi).compressor_stage)
    } else {
        let source = av1_lookahead_peek(lookahead, plan.src_index, (*cpi).compressor_stage);
        if !source.is_null() {
            (*cm).showable_frame = 1;
        }
        source
    }
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid and initialized.
unsafe fn allow_show_existing(cpi: *const AV1_COMP, frame_flags: u32) -> i32 {
    let frame_number = (*cpi).common.current_frame.frame_number;
    if frame_number == 0 {
        return 0;
    }
    let lookahead_src = av1_lookahead_peek((*(*cpi).ppi).lookahead, 0, (*cpi).compressor_stage);
    let lookahead_flags = if lookahead_src.is_null() {
        None
    } else {
        Some((*lookahead_src).flags)
    };
    core::allow_show_existing(
        frame_number,
        lookahead_flags,
        (*cpi).oxcf.tool_cfg.error_resilient_mode,
        (*cpi).oxcf.kf_cfg.enable_sframe,
        (*cpi).rc.frames_to_key,
        frame_flags,
    )
}

pub extern "C-unwind" fn av1_get_refresh_ref_frame_map(refresh_frame_flags: i32) -> i32 {
    core::get_refresh_ref_frame_map(refresh_frame_flags)
}

// SAFETY: `cpi` and `(*cpi).ppi` must be valid, `ref_frame_map_pairs` must
// point to `REF_FRAMES` (8) initialized `RefFrameMapPair` entries, and
// `gf_index` must be in bounds of `gf_group`.
pub unsafe extern "C-unwind" fn av1_calc_refresh_idx_for_intnl_arf(
    cpi: *mut AV1_COMP,
    ref_frame_map_pairs: *mut RefFrameMapPair,
    gf_index: i32,
) -> i32 {
    let pairs = *(ref_frame_map_pairs as *const [RefFrameMapPair; 8]);
    let gf_group = &raw const (*(*cpi).ppi).gf_group;
    let enable_refresh_skip = is_one_pass_rt_params(cpi) == 0;
    core::calc_refresh_idx_for_intnl_arf(
        &pairs,
        &(*gf_group).skip_frame_refresh[gf_index as usize],
        enable_refresh_skip,
        (*gf_group).display_idx[gf_index as usize],
    )
}

// SAFETY: `cpi`, `(*cpi).ppi`, and `frame_params` must be valid and
// initialized; `ref_frame_map_pairs` must point to 8 initialized
// `RefFrameMapPair` entries; `gf_index` must be in bounds of `gf_group`.
pub unsafe extern "C-unwind" fn av1_get_refresh_frame_flags(
    cpi: *const AV1_COMP,
    frame_params: *const EncodeFrameParams,
    frame_update_type: FRAME_UPDATE_TYPE,
    gf_index: i32,
    cur_disp_order: i32,
    ref_frame_map_pairs: *mut RefFrameMapPair,
) -> i32 {
    let ppi = (*cpi).ppi;
    let gf_group = &raw const (*ppi).gf_group;
    let gf_idx = gf_index as usize;
    let pairs = *(ref_frame_map_pairs as *const [RefFrameMapPair; 8]);
    let rtc_ref = read_rtc_ref_summary(&raw const (*ppi).rtc_ref);
    let ext_flags = read_ext_refresh_flags(&raw const (*cpi).ext_flags.refresh_frame);
    let use_ducky_rcl = (*cpi).use_ducky_encode != 0
        && (*cpi).ducky_encode_info.frame_info.gop_mode as i32 == DUCKY_ENCODE_GOP_MODE_RCL as i32;
    let use_rtc_one_layer = use_rtc_reference_structure_one_layer(cpi) != 0;
    let enable_refresh_skip = is_one_pass_rt_params(cpi) == 0;
    core::get_refresh_frame_flags(
        (*gf_group).refbuf_state[gf_idx],
        (*frame_params).frame_type,
        (*frame_params).show_existing_frame != 0,
        &rtc_ref,
        ext_flags,
        use_ducky_rcl,
        (*gf_group).update_ref_idx[gf_idx],
        use_rtc_one_layer,
        &(*cpi).common.remapped_ref_idx,
        frame_update_type,
        &pairs,
        &(*gf_group).skip_frame_refresh[gf_idx],
        enable_refresh_skip,
        cur_disp_order,
    )
}

// SAFETY: `cpi`, `(*cpi).ppi`, `dest` (writable for `dest_size` bytes),
// `frame_input`, `frame_params`, and `frame_size` must be valid for the
// duration of encoding.
unsafe fn denoise_and_encode(
    cpi: *mut AV1_COMP,
    dest: *mut u8,
    dest_size: usize,
    frame_input: *mut EncodeFrameInput,
    frame_params: *const EncodeFrameParams,
    frame_size: *mut usize,
) -> i32 {
    let oxcf = &raw const (*cpi).oxcf;
    let cm = &raw mut (*cpi).common;
    let ppi = (*cpi).ppi;
    let gf_group = &raw mut (*ppi).gf_group;
    let gf_idx = (*cpi).gf_frame_index as i32;
    let update_type = get_frame_update_type(gf_group, gf_idx);
    let is_second_arf = av1_gop_is_second_arf(gf_group, gf_idx) != 0;
    let is_stat_gen = is_stat_generation_stage(cpi) != 0;
    let mut apply_filtering = core::initial_apply_filtering(
        av1_is_temporal_filter_on(oxcf) != 0,
        is_stat_gen,
        update_type,
        is_second_arf,
    );

    if apply_filtering {
        if (*frame_params).frame_type as i32 == KEY_FRAME as i32 {
            let allow_kf_filtering = (*oxcf).kf_cfg.enable_keyframe_filtering != 0
                && (*frame_params).show_existing_frame == 0
                && is_lossless_requested(&raw const (*oxcf).rc_cfg) == 0;
            if allow_kf_filtering {
                let mut y_noise_level = 0.0_f64;
                av1_estimate_noise_level(
                    (*frame_input).source,
                    &raw mut y_noise_level,
                    AOM_PLANE_Y,
                    AOM_PLANE_Y,
                    (*(*cm).seq_params).bit_depth as i32,
                    NOISE_ESTIMATION_EDGE_THRESHOLD,
                );
                apply_filtering = y_noise_level > 0.0_f64;
            } else {
                apply_filtering = false;
            }
            if apply_filtering {
                av1_setup_past_independence(cm as *mut AV1Common);
            }
        } else if is_second_arf {
            apply_filtering = (*cpi).sf.hl_sf.second_alt_ref_filtering != 0;
        }
    }

    let source_buffer = (*frame_input).source;
    (*cm).current_frame.frame_type = (*frame_params).frame_type;
    av1_set_frame_size(cpi, (*cm).width, (*cm).height);

    if apply_filtering {
        let mut show_existing_alt_ref = 0;
        let mut frame_diff = FRAME_DIFF { sum: 0, sse: 0 };
        let mut top_index = 0;
        let mut bottom_index = 0;
        let q_index = av1_rc_pick_q_and_bounds(
            cpi,
            (*oxcf).frm_dim_cfg.width,
            (*oxcf).frm_dim_cfg.height,
            gf_idx,
            &raw mut bottom_index,
            &raw mut top_index,
        );
        if update_type as i32 == KF_UPDATE as i32 || update_type as i32 == ARF_UPDATE as i32 {
            let tf_buf =
                av1_tf_info_get_filtered_buf(&raw mut (*ppi).tf_info, gf_idx, &raw mut frame_diff);
            if !tf_buf.is_null() {
                (*frame_input).source = tf_buf;
                show_existing_alt_ref = av1_check_show_filtered_frame(
                    tf_buf,
                    &raw mut frame_diff,
                    q_index,
                    (*(*cm).seq_params).bit_depth,
                    i32::from((*oxcf).algo_cfg.enable_overlay),
                    0,
                );
                if show_existing_alt_ref != 0 {
                    (*cm).showable_frame |= 1;
                } else {
                    (*cm).showable_frame = 0;
                }
            }
            if (*gf_group).frame_type[gf_idx as usize] as i32 != KEY_FRAME as i32 {
                (*ppi).show_existing_alt_ref = show_existing_alt_ref;
            }
        }
        if is_second_arf {
            let ret = aom_realloc_frame_buffer(
                &raw mut (*ppi).tf_info.tf_buf_second_arf,
                (*oxcf).frm_dim_cfg.width,
                (*oxcf).frm_dim_cfg.height,
                (*(*cm).seq_params).subsampling_x,
                (*(*cm).seq_params).subsampling_y,
                (*(*cm).seq_params).use_highbitdepth as i32,
                (*oxcf).border_in_pixels,
                (*cm).features.byte_alignment,
                ptr::null_mut(),
                None,
                ptr::null_mut(),
                (*cpi).alloc_pyramid,
                0,
            );
            if ret != 0 {
                aom_internal_error(
                    (*cm).error,
                    AOM_CODEC_MEM_ERROR,
                    b"Failed to allocate tf_buf_second_arf\0" as *const u8 as *const c_char,
                );
            }
            let tf_buf_second_arf = &raw mut (*ppi).tf_info.tf_buf_second_arf;
            let arf_src_index = i32::from((*gf_group).arf_src_offset[gf_idx as usize]);
            av1_temporal_filter(
                cpi,
                arf_src_index,
                gf_idx,
                &raw mut frame_diff,
                tf_buf_second_arf,
            );
            show_existing_alt_ref = av1_check_show_filtered_frame(
                tf_buf_second_arf,
                &raw mut frame_diff,
                q_index,
                (*(*cm).seq_params).bit_depth,
                1,
                1,
            );
            if show_existing_alt_ref != 0 {
                aom_extend_frame_borders_c(
                    tf_buf_second_arf as *mut yv12_buffer_config,
                    av1_num_planes(cm),
                );
                (*frame_input).source = tf_buf_second_arf;
            }
            (*cm).showable_frame |= 1;
        }
        if !(*source_buffer).metadata.is_null()
            && aom_copy_metadata_to_frame_buffer((*frame_input).source, (*source_buffer).metadata)
                != 0
        {
            aom_internal_error(
                (*cm).error,
                AOM_CODEC_MEM_ERROR,
                b"Failed to copy source metadata to the temporal filtered frame\0" as *const u8
                    as *const c_char,
            );
        }
    }

    (*cm).show_frame = (*frame_params).show_frame;
    if core::should_set_mv_params((*frame_params).frame_type, update_type) {
        av1_set_mv_search_params(cpi);
    }

    if gf_idx == 0 && !is_stat_gen {
        let use_ducky_rcl = (*cpi).use_ducky_encode != 0
            && (*cpi).ducky_encode_info.frame_info.gop_mode as i32
                == DUCKY_ENCODE_GOP_MODE_RCL as i32;
        if core::should_allow_tpl(
            (*oxcf).gf_cfg.lag_in_frames,
            (*oxcf).algo_cfg.enable_tpl_model,
            (*gf_group).size,
            (*frame_params).frame_type,
            update_type,
            use_ducky_rcl,
        ) {
            if (*cpi).skip_tpl_setup_stats == 0 {
                av1_tpl_preload_rc_estimate(cpi, frame_params);
                av1_tpl_setup_stats(cpi, 0, frame_params);
            }
        } else {
            av1_init_tpl_stats(&raw mut (*ppi).tpl_data);
        }
    }

    if av1_encode(cpi, dest, dest_size, frame_input, frame_params, frame_size)
        != AOM_CODEC_OK as i32
    {
        return AOM_CODEC_ERROR as i32;
    }

    if apply_filtering && is_psnr_calc_enabled(cpi) != 0 {
        (*cpi).source = av1_realloc_and_scale_if_required(
            cm,
            source_buffer,
            &raw mut (*cpi).scaled_source,
            (*cm).features.interp_filter,
            0,
            false,
            true,
            (*oxcf).border_in_pixels,
            (*cpi).alloc_pyramid,
        );
        (*cpi).unscaled_source = source_buffer;
    }
    AOM_CODEC_OK as i32
}

// SAFETY: `ref_frame_map_pairs` must point to 8 initialized `RefFrameMapPair`
// entries, `cpi` and `(*cpi).ppi` must be valid with `gf_index` in bounds of
// `gf_group`, and `remapped_ref_idx` must point to 8 writable `i32` slots.
pub unsafe extern "C-unwind" fn av1_get_ref_frames(
    ref_frame_map_pairs: *mut RefFrameMapPair,
    cur_frame_disp: i32,
    cpi: *const AV1_COMP,
    gf_index: i32,
    is_parallel_encode: i32,
    remapped_ref_idx: *mut i32,
) {
    let pairs = *(ref_frame_map_pairs as *const [RefFrameMapPair; 8]);
    let gf_group = &raw const (*(*cpi).ppi).gf_group;
    let gf_idx = gf_index as usize;
    let is_one_pass_rt = is_one_pass_rt_params(cpi) != 0;
    let parallel_intnl_arf_skip = if !is_one_pass_rt
        && gf_idx > 0
        && (*gf_group).frame_parallel_level[gf_idx] == 2
        && (*gf_group).frame_parallel_level[gf_idx - 1] == 1
        && (*gf_group).update_type[gf_idx - 1] as i32 == INTNL_ARF_UPDATE as i32
    {
        Some((*gf_group).skip_frame_as_ref[gf_idx])
    } else {
        None
    };

    let input = core::RefFramesInput {
        use_ext_ref_frame_map: (*gf_group).use_ext_ref_frame_map[gf_idx] != 0,
        use_ducky_rcl: (*cpi).use_ducky_encode != 0
            && (*cpi).ducky_encode_info.frame_info.gop_mode as i32
                == DUCKY_ENCODE_GOP_MODE_RCL as i32,
        ref_frame_list: (*gf_group).ref_frame_list[gf_idx],
        is_one_pass_rt,
        parallel_intnl_arf_skip,
        is_parallel_encode: is_parallel_encode != 0,
        ref_idx_to_skip: (*cpi).ref_idx_to_skip,
        cur_update_type: (*gf_group).update_type[gf_idx],
    };

    let mapped = core::get_ref_frames(&pairs, cur_frame_disp, &input);
    ptr::copy_nonoverlapping(mapped.as_ptr(), remapped_ref_idx, 8);
}

// SAFETY: `cpi`, `(*cpi).ppi`, `size`, `dest` (writable for `dest_size` bytes),
// `frame_flags`, `time_stamp`, `time_end`, `timestamp_ratio`, and
// `pop_lookahead` must be valid for the call.
pub unsafe extern "C-unwind" fn av1_encode_strategy(
    cpi: *mut AV1_COMP,
    size: *mut usize,
    dest: *mut u8,
    dest_size: usize,
    frame_flags: *mut u32,
    time_stamp: *mut i64,
    time_end: *mut i64,
    timestamp_ratio: *const aom_rational64_t,
    pop_lookahead: *mut i32,
    mut flush: i32,
) -> i32 {
    let oxcf = &raw mut (*cpi).oxcf;
    let cm = &raw mut (*cpi).common;
    let ppi = (*cpi).ppi;
    let gf_group = &raw mut (*ppi).gf_group;
    let ext_flags = &raw mut (*cpi).ext_flags;
    let gf_cfg = &raw mut (*oxcf).gf_cfg;

    let mut frame_input = core::zero_frame_input();
    let mut frame_params = core::zero_frame_params();
    let mut frame_size = 0_usize;

    if flush == 0 {
        let srcbuf_size = av1_lookahead_depth((*ppi).lookahead, (*cpi).compressor_stage);
        let pop_size = av1_lookahead_pop_sz((*ppi).lookahead, (*cpi).compressor_stage);
        if srcbuf_size < pop_size {
            return -1;
        }
    }
    if av1_lookahead_peek((*ppi).lookahead, 0, (*cpi).compressor_stage).is_null() {
        if flush != 0
            && (*oxcf).pass as u32 == AOM_RC_FIRST_PASS as u32
            && (*ppi).twopass.first_pass_done == 0
        {
            av1_end_first_pass(cpi);
            (*ppi).twopass.first_pass_done = 1;
        }
        return -1;
    }

    if has_no_stats_stage(cpi) != 0 && is_one_pass_rt_lag_params(cpi) == 0 {
        core::clamp_no_stats_pyr_heights(&mut *gf_cfg);
    }

    alloc_mb_mode_info_buffers(cpi);
    (*cpi).cb_delta_rdmult_enabled = 0;
    (*cpi).skip_tpl_setup_stats = 0;

    if (*oxcf).pass as u32 != AOM_RC_FIRST_PASS as u32 {
        let tpl_data = &raw mut (*ppi).tpl_data;
        if (*tpl_data).tpl_stats_pool[0].is_null() {
            av1_setup_tpl_buffers(
                ppi,
                &raw mut (*cm).mi_params,
                (*oxcf).frm_dim_cfg.width,
                (*oxcf).frm_dim_cfg.height,
                0,
                (*oxcf).gf_cfg.lag_in_frames,
            );
        }
    }

    (*cpi).twopass_frame.this_frame = ptr::null();
    let use_one_pass_rt_params = is_one_pass_rt_params(cpi);
    let is_stat_gen = is_stat_generation_stage(cpi) != 0;
    if use_one_pass_rt_params == 0 && !is_stat_gen {
        if (*gf_group).frame_parallel_level[(*cpi).gf_frame_index as usize] > 0 {
            (*cpi).rc.frame_level_rate_correction_factors = (*ppi).p_rc.rate_correction_factors;
        }
        (*cpi).mv_stats = (*ppi).mv_stats;
        av1_get_second_pass_params(cpi, &raw mut frame_params, *frame_flags);
    }

    if !is_stat_gen {
        let gf_idx = (*cpi).gf_frame_index as usize;
        let update_type = (*gf_group).update_type[gf_idx];
        let allow_se = allow_show_existing(cpi, *frame_flags);
        frame_params.show_existing_frame = core::compute_show_existing_frame(
            update_type,
            (*gf_group).refbuf_state[gf_idx],
            (*ppi).show_existing_alt_ref,
            allow_se,
        );

        if (*oxcf).rc_cfg.drop_frames_water_mark != 0
            && (update_type as i32 == OVERLAY_UPDATE as i32
                || update_type as i32 == INTNL_OVERLAY_UPDATE as i32)
        {
            let dropped = core::check_overlay_source_dropped(
                gf_idx,
                ::core::slice::from_raw_parts(
                    (&raw const (*gf_group).update_type).cast::<FRAME_UPDATE_TYPE>(),
                    gf_idx + 1,
                ),
                ::core::slice::from_raw_parts(
                    (&raw const (*gf_group).display_idx).cast::<i32>(),
                    gf_idx + 1,
                ),
                ::core::slice::from_raw_parts(
                    (&raw const (*gf_group).is_frame_dropped).cast::<bool>(),
                    gf_idx + 1,
                ),
            );
            if dropped {
                frame_params.show_existing_frame = 0;
                c_assert!(
                    !(*cpi).is_dropped_frame,
                    c"!cpi->is_dropped_frame",
                    c"upstream/aom/av1/encoder/encode_strategy.c",
                    1426,
                    c"av1_encode_strategy"
                );
                (*cpi).is_dropped_frame = true;
            }
        }
        if update_type as i32 == OVERLAY_UPDATE as i32 {
            (*ppi).show_existing_alt_ref = 0;
        }
    } else {
        frame_params.show_existing_frame = 0;
    }

    let source;
    let mut last_source = ptr::null_mut();
    if frame_params.show_existing_frame != 0 {
        source = av1_lookahead_peek((*ppi).lookahead, 0, (*cpi).compressor_stage);
        *pop_lookahead = 1;
        frame_params.show_frame = 1;
    } else {
        source = choose_frame_source(
            cpi,
            &raw mut flush,
            pop_lookahead,
            &raw mut last_source,
            &raw mut frame_params.show_frame,
        );
    }
    if source.is_null() {
        if flush != 0
            && (*oxcf).pass as u32 == AOM_RC_FIRST_PASS as u32
            && (*ppi).twopass.first_pass_done == 0
        {
            av1_end_first_pass(cpi);
            (*ppi).twopass.first_pass_done = 1;
        }
        return -1;
    }

    (*gf_group).src_offset[(*cpi).gf_frame_index as usize] = 0;
    frame_input.source = &raw mut (*source).img;
    if ((*ppi).use_svc != 0 || (*cpi).rc.prev_frame_is_dropped != 0) && !last_source.is_null() {
        av1_svc_set_last_source(cpi, &raw mut frame_input, &raw mut (*last_source).img);
    } else {
        frame_input.last_source = if !last_source.is_null() {
            &raw mut (*last_source).img
        } else {
            ptr::null_mut()
        };
    }

    frame_input.ts_duration = (*source).ts_end - (*source).ts_start;
    (*cpi).unfiltered_source = frame_input.source;
    *time_stamp = (*source).ts_start;
    *time_end = (*source).ts_end;
    if (*source).ts_start < (*cpi).time_stamps.first_ts_start {
        (*cpi).time_stamps.first_ts_start = (*source).ts_start;
        (*cpi).time_stamps.prev_ts_end = (*source).ts_start;
    }

    av1_apply_encoding_flags(cpi, (*source).flags);
    *frame_flags = if (*source).flags & AOM_EFLAG_FORCE_KF as aom_enc_frame_flags_t != 0 {
        FRAMEFLAGS_KEY as u32
    } else {
        0
    };
    if frame_params.show_frame != 0 {
        adjust_frame_rate(cpi, (*source).ts_start, (*source).ts_end);
    }

    if frame_params.show_existing_frame == 0 {
        if !(*cpi).film_grain_table.is_null() {
            (*(*cm).cur_frame).film_grain_params_present = aom_film_grain_table_lookup(
                (*cpi).film_grain_table,
                *time_stamp,
                *time_end,
                0,
                &raw mut (*cm).film_grain_params,
            ) as u8;
        } else {
            (*(*cm).cur_frame).film_grain_params_present =
                (*(*cm).seq_params).film_grain_params_present;
        }
        let pts64 = ticks_to_timebase_units(timestamp_ratio, *time_stamp) as i64;
        if pts64 < 0 || pts64 > u32::MAX as i64 {
            return AOM_CODEC_ERROR as i32;
        }
        (*cm).frame_presentation_time = pts64 as u32;
    }

    if use_one_pass_rt_params != 0 {
        av1_get_one_pass_rt_params(
            cpi,
            &raw mut frame_params.frame_type,
            &raw mut frame_input,
            *frame_flags,
        );
        if use_rtc_reference_structure_one_layer(cpi) != 0 {
            av1_set_rtc_reference_structure_one_layer(cpi, i32::from((*cpi).gf_frame_index == 0));
        }
    } else if is_one_pass_rt_lag_params(cpi) != 0 && (*oxcf).rc_cfg.mode as u32 == AOM_CBR as u32 {
        let gf_idx = (*cpi).gf_frame_index as usize;
        let cur_update_type = (*gf_group).update_type[gf_idx];
        let target = if cur_update_type as i32 == KF_UPDATE as i32 {
            av1_calc_iframe_target_size_one_pass_cbr(cpi)
        } else {
            av1_calc_pframe_target_size_one_pass_cbr(cpi, cur_update_type)
        };
        (*gf_group).bit_allocation[gf_idx] = target;
        av1_rc_set_frame_target(cpi, target, (*cm).width, (*cm).height);
        (*cpi).rc.base_frame_target = target;
    }

    let frame_update_type = get_frame_update_type(gf_group, (*cpi).gf_frame_index as i32);
    if frame_params.show_existing_frame != 0 && frame_params.frame_type as i32 != KEY_FRAME as i32 {
        frame_params.frame_type = INTER_FRAME as i32 as FRAME_TYPE;
    }
    frame_params.speed = (*oxcf).speed;

    let is_stat_gen = is_stat_generation_stage(cpi) != 0;
    let no_stats = has_no_stats_stage(cpi) != 0;
    if use_one_pass_rt_params == 0 && (is_stat_gen || no_stats) {
        frame_params.frame_type = core::resolve_non_rt_frame_type(
            frame_params.frame_type,
            (*cm).current_frame.frame_number,
            (*oxcf).kf_cfg.key_freq_max,
            *frame_flags,
            frame_update_type,
            is_stat_gen,
        );
    }

    if no_stats && (*oxcf).q_cfg.aq_mode as i32 == CYCLIC_REFRESH_AQ as i32 {
        av1_cyclic_refresh_update_parameters(cpi);
    } else if is_stat_gen {
        (*cpi).td.mb.e_mbd.lossless[0] = is_lossless_requested(&raw mut (*oxcf).rc_cfg);
    }

    if !is_stat_gen {
        core::apply_ext_overrides(&mut (*cm).features, &mut frame_params, &mut *ext_flags);
    }

    let force_refresh_all = core::force_refresh_all_flag(
        frame_params.frame_type,
        frame_params.show_frame,
        frame_params.show_existing_frame,
    );
    av1_configure_buffer_updates(
        cpi,
        &raw mut frame_params.refresh_frame,
        frame_update_type,
        (*gf_group).refbuf_state[(*cpi).gf_frame_index as usize],
        force_refresh_all,
    );

    if !is_stat_gen {
        let mut ref_frame_buf = [ptr::null::<YV12_BUFFER_CONFIG>(); 7];
        let mut ref_frame_map_pairs = [RefFrameMapPair {
            pyr_level: 0,
            disp_order: 0,
        }; 8];
        init_ref_map_pair(cpi, ref_frame_map_pairs.as_mut_ptr());
        let gf_idx = (*cpi).gf_frame_index as usize;
        let order_offset = i32::from((*gf_group).arf_src_offset[gf_idx]);
        let cur_frame_disp = (*cm)
            .current_frame
            .frame_number
            .wrapping_add(order_offset as u32) as i32;

        if (*gf_group).frame_parallel_level[gf_idx] == 0 {
            if !(*ext_flags).refresh_frame.update_pending {
                av1_get_ref_frames(
                    ref_frame_map_pairs.as_mut_ptr(),
                    cur_frame_disp,
                    cpi,
                    gf_idx as i32,
                    1,
                    (*cm).remapped_ref_idx.as_mut_ptr(),
                );
            } else if (*ppi).rtc_ref.set_ref_frame_config != 0
                || use_rtc_reference_structure_one_layer(cpi) != 0
            {
                for i in 0..INTER_REFS_PER_FRAME as usize {
                    (*cm).remapped_ref_idx[i] = (*ppi).rtc_ref.ref_idx[i];
                }
            }
        }

        let mut has_ref_frames = false;
        for i in 0..INTER_REFS_PER_FRAME as usize {
            let ref_frame = get_ref_frame_buf(cm, ref_frame_priority_order[i]);
            if !ref_frame.is_null() {
                ref_frame_buf[i] = &raw const (*ref_frame).buf;
                has_ref_frames = true;
            }
        }
        if !has_ref_frames
            && (frame_params.frame_type as i32 == INTER_FRAME as i32
                || frame_params.frame_type as i32 == S_FRAME as i32)
        {
            return AOM_CODEC_ERROR as i32;
        }

        frame_params.ref_frame_flags = get_ref_frame_flags(
            &raw mut (*cpi).sf,
            is_one_pass_rt_params(cpi),
            ref_frame_buf.as_mut_ptr(),
            (*ext_flags).ref_frame_flags,
        );
        if (*gf_group).is_frame_non_ref[gf_idx] {
            frame_params.primary_ref_frame = PRIMARY_REF_NONE;
        } else {
            frame_params.primary_ref_frame = choose_primary_ref_frame(cpi, &raw const frame_params);
        }
        frame_params.order_offset = order_offset;

        if !(*cpi).refresh_idx_available {
            frame_params.refresh_frame_flags = av1_get_refresh_frame_flags(
                cpi,
                &raw const frame_params,
                frame_update_type,
                gf_idx as i32,
                cur_frame_disp,
                ref_frame_map_pairs.as_mut_ptr(),
            );
        } else {
            c_assert!(
                (*cpi).ref_refresh_index != -1,
                c"cpi->ref_refresh_index != INVALID_IDX",
                c"upstream/aom/av1/encoder/encode_strategy.c",
                1680,
                c"av1_encode_strategy"
            );
            frame_params.refresh_frame_flags = 1 << (*cpi).ref_refresh_index;
        }
        if (*gf_group).is_frame_non_ref[gf_idx] {
            frame_params.refresh_frame_flags = 0;
        }

        frame_params.existing_fb_idx_to_show = if frame_params.show_existing_frame != 0 {
            let mut slot_orders = [None; 8];
            for (frame, slot) in slot_orders.iter_mut().enumerate() {
                let buf = (*cm).ref_frame_map[frame];
                if !buf.is_null() {
                    *slot = Some((*buf).display_order_hint as i32);
                }
            }
            core::find_existing_fb_idx_to_show(&slot_orders, cur_frame_disp)
        } else {
            INVALID_IDX
        };
    }

    frame_params.remapped_ref_idx = (*cm).remapped_ref_idx;
    (*cpi).td.mb.delta_qindex = 0;
    (*cpi).td.mb.rdmult_delta_qindex = 0;
    if frame_params.show_existing_frame == 0 {
        (*cm).quant_params.using_qmatrix = (*oxcf).q_cfg.using_qm;
    }

    let is_intra_frame = frame_params.frame_type as i32 == KEY_FRAME as i32
        || frame_params.frame_type as i32 == INTRA_ONLY_FRAME as i32;
    if !is_stat_gen
        && ((*oxcf).pass as u32 == AOM_RC_ONE_PASS as u32
            || (*oxcf).pass as u32 >= AOM_RC_SECOND_PASS as u32)
        && is_intra_frame
    {
        av1_set_screen_content_options(cpi, &raw mut (*cm).features);
    }

    let encode_res = if has_no_stats_stage(cpi) != 0
        && (*oxcf).mode as i32 == REALTIME as i32
        && (*gf_cfg).lag_in_frames == 0
    {
        av1_encode(
            cpi,
            dest,
            dest_size,
            &raw mut frame_input,
            &raw mut frame_params,
            &raw mut frame_size,
        )
    } else {
        denoise_and_encode(
            cpi,
            dest,
            dest_size,
            &raw mut frame_input,
            &raw mut frame_params,
            &raw mut frame_size,
        )
    };
    if encode_res != AOM_CODEC_OK as i32 {
        return AOM_CODEC_ERROR as i32;
    }

    if is_psnr_calc_enabled(cpi) != 0 && (*cpi).sf.rt_sf.use_rtc_tf != 0 {
        c_assert!(
            (*cpi).orig_source.buffer_alloc_sz > 0,
            c"cpi->orig_source.buffer_alloc_sz > 0",
            c"upstream/aom/av1/encoder/encode_strategy.c",
            1748,
            c"av1_encode_strategy"
        );
        (*cpi).source = &raw mut (*cpi).orig_source;
    }

    if is_stat_generation_stage(cpi) == 0 {
        let updated = core::update_frame_flags(
            *frame_flags,
            encode_show_existing_frame(cm) != 0,
            (*cpi).refresh_frame,
            (*cm).current_frame.frame_type,
        );
        *frame_flags = core::additional_frame_flags(
            updated,
            frame_is_intra_only(cm) != 0,
            frame_is_sframe(cm) != 0,
            (*cm).features.error_resilient_mode,
        );
    }

    *size = frame_size;
    if *size > 0 {
        (*cpi).droppable = is_frame_droppable(
            &raw const (*ppi).rtc_ref,
            &raw const (*ext_flags).refresh_frame,
        );
    }

    if *size > 0
        && ((*ppi).use_svc != 0 || (*oxcf).rc_cfg.drop_frames_water_mark > 0)
        && (*cpi).svc.spatial_layer_id == (*cpi).svc.number_spatial_layers - 1
        && (*cpi).svc.temporal_layer_id == 0
        && (*(*cpi).unscaled_source)
            .c2rust_unnamed
            .c2rust_unnamed
            .y_width
            == (*cpi)
                .svc
                .source_last_TL0
                .c2rust_unnamed
                .c2rust_unnamed
                .y_width
        && (*(*cpi).unscaled_source)
            .c2rust_unnamed_0
            .c2rust_unnamed
            .y_height
            == (*cpi)
                .svc
                .source_last_TL0
                .c2rust_unnamed_0
                .c2rust_unnamed
                .y_height
    {
        aom_yv12_copy_y_c(
            (*cpi).unscaled_source,
            &raw mut (*cpi).svc.source_last_TL0,
            1,
        );
        aom_yv12_copy_u_c(
            (*cpi).unscaled_source,
            &raw mut (*cpi).svc.source_last_TL0,
            1,
        );
        aom_yv12_copy_v_c(
            (*cpi).unscaled_source,
            &raw mut (*cpi).svc.source_last_TL0,
            1,
        );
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
}
