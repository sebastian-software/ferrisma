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

// Ported from upstream/aom/av1/decoder/decodemv.c.
// Mode, motion-vector, segmentation, delta-q/lf, palette, and tx-type decoding
// logic runs in safe Rust inside `mod core`; only narrow raw-pointer shims at
// the `AV1_COMMON`/`MACROBLOCKD`/`MB_MODE_INFO` boundary cross `unsafe`.

use crate::aom::aom_codec::{aom_internal_error, aom_merge_corrupted_flag};
use crate::aom_dsp::bitreader::reader_parts;
use crate::av1::common::av1_common_int::{
    av1_num_planes, frame_is_intra_only, get_mi_grid_idx, get_ref_scale_factors_const,
    get_y_mode_cdf,
};
use crate::av1::common::blockd::{
    av1_allow_palette, has_second_ref, have_nearmv_in_inter_mode, is_inter_block,
    is_inter_compound_mode, is_interintra_allowed, is_intrabc_block,
    is_motion_variation_allowed_bsize, motion_mode_allowed,
};
use crate::av1::common::cfl::{is_cfl_allowed, store_cfl_required};
use crate::av1::common::common_data::{mi_size_high, mi_size_wide, size_group_lookup};
use crate::av1::common::filter::av1_broadcast_interp_filter;
use crate::av1::common::mv::core::gm_get_motion_vector;
use crate::av1::common::mvref_common::{
    av1_collect_neighbors_ref_counts, av1_copy_frame_mvs, av1_findSamples, av1_find_best_ref_mvs,
    av1_find_mv_refs, av1_find_ref_dv, av1_is_dv_valid, av1_mode_context_analyzer,
    av1_ref_frame_type, av1_selectSamples,
};
use crate::av1::common::pred_common::{
    av1_get_comp_reference_type_context, av1_get_intra_inter_context, av1_get_palette_cache,
    av1_get_palette_mode_ctx, av1_get_pred_cdf_comp_bwdref_p, av1_get_pred_cdf_comp_bwdref_p1,
    av1_get_pred_cdf_comp_ref_p, av1_get_pred_cdf_comp_ref_p1, av1_get_pred_cdf_comp_ref_p2,
    av1_get_pred_cdf_single_ref_p1, av1_get_pred_cdf_single_ref_p2, av1_get_pred_cdf_single_ref_p3,
    av1_get_pred_cdf_single_ref_p4, av1_get_pred_cdf_single_ref_p5, av1_get_pred_cdf_single_ref_p6,
    av1_get_pred_cdf_uni_comp_ref_p, av1_get_pred_cdf_uni_comp_ref_p1,
    av1_get_pred_cdf_uni_comp_ref_p2, av1_get_pred_context_seg_id,
    av1_get_pred_context_switchable_interp, av1_get_reference_mode_context,
    av1_get_skip_mode_context, av1_get_skip_txfm_context, av1_get_spatial_seg_pred,
    get_comp_group_idx_context, get_comp_index_context,
};
use crate::av1::common::reconinter::{
    av1_count_overlappable_neighbors, av1_is_interp_needed, is_any_masked_compound_used,
    set_default_interp_filters,
};
use crate::av1::common::reconintra::{av1_allow_intrabc, av1_filter_intra_allowed};
use crate::av1::common::seg_common::set_segment_id;
use crate::av1::common::warped_motion::av1_find_projection;
use crate::av1::decoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::aom_dsp::bitreader::{read_bit, read_cdf, read_literal};
    use crate::aom_dsp::prob::update_cdf_slice;
    use crate::aom_ports::bitops::aom_ceil_log2;
    use crate::av1::common::blockd::{
        av1_get_ext_tx_set_type, av1_num_ext_tx_set, compound_ref0_mode, compound_ref1_mode,
        get_ext_tx_set, get_ext_tx_types, get_uv_mode, have_nearmv_in_inter_mode,
        is_comp_ref_allowed, is_inter_compound_mode,
    };
    use crate::av1::common::common_data::txsize_sqr_map;
    use crate::av1::common::entropymode::av1_ext_tx_inv;
    use crate::av1::common::entropymv::{mv_joint_horizontal, mv_joint_vertical};
    use crate::av1::common::mv::core::integer_mv_precision;
    use crate::av1::common::mv::kZeroMv;
    use crate::av1::common::pred_common::av1_get_palette_bsize_ctx;
    use crate::av1::common::reconinter::{av1_is_wedge_used, is_interinter_compound_used};
    use crate::av1::common::reconintra::{av1_is_directional_mode, av1_use_angle_delta};
    use crate::platform::c_assert;
    use crate::types::*;

    pub(super) struct SymbolReader<'a> {
        ec: &'a mut OdEcDecCore,
        buf: &'a [u8],
        allow_update_cdf: bool,
    }

    impl<'a> SymbolReader<'a> {
        #[inline]
        pub(super) fn new(ec: &'a mut OdEcDecCore, buf: &'a [u8], allow_update_cdf: bool) -> Self {
            Self {
                ec,
                buf,
                allow_update_cdf,
            }
        }

        #[inline]
        pub(super) fn read_bit(&mut self) -> i32 {
            read_bit(self.ec, self.buf)
        }

        #[inline]
        pub(super) fn read_literal(&mut self, bits: i32) -> i32 {
            read_literal(self.ec, self.buf, bits)
        }

        #[inline]
        pub(super) fn read_symbol(&mut self, cdf: &mut [aom_cdf_prob], nsymbs: usize) -> i32 {
            let ret = read_cdf(self.ec, self.buf, &cdf[..nsymbs]);
            if self.allow_update_cdf {
                update_cdf_slice(&mut cdf[..=nsymbs], ret as i8, nsymbs);
            }
            ret
        }
    }

    #[inline]
    pub(super) fn seg_active(
        seg: &segmentation,
        segment_id: u8,
        feature: SEG_LVL_FEATURES,
    ) -> bool {
        seg.enabled != 0
            && (seg.feature_mask[segment_id as usize] & (1u32 << (feature as u32))) != 0
    }

    #[inline]
    pub(super) fn seg_data(seg: &segmentation, segment_id: i32, feature: SEG_LVL_FEATURES) -> i32 {
        seg.feature_data[segment_id as usize][feature as usize] as i32
    }

    #[inline]
    pub(super) fn read_intra_mode(
        reader: &mut SymbolReader<'_>,
        cdf: &mut [aom_cdf_prob],
    ) -> PREDICTION_MODE {
        reader.read_symbol(cdf, INTRA_MODES as usize) as PREDICTION_MODE
    }

    #[inline]
    pub(super) fn read_angle_delta(reader: &mut SymbolReader<'_>, cdf: &mut [aom_cdf_prob]) -> i32 {
        reader.read_symbol(cdf, 2 * 3 + 1) - MAX_ANGLE_DELTA
    }

    #[inline]
    pub(super) fn read_intra_mode_uv(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        cfl_allowed: CFL_ALLOWED_TYPE,
        y_mode: PREDICTION_MODE,
    ) -> UV_PREDICTION_MODE {
        let nsymbs = (UV_INTRA_MODES as i32 - i32::from(cfl_allowed == 0)) as usize;
        reader.read_symbol(
            &mut ec_ctx.uv_mode_cdf[cfl_allowed as usize][y_mode as usize],
            nsymbs,
        ) as UV_PREDICTION_MODE
    }

    pub(super) fn read_cfl_alphas(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
    ) -> (u8, i8) {
        let joint_sign = reader.read_symbol(
            &mut ec_ctx.cfl_sign_cdf,
            (CFL_SIGNS as usize) * (CFL_SIGNS as usize) - 1,
        ) as i8;
        let mut idx: u8 = 0;
        let u_sign = ((joint_sign as i32 + 1) * 11) >> 5;
        if u_sign != CFL_SIGN_ZERO as i32 {
            let cdf_u =
                &mut ec_ctx.cfl_alpha_cdf[(joint_sign as i32 + 1 - CFL_SIGNS as i32) as usize];
            idx =
                ((reader.read_symbol(cdf_u, 1 << 4) as u8 as i32) << CFL_ALPHABET_SIZE_LOG2) as u8;
        }
        let v_sign = joint_sign as i32 + 1 - CFL_SIGNS as i32 * u_sign;
        if v_sign != CFL_SIGN_ZERO as i32 {
            let cdf_v = &mut ec_ctx.cfl_alpha_cdf
                [(v_sign * CFL_SIGNS as i32 + u_sign - CFL_SIGNS as i32) as usize];
            idx = (idx as i32 + reader.read_symbol(cdf_v, 1 << 4) as u8 as i32) as u8;
        }
        (idx, joint_sign)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn read_cdef_step(
        reader: &mut SymbolReader<'_>,
        coded_lossless: bool,
        allow_intrabc: bool,
        cdef_bits: i32,
        mib_size: i32,
        sb_size: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        skip_txfm: u8,
        cdef_transmitted: &mut [bool; 4],
    ) -> Option<(i32, i32, i8)> {
        if coded_lossless {
            return None;
        }
        if allow_intrabc {
            c_assert!(
                cdef_bits == 0,
                c"cm->cdef_info.cdef_bits == 0",
                c"upstream/aom/av1/decoder/decodemv.c",
                44,
                c"read_cdef"
            );
            return None;
        }
        let sb_mask = mib_size - 1;
        if (mi_row & sb_mask) == 0 && (mi_col & sb_mask) == 0 {
            *cdef_transmitted = [false; 4];
        }
        let cdef_size = 1 << (6 - MI_SIZE_LOG2);
        let cdef_unit_row = i32::from((mi_row & cdef_size) != 0);
        let cdef_unit_col = i32::from((mi_col & cdef_size) != 0);
        let index = if sb_size as i32 == BLOCK_128X128 as i32 {
            (cdef_unit_col + 2 * cdef_unit_row) as usize
        } else {
            0
        };
        if !cdef_transmitted[index] && skip_txfm == 0 {
            let first_block_mask = !(cdef_size - 1);
            let strength = reader.read_literal(cdef_bits) as i8;
            cdef_transmitted[index] = true;
            Some((
                mi_row & first_block_mask,
                mi_col & first_block_mask,
                strength,
            ))
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn read_delta_val(
        reader: &mut SymbolReader<'_>,
        cdf: &mut [aom_cdf_prob],
        small_limit: i32,
        bsize: BLOCK_SIZE,
        sb_size: BLOCK_SIZE,
        mib_size: i32,
        skip_txfm: u8,
        mi_row: i32,
        mi_col: i32,
    ) -> i32 {
        let read_flag = (mi_col & (mib_size - 1)) == 0 && (mi_row & (mib_size - 1)) == 0;
        if (bsize as i32 != sb_size as i32 || skip_txfm == 0) && read_flag {
            let mut abs_val = reader.read_symbol(cdf, 4);
            if abs_val >= small_limit {
                let rem_bits = reader.read_literal(3) + 1;
                let thr = (1 << rem_bits) + 1;
                abs_val = reader.read_literal(rem_bits) + thr;
            }
            let sign = if abs_val != 0 { reader.read_bit() } else { 1 };
            if sign != 0 {
                -abs_val
            } else {
                abs_val
            }
        } else {
            0
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn read_delta_q_params(
        reader: &mut SymbolReader<'_>,
        ec_ctx: &mut FRAME_CONTEXT,
        delta_q_info: &DeltaQInfo,
        num_planes: i32,
        bsize: BLOCK_SIZE,
        sb_size: BLOCK_SIZE,
        mib_size: i32,
        skip_txfm: u8,
        mi_row: i32,
        mi_col: i32,
        current_base_qindex: &mut i32,
        delta_lf: &mut [i8; 4],
        delta_lf_from_base: &mut i8,
        mbmi_delta_lf: &mut [i8; 4],
        mbmi_delta_lf_from_base: &mut i8,
    ) {
        if delta_q_info.delta_q_present_flag == 0 {
            return;
        }
        let dq = read_delta_val(
            reader,
            &mut ec_ctx.delta_q_cdf,
            DELTA_Q_SMALL,
            bsize,
            sb_size,
            mib_size,
            skip_txfm,
            mi_row,
            mi_col,
        );
        *current_base_qindex = clamp(
            *current_base_qindex + dq * delta_q_info.delta_q_res,
            1,
            MAXQ,
        );
        if delta_q_info.delta_lf_present_flag != 0 {
            if delta_q_info.delta_lf_multi != 0 {
                let frame_lf_count = if num_planes > 1 {
                    FRAME_LF_COUNT
                } else {
                    FRAME_LF_COUNT - 2
                } as usize;
                for lf_id in 0..frame_lf_count {
                    let dlf = read_delta_val(
                        reader,
                        &mut ec_ctx.delta_lf_multi_cdf[lf_id],
                        DELTA_LF_SMALL,
                        bsize,
                        sb_size,
                        mib_size,
                        skip_txfm,
                        mi_row,
                        mi_col,
                    );
                    let tmp = delta_lf[lf_id] as i32 + dlf * delta_q_info.delta_lf_res;
                    delta_lf[lf_id] = clamp(tmp, -MAX_LOOP_FILTER, MAX_LOOP_FILTER) as i8;
                    mbmi_delta_lf[lf_id] = delta_lf[lf_id];
                }
            } else {
                let dlf = read_delta_val(
                    reader,
                    &mut ec_ctx.delta_lf_cdf,
                    DELTA_LF_SMALL,
                    bsize,
                    sb_size,
                    mib_size,
                    skip_txfm,
                    mi_row,
                    mi_col,
                );
                let tmp = *delta_lf_from_base as i32 + dlf * delta_q_info.delta_lf_res;
                *delta_lf_from_base = clamp(tmp, -MAX_LOOP_FILTER, MAX_LOOP_FILTER) as i8;
                *mbmi_delta_lf_from_base = *delta_lf_from_base;
            }
        }
    }

    #[inline]
    pub(super) fn read_inter_mode(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        ctx: i16,
    ) -> PREDICTION_MODE {
        let mode_ctx = (ctx as i32 & NEWMV_CTX_MASK) as usize;
        if reader.read_symbol(&mut ec_ctx.newmv_cdf[mode_ctx], 2) == 0 {
            return NEWMV as PREDICTION_MODE;
        }
        let mode_ctx = ((ctx as i32 >> GLOBALMV_OFFSET) & GLOBALMV_CTX_MASK) as usize;
        if reader.read_symbol(&mut ec_ctx.zeromv_cdf[mode_ctx], 2) == 0 {
            return GLOBALMV as PREDICTION_MODE;
        }
        let mode_ctx = ((ctx as i32 >> REFMV_OFFSET) & REFMV_CTX_MASK) as usize;
        if reader.read_symbol(&mut ec_ctx.refmv_cdf[mode_ctx], 2) == 0 {
            NEARESTMV as PREDICTION_MODE
        } else {
            NEARMV as PREDICTION_MODE
        }
    }

    #[inline]
    pub(super) fn read_inter_compound_mode(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        ctx: i16,
    ) -> PREDICTION_MODE {
        let mode = reader.read_symbol(
            &mut ec_ctx.inter_compound_mode_cdf[ctx as usize],
            (1 + NEW_NEWMV as i32 - NEAREST_NEARESTMV as i32) as usize,
        );
        let result = (NEAREST_NEARESTMV as i32 + mode) as PREDICTION_MODE;
        c_assert!(
            is_inter_compound_mode(result) != 0,
            c"is_inter_compound_mode(NEAREST_NEARESTMV + mode)",
            c"upstream/aom/av1/decoder/decodemv.c",
            254,
            c"read_inter_compound_mode"
        );
        result
    }

    #[inline]
    fn drl_ctx_for_weights(weights: &[u16; 8], ref_idx: usize) -> usize {
        let w0 = i32::from(weights[ref_idx]);
        let w1 = i32::from(weights[ref_idx + 1]);
        if w0 >= REF_CAT_LEVEL && w1 >= REF_CAT_LEVEL {
            0
        } else if w0 >= REF_CAT_LEVEL && w1 < REF_CAT_LEVEL {
            1
        } else if w0 < REF_CAT_LEVEL && w1 < REF_CAT_LEVEL {
            2
        } else {
            0
        }
    }

    pub(super) fn read_drl_idx(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        mode: PREDICTION_MODE,
        ref_mv_count: u8,
        weights: &[u16; 8],
    ) -> u8 {
        let mut ref_mv_idx = 0u8;
        if mode as i32 == NEWMV as i32 || mode as i32 == NEW_NEWMV as i32 {
            for idx in 0..2 {
                if (ref_mv_count as i32) > idx + 1 {
                    let drl_ctx = drl_ctx_for_weights(weights, idx as usize);
                    let drl_idx = reader.read_symbol(&mut ec_ctx.drl_cdf[drl_ctx], 2);
                    ref_mv_idx = (idx + drl_idx) as u8;
                    if drl_idx == 0 {
                        return ref_mv_idx;
                    }
                }
            }
        }
        if have_nearmv_in_inter_mode(mode) != 0 {
            for idx in 1..3 {
                if (ref_mv_count as i32) > idx + 1 {
                    let drl_ctx = drl_ctx_for_weights(weights, idx as usize);
                    let drl_idx = reader.read_symbol(&mut ec_ctx.drl_cdf[drl_ctx], 2);
                    ref_mv_idx = (idx + drl_idx - 1) as u8;
                    if drl_idx == 0 {
                        return ref_mv_idx;
                    }
                }
            }
        }
        ref_mv_idx
    }

    pub(super) fn read_motion_mode_from_allowed(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        bsize: BLOCK_SIZE,
        last_allowed: MOTION_MODE,
    ) -> MOTION_MODE {
        if last_allowed as i32 == SIMPLE_TRANSLATION as i32 {
            return SIMPLE_TRANSLATION as MOTION_MODE;
        }
        let motion_mode = if last_allowed as i32 == OBMC_CAUSAL as i32 {
            reader.read_symbol(&mut ec_ctx.obmc_cdf[bsize as usize], 2)
        } else {
            reader.read_symbol(
                &mut ec_ctx.motion_mode_cdf[bsize as usize],
                MOTION_MODES as usize,
            )
        };
        (SIMPLE_TRANSLATION as i32 + motion_mode) as MOTION_MODE
    }

    #[inline]
    pub(super) fn neg_deinterleave(diff: i32, ref_0: i32, max: i32) -> i32 {
        if ref_0 == 0 {
            return diff;
        }
        if ref_0 >= max - 1 {
            return max - diff - 1;
        }
        if 2 * ref_0 < max {
            if diff <= 2 * ref_0 {
                if diff & 1 != 0 {
                    return ref_0 + ((diff + 1) >> 1);
                } else {
                    return ref_0 - (diff >> 1);
                }
            }
            diff
        } else {
            if diff <= 2 * (max - ref_0 - 1) {
                if diff & 1 != 0 {
                    return ref_0 + ((diff + 1) >> 1);
                } else {
                    return ref_0 - (diff >> 1);
                }
            }
            max - (diff + 1)
        }
    }

    pub(super) fn read_segment_id_from_pred(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        last_active_segid: i32,
        pred: u8,
        cdf_num: i32,
        skip: bool,
    ) -> Result<i32, &'static [u8]> {
        if skip {
            return Ok(pred as i32);
        }
        let coded_id =
            reader.read_symbol(&mut ec_ctx.seg.spatial_pred_seg_cdf[cdf_num as usize], 8);
        let segment_id = neg_deinterleave(coded_id, pred as i32, last_active_segid + 1);
        if segment_id < 0 || segment_id > last_active_segid {
            return Err(b"Corrupted segment_ids\0");
        }
        Ok(segment_id)
    }

    pub(super) fn merge_colors(
        colors: &mut [u16],
        cached_colors: &[u16],
        n_colors: usize,
        n_cached_colors: usize,
    ) {
        if n_cached_colors == 0 {
            return;
        }
        let mut cache_idx = 0usize;
        let mut trans_idx = n_cached_colors;
        for i in 0..n_colors {
            if cache_idx < n_cached_colors
                && (trans_idx >= n_colors || cached_colors[cache_idx] <= colors[trans_idx])
            {
                colors[i] = cached_colors[cache_idx];
                cache_idx += 1;
            } else {
                c_assert!(
                    trans_idx < n_colors,
                    c"trans_idx < n_colors",
                    c"upstream/aom/av1/decoder/decodemv.c",
                    472,
                    c"merge_colors"
                );
                colors[i] = colors[trans_idx];
                trans_idx += 1;
            }
        }
    }

    pub(super) fn read_palette_colors_y(
        reader: &mut SymbolReader<'_>,
        bit_depth: i32,
        color_cache: &[u16],
        n_cache: usize,
        palette_colors: &mut [u16; 24],
        n: usize,
    ) {
        let mut cached_colors = [0u16; 8];
        let mut idx = 0usize;
        let mut i = 0usize;
        while i < n_cache && idx < n {
            if reader.read_bit() != 0 {
                cached_colors[idx] = color_cache[i];
                idx += 1;
            }
            i += 1;
        }
        if idx < n {
            let n_cached_colors = idx;
            palette_colors[idx] = reader.read_literal(bit_depth) as u16;
            idx += 1;
            if idx < n {
                let min_bits = bit_depth - 3;
                let mut bits = min_bits + reader.read_literal(2);
                let mut range = (1 << bit_depth) - palette_colors[idx - 1] as i32 - 1;
                while idx < n {
                    c_assert!(
                        range >= 0,
                        c"range >= 0",
                        c"upstream/aom/av1/decoder/decodemv.c",
                        495,
                        c"read_palette_colors_y"
                    );
                    let delta = reader.read_literal(bits) + 1;
                    palette_colors[idx] = clamp(
                        palette_colors[idx - 1] as i32 + delta,
                        0,
                        (1 << bit_depth) - 1,
                    ) as u16;
                    range -= palette_colors[idx] as i32 - palette_colors[idx - 1] as i32;
                    bits = bits.min(aom_ceil_log2(range));
                    idx += 1;
                }
            }
            merge_colors(palette_colors, &cached_colors, n, n_cached_colors);
        } else {
            palette_colors[..n].copy_from_slice(&cached_colors[..n]);
        }
    }

    pub(super) fn read_palette_colors_uv(
        reader: &mut SymbolReader<'_>,
        bit_depth: i32,
        color_cache: &[u16],
        n_cache: usize,
        palette_colors: &mut [u16; 24],
        n: usize,
    ) {
        let max_s = PALETTE_MAX_SIZE as usize;
        let mut cached_colors = [0u16; 8];
        let mut idx = 0usize;
        let mut i = 0usize;
        while i < n_cache && idx < n {
            if reader.read_bit() != 0 {
                cached_colors[idx] = color_cache[i];
                idx += 1;
            }
            i += 1;
        }
        if idx < n {
            let n_cached_colors = idx;
            let mut u_idx = idx + max_s;
            palette_colors[u_idx] = reader.read_literal(bit_depth) as u16;
            u_idx += 1;
            if u_idx < max_s + n {
                let min_bits = bit_depth - 3;
                let mut bits = min_bits + reader.read_literal(2);
                let mut range = (1 << bit_depth) - palette_colors[u_idx - 1] as i32;
                while u_idx < max_s + n {
                    c_assert!(
                        range >= 0,
                        c"range >= 0",
                        c"upstream/aom/av1/decoder/decodemv.c",
                        529,
                        c"read_palette_colors_uv"
                    );
                    let delta = reader.read_literal(bits);
                    palette_colors[u_idx] = clamp(
                        palette_colors[u_idx - 1] as i32 + delta,
                        0,
                        (1 << bit_depth) - 1,
                    ) as u16;
                    range -= palette_colors[u_idx] as i32 - palette_colors[u_idx - 1] as i32;
                    bits = bits.min(aom_ceil_log2(range));
                    u_idx += 1;
                }
            }
            merge_colors(
                &mut palette_colors[max_s..],
                &cached_colors,
                n,
                n_cached_colors,
            );
        } else {
            palette_colors[max_s..(max_s + n)].copy_from_slice(&cached_colors[..n]);
        }

        let v_base = 2 * max_s;
        if reader.read_bit() != 0 {
            let min_bits_v = bit_depth - 4;
            let max_val = 1 << bit_depth;
            let bits = min_bits_v + reader.read_literal(2);
            palette_colors[v_base] = reader.read_literal(bit_depth) as u16;
            for j in 1..n {
                let mut delta = reader.read_literal(bits);
                if delta != 0 && reader.read_bit() != 0 {
                    delta = -delta;
                }
                let mut val = palette_colors[v_base + j - 1] as i32 + delta;
                if val < 0 {
                    val += max_val;
                }
                if val >= max_val {
                    val -= max_val;
                }
                palette_colors[v_base + j] = val as u16;
            }
        } else {
            for j in 0..n {
                palette_colors[v_base + j] = reader.read_literal(bit_depth) as u16;
            }
        }
    }

    pub(super) fn read_palette_size_y(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        bsize: BLOCK_SIZE,
        palette_mode_ctx: i32,
    ) -> u8 {
        let bsize_ctx = av1_get_palette_bsize_ctx(bsize) as usize;
        if reader.read_symbol(
            &mut ec_ctx.palette_y_mode_cdf[bsize_ctx][palette_mode_ctx as usize],
            2,
        ) != 0
        {
            (reader.read_symbol(
                &mut ec_ctx.palette_y_size_cdf[bsize_ctx],
                PALETTE_SIZES as usize,
            ) + 2) as u8
        } else {
            0
        }
    }

    pub(super) fn read_palette_size_uv(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        bsize: BLOCK_SIZE,
        y_palette_size: u8,
    ) -> u8 {
        let bsize_ctx = av1_get_palette_bsize_ctx(bsize) as usize;
        let palette_uv_mode_ctx = usize::from(y_palette_size > 0);
        if reader.read_symbol(&mut ec_ctx.palette_uv_mode_cdf[palette_uv_mode_ctx], 2) != 0 {
            (reader.read_symbol(
                &mut ec_ctx.palette_uv_size_cdf[bsize_ctx],
                PALETTE_SIZES as usize,
            ) + 2) as u8
        } else {
            0
        }
    }

    pub(super) fn read_filter_intra_mode_info(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        allowed: bool,
        bsize: BLOCK_SIZE,
        info: &mut FILTER_INTRA_MODE_INFO,
    ) {
        if allowed {
            info.use_filter_intra =
                reader.read_symbol(&mut ec_ctx.filter_intra_cdfs[bsize as usize], 2) as u8;
            if info.use_filter_intra != 0 {
                info.filter_intra_mode = reader.read_symbol(
                    &mut ec_ctx.filter_intra_mode_cdf,
                    FILTER_INTRA_MODES as usize,
                ) as FILTER_INTRA_MODE;
            }
        } else {
            info.use_filter_intra = 0;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn read_tx_type(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        tx_size: TX_SIZE,
        inter_block: i32,
        reduced_tx_set_used: i32,
        skip_or_lossless: bool,
        intra_mode: PREDICTION_MODE,
    ) -> u8 {
        if skip_or_lossless {
            return DCT_DCT as u8;
        }
        if get_ext_tx_types(tx_size, inter_block, reduced_tx_set_used) <= 1 {
            return DCT_DCT as u8;
        }
        let tx_set_type = av1_get_ext_tx_set_type(tx_size, inter_block, reduced_tx_set_used);
        let eset = get_ext_tx_set(tx_size, inter_block, reduced_tx_set_used);
        c_assert!(
            eset != 0,
            c"eset != 0",
            c"upstream/aom/av1/decoder/decodemv.c",
            651,
            c"av1_read_tx_type"
        );
        let square_tx_size = txsize_sqr_map[tx_size as usize] as usize;
        let nsymbs = av1_num_ext_tx_set[tx_set_type as usize] as usize;
        let sym = if inter_block != 0 {
            reader.read_symbol(
                &mut ec_ctx.inter_ext_tx_cdf[eset as usize][square_tx_size],
                nsymbs,
            )
        } else {
            reader.read_symbol(
                &mut ec_ctx.intra_ext_tx_cdf[eset as usize][square_tx_size][intra_mode as usize],
                nsymbs,
            )
        };
        av1_ext_tx_inv[tx_set_type as usize][sym as usize] as u8
    }

    #[inline]
    pub(super) fn is_mv_valid(mv: MV) -> bool {
        let r = mv.row as i32;
        let c = mv.col as i32;
        r > MV_LOW && r < MV_UPP && c > MV_LOW && c < MV_UPP
    }

    pub(super) fn read_mv_component(
        reader: &mut SymbolReader<'_>,
        mvcomp: &mut nmv_component,
        use_subpel: bool,
        usehp: bool,
    ) -> i32 {
        let sign = reader.read_symbol(&mut mvcomp.sign_cdf, 2);
        let mv_class = reader.read_symbol(&mut mvcomp.classes_cdf, 11);
        let class0 = mv_class == MV_CLASS_0 as i32;
        let (d, mut mag) = if class0 {
            (reader.read_symbol(&mut mvcomp.class0_cdf, 2), 0)
        } else {
            let n = mv_class + CLASS0_BITS - 1;
            let mut d = 0i32;
            for i in 0..n {
                d |= reader.read_symbol(&mut mvcomp.bits_cdf[i as usize], 2) << i;
            }
            (d, CLASS0_SIZE << (mv_class + 2))
        };
        let (fr, hp) = if use_subpel {
            let fr_cdf = if class0 {
                &mut mvcomp.class0_fp_cdf[d as usize]
            } else {
                &mut mvcomp.fp_cdf
            };
            let fr = reader.read_symbol(fr_cdf, 4);
            let hp = if usehp {
                let hp_cdf = if class0 {
                    &mut mvcomp.class0_hp_cdf
                } else {
                    &mut mvcomp.hp_cdf
                };
                reader.read_symbol(hp_cdf, 2)
            } else {
                1
            };
            (fr, hp)
        } else {
            (3, 1)
        };
        mag += ((d << 3) | (fr << 1) | hp) + 1;
        if sign != 0 {
            -mag
        } else {
            mag
        }
    }

    #[inline]
    pub(super) fn read_mv(
        reader: &mut SymbolReader<'_>,
        ref_mv: MV,
        ctx: &mut nmv_context,
        precision: MvSubpelPrecision,
    ) -> MV {
        let mut diff = kZeroMv;
        let joint_type = reader.read_symbol(&mut ctx.joints_cdf, 4) as MV_JOINT_TYPE;
        let use_subpel = precision as i32 > MV_SUBPEL_NONE as i32;
        let usehp = precision as i32 > MV_SUBPEL_LOW_PRECISION as i32;
        if mv_joint_vertical(joint_type) != 0 {
            diff.row = read_mv_component(reader, &mut ctx.comps[0], use_subpel, usehp) as i16;
        }
        if mv_joint_horizontal(joint_type) != 0 {
            diff.col = read_mv_component(reader, &mut ctx.comps[1], use_subpel, usehp) as i16;
        }
        MV {
            row: (ref_mv.row as i32 + diff.row as i32) as i16,
            col: (ref_mv.col as i32 + diff.col as i32) as i16,
        }
    }

    #[inline]
    pub(super) fn lower_precision_mv(mv: &mut MV, allow_hp: i32, is_integer: i32) {
        if is_integer != 0 {
            integer_mv_precision(mv);
        } else if allow_hp == 0 {
            if (mv.row as i32) & 1 != 0 {
                mv.row = (mv.row as i32 + if mv.row > 0 { -1 } else { 1 }) as i16;
            }
            if (mv.col as i32) & 1 != 0 {
                mv.col = (mv.col as i32 + if mv.col > 0 { -1 } else { 1 }) as i16;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn assign_mv_values(
        reader: &mut SymbolReader<'_>,
        nmvc: &mut nmv_context,
        mode: PREDICTION_MODE,
        ref_mv: [MV; 2],
        nearest_mv: [MV; 2],
        near_mv: [MV; 2],
        gm_mv: [MV; 2],
        is_compound: bool,
        allow_hp: i32,
        cur_frame_force_integer_mv: bool,
    ) -> ([MV; 2], bool) {
        let prec = if cur_frame_force_integer_mv {
            MV_SUBPEL_NONE as MvSubpelPrecision
        } else {
            allow_hp as MvSubpelPrecision
        };
        let mut out = [kZeroMv; 2];
        match mode as u32 {
            NEWMV => {
                out[0] = read_mv(reader, ref_mv[0], nmvc, prec);
            }
            NEARESTMV => {
                out[0] = nearest_mv[0];
            }
            NEARMV => {
                out[0] = near_mv[0];
            }
            GLOBALMV => {
                out[0] = gm_mv[0];
            }
            NEW_NEWMV => {
                c_assert!(
                    is_compound,
                    c"is_compound",
                    c"upstream/aom/av1/decoder/decodemv.c",
                    1150,
                    c"assign_mv"
                );
                out[0] = read_mv(reader, ref_mv[0], nmvc, prec);
                out[1] = read_mv(reader, ref_mv[1], nmvc, prec);
            }
            NEAREST_NEARESTMV => {
                c_assert!(
                    is_compound,
                    c"is_compound",
                    c"upstream/aom/av1/decoder/decodemv.c",
                    1158,
                    c"assign_mv"
                );
                out[0] = nearest_mv[0];
                out[1] = nearest_mv[1];
            }
            NEAR_NEARMV => {
                c_assert!(
                    is_compound,
                    c"is_compound",
                    c"upstream/aom/av1/decoder/decodemv.c",
                    1164,
                    c"assign_mv"
                );
                out[0] = near_mv[0];
                out[1] = near_mv[1];
            }
            NEW_NEARESTMV => {
                out[0] = read_mv(reader, ref_mv[0], nmvc, prec);
                c_assert!(
                    is_compound,
                    c"is_compound",
                    c"upstream/aom/av1/decoder/decodemv.c",
                    1172,
                    c"assign_mv"
                );
                out[1] = nearest_mv[1];
            }
            NEAREST_NEWMV => {
                out[0] = nearest_mv[0];
                out[1] = read_mv(reader, ref_mv[1], nmvc, prec);
                c_assert!(
                    is_compound,
                    c"is_compound",
                    c"upstream/aom/av1/decoder/decodemv.c",
                    1180,
                    c"assign_mv"
                );
            }
            NEAR_NEWMV => {
                out[0] = near_mv[0];
                out[1] = read_mv(reader, ref_mv[1], nmvc, prec);
                c_assert!(
                    is_compound,
                    c"is_compound",
                    c"upstream/aom/av1/decoder/decodemv.c",
                    1187,
                    c"assign_mv"
                );
            }
            NEW_NEARMV => {
                out[0] = read_mv(reader, ref_mv[0], nmvc, prec);
                c_assert!(
                    is_compound,
                    c"is_compound",
                    c"upstream/aom/av1/decoder/decodemv.c",
                    1193,
                    c"assign_mv"
                );
                out[1] = near_mv[1];
            }
            GLOBAL_GLOBALMV => {
                c_assert!(
                    is_compound,
                    c"is_compound",
                    c"upstream/aom/av1/decoder/decodemv.c",
                    1198,
                    c"assign_mv"
                );
                out[0] = gm_mv[0];
                out[1] = gm_mv[1];
            }
            _ => return (out, false),
        }
        let mut valid = is_mv_valid(out[0]);
        if is_compound {
            valid = valid && is_mv_valid(out[1]);
        }
        (out, valid)
    }

    pub(super) fn read_intra_uv_and_angles(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        bsize: BLOCK_SIZE,
        y_mode: PREDICTION_MODE,
        monochrome: bool,
        is_chroma_ref: bool,
        cfl_allowed: CFL_ALLOWED_TYPE,
    ) -> (i8, UV_PREDICTION_MODE, u8, i8, i8) {
        let use_angle_delta = av1_use_angle_delta(bsize) != 0;
        let angle_y = if use_angle_delta && av1_is_directional_mode(y_mode) != 0 {
            read_angle_delta(
                reader,
                &mut ec_ctx.angle_delta_cdf[(y_mode as i32 - V_PRED as i32) as usize],
            ) as i8
        } else {
            0
        };
        if !monochrome && is_chroma_ref {
            let uv_mode = read_intra_mode_uv(ec_ctx, reader, cfl_allowed, y_mode);
            let (cfl_alpha_idx, cfl_alpha_signs) = if uv_mode as i32 == UV_CFL_PRED as i32 {
                read_cfl_alphas(ec_ctx, reader)
            } else {
                (0, 0)
            };
            let intra_mode = get_uv_mode(uv_mode);
            let angle_uv = if use_angle_delta && av1_is_directional_mode(intra_mode) != 0 {
                read_angle_delta(
                    reader,
                    &mut ec_ctx.angle_delta_cdf[(intra_mode as i32 - V_PRED as i32) as usize],
                ) as i8
            } else {
                0
            };
            (angle_y, uv_mode, cfl_alpha_idx, cfl_alpha_signs, angle_uv)
        } else {
            (angle_y, UV_DC_PRED as UV_PREDICTION_MODE, 0, 0, 0)
        }
    }

    pub(super) fn read_block_reference_mode(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        bsize: BLOCK_SIZE,
        frame_ref_mode: REFERENCE_MODE,
        ref_mode_ctx: i32,
    ) -> REFERENCE_MODE {
        if is_comp_ref_allowed(bsize) == 0 {
            return SINGLE_REFERENCE as REFERENCE_MODE;
        }
        if frame_ref_mode as i32 == REFERENCE_MODE_SELECT as i32 {
            reader.read_symbol(&mut ec_ctx.comp_inter_cdf[ref_mode_ctx as usize], 2)
                as REFERENCE_MODE
        } else {
            c_assert!(
                frame_ref_mode as i32 == SINGLE_REFERENCE as i32,
                c"cm->current_frame.reference_mode == SINGLE_REFERENCE",
                c"upstream/aom/av1/decoder/decodemv.c",
                914,
                c"read_block_reference_mode"
            );
            frame_ref_mode
        }
    }

    #[inline]
    pub(super) fn read_interintra_mode_and_wedge(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        bsize: BLOCK_SIZE,
        bsize_group: usize,
    ) -> Option<(INTERINTRA_MODE, u8, i8)> {
        if reader.read_symbol(&mut ec_ctx.interintra_cdf[bsize_group], 2) == 0 {
            return None;
        }
        let ii_mode = reader.read_symbol(
            &mut ec_ctx.interintra_mode_cdf[bsize_group],
            INTERINTRA_MODES as usize,
        ) as INTERINTRA_MODE;
        let mut use_wedge = 0u8;
        let mut wedge_idx = 0i8;
        if av1_is_wedge_used(bsize) != 0 {
            use_wedge =
                reader.read_symbol(&mut ec_ctx.wedge_interintra_cdf[bsize as usize], 2) as u8;
            if use_wedge != 0 {
                wedge_idx = reader.read_symbol(&mut ec_ctx.wedge_idx_cdf[bsize as usize], 16) as i8;
            }
        }
        Some((ii_mode, use_wedge, wedge_idx))
    }

    pub(super) struct CompoundParams {
        pub(super) comp_group_idx: u8,
        pub(super) compound_idx: u8,
        pub(super) comp_type: COMPOUND_TYPE,
        pub(super) wedge_index: i8,
        pub(super) wedge_sign: i8,
        pub(super) mask_type: DIFFWTD_MASK_TYPE,
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn read_compound_params(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        bsize: BLOCK_SIZE,
        mode: PREDICTION_MODE,
        motion_mode: MOTION_MODE,
        frame_ref_mode: REFERENCE_MODE,
        masked_compound_used: bool,
        enable_dist_wtd_comp: bool,
        ctx_comp_group_idx: usize,
        comp_index_ctx: usize,
    ) -> CompoundParams {
        let mut res = CompoundParams {
            comp_group_idx: 0,
            compound_idx: 1,
            comp_type: COMPOUND_AVERAGE as COMPOUND_TYPE,
            wedge_index: 0,
            wedge_sign: 0,
            mask_type: 0 as DIFFWTD_MASK_TYPE,
        };
        if masked_compound_used {
            res.comp_group_idx =
                reader.read_symbol(&mut ec_ctx.comp_group_idx_cdf[ctx_comp_group_idx], 2) as u8;
        }
        if res.comp_group_idx == 0 {
            if enable_dist_wtd_comp {
                res.compound_idx =
                    reader.read_symbol(&mut ec_ctx.compound_index_cdf[comp_index_ctx], 2) as u8;
                res.comp_type = if res.compound_idx != 0 {
                    COMPOUND_AVERAGE as COMPOUND_TYPE
                } else {
                    COMPOUND_DISTWTD as COMPOUND_TYPE
                };
            }
        } else {
            c_assert!(
                frame_ref_mode as i32 != SINGLE_REFERENCE as i32
                    && is_inter_compound_mode(mode) != 0
                    && motion_mode as i32 == SIMPLE_TRANSLATION as i32,
                c"cm->current_frame.reference_mode != SINGLE_REFERENCE && is_inter_compound_mode(mbmi->mode) && mbmi->motion_mode == SIMPLE_TRANSLATION",
                c"upstream/aom/av1/decoder/decodemv.c",
                1455,
                c"read_inter_block_mode_info"
            );
            c_assert!(
                masked_compound_used,
                c"masked_compound_used",
                c"upstream/aom/av1/decoder/decodemv.c",
                1456,
                c"read_inter_block_mode_info"
            );
            if is_interinter_compound_used(COMPOUND_WEDGE as COMPOUND_TYPE, bsize) != 0 {
                res.comp_type = (COMPOUND_WEDGE as i32
                    + reader.read_symbol(
                        &mut ec_ctx.compound_type_cdf[bsize as usize],
                        MASKED_COMPOUND_TYPES as usize,
                    )) as COMPOUND_TYPE;
            } else {
                res.comp_type = COMPOUND_DIFFWTD as COMPOUND_TYPE;
            }
            if res.comp_type as i32 == COMPOUND_WEDGE as i32 {
                c_assert!(
                    is_interinter_compound_used(COMPOUND_WEDGE as COMPOUND_TYPE, bsize) != 0,
                    c"is_interinter_compound_used(COMPOUND_WEDGE, bsize)",
                    c"upstream/aom/av1/decoder/decodemv.c",
                    1469,
                    c"read_inter_block_mode_info"
                );
                res.wedge_index =
                    reader.read_symbol(&mut ec_ctx.wedge_idx_cdf[bsize as usize], 16) as i8;
                res.wedge_sign = reader.read_bit() as i8;
            } else {
                c_assert!(
                    res.comp_type as i32 == COMPOUND_DIFFWTD as i32,
                    c"mbmi->interinter_comp.type == COMPOUND_DIFFWTD",
                    c"upstream/aom/av1/decoder/decodemv.c",
                    1474,
                    c"read_inter_block_mode_info"
                );
                res.mask_type = reader.read_literal(1) as DIFFWTD_MASK_TYPE;
            }
        }
        res
    }

    pub(super) fn select_compound_ref_mvs(
        mode: PREDICTION_MODE,
        ref_mv_idx: u8,
        ref_mv_count: u8,
        is_compound: bool,
        allow_hp: i32,
        cur_frame_force_integer_mv: bool,
        stack_this: &[MV; 8],
        stack_comp: &[MV; 8],
        nearestmv: &mut [MV; 2],
        nearmv: &mut [MV; 2],
    ) -> [MV; 2] {
        let is_int = i32::from(cur_frame_force_integer_mv);
        if is_compound && mode as i32 != GLOBAL_GLOBALMV as i32 {
            let idx = (ref_mv_idx as usize) + 1;
            nearestmv[0] = stack_this[0];
            nearestmv[1] = stack_comp[0];
            nearmv[0] = stack_this[idx];
            nearmv[1] = stack_comp[idx];
            lower_precision_mv(&mut nearestmv[0], allow_hp, is_int);
            lower_precision_mv(&mut nearestmv[1], allow_hp, is_int);
            lower_precision_mv(&mut nearmv[0], allow_hp, is_int);
            lower_precision_mv(&mut nearmv[1], allow_hp, is_int);
        } else if ref_mv_idx > 0 && mode as i32 == NEARMV as i32 {
            nearmv[0] = stack_this[1 + ref_mv_idx as usize];
        }

        let mut ref_mv = [nearestmv[0], nearestmv[1]];
        if is_compound {
            let mut idx0 = ref_mv_idx as usize;
            if mode as i32 == NEAR_NEWMV as i32 || mode as i32 == NEW_NEARMV as i32 {
                idx0 = 1 + ref_mv_idx as usize;
            }
            if compound_ref0_mode(mode) as i32 == NEWMV as i32 {
                ref_mv[0] = stack_this[idx0];
            }
            if compound_ref1_mode(mode) as i32 == NEWMV as i32 {
                ref_mv[1] = stack_comp[idx0];
            }
        } else if mode as i32 == NEWMV as i32 && ref_mv_count > 1 {
            ref_mv[0] = stack_this[ref_mv_idx as usize];
        }
        ref_mv
    }

    pub(super) fn read_dv_quantized(
        reader: &mut SymbolReader<'_>,
        ref_dv: MV,
        ndvc: &mut nmv_context,
    ) -> MV {
        let mut mv = read_mv(reader, ref_dv, ndvc, MV_SUBPEL_NONE as MvSubpelPrecision);
        c_assert!(
            (mv.col as i32) & 7 == 0,
            c"(mv->as_mv.col & 7) == 0",
            c"upstream/aom/av1/decoder/decodemv.c",
            683,
            c"assign_dv"
        );
        c_assert!(
            (mv.row as i32) & 7 == 0,
            c"(mv->as_mv.row & 7) == 0",
            c"upstream/aom/av1/decoder/decodemv.c",
            684,
            c"assign_dv"
        );
        mv.col = ((mv.col as i32 >> 3) * 8) as i16;
        mv.row = ((mv.row as i32 >> 3) * 8) as i16;
        mv
    }

    pub(super) fn read_switchable_interp_filters(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        enable_dual_filter: bool,
        ctx_dir0: usize,
        ctx_dir1: usize,
    ) -> (u16, u16) {
        let f0 = reader.read_symbol(
            &mut ec_ctx.switchable_interp_cdf[ctx_dir0],
            SWITCHABLE_FILTERS as usize,
        ) as u16;
        let f1 = if enable_dual_filter {
            reader.read_symbol(
                &mut ec_ctx.switchable_interp_cdf[ctx_dir1],
                SWITCHABLE_FILTERS as usize,
            ) as u16
        } else {
            f0
        };
        (f1, f0)
    }

    #[inline]
    pub(super) fn read_binary_cdf(
        reader: &mut SymbolReader<'_>,
        cdf: &mut [aom_cdf_prob; 3],
    ) -> i32 {
        reader.read_symbol(cdf, 2)
    }
}

pub extern "C-unwind" fn av1_neg_deinterleave(diff: i32, ref_0: i32, max: i32) -> i32 {
    core::neg_deinterleave(diff, ref_0, max)
}

// SAFETY: caller guarantees `cm`, `xd`, and `r` point to initialized decoder
// state for the current block, `(*xd).mi[0]` and `(*xd).tile_ctx` are valid,
// and `(*xd).tx_type_map` has writable space at `blk_row * tx_type_map_stride + blk_col`.
pub unsafe extern "C-unwind" fn av1_read_tx_type(
    cm: *const AV1_COMMON,
    xd: *mut MACROBLOCKD,
    blk_row: i32,
    blk_col: i32,
    tx_size: TX_SIZE,
    r: *mut aom_reader,
) {
    let mbmi = *(*xd).mi;
    let tx_type_ptr = (*xd)
        .tx_type_map
        .offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize);
    let seg_skip = core::seg_active(
        &(*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_SKIP as SEG_LVL_FEATURES,
    );
    let qindex = (*xd).qindex[(*mbmi).segment_id() as usize];
    let skip_or_lossless = (*mbmi).skip_txfm != 0 || seg_skip || qindex == 0;
    let inter_block = is_inter_block(mbmi);
    let intra_mode = if (*mbmi).filter_intra_mode_info.use_filter_intra != 0 {
        crate::av1::common::blockd::fimode_to_intradir
            [(*mbmi).filter_intra_mode_info.filter_intra_mode as usize]
    } else {
        (*mbmi).mode
    };
    let allow_update_cdf = (*r).allow_update_cdf != 0;
    let (ec, buf) = reader_parts(r);
    let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
    let ec_ctx = &mut *(*xd).tile_ctx;
    let val = core::read_tx_type(
        ec_ctx,
        &mut reader,
        tx_size,
        inter_block,
        (*cm).features.reduced_tx_set_used as i32,
        skip_or_lossless,
        intra_mode,
    );
    tx_type_ptr.write(val);
}

// SAFETY: caller guarantees `cm`, `r`, and `xd` are valid; `cm.mi_params.mi_grid_base`
// covers the current superblock's CDEF unit origin exclusively for this tile worker.
unsafe fn read_cdef_shim(cm: *mut AV1_COMMON, r: *mut aom_reader, xd: *mut MACROBLOCKD) {
    let skip_txfm = (**(*xd).mi).skip_txfm;
    let allow_update_cdf = (*r).allow_update_cdf != 0;
    let (ec, buf) = reader_parts(r);
    let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
    let seq = &*(*cm).seq_params;
    if let Some((grid_row, grid_col, strength)) = core::read_cdef_step(
        &mut reader,
        (*cm).features.coded_lossless,
        (*cm).features.allow_intrabc,
        (*cm).cdef_info.cdef_bits,
        seq.mib_size,
        seq.sb_size,
        (*xd).mi_row,
        (*xd).mi_col,
        skip_txfm,
        &mut (*xd).cdef_transmitted,
    ) {
        let mi_params = &raw mut (*cm).mi_params;
        let grid_idx = get_mi_grid_idx(mi_params, grid_row, grid_col);
        let grid_mbmi = *(*mi_params).mi_grid_base.offset(grid_idx as isize);
        (*grid_mbmi).set_cdef_strength(strength);
    }
}

// SAFETY: caller guarantees `cm`, `xd`, and `r` are valid and `(*xd).error_info`
// has an active `setjmp` target.
unsafe fn read_segment_id_shim(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    r: *mut aom_reader,
    skip: bool,
) -> i32 {
    let mut cdf_num = 0i32;
    let pred = av1_get_spatial_seg_pred(cm, xd, &raw mut cdf_num, 0) as u8;
    let allow_update_cdf = (*r).allow_update_cdf != 0;
    let (ec, buf) = reader_parts(r);
    let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
    let ec_ctx = &mut *(*xd).tile_ctx;
    match core::read_segment_id_from_pred(
        ec_ctx,
        &mut reader,
        (*cm).seg.last_active_segid,
        pred,
        cdf_num,
        skip,
    ) {
        Ok(id) => id,
        Err(msg) => {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                msg.as_ptr().cast::<::core::ffi::c_char>(),
            );
            0
        }
    }
}

// SAFETY: caller guarantees `segment_ids` is readable over `y in 0..y_mis`,
// `x in 0..x_mis` at stride `mi_cols` from `mi_offset`.
unsafe fn dec_get_segment_id_shim(
    mi_cols: i32,
    segment_ids: *const u8,
    mi_offset: i32,
    x_mis: i32,
    y_mis: i32,
) -> i32 {
    let mut segment_id = i32::MAX;
    for y in 0..y_mis {
        let row = segment_ids.offset((mi_offset + y * mi_cols) as isize);
        for x in 0..x_mis {
            let v = *row.offset(x as isize) as i32;
            if v < segment_id {
                segment_id = v;
            }
        }
    }
    c_assert!(
        segment_id >= 0 && segment_id < 8,
        c"segment_id >= 0 && segment_id < MAX_SEGMENTS",
        c"upstream/aom/av1/decoder/decodemv.c",
        310,
        c"dec_get_segment_id"
    );
    segment_id
}

// SAFETY: caller guarantees `current_segment_ids` is writable (and disjoint from
// `last_segment_ids` when non-null) over this block's `y_mis x x_mis` region.
unsafe fn copy_segment_id_shim(
    mi_cols: i32,
    last_segment_ids: *const u8,
    current_segment_ids: *mut u8,
    mi_offset: i32,
    x_mis: i32,
    y_mis: i32,
) {
    if !last_segment_ids.is_null() {
        c_assert!(
            last_segment_ids != current_segment_ids as *const u8,
            c"last_segment_ids != current_segment_ids",
            c"upstream/aom/av1/decoder/decodemv.c",
            342,
            c"copy_segment_id"
        );
        for y in 0..y_mis {
            let off = (mi_offset + y * mi_cols) as isize;
            ::core::ptr::copy_nonoverlapping(
                last_segment_ids.offset(off),
                current_segment_ids.offset(off),
                x_mis as usize,
            );
        }
    } else {
        for y in 0..y_mis {
            let off = (mi_offset + y * mi_cols) as isize;
            ::core::ptr::write_bytes(current_segment_ids.offset(off), 0, x_mis as usize);
        }
    }
}

// SAFETY: caller guarantees `cm`, `xd`, and `r` are valid and `(*cm).cur_frame`
// owns a `seg_map` covering the current block's MI extent.
unsafe fn read_intra_segment_id_shim(
    cm: *mut AV1_COMMON,
    xd: *const MACROBLOCKD,
    bsize: BLOCK_SIZE,
    r: *mut aom_reader,
    skip: bool,
) -> i32 {
    if (*cm).seg.enabled == 0 {
        return 0;
    }
    c_assert!(
        (*cm).seg.update_map != 0 && (*cm).seg.temporal_update == 0,
        c"seg->update_map && !seg->temporal_update",
        c"upstream/aom/av1/decoder/decodemv.c",
        319,
        c"read_intra_segment_id"
    );
    let mi_cols = (*cm).mi_params.mi_cols;
    let mi_rows = (*cm).mi_params.mi_rows;
    let mi_row = (*xd).mi_row;
    let mi_col = (*xd).mi_col;
    let mi_offset = mi_row * mi_cols + mi_col;
    let x_mis = (mi_cols - mi_col).min(mi_size_wide[bsize as usize] as i32);
    let y_mis = (mi_rows - mi_row).min(mi_size_high[bsize as usize] as i32);
    let segment_id = read_segment_id_shim(cm, xd, r, skip);
    set_segment_id(
        (*(*cm).cur_frame).seg_map,
        mi_offset,
        x_mis,
        y_mis,
        mi_cols,
        segment_id as u8,
    );
    segment_id
}

// SAFETY: caller guarantees `cm`, `xd`, and `r` are valid and `(*cm).cur_frame`
// owns a `seg_map` covering the current block's MI extent.
unsafe fn read_inter_segment_id_shim(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    preskip: bool,
    r: *mut aom_reader,
) -> i32 {
    let mbmi = *(*xd).mi;
    let mi_cols = (*cm).mi_params.mi_cols;
    let mi_rows = (*cm).mi_params.mi_rows;
    let mi_row = (*xd).mi_row;
    let mi_col = (*xd).mi_col;
    let mi_offset = mi_row * mi_cols + mi_col;
    let x_mis = (mi_cols - mi_col).min(mi_size_wide[(*mbmi).bsize as usize] as i32);
    let y_mis = (mi_rows - mi_row).min(mi_size_high[(*mbmi).bsize as usize] as i32);

    if (*cm).seg.enabled == 0 {
        return 0;
    }
    if (*cm).seg.update_map == 0 {
        copy_segment_id_shim(
            mi_cols,
            (*cm).last_frame_seg_map,
            (*(*cm).cur_frame).seg_map,
            mi_offset,
            x_mis,
            y_mis,
        );
        return if !(*cm).last_frame_seg_map.is_null() {
            dec_get_segment_id_shim(mi_cols, (*cm).last_frame_seg_map, mi_offset, x_mis, y_mis)
        } else {
            0
        };
    }

    if preskip {
        if (*cm).seg.segid_preskip == 0 {
            return 0;
        }
    } else if (*mbmi).skip_txfm != 0 {
        if (*cm).seg.temporal_update != 0 {
            (*mbmi).set_seg_id_predicted(0);
        }
        let segment_id = read_segment_id_shim(cm, xd, r, true) as u8;
        set_segment_id(
            (*(*cm).cur_frame).seg_map,
            mi_offset,
            x_mis,
            y_mis,
            mi_cols,
            segment_id,
        );
        return segment_id as i32;
    }

    let segment_id = if (*cm).seg.temporal_update != 0 {
        let ctx = av1_get_pred_context_seg_id(xd) as usize;
        let predicted = {
            let allow_update_cdf = (*r).allow_update_cdf != 0;
            let (ec, buf) = reader_parts(r);
            let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
            let ec_ctx = &mut *(*xd).tile_ctx;
            reader.read_symbol(&mut ec_ctx.seg.pred_cdf[ctx], 2) as u8
        };
        (*mbmi).set_seg_id_predicted(predicted);
        if predicted != 0 {
            if !(*cm).last_frame_seg_map.is_null() {
                dec_get_segment_id_shim(mi_cols, (*cm).last_frame_seg_map, mi_offset, x_mis, y_mis)
                    as u8
            } else {
                0
            }
        } else {
            read_segment_id_shim(cm, xd, r, false) as u8
        }
    } else {
        read_segment_id_shim(cm, xd, r, false) as u8
    };
    set_segment_id(
        (*(*cm).cur_frame).seg_map,
        mi_offset,
        x_mis,
        y_mis,
        mi_cols,
        segment_id,
    );
    segment_id as i32
}

// SAFETY: caller guarantees `cm`, `xd`, and `r` are valid initialized decoder pointers.
unsafe fn read_delta_q_params_shim(cm: *mut AV1_COMMON, xd: *mut MACROBLOCKD, r: *mut aom_reader) {
    if (*cm).delta_q_info.delta_q_present_flag == 0 {
        return;
    }
    let mbmi = *(*xd).mi;
    let num_planes = av1_num_planes(cm);
    let seq = &*(*cm).seq_params;
    let allow_update_cdf = (*r).allow_update_cdf != 0;
    let (ec, buf) = reader_parts(r);
    let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
    let ec_ctx = &mut *(*xd).tile_ctx;
    core::read_delta_q_params(
        &mut reader,
        ec_ctx,
        &(*cm).delta_q_info,
        num_planes,
        (*mbmi).bsize,
        seq.sb_size,
        seq.mib_size,
        (*mbmi).skip_txfm,
        (*xd).mi_row,
        (*xd).mi_col,
        &mut (*xd).current_base_qindex,
        &mut (*xd).delta_lf,
        &mut (*xd).delta_lf_from_base,
        &mut (*mbmi).delta_lf,
        &mut (*mbmi).delta_lf_from_base,
    );
}

// SAFETY: caller guarantees `cm`, `xd`, and `r` are valid initialized decoder pointers.
unsafe fn read_palette_mode_info_shim(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
) {
    let num_planes = av1_num_planes(cm);
    let mbmi = *(*xd).mi;
    let bsize = (*mbmi).bsize;
    c_assert!(
        av1_allow_palette((*cm).features.allow_screen_content_tools as i32, bsize) != 0,
        c"av1_allow_palette(cm->features.allow_screen_content_tools, bsize)",
        c"upstream/aom/av1/decoder/decodemv.c",
        572,
        c"read_palette_mode_info"
    );
    let bit_depth = (*(*cm).seq_params).bit_depth as i32;
    let allow_update_cdf = (*r).allow_update_cdf != 0;

    if (*mbmi).mode as i32 == DC_PRED as i32 {
        let palette_mode_ctx = av1_get_palette_mode_ctx(xd);
        let y_size = {
            let (ec, buf) = reader_parts(r);
            let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
            let ec_ctx = &mut *(*xd).tile_ctx;
            core::read_palette_size_y(ec_ctx, &mut reader, bsize, palette_mode_ctx)
        };
        if y_size != 0 {
            (*mbmi).palette_mode_info.palette_size[0] = y_size;
            let mut color_cache = [0u16; 16];
            let n_cache = av1_get_palette_cache(xd, 0, color_cache.as_mut_ptr()) as usize;
            let (ec, buf) = reader_parts(r);
            let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
            core::read_palette_colors_y(
                &mut reader,
                bit_depth,
                &color_cache,
                n_cache,
                &mut (*mbmi).palette_mode_info.palette_colors,
                y_size as usize,
            );
        }
    }

    if num_planes > 1 && (*mbmi).uv_mode as i32 == UV_DC_PRED as i32 && (*xd).is_chroma_ref {
        let y_size = (*mbmi).palette_mode_info.palette_size[0];
        let uv_size = {
            let (ec, buf) = reader_parts(r);
            let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
            let ec_ctx = &mut *(*xd).tile_ctx;
            core::read_palette_size_uv(ec_ctx, &mut reader, bsize, y_size)
        };
        if uv_size != 0 {
            (*mbmi).palette_mode_info.palette_size[1] = uv_size;
            let mut color_cache = [0u16; 16];
            let n_cache = av1_get_palette_cache(xd, 1, color_cache.as_mut_ptr()) as usize;
            let (ec, buf) = reader_parts(r);
            let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
            core::read_palette_colors_uv(
                &mut reader,
                bit_depth,
                &color_cache,
                n_cache,
                &mut (*mbmi).palette_mode_info.palette_colors,
                uv_size as usize,
            );
        }
    }
}

// SAFETY: caller guarantees `cm`, `dcb`, and `r` are valid and `(*dcb).xd.error_info`
// has an active `setjmp` target.
unsafe fn read_intrabc_info_shim(
    cm: *mut AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
) {
    let xd = &raw mut (*dcb).xd;
    let mbmi = *(*xd).mi;
    let allow_update_cdf = (*r).allow_update_cdf != 0;
    let use_intrabc = {
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        reader.read_symbol(&mut ec_ctx.intrabc_cdf, 2) as u8
    };
    (*mbmi).set_use_intrabc(use_intrabc);
    if use_intrabc != 0 {
        let bsize = (*mbmi).bsize;
        (*mbmi).mode = DC_PRED as PREDICTION_MODE;
        (*mbmi).uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
        (*mbmi).interp_filters = av1_broadcast_interp_filter(BILINEAR);
        (*mbmi).motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
        let mut inter_mode_ctx = [0i16; 29];
        let mut ref_mvs = [[int_mv { as_int: 0 }; 2]; 1];
        av1_find_mv_refs(
            cm,
            xd,
            mbmi,
            INTRA_FRAME as MV_REFERENCE_FRAME,
            (*dcb).ref_mv_count.as_mut_ptr(),
            (*xd).ref_mv_stack.as_mut_ptr(),
            (*xd).weight.as_mut_ptr(),
            ref_mvs.as_mut_ptr(),
            ::core::ptr::null_mut(),
            inter_mode_ctx.as_mut_ptr(),
        );
        let mut nearestmv = int_mv { as_int: 0 };
        let mut nearmv = int_mv { as_int: 0 };
        av1_find_best_ref_mvs(
            0,
            ref_mvs[INTRA_FRAME as usize].as_mut_ptr(),
            &raw mut nearestmv,
            &raw mut nearmv,
            0,
        );
        let mut dv_ref = if nearestmv.as_int == 0 {
            nearmv
        } else {
            nearestmv
        };
        if dv_ref.as_int == 0 {
            av1_find_ref_dv(
                &raw mut dv_ref,
                &raw mut (*xd).tile,
                (*(*cm).seq_params).mib_size,
                (*xd).mi_row,
            );
        }
        let mut ref_mv = dv_ref.as_mv;
        let mut valid_dv = ((ref_mv.col as i32) & 7 == 0) && ((ref_mv.row as i32) & 7 == 0);
        ref_mv.col = ((ref_mv.col as i32 >> 3) * 8) as i16;
        ref_mv.row = ((ref_mv.row as i32 >> 3) * 8) as i16;
        let decoded_mv = {
            let (ec, buf) = reader_parts(r);
            let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
            let ec_ctx = &mut *(*xd).tile_ctx;
            core::read_dv_quantized(&mut reader, ref_mv, &mut ec_ctx.ndvc)
        };
        (*mbmi).mv[0].as_mv = decoded_mv;
        valid_dv = valid_dv
            && core::is_mv_valid(decoded_mv)
            && av1_is_dv_valid(
                decoded_mv,
                cm,
                xd,
                (*xd).mi_row,
                (*xd).mi_col,
                bsize,
                (*(*cm).seq_params).mib_size_log2,
            ) != 0;
        if !valid_dv {
            aom_internal_error(
                (*xd).error_info as *mut aom_internal_error_info,
                AOM_CODEC_CORRUPT_FRAME,
                b"Invalid intrabc dv\0"
                    .as_ptr()
                    .cast::<::core::ffi::c_char>(),
            );
        }
    }
}

// SAFETY: caller guarantees `cm`, `xd`, and `r` are valid initialized decoder pointers.
unsafe fn read_ref_frames_shim(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    r: *mut aom_reader,
    segment_id: i32,
) -> [MV_REFERENCE_FRAME; 2] {
    let mbmi = *(*xd).mi;
    if (*mbmi).skip_mode() != 0 {
        return [
            (LAST_FRAME as i32 + (*cm).current_frame.skip_mode_info.ref_frame_idx_0)
                as MV_REFERENCE_FRAME,
            (LAST_FRAME as i32 + (*cm).current_frame.skip_mode_info.ref_frame_idx_1)
                as MV_REFERENCE_FRAME,
        ];
    }
    let seg = &(*cm).seg;
    if core::seg_active(seg, segment_id as u8, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES) {
        return [
            core::seg_data(seg, segment_id, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES)
                as MV_REFERENCE_FRAME,
            NONE_FRAME as MV_REFERENCE_FRAME,
        ];
    }
    if core::seg_active(seg, segment_id as u8, SEG_LVL_SKIP as SEG_LVL_FEATURES)
        || core::seg_active(seg, segment_id as u8, SEG_LVL_GLOBALMV as SEG_LVL_FEATURES)
    {
        return [
            LAST_FRAME as MV_REFERENCE_FRAME,
            NONE_FRAME as MV_REFERENCE_FRAME,
        ];
    }

    let mut ref_frame = [NONE_FRAME as MV_REFERENCE_FRAME; 2];
    let allow_update_cdf = (*r).allow_update_cdf != 0;
    let ref_mode_ctx = av1_get_reference_mode_context(xd);
    let mode = {
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        core::read_block_reference_mode(
            ec_ctx,
            &mut reader,
            (*mbmi).bsize,
            (*cm).current_frame.reference_mode,
            ref_mode_ctx,
        )
    };

    let read_bin = |cdf_ptr: *mut aom_cdf_prob| -> i32 {
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let cdf = &mut *(cdf_ptr.cast::<[aom_cdf_prob; 3]>());
        core::read_binary_cdf(&mut reader, cdf)
    };

    if mode as i32 == COMPOUND_REFERENCE as i32 {
        let comp_ctx = av1_get_comp_reference_type_context(xd) as usize;
        let comp_ref_type = {
            let (ec, buf) = reader_parts(r);
            let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
            let ec_ctx = &mut *(*xd).tile_ctx;
            reader.read_symbol(&mut ec_ctx.comp_ref_type_cdf[comp_ctx], 2) as COMP_REFERENCE_TYPE
        };
        if comp_ref_type as i32 == UNIDIR_COMP_REFERENCE as i32 {
            if read_bin(av1_get_pred_cdf_uni_comp_ref_p(xd)) != 0 {
                ref_frame[0] = BWDREF_FRAME as MV_REFERENCE_FRAME;
                ref_frame[1] = ALTREF_FRAME as MV_REFERENCE_FRAME;
            } else if read_bin(av1_get_pred_cdf_uni_comp_ref_p1(xd)) != 0 {
                if read_bin(av1_get_pred_cdf_uni_comp_ref_p2(xd)) != 0 {
                    ref_frame[0] = LAST_FRAME as MV_REFERENCE_FRAME;
                    ref_frame[1] = GOLDEN_FRAME as MV_REFERENCE_FRAME;
                } else {
                    ref_frame[0] = LAST_FRAME as MV_REFERENCE_FRAME;
                    ref_frame[1] = LAST3_FRAME as MV_REFERENCE_FRAME;
                }
            } else {
                ref_frame[0] = LAST_FRAME as MV_REFERENCE_FRAME;
                ref_frame[1] = LAST2_FRAME as MV_REFERENCE_FRAME;
            }
            return ref_frame;
        }
        c_assert!(
            comp_ref_type as i32 == BIDIR_COMP_REFERENCE as i32,
            c"comp_ref_type == BIDIR_COMP_REFERENCE",
            c"upstream/aom/av1/decoder/decodemv.c",
            985,
            c"read_ref_frames"
        );
        if read_bin(av1_get_pred_cdf_comp_ref_p(xd)) == 0 {
            ref_frame[0] = if read_bin(av1_get_pred_cdf_comp_ref_p1(xd)) != 0 {
                LAST2_FRAME as MV_REFERENCE_FRAME
            } else {
                LAST_FRAME as MV_REFERENCE_FRAME
            };
        } else {
            ref_frame[0] = if read_bin(av1_get_pred_cdf_comp_ref_p2(xd)) != 0 {
                GOLDEN_FRAME as MV_REFERENCE_FRAME
            } else {
                LAST3_FRAME as MV_REFERENCE_FRAME
            };
        }
        if read_bin(av1_get_pred_cdf_comp_bwdref_p(xd)) == 0 {
            ref_frame[1] = if read_bin(av1_get_pred_cdf_comp_bwdref_p1(xd)) != 0 {
                ALTREF2_FRAME as MV_REFERENCE_FRAME
            } else {
                BWDREF_FRAME as MV_REFERENCE_FRAME
            };
        } else {
            ref_frame[1] = ALTREF_FRAME as MV_REFERENCE_FRAME;
        }
    } else if mode as i32 == SINGLE_REFERENCE as i32 {
        if read_bin(av1_get_pred_cdf_single_ref_p1(xd)) != 0 {
            if read_bin(av1_get_pred_cdf_single_ref_p2(xd)) == 0 {
                ref_frame[0] = if read_bin(av1_get_pred_cdf_single_ref_p6(xd)) != 0 {
                    ALTREF2_FRAME as MV_REFERENCE_FRAME
                } else {
                    BWDREF_FRAME as MV_REFERENCE_FRAME
                };
            } else {
                ref_frame[0] = ALTREF_FRAME as MV_REFERENCE_FRAME;
            }
        } else if read_bin(av1_get_pred_cdf_single_ref_p3(xd)) != 0 {
            ref_frame[0] = if read_bin(av1_get_pred_cdf_single_ref_p5(xd)) != 0 {
                GOLDEN_FRAME as MV_REFERENCE_FRAME
            } else {
                LAST3_FRAME as MV_REFERENCE_FRAME
            };
        } else {
            ref_frame[0] = if read_bin(av1_get_pred_cdf_single_ref_p4(xd)) != 0 {
                LAST2_FRAME as MV_REFERENCE_FRAME
            } else {
                LAST_FRAME as MV_REFERENCE_FRAME
            };
        }
        ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
    } else {
        c_assert!(
            false,
            c"0 && \"Invalid prediction mode.\"",
            c"upstream/aom/av1/decoder/decodemv.c",
            1029,
            c"read_ref_frames"
        );
    }
    ref_frame
}

// SAFETY: caller guarantees `cm`, `dcb`, and `r` are valid initialized decoder pointers.
unsafe fn read_intra_frame_mode_info_shim(
    cm: *mut AV1_COMMON,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
) {
    let xd = &raw mut (*dcb).xd;
    let mbmi = *(*xd).mi;
    let bsize = (*mbmi).bsize;
    let allow_update_cdf = (*r).allow_update_cdf != 0;

    if (*cm).seg.segid_preskip != 0 {
        let seg_id = read_intra_segment_id_shim(cm, xd, bsize, r, false) as u8;
        (*mbmi).set_segment_id(seg_id);
    }
    (*mbmi).skip_txfm = if core::seg_active(
        &(*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_SKIP as SEG_LVL_FEATURES,
    ) {
        1
    } else {
        let ctx = av1_get_skip_txfm_context(xd) as usize;
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        reader.read_symbol(&mut ec_ctx.skip_txfm_cdfs[ctx], 2) as u8
    };
    if (*cm).seg.segid_preskip == 0 {
        let seg_id = read_intra_segment_id_shim(cm, xd, bsize, r, (*mbmi).skip_txfm != 0) as u8;
        (*mbmi).set_segment_id(seg_id);
    }

    read_cdef_shim(cm, r, xd);
    read_delta_q_params_shim(cm, xd, r);
    (*mbmi).current_qindex = (*xd).current_base_qindex;
    (*mbmi).ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
    (*mbmi).ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
    (*mbmi).palette_mode_info.palette_size[0] = 0;
    (*mbmi).palette_mode_info.palette_size[1] = 0;
    (*mbmi).filter_intra_mode_info.use_filter_intra = 0;

    let mi_row = (*xd).mi_row;
    let mi_col = (*xd).mi_col;
    (*xd).above_txfm_context = (*(*cm)
        .above_contexts
        .txfm
        .offset((*xd).tile.tile_row as isize))
    .offset(mi_col as isize);
    (*xd).left_txfm_context = (*xd)
        .left_txfm_context_buffer
        .as_mut_ptr()
        .offset((mi_row & MAX_MIB_MASK) as isize);

    if av1_allow_intrabc(cm) != 0 {
        read_intrabc_info_shim(cm, dcb, r);
        if is_intrabc_block(mbmi) != 0 {
            return;
        }
    }

    let y_cdf_ptr = get_y_mode_cdf((*xd).tile_ctx, (*xd).above_mbmi, (*xd).left_mbmi);
    let y_mode = {
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let y_cdf = ::core::slice::from_raw_parts_mut(y_cdf_ptr, INTRA_MODES as usize + 1);
        core::read_intra_mode(&mut reader, y_cdf)
    };
    (*mbmi).mode = y_mode;

    let cfl_allowed = is_cfl_allowed(xd);
    let (angle_y, uv_mode, cfl_alpha_idx, cfl_alpha_signs, angle_uv) = {
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        core::read_intra_uv_and_angles(
            ec_ctx,
            &mut reader,
            bsize,
            y_mode,
            (*(*cm).seq_params).monochrome != 0,
            (*xd).is_chroma_ref,
            cfl_allowed,
        )
    };
    (*mbmi).angle_delta[PLANE_TYPE_Y as usize] = angle_y;
    (*mbmi).uv_mode = uv_mode;
    if uv_mode as i32 == UV_CFL_PRED as i32 {
        (*mbmi).cfl_alpha_idx = cfl_alpha_idx;
        (*mbmi).cfl_alpha_signs = cfl_alpha_signs;
    }
    if (*(*cm).seq_params).monochrome == 0 && (*xd).is_chroma_ref {
        (*mbmi).angle_delta[PLANE_TYPE_UV as usize] = angle_uv;
    }
    (*xd).cfl.store_y = store_cfl_required(cm, xd) as i32;
    if av1_allow_palette((*cm).features.allow_screen_content_tools as i32, bsize) != 0 {
        read_palette_mode_info_shim(cm, xd, r);
    }
    let filter_allowed = av1_filter_intra_allowed(cm, mbmi) != 0;
    {
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        core::read_filter_intra_mode_info(
            ec_ctx,
            &mut reader,
            filter_allowed,
            bsize,
            &mut (*mbmi).filter_intra_mode_info,
        );
    }
}

// SAFETY: caller guarantees `cm`, `xd`, `mbmi`, and `r` are valid initialized decoder pointers.
unsafe fn read_intra_block_mode_info_shim(
    cm: *mut AV1_COMMON,
    xd: *mut MACROBLOCKD,
    mbmi: *mut MB_MODE_INFO,
    r: *mut aom_reader,
) {
    let bsize = (*mbmi).bsize;
    let allow_update_cdf = (*r).allow_update_cdf != 0;
    (*mbmi).ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
    (*mbmi).ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;

    let y_mode = {
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        core::read_intra_mode(
            &mut reader,
            &mut ec_ctx.y_mode_cdf[size_group_lookup[bsize as usize] as usize],
        )
    };
    (*mbmi).mode = y_mode;

    let cfl_allowed = is_cfl_allowed(xd);
    let (angle_y, uv_mode, cfl_alpha_idx, cfl_alpha_signs, angle_uv) = {
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        core::read_intra_uv_and_angles(
            ec_ctx,
            &mut reader,
            bsize,
            y_mode,
            (*(*cm).seq_params).monochrome != 0,
            (*xd).is_chroma_ref,
            cfl_allowed,
        )
    };
    (*mbmi).angle_delta[PLANE_TYPE_Y as usize] = angle_y;
    (*mbmi).uv_mode = uv_mode;
    if uv_mode as i32 == UV_CFL_PRED as i32 {
        (*mbmi).cfl_alpha_idx = cfl_alpha_idx;
        (*mbmi).cfl_alpha_signs = cfl_alpha_signs;
    }
    if (*(*cm).seq_params).monochrome == 0 && (*xd).is_chroma_ref {
        (*mbmi).angle_delta[PLANE_TYPE_UV as usize] = angle_uv;
    }
    (*xd).cfl.store_y = store_cfl_required(cm, xd) as i32;
    (*mbmi).palette_mode_info.palette_size[0] = 0;
    (*mbmi).palette_mode_info.palette_size[1] = 0;
    if av1_allow_palette((*cm).features.allow_screen_content_tools as i32, bsize) != 0 {
        read_palette_mode_info_shim(cm, xd, r);
    }
    let filter_allowed = av1_filter_intra_allowed(cm, mbmi) != 0;
    {
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        core::read_filter_intra_mode_info(
            ec_ctx,
            &mut reader,
            filter_allowed,
            bsize,
            &mut (*mbmi).filter_intra_mode_info,
        );
    }
}

// SAFETY: caller guarantees `pbi`, `dcb`, `mbmi`, and `r` are valid initialized
// decoder pointers and `(*dcb).xd.error_info` has an active `setjmp` target.
unsafe fn read_inter_block_mode_info_shim(
    pbi: *mut AV1Decoder,
    dcb: *mut DecoderCodingBlock,
    mbmi: *mut MB_MODE_INFO,
    r: *mut aom_reader,
) {
    let cm = &raw mut (*pbi).common;
    let bsize = (*mbmi).bsize;
    let allow_hp = (*cm).features.allow_high_precision_mv as i32;
    let force_int_mv = (*cm).features.cur_frame_force_integer_mv;
    let allow_update_cdf = (*r).allow_update_cdf != 0;
    let xd = &raw mut (*dcb).xd;

    let mut ref_mvs = [[int_mv { as_int: 0 }; 2]; 29];
    let mut inter_mode_ctx = [0i16; 29];
    let mut pts = [0i32; 16];
    let mut pts_inref = [0i32; 16];

    (*mbmi).uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
    (*mbmi).palette_mode_info.palette_size[0] = 0;
    (*mbmi).palette_mode_info.palette_size[1] = 0;

    av1_collect_neighbors_ref_counts(xd);
    (*mbmi).ref_frame = read_ref_frames_shim(cm, xd, r, (*mbmi).segment_id() as i32);
    let is_compound = has_second_ref(mbmi) != 0;
    let ref_frame = av1_ref_frame_type((*mbmi).ref_frame.as_mut_ptr()) as MV_REFERENCE_FRAME;

    av1_find_mv_refs(
        cm,
        xd,
        mbmi,
        ref_frame,
        (*dcb).ref_mv_count.as_mut_ptr(),
        (*xd).ref_mv_stack.as_mut_ptr(),
        (*xd).weight.as_mut_ptr(),
        ref_mvs.as_mut_ptr(),
        ::core::ptr::null_mut(),
        inter_mode_ctx.as_mut_ptr(),
    );

    (*mbmi).set_ref_mv_idx(0);
    if (*mbmi).skip_mode() != 0 {
        c_assert!(
            is_compound,
            c"is_compound",
            c"upstream/aom/av1/decoder/decodemv.c",
            1304,
            c"read_inter_block_mode_info"
        );
        (*mbmi).mode = NEAREST_NEARESTMV as PREDICTION_MODE;
    } else if core::seg_active(
        &(*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_SKIP as SEG_LVL_FEATURES,
    ) || core::seg_active(
        &(*cm).seg,
        (*mbmi).segment_id(),
        SEG_LVL_GLOBALMV as SEG_LVL_FEATURES,
    ) {
        (*mbmi).mode = GLOBALMV as PREDICTION_MODE;
    } else {
        let mode_ctx =
            av1_mode_context_analyzer(inter_mode_ctx.as_mut_ptr(), (*mbmi).ref_frame.as_mut_ptr());
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        (*mbmi).mode = if is_compound {
            core::read_inter_compound_mode(ec_ctx, &mut reader, mode_ctx)
        } else {
            core::read_inter_mode(ec_ctx, &mut reader, mode_ctx)
        };
        if (*mbmi).mode as i32 == NEWMV as i32
            || (*mbmi).mode as i32 == NEW_NEWMV as i32
            || have_nearmv_in_inter_mode((*mbmi).mode) != 0
        {
            let drl_idx = core::read_drl_idx(
                ec_ctx,
                &mut reader,
                (*mbmi).mode,
                (*dcb).ref_mv_count[ref_frame as usize],
                &(*xd).weight[ref_frame as usize],
            );
            (*mbmi).set_ref_mv_idx(drl_idx);
        }
    }

    if i32::from(is_compound) != is_inter_compound_mode((*mbmi).mode) {
        aom_internal_error(
            (*xd).error_info as *mut aom_internal_error_info,
            AOM_CODEC_CORRUPT_FRAME,
            b"Prediction mode %d invalid with ref frame %d %d\0"
                .as_ptr()
                .cast::<::core::ffi::c_char>(),
            (*mbmi).mode as i32,
            (*mbmi).ref_frame[0] as i32,
            (*mbmi).ref_frame[1] as i32,
        );
    }

    let mut nearest_raw = [int_mv { as_int: 0 }; 2];
    let mut near_raw = [int_mv { as_int: 0 }; 2];
    if !is_compound && (*mbmi).mode as i32 != GLOBALMV as i32 {
        av1_find_best_ref_mvs(
            allow_hp,
            ref_mvs[(*mbmi).ref_frame[0] as usize].as_mut_ptr(),
            &raw mut nearest_raw[0],
            &raw mut near_raw[0],
            i32::from(force_int_mv),
        );
    }

    let mut nearestmv = [nearest_raw[0].as_mv, nearest_raw[1].as_mv];
    let mut nearmv = [near_raw[0].as_mv, near_raw[1].as_mv];
    let stack_idx = if is_compound || (*mbmi).mode as i32 == NEWMV as i32 {
        ref_frame as usize
    } else {
        (*mbmi).ref_frame[0] as usize
    };
    let mut stack_this = [MV { row: 0, col: 0 }; 8];
    let mut stack_comp = [MV { row: 0, col: 0 }; 8];
    for i in 0..8 {
        stack_this[i] = (*xd).ref_mv_stack[stack_idx][i].this_mv.as_mv;
        stack_comp[i] = (*xd).ref_mv_stack[stack_idx][i].comp_mv.as_mv;
    }

    let ref_mv = core::select_compound_ref_mvs(
        (*mbmi).mode,
        (*mbmi).ref_mv_idx(),
        (*dcb).ref_mv_count[ref_frame as usize],
        is_compound,
        allow_hp,
        force_int_mv,
        &stack_this,
        &stack_comp,
        &mut nearestmv,
        &mut nearmv,
    );

    if (*mbmi).skip_mode() != 0 {
        c_assert!(
            (*mbmi).mode as i32 == NEAREST_NEARESTMV as i32,
            c"mbmi->mode == NEAREST_NEARESTMV",
            c"upstream/aom/av1/decoder/decodemv.c",
            1376,
            c"read_inter_block_mode_info"
        );
    }

    let mut gm_mv = [MV { row: 0, col: 0 }; 2];
    if (*mbmi).mode as i32 == GLOBALMV as i32 || (*mbmi).mode as i32 == GLOBAL_GLOBALMV as i32 {
        gm_mv[0] = gm_get_motion_vector(
            &(*cm).global_motion[(*mbmi).ref_frame[0] as usize],
            allow_hp,
            bsize,
            (*xd).mi_col,
            (*xd).mi_row,
            i32::from(force_int_mv),
        )
        .as_mv;
        if (*mbmi).mode as i32 == GLOBAL_GLOBALMV as i32 {
            gm_mv[1] = gm_get_motion_vector(
                &(*cm).global_motion[(*mbmi).ref_frame[1] as usize],
                allow_hp,
                bsize,
                (*xd).mi_col,
                (*xd).mi_row,
                i32::from(force_int_mv),
            )
            .as_mv;
        }
    }

    let (assigned_mvs, mv_valid) = {
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        core::assign_mv_values(
            &mut reader,
            &mut ec_ctx.nmvc,
            (*mbmi).mode,
            ref_mv,
            nearestmv,
            nearmv,
            gm_mv,
            is_compound,
            allow_hp,
            force_int_mv,
        )
    };
    (*mbmi).mv[0].as_mv = assigned_mvs[0];
    if is_compound {
        (*mbmi).mv[1].as_mv = assigned_mvs[1];
    }
    aom_merge_corrupted_flag(&raw mut (*dcb).corrupted, i32::from(!mv_valid));

    (*mbmi).set_use_wedge_interintra(0);
    if (*(*cm).seq_params).enable_interintra_compound != 0
        && (*mbmi).skip_mode() == 0
        && is_interintra_allowed(mbmi) != 0
    {
        let bsize_group = size_group_lookup[bsize as usize] as usize;
        c_assert!(
            (*mbmi).ref_frame[1] as i32 == NONE_FRAME as i32,
            c"mbmi->ref_frame[1] == NONE_FRAME",
            c"upstream/aom/av1/decoder/decodemv.c",
            1389,
            c"read_inter_block_mode_info"
        );
        let interintra = {
            let (ec, buf) = reader_parts(r);
            let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
            let ec_ctx = &mut *(*xd).tile_ctx;
            core::read_interintra_mode_and_wedge(ec_ctx, &mut reader, bsize, bsize_group)
        };
        if let Some((ii_mode, use_wedge, wedge_idx)) = interintra {
            (*mbmi).ref_frame[1] = INTRA_FRAME as MV_REFERENCE_FRAME;
            (*mbmi).interintra_mode = ii_mode;
            (*mbmi).angle_delta[PLANE_TYPE_Y as usize] = 0;
            (*mbmi).angle_delta[PLANE_TYPE_UV as usize] = 0;
            (*mbmi).filter_intra_mode_info.use_filter_intra = 0;
            (*mbmi).set_use_wedge_interintra(use_wedge);
            if use_wedge != 0 {
                (*mbmi).interintra_wedge_index = wedge_idx;
            }
        }
    }

    for ref_idx in 0..(1 + has_second_ref(mbmi) as usize) {
        let frame = (*mbmi).ref_frame[ref_idx];
        (*xd).block_ref_scale_factors[ref_idx] = get_ref_scale_factors_const(cm, frame);
    }

    (*mbmi).motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
    if is_motion_variation_allowed_bsize((*mbmi).bsize) != 0
        && (*mbmi).skip_mode() == 0
        && has_second_ref(mbmi) == 0
    {
        (*mbmi).num_proj_ref = av1_findSamples(cm, xd, pts.as_mut_ptr(), pts_inref.as_mut_ptr());
    }
    av1_count_overlappable_neighbors(cm, xd);
    if (*mbmi).ref_frame[1] as i32 != INTRA_FRAME as i32
        && (*cm).features.switchable_motion_mode
        && (*mbmi).skip_mode() == 0
    {
        let last_allowed = motion_mode_allowed(
            (*xd).global_motion,
            xd,
            mbmi,
            (*cm).features.allow_warped_motion as i32,
        );
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        (*mbmi).motion_mode =
            core::read_motion_mode_from_allowed(ec_ctx, &mut reader, bsize, last_allowed);
    }

    (*mbmi).set_comp_group_idx(0);
    (*mbmi).set_compound_idx(1);
    (*mbmi).interinter_comp.type_0 = COMPOUND_AVERAGE as COMPOUND_TYPE;
    if has_second_ref(mbmi) != 0 && (*mbmi).skip_mode() == 0 {
        let masked_compound_used = is_any_masked_compound_used(bsize) != 0
            && (*(*cm).seq_params).enable_masked_compound != 0;
        let ctx_comp_group_idx = if masked_compound_used {
            get_comp_group_idx_context(xd) as usize
        } else {
            0
        };
        let enable_dist_wtd_comp = (*(*cm).seq_params).order_hint_info.enable_dist_wtd_comp != 0;
        let comp_index_ctx = if enable_dist_wtd_comp {
            get_comp_index_context(cm, xd) as usize
        } else {
            0
        };
        let cp = {
            let (ec, buf) = reader_parts(r);
            let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
            let ec_ctx = &mut *(*xd).tile_ctx;
            core::read_compound_params(
                ec_ctx,
                &mut reader,
                bsize,
                (*mbmi).mode,
                (*mbmi).motion_mode,
                (*cm).current_frame.reference_mode,
                masked_compound_used,
                enable_dist_wtd_comp,
                ctx_comp_group_idx,
                comp_index_ctx,
            )
        };
        (*mbmi).set_comp_group_idx(cp.comp_group_idx);
        (*mbmi).set_compound_idx(cp.compound_idx);
        (*mbmi).interinter_comp.type_0 = cp.comp_type;
        if cp.comp_group_idx != 0 {
            if cp.comp_type as i32 == COMPOUND_WEDGE as i32 {
                (*mbmi).interinter_comp.wedge_index = cp.wedge_index;
                (*mbmi).interinter_comp.wedge_sign = cp.wedge_sign;
            } else {
                (*mbmi).interinter_comp.mask_type = cp.mask_type;
            }
        }
    }

    let interp_filter = (*cm).features.interp_filter;
    if av1_is_interp_needed(xd) == 0 {
        set_default_interp_filters(mbmi, interp_filter);
    } else if interp_filter as i32 != SWITCHABLE as i32 {
        (*mbmi).interp_filters = av1_broadcast_interp_filter(interp_filter);
    } else {
        let enable_dual = (*(*cm).seq_params).enable_dual_filter != 0;
        let ctx0 = av1_get_pred_context_switchable_interp(xd, 0) as usize;
        let ctx1 = if enable_dual {
            av1_get_pred_context_switchable_interp(xd, 1) as usize
        } else {
            0
        };
        let (x_filter, y_filter) = {
            let (ec, buf) = reader_parts(r);
            let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
            let ec_ctx = &mut *(*xd).tile_ctx;
            core::read_switchable_interp_filters(ec_ctx, &mut reader, enable_dual, ctx0, ctx1)
        };
        (*mbmi).interp_filters.as_filters.x_filter = x_filter;
        (*mbmi).interp_filters.as_filters.y_filter = y_filter;
    }

    if (*mbmi).motion_mode as i32 == WARPED_CAUSAL as i32 {
        (*mbmi).wm_params.wmtype = AFFINE as TransformationType;
        (*mbmi).wm_params.invalid = 0;
        if (*mbmi).num_proj_ref > 1 {
            (*mbmi).num_proj_ref = av1_selectSamples(
                &raw mut (*mbmi).mv[0].as_mv,
                pts.as_mut_ptr(),
                pts_inref.as_mut_ptr(),
                (*mbmi).num_proj_ref as i32,
                bsize,
            );
        }
        if av1_find_projection(
            (*mbmi).num_proj_ref as i32,
            pts.as_mut_ptr(),
            pts_inref.as_mut_ptr(),
            bsize,
            (*mbmi).mv[0].as_mv.row as i32,
            (*mbmi).mv[0].as_mv.col as i32,
            &raw mut (*mbmi).wm_params,
            (*xd).mi_row,
            (*xd).mi_col,
        ) != 0
        {
            (*mbmi).wm_params.invalid = 1;
        }
    }
    (*xd).cfl.store_y = store_cfl_required(cm, xd) as i32;
}

// SAFETY: caller guarantees `pbi`, `dcb`, and `r` are valid initialized decoder pointers.
unsafe fn read_inter_frame_mode_info_shim(
    pbi: *mut AV1Decoder,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
) {
    let cm = &raw mut (*pbi).common;
    let xd = &raw mut (*dcb).xd;
    let mbmi = *(*xd).mi;
    let allow_update_cdf = (*r).allow_update_cdf != 0;

    (*mbmi).mv[0].as_int = 0;
    (*mbmi).mv[1].as_int = 0;
    let preskip_seg_id = read_inter_segment_id_shim(cm, xd, true, r) as u8;
    (*mbmi).set_segment_id(preskip_seg_id);

    let seg_id = (*mbmi).segment_id();
    let skip_mode = if (*cm).current_frame.skip_mode_info.skip_mode_flag == 0
        || core::seg_active(&(*cm).seg, seg_id, SEG_LVL_SKIP as SEG_LVL_FEATURES)
        || crate::av1::common::blockd::is_comp_ref_allowed((*mbmi).bsize) == 0
        || core::seg_active(&(*cm).seg, seg_id, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES)
        || core::seg_active(&(*cm).seg, seg_id, SEG_LVL_GLOBALMV as SEG_LVL_FEATURES)
    {
        0u8
    } else {
        let ctx = av1_get_skip_mode_context(xd) as usize;
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        reader.read_symbol(&mut ec_ctx.skip_mode_cdfs[ctx], 2) as u8
    };
    (*mbmi).set_skip_mode(skip_mode);

    (*mbmi).skip_txfm = if skip_mode != 0 {
        1
    } else if core::seg_active(&(*cm).seg, seg_id, SEG_LVL_SKIP as SEG_LVL_FEATURES) {
        1
    } else {
        let ctx = av1_get_skip_txfm_context(xd) as usize;
        let (ec, buf) = reader_parts(r);
        let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
        let ec_ctx = &mut *(*xd).tile_ctx;
        reader.read_symbol(&mut ec_ctx.skip_txfm_cdfs[ctx], 2) as u8
    };

    if (*cm).seg.segid_preskip == 0 {
        let postskip_seg_id = read_inter_segment_id_shim(cm, xd, false, r) as u8;
        (*mbmi).set_segment_id(postskip_seg_id);
    }
    read_cdef_shim(cm, r, xd);
    read_delta_q_params_shim(cm, xd, r);

    let inter_block = if (*mbmi).skip_mode() != 0 {
        true
    } else {
        let seg_id = (*mbmi).segment_id();
        if core::seg_active(&(*cm).seg, seg_id, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES) {
            let frame = core::seg_data(
                &(*cm).seg,
                seg_id as i32,
                SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
            );
            frame >= LAST_FRAME as i32 && frame != INTRA_FRAME as i32
        } else if core::seg_active(&(*cm).seg, seg_id, SEG_LVL_GLOBALMV as SEG_LVL_FEATURES) {
            true
        } else {
            let ctx = av1_get_intra_inter_context(xd) as usize;
            let (ec, buf) = reader_parts(r);
            let mut reader = core::SymbolReader::new(ec, buf, allow_update_cdf);
            let ec_ctx = &mut *(*xd).tile_ctx;
            reader.read_symbol(&mut ec_ctx.intra_inter_cdf[ctx], 2) != 0
        }
    };

    (*mbmi).current_qindex = (*xd).current_base_qindex;
    (*xd).above_txfm_context = (*(*cm)
        .above_contexts
        .txfm
        .offset((*xd).tile.tile_row as isize))
    .offset((*xd).mi_col as isize);
    (*xd).left_txfm_context = (*xd)
        .left_txfm_context_buffer
        .as_mut_ptr()
        .offset(((*xd).mi_row & MAX_MIB_MASK) as isize);

    if inter_block {
        read_inter_block_mode_info_shim(pbi, dcb, mbmi, r);
    } else {
        read_intra_block_mode_info_shim(cm, xd, mbmi, r);
    }
}

// SAFETY: caller guarantees `(*(*cm).cur_frame).mvs` has exclusive writable
// space for this block's `(mi_row >> 1, mi_col >> 1)` region of size
// `(y_mis >> 1) x (x_mis >> 1)` at stride `((mi_cols + 1) >> 1)`.
unsafe fn intra_copy_frame_mvs_shim(
    cm: *mut AV1_COMMON,
    mi_row: i32,
    mi_col: i32,
    x_mis: i32,
    y_mis: i32,
) {
    let frame_mvs_stride = (((*cm).mi_params.mi_cols + 1) >> 1) as usize;
    let base = (*(*cm).cur_frame)
        .mvs
        .add((mi_row >> 1) as usize * frame_mvs_stride + (mi_col >> 1) as usize);
    let x_cnt = ((x_mis + 1) >> 1) as usize;
    let y_cnt = ((y_mis + 1) >> 1) as usize;
    for h in 0..y_cnt {
        let row_ptr = base.add(h * frame_mvs_stride);
        for w in 0..x_cnt {
            (*row_ptr.add(w)).ref_frame = NONE_FRAME as MV_REFERENCE_FRAME;
        }
    }
}

// SAFETY: caller guarantees `pbi`, `dcb`, and `r` point to valid initialized
// decoder state for the current coding block, and `(*dcb).xd.mi[0]` /
// `(*dcb).xd.tile_ctx` / `(*dcb).xd.error_info` are valid for this tile worker.
pub unsafe extern "C-unwind" fn av1_read_mode_info(
    pbi: *mut AV1Decoder,
    dcb: *mut DecoderCodingBlock,
    r: *mut aom_reader,
    x_mis: i32,
    y_mis: i32,
) {
    let cm = &raw mut (*pbi).common;
    let xd = &raw mut (*dcb).xd;
    let mi = *(*xd).mi;
    (*mi).set_use_intrabc(0);
    if frame_is_intra_only(cm) != 0 {
        read_intra_frame_mode_info_shim(cm, dcb, r);
        if (*(*cm).seq_params).order_hint_info.enable_ref_frame_mvs != 0 {
            intra_copy_frame_mvs_shim(cm, (*xd).mi_row, (*xd).mi_col, x_mis, y_mis);
        }
    } else {
        read_inter_frame_mode_info_shim(pbi, dcb, r);
        if (*(*cm).seq_params).order_hint_info.enable_ref_frame_mvs != 0 {
            av1_copy_frame_mvs(cm, mi, (*xd).mi_row, (*xd).mi_col, x_mis, y_mis);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aom_dsp::bitreader::aom_reader_init;
    use crate::aom_dsp::bitwriter::{
        aom_start_encode, aom_stop_encode, aom_write_bit, aom_write_literal, aom_write_symbol,
    };

    fn uniform_cdf<const N: usize>(nsymbs: usize) -> [aom_cdf_prob; N] {
        let mut cdf = [0 as aom_cdf_prob; N];
        for s in 0..nsymbs {
            cdf[s] = ((CDF_PROB_TOP as usize) - (((s + 1) * (CDF_PROB_TOP as usize)) / nsymbs))
                as aom_cdf_prob;
        }
        cdf
    }

    #[test]
    fn neg_deinterleave_covers_all_branches() {
        // ref == 0 -> identity
        assert_eq!(av1_neg_deinterleave(3, 0, 8), 3);
        // ref >= max - 1 -> reverse
        assert_eq!(av1_neg_deinterleave(0, 7, 8), 7);
        assert_eq!(av1_neg_deinterleave(2, 7, 8), 5);
        // 2 * ref < max
        assert_eq!(av1_neg_deinterleave(0, 2, 8), 2);
        assert_eq!(av1_neg_deinterleave(1, 2, 8), 3);
        assert_eq!(av1_neg_deinterleave(2, 2, 8), 1);
        assert_eq!(av1_neg_deinterleave(5, 2, 8), 5);
        // 2 * ref >= max
        assert_eq!(av1_neg_deinterleave(0, 5, 8), 5);
        assert_eq!(av1_neg_deinterleave(1, 5, 8), 6);
        assert_eq!(av1_neg_deinterleave(2, 5, 8), 4);
        assert_eq!(av1_neg_deinterleave(5, 5, 8), 2);
    }

    #[test]
    fn merge_colors_sorts_cached_and_transmitted_palette() {
        let cached = [10u16, 40, 90];
        let mut colors = [0u16, 0, 0, 20, 50, 100];
        core::merge_colors(&mut colors, &cached, 6, 3);
        assert_eq!(colors, [10, 20, 40, 50, 90, 100]);
    }

    #[test]
    fn mv_component_and_joint_mv_round_trip() {
        let mut enc_nmvc: nmv_context = unsafe { ::core::mem::zeroed() };
        enc_nmvc.joints_cdf = uniform_cdf(4);
        for c in &mut enc_nmvc.comps {
            c.sign_cdf = uniform_cdf(2);
            c.classes_cdf = uniform_cdf(11);
            c.class0_cdf = uniform_cdf(2);
            for b in &mut c.bits_cdf {
                *b = uniform_cdf(2);
            }
            for fp in &mut c.class0_fp_cdf {
                *fp = uniform_cdf(4);
            }
            c.fp_cdf = uniform_cdf(4);
            c.class0_hp_cdf = uniform_cdf(2);
            c.hp_cdf = uniform_cdf(2);
        }
        let mut dec_nmvc = enc_nmvc;

        let mut encoded = [0u8; 64];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 1,
        };
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());
        unsafe {
            // MV_JOINT_HNZVNZ = 3
            aom_write_symbol(&raw mut writer, 3, enc_nmvc.joints_cdf.as_mut_ptr(), 4);
            // row diff: sign=1 (-), class0, d=1, fr=2, hp=1 => -( (1<<3 | 2<<1 | 1) + 1 ) = -14
            aom_write_symbol(
                &raw mut writer,
                1,
                enc_nmvc.comps[0].sign_cdf.as_mut_ptr(),
                2,
            );
            aom_write_symbol(
                &raw mut writer,
                0,
                enc_nmvc.comps[0].classes_cdf.as_mut_ptr(),
                11,
            );
            aom_write_symbol(
                &raw mut writer,
                1,
                enc_nmvc.comps[0].class0_cdf.as_mut_ptr(),
                2,
            );
            aom_write_symbol(
                &raw mut writer,
                2,
                enc_nmvc.comps[0].class0_fp_cdf[1].as_mut_ptr(),
                4,
            );
            aom_write_symbol(
                &raw mut writer,
                1,
                enc_nmvc.comps[0].class0_hp_cdf.as_mut_ptr(),
                2,
            );
            // col diff: sign=0 (+), class=1 (n=1 bit, d=1, mag=2<<3=16), fr=0, hp=0
            // => 16 + ((1<<3 | 0 | 0) + 1) = 25
            aom_write_symbol(
                &raw mut writer,
                0,
                enc_nmvc.comps[1].sign_cdf.as_mut_ptr(),
                2,
            );
            aom_write_symbol(
                &raw mut writer,
                1,
                enc_nmvc.comps[1].classes_cdf.as_mut_ptr(),
                11,
            );
            aom_write_symbol(
                &raw mut writer,
                1,
                enc_nmvc.comps[1].bits_cdf[0].as_mut_ptr(),
                2,
            );
            aom_write_symbol(&raw mut writer, 0, enc_nmvc.comps[1].fp_cdf.as_mut_ptr(), 4);
            aom_write_symbol(&raw mut writer, 0, enc_nmvc.comps[1].hp_cdf.as_mut_ptr(), 2);
            aom_stop_encode(&raw mut writer);
        }

        let mut reader_raw: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe { aom_reader_init(&raw mut reader_raw, encoded.as_ptr(), writer.pos as usize) },
            0
        );
        reader_raw.allow_update_cdf = 1;
        let (ec, buf) = unsafe { reader_parts(&raw mut reader_raw) };
        let mut sr = core::SymbolReader::new(ec, buf, true);
        let mv = core::read_mv(
            &mut sr,
            MV { row: 100, col: -20 },
            &mut dec_nmvc,
            MV_SUBPEL_HIGH_PRECISION as MvSubpelPrecision,
        );
        assert_eq!(mv.row, 86);
        assert_eq!(mv.col, 5);
        assert!(core::is_mv_valid(mv));
        assert!(!core::is_mv_valid(MV {
            row: MV_UPP as i16,
            col: 0
        }));
    }

    #[test]
    fn segment_id_rejects_out_of_range_and_delta_q_round_trip() {
        let mut enc_ctx: Box<FRAME_CONTEXT> = Box::new(unsafe { ::core::mem::zeroed() });
        enc_ctx.seg.spatial_pred_seg_cdf[0] = uniform_cdf(8);
        enc_ctx.delta_q_cdf = uniform_cdf(4);
        let mut dec_ctx = enc_ctx.clone();

        let mut encoded = [0u8; 64];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 0,
        };
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());
        unsafe {
            // Segment coded_id = 5 with pred = 0, last_active_segid = 2 -> corrupt!
            aom_write_symbol(
                &raw mut writer,
                5,
                enc_ctx.seg.spatial_pred_seg_cdf[0].as_mut_ptr(),
                8,
            );
            // Delta q: abs=3 (== DELTA_Q_SMALL), rem_bits_code=0 (rem_bits=1, thr=3), rem=1 -> abs=4, sign=1 (-) -> -4
            aom_write_symbol(&raw mut writer, 3, enc_ctx.delta_q_cdf.as_mut_ptr(), 4);
            aom_write_literal(&raw mut writer, 0, 3);
            aom_write_literal(&raw mut writer, 1, 1);
            aom_write_bit(&raw mut writer, 1);
            aom_stop_encode(&raw mut writer);
        }

        let mut reader_raw: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe { aom_reader_init(&raw mut reader_raw, encoded.as_ptr(), writer.pos as usize) },
            0
        );
        let (ec, buf) = unsafe { reader_parts(&raw mut reader_raw) };
        let mut sr = core::SymbolReader::new(ec, buf, false);

        assert!(core::read_segment_id_from_pred(&mut dec_ctx, &mut sr, 2, 0, 0, false).is_err());

        let dq_info = DeltaQInfo {
            delta_q_present_flag: 1,
            delta_q_res: 2,
            delta_lf_present_flag: 0,
            delta_lf_res: 1,
            delta_lf_multi: 0,
        };
        let mut qindex = 100;
        let mut dlf = [0i8; 4];
        let mut dlf_base = 0i8;
        let mut mbmi_dlf = [0i8; 4];
        let mut mbmi_dlf_base = 0i8;
        core::read_delta_q_params(
            &mut sr,
            &mut dec_ctx,
            &dq_info,
            3,
            BLOCK_64X64 as BLOCK_SIZE,
            BLOCK_64X64 as BLOCK_SIZE,
            16,
            0,
            0,
            0,
            &mut qindex,
            &mut dlf,
            &mut dlf_base,
            &mut mbmi_dlf,
            &mut mbmi_dlf_base,
        );
        assert_eq!(qindex, 92);
    }

    #[test]
    fn read_ref_frames_shim_avoids_mbmi_aliasing_under_miri() {
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut xd: Box<MACROBLOCKD> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mbmi: Box<MB_MODE_INFO> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut enc_ctx: Box<FRAME_CONTEXT> = Box::new(unsafe { ::core::mem::zeroed() });

        for cdf in &mut enc_ctx.comp_inter_cdf {
            *cdf = uniform_cdf(2);
        }
        for cdf in &mut enc_ctx.comp_ref_type_cdf {
            *cdf = uniform_cdf(2);
        }
        for arr in &mut enc_ctx.uni_comp_ref_cdf {
            for cdf in arr {
                *cdf = uniform_cdf(2);
            }
        }
        for arr in &mut enc_ctx.single_ref_cdf {
            for cdf in arr {
                *cdf = uniform_cdf(2);
            }
        }
        let mut dec_ctx = enc_ctx.clone();

        // Encode two blocks' reference frames:
        // 1) SINGLE_REFERENCE -> GOLDEN_FRAME (p1=0, p3=1, p5=1)
        // 2) COMPOUND_REFERENCE -> UNIDIR -> (LAST_FRAME, GOLDEN_FRAME) (p=0, p1=1, p2=1)
        let mut encoded = [0u8; 64];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 0,
        };
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());
        let bin_cdf = uniform_cdf::<3>(2);
        unsafe {
            // Block 1: mode = SINGLE_REFERENCE (0), p1=0, p3=1, p5=1
            aom_write_symbol(&raw mut writer, 0, bin_cdf.as_ptr().cast_mut(), 2);
            aom_write_symbol(&raw mut writer, 0, bin_cdf.as_ptr().cast_mut(), 2);
            aom_write_symbol(&raw mut writer, 1, bin_cdf.as_ptr().cast_mut(), 2);
            aom_write_symbol(&raw mut writer, 1, bin_cdf.as_ptr().cast_mut(), 2);
            // Block 2: mode = COMPOUND_REFERENCE (1), UNIDIR (0), p=0, p1=1, p2=1
            aom_write_symbol(&raw mut writer, 1, bin_cdf.as_ptr().cast_mut(), 2);
            aom_write_symbol(&raw mut writer, 0, bin_cdf.as_ptr().cast_mut(), 2);
            aom_write_symbol(&raw mut writer, 0, bin_cdf.as_ptr().cast_mut(), 2);
            aom_write_symbol(&raw mut writer, 1, bin_cdf.as_ptr().cast_mut(), 2);
            aom_write_symbol(&raw mut writer, 1, bin_cdf.as_ptr().cast_mut(), 2);
            aom_stop_encode(&raw mut writer);
        }

        let mut reader_raw: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe { aom_reader_init(&raw mut reader_raw, encoded.as_ptr(), writer.pos as usize) },
            0
        );

        cm.current_frame.reference_mode = REFERENCE_MODE_SELECT as REFERENCE_MODE;
        cm.current_frame.skip_mode_info.ref_frame_idx_0 = 1; // LAST2_FRAME
        cm.current_frame.skip_mode_info.ref_frame_idx_1 = 3; // GOLDEN_FRAME
        mbmi.bsize = BLOCK_16X16 as BLOCK_SIZE;

        let mut mi_slot: *mut MB_MODE_INFO = &raw mut *mbmi;
        xd.mi = &raw mut mi_slot;
        xd.tile_ctx = &raw mut *dec_ctx;

        // Exercise the exact caller shape from `read_inter_block_mode_info_shim`:
        // 1) skip_mode = 1
        unsafe {
            let mbmi_ptr = *xd.mi;
            (*mbmi_ptr).set_skip_mode(1);
            (*mbmi_ptr).ref_frame = read_ref_frames_shim(
                &raw mut *cm,
                &raw mut *xd,
                &raw mut reader_raw,
                (*mbmi_ptr).segment_id() as i32,
            );
            assert_eq!(
                (*mbmi_ptr).ref_frame,
                [
                    LAST2_FRAME as MV_REFERENCE_FRAME,
                    GOLDEN_FRAME as MV_REFERENCE_FRAME
                ]
            );

            // 2) skip_mode = 0, single reference
            (*mbmi_ptr).set_skip_mode(0);
            (*mbmi_ptr).ref_frame = read_ref_frames_shim(
                &raw mut *cm,
                &raw mut *xd,
                &raw mut reader_raw,
                (*mbmi_ptr).segment_id() as i32,
            );
            assert_eq!(
                (*mbmi_ptr).ref_frame,
                [
                    GOLDEN_FRAME as MV_REFERENCE_FRAME,
                    NONE_FRAME as MV_REFERENCE_FRAME
                ]
            );

            // 3) skip_mode = 0, unidirectional compound reference
            (*mbmi_ptr).ref_frame = read_ref_frames_shim(
                &raw mut *cm,
                &raw mut *xd,
                &raw mut reader_raw,
                (*mbmi_ptr).segment_id() as i32,
            );
            assert_eq!(
                (*mbmi_ptr).ref_frame,
                [
                    LAST_FRAME as MV_REFERENCE_FRAME,
                    GOLDEN_FRAME as MV_REFERENCE_FRAME
                ]
            );
        }
    }

    #[test]
    fn intra_copy_frame_mvs_shim_bottom_edge_with_nonzero_mi_col_miri_clean() {
        // 24x24 keyframe: mi_cols = 6, mi_rows = 6 -> 8x8 MV grid is 3x3 = 9 entries.
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut cur_frame: Box<RefCntBuffer> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mvs = vec![
            MV_REF {
                mv: int_mv { as_int: 0 },
                ref_frame: LAST_FRAME as MV_REFERENCE_FRAME,
            };
            9
        ];
        cm.mi_params.mi_cols = 6;
        cm.mi_params.mi_rows = 6;
        cur_frame.mvs = mvs.as_mut_ptr();
        cm.cur_frame = &raw mut *cur_frame;

        // Bottom-edge block with mi_col > 0 (row 2 of 3, cols 1..3):
        // previously stepped past end of `mvs` after the final row.
        unsafe {
            intra_copy_frame_mvs_shim(&raw mut *cm, 4, 2, 4, 2);
        }
        for idx in 0..9 {
            let expected = if idx == 7 || idx == 8 {
                NONE_FRAME as MV_REFERENCE_FRAME
            } else {
                LAST_FRAME as MV_REFERENCE_FRAME
            };
            assert_eq!(mvs[idx].ref_frame, expected, "idx {idx}");
        }
    }

    #[test]
    fn inter_segment_id_temporal_update_avoids_mbmi_aliasing_under_miri() {
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut cur_frame: Box<RefCntBuffer> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut xd: Box<MACROBLOCKD> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mbmi: Box<MB_MODE_INFO> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut enc_ctx: Box<FRAME_CONTEXT> = Box::new(unsafe { ::core::mem::zeroed() });
        for cdf in &mut enc_ctx.seg.pred_cdf {
            *cdf = uniform_cdf(2);
        }
        for cdf in &mut enc_ctx.seg.spatial_pred_seg_cdf {
            *cdf = uniform_cdf(8);
        }
        let mut dec_ctx = enc_ctx.clone();

        let mut encoded = [0u8; 64];
        let mut writer = aom_writer {
            pos: 0,
            buffer: ::core::ptr::null_mut(),
            size: 0,
            ec: od_ec_enc::default(),
            allow_update_cdf: 0,
        };
        aom_start_encode(&mut writer, encoded.as_mut_ptr(), encoded.len());
        let bin_cdf = uniform_cdf::<3>(2);
        unsafe {
            // Preskip call: temporal predicted = 1 -> copies segment id 3 from last_frame_seg_map.
            aom_write_symbol(&raw mut writer, 1, bin_cdf.as_ptr().cast_mut(), 2);
            // Postskip call with skip_txfm = 1: reads spatial seg_id without pred_cdf, sets seg_id_predicted = 0.
            aom_stop_encode(&raw mut writer);
        }

        let mut reader_raw: aom_reader = unsafe { ::core::mem::zeroed() };
        assert_eq!(
            unsafe { aom_reader_init(&raw mut reader_raw, encoded.as_ptr(), writer.pos as usize) },
            0
        );

        let mut cur_seg_map = [0u8; 16];
        let mut last_seg_map = [3u8; 16];
        cm.mi_params.mi_cols = 4;
        cm.mi_params.mi_rows = 4;
        cm.seg.enabled = 1;
        cm.seg.update_map = 1;
        cm.seg.temporal_update = 1;
        cm.seg.segid_preskip = 1;
        cm.seg.last_active_segid = 7;
        cm.last_frame_seg_map = last_seg_map.as_mut_ptr();
        cur_frame.seg_map = cur_seg_map.as_mut_ptr();
        cm.cur_frame = &raw mut *cur_frame;

        mbmi.bsize = BLOCK_8X8 as BLOCK_SIZE;
        let mut mi_slot: *mut MB_MODE_INFO = &raw mut *mbmi;
        xd.mi = &raw mut mi_slot;
        xd.tile_ctx = &raw mut *dec_ctx;

        unsafe {
            let mbmi_ptr = *xd.mi;
            // Preskip path: temporal_update = 1 writes `set_seg_id_predicted(1)` inside shim.
            let seg_id =
                read_inter_segment_id_shim(&raw mut *cm, &raw mut *xd, true, &raw mut reader_raw)
                    as u8;
            (*mbmi_ptr).set_segment_id(seg_id);
            assert_eq!((*mbmi_ptr).segment_id(), 3);
            assert_eq!((*mbmi_ptr).seg_id_predicted(), 1);

            // Postskip path with skip_txfm = 1: writes `set_seg_id_predicted(0)` inside shim.
            cm.seg.segid_preskip = 0;
            (*mbmi_ptr).skip_txfm = 1;
            let seg_id2 =
                read_inter_segment_id_shim(&raw mut *cm, &raw mut *xd, false, &raw mut reader_raw)
                    as u8;
            (*mbmi_ptr).set_segment_id(seg_id2);
            assert_eq!((*mbmi_ptr).seg_id_predicted(), 0);
        }
    }
}
