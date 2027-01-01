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

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::bitreader::reader_parts;
use crate::av1::common::av1_common_int::{
    get_mi_grid_idx, get_ref_scale_factors_const, get_y_mode_cdf, num_planes_from_seq,
};
use crate::av1::common::blockd::{mbmi_is_inter, motion_mode_allowed};
use crate::av1::common::cfl::{is_cfl_allowed, store_cfl_required};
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
    av1_count_overlappable_neighbors, av1_is_interp_needed, set_default_interp_filters,
};
use crate::av1::common::reconintra::{av1_allow_intrabc, av1_filter_intra_allowed};
use crate::av1::common::seg_common::set_segment_id;
use crate::av1::common::warped_motion::av1_find_projection;
use crate::av1::decoder::types::*;
use crate::types::*;

#[forbid(unsafe_code)]
mod core {
    use crate::aom_dsp::aom_dsp_common::clamp;
    use crate::aom_dsp::bitreader::{read_bit, read_cdf, read_literal};
    use crate::aom_dsp::prob::update_cdf_slice;
    use crate::aom_ports::bitops::aom_ceil_log2;
    use crate::av1::common::blockd::{
        av1_allow_palette, av1_get_ext_tx_set_type, av1_num_ext_tx_set, compound_ref0_mode,
        compound_ref1_mode, fimode_to_intradir, get_ext_tx_set, get_ext_tx_types, get_uv_mode,
        have_nearmv_in_inter_mode, interintra_allowed_ref, is_comp_ref_allowed,
        is_inter_compound_mode, is_interintra_allowed_bsize, is_interintra_allowed_mode,
        is_motion_variation_allowed_bsize, mbmi_has_second_ref, mbmi_is_intrabc,
    };
    use crate::av1::common::common_data::{
        mi_size_high, mi_size_wide, size_group_lookup, txsize_sqr_map,
    };
    use crate::av1::common::entropymode::av1_ext_tx_inv;
    use crate::av1::common::entropymv::{mv_joint_horizontal, mv_joint_vertical};
    use crate::av1::common::filter::av1_broadcast_interp_filter;
    use crate::av1::common::mv::core::integer_mv_precision;
    use crate::av1::common::mv::kZeroMv;
    use crate::av1::common::pred_common::av1_get_palette_bsize_ctx;
    use crate::av1::common::reconinter::{
        av1_is_wedge_used, is_any_masked_compound_used, is_interinter_compound_used,
    };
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn read_tx_type_for_block(
        ec_ctx: &mut FRAME_CONTEXT,
        reader: &mut SymbolReader<'_>,
        seg: &segmentation,
        mbmi: &MB_MODE_INFO,
        qindex: i32,
        inter_block: i32,
        reduced_tx_set_used: i32,
        tx_size: TX_SIZE,
    ) -> u8 {
        let seg_skip = seg_active(seg, mbmi.segment_id(), SEG_LVL_SKIP as SEG_LVL_FEATURES);
        let skip_or_lossless = mbmi.skip_txfm != 0 || seg_skip || qindex == 0;
        let intra_mode = if mbmi.filter_intra_mode_info.use_filter_intra != 0 {
            fimode_to_intradir[mbmi.filter_intra_mode_info.filter_intra_mode as usize]
        } else {
            mbmi.mode
        };
        read_tx_type(
            ec_ctx,
            reader,
            tx_size,
            inter_block,
            reduced_tx_set_used,
            skip_or_lossless,
            intra_mode,
        )
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(super) fn read_tx_type_into(
        tx_cell: &mut ::core::mem::MaybeUninit<u8>,
        ec_ctx: &mut FRAME_CONTEXT,
        ec: &mut OdEcDecCore,
        buf: &[u8],
        allow_update_cdf: bool,
        seg: &segmentation,
        mbmi: &MB_MODE_INFO,
        qindex: i32,
        inter_block: i32,
        reduced_tx_set_used: i32,
        tx_size: TX_SIZE,
    ) {
        let mut rd = SymbolReader::new(ec, buf, allow_update_cdf);
        tx_cell.write(read_tx_type_for_block(
            ec_ctx,
            &mut rd,
            seg,
            mbmi,
            qindex,
            inter_block,
            reduced_tx_set_used,
            tx_size,
        ));
    }

    #[derive(Copy, Clone)]
    pub(super) struct MvFrameInfo {
        pub(super) frame_is_intra_only: bool,
        pub(super) num_planes: i32,
        pub(super) monochrome: bool,
        pub(super) bit_depth: i32,
        pub(super) sb_size: BLOCK_SIZE,
        pub(super) mib_size: i32,
        pub(super) mib_size_log2: i32,
        pub(super) mi_cols: i32,
        pub(super) mi_rows: i32,
        pub(super) seg_enabled: u8,
        pub(super) seg_update_map: u8,
        pub(super) seg_temporal_update: u8,
        pub(super) seg_preskip: u8,
        pub(super) seg_last_active: i32,
        pub(super) delta_q_info: DeltaQInfo,
        pub(super) cdef_bits: i32,
        pub(super) coded_lossless: bool,
        pub(super) features_allow_intrabc: bool,
        pub(super) allow_intrabc_frame: bool,
        pub(super) allow_screen_content_tools: i32,
        pub(super) allow_high_precision_mv: i32,
        pub(super) cur_frame_force_integer_mv: bool,
        pub(super) switchable_motion_mode: bool,
        pub(super) allow_warped_motion: i32,
        pub(super) interp_filter: InterpFilter,
        pub(super) enable_interintra_compound: bool,
        pub(super) enable_masked_compound: bool,
        pub(super) enable_dist_wtd_comp: bool,
        pub(super) enable_dual_filter: bool,
        pub(super) enable_ref_frame_mvs: bool,
        pub(super) skip_mode_flag: i32,
        pub(super) skip_mode_ref0: i32,
        pub(super) skip_mode_ref1: i32,
        pub(super) reference_mode: REFERENCE_MODE,
    }

    #[derive(Copy, Clone)]
    pub(super) enum RefPredBin {
        UniCompP,
        UniCompP1,
        UniCompP2,
        CompRefP,
        CompRefP1,
        CompRefP2,
        CompBwdRefP,
        CompBwdRefP1,
        SingleRefP1,
        SingleRefP2,
        SingleRefP3,
        SingleRefP4,
        SingleRefP5,
        SingleRefP6,
    }

    #[derive(Copy, Clone)]
    pub(super) enum SegMapOp {
        Set {
            mi_row: i32,
            mi_col: i32,
            x_mis: i32,
            y_mis: i32,
            segment_id: u8,
        },
        CopyFromLast {
            mi_row: i32,
            mi_col: i32,
            x_mis: i32,
            y_mis: i32,
        },
        MinFromLast {
            mi_row: i32,
            mi_col: i32,
            x_mis: i32,
            y_mis: i32,
        },
        ClearIntraMvs {
            mi_row: i32,
            mi_col: i32,
            x_mis: i32,
            y_mis: i32,
        },
    }

    #[derive(Copy, Clone)]
    pub(super) enum MvQuery {
        PredContextSegId,
        SkipTxfmContext,
        SkipModeContext,
        IntraInterContext,
        RefModeContext,
        CompRefTypeContext,
        PaletteModeCtx,
        IsCflAllowed,
        StoreCflRequired,
        FilterIntraAllowed,
        CompGroupIdxCtx,
        CompIndexCtx,
        IsInterpNeeded,
        SwitchableInterpCtx(i32),
        MotionModeAllowed(i32),
        RefFrameType,
        SegActive(u8, SEG_LVL_FEATURES),
        SegData(i32, SEG_LVL_FEATURES),
    }

    pub(super) enum MvCmd<'a> {
        SpatialSegPred(&'a mut i32, &'a mut u8),
        PaletteCache(i32, &'a mut [u16; 16], &'a mut usize),
        CollectNeighborsRefCounts,
        FindMvRefs(MV_REFERENCE_FRAME, &'a mut [[int_mv; 2]], &'a mut [i16; 29]),
        ModeContextAnalyzer(&'a mut [i16; 29], &'a mut i16),
        FindBestRefMvs(i32, &'a mut [int_mv; 2], &'a mut MV, &'a mut MV, i32),
        FindRefDv(&'a mut MV, i32),
        ReadRefMvStack(usize, &'a mut [MV; 8], &'a mut [MV; 8]),
        GmMotionVector(MV_REFERENCE_FRAME, i32, BLOCK_SIZE, i32, &'a mut MV),
        IsDvValid(MV, BLOCK_SIZE, i32, &'a mut bool),
        MergeCorrupted(bool),
        SetRefScaleFactors(usize),
        FindSamples(&'a mut [i32; 16], &'a mut [i32; 16], &'a mut u8),
        CountOverlappableNeighbors,
        SetDefaultInterpFilters(InterpFilter),
        SelectAndProjectWarp(&'a mut [i32; 16], &'a mut [i32; 16], BLOCK_SIZE),
        CopyFrameMvs(i32, i32),
        RefMvCount(usize, &'a mut u8),
        CorruptError(&'static [u8]),
        InvalidModeError(i32, i32, i32),
    }

    #[inline]
    pub(super) fn check_mi_rect(
        mi_row: i32,
        mi_col: i32,
        x_mis: i32,
        y_mis: i32,
        mi_rows: i32,
        mi_cols: i32,
    ) {
        assert!(
            mi_row >= 0
                && mi_col >= 0
                && x_mis >= 0
                && y_mis >= 0
                && mi_rows >= 0
                && mi_cols >= 0
                && mi_rows.checked_mul(mi_cols).is_some()
                && mi_row.checked_add(y_mis).is_some_and(|e| e <= mi_rows)
                && mi_col.checked_add(x_mis).is_some_and(|e| e <= mi_cols)
        );
    }

    #[inline]
    pub(super) fn assert_distinct_seg_maps(same: bool) {
        c_assert!(
            !same,
            c"last_segment_ids != current_segment_ids",
            c"upstream/aom/av1/decoder/decodemv.c",
            342,
            c"copy_segment_id"
        );
    }

    #[inline]
    pub(super) fn min_seg_row(row: &[u8], mut best: i32) -> i32 {
        for &v in row {
            if (v as i32) < best {
                best = v as i32;
            }
        }
        best
    }

    #[inline]
    pub(super) fn assert_valid_seg_id(segment_id: i32) {
        c_assert!(
            segment_id >= 0 && segment_id < 8,
            c"segment_id >= 0 && segment_id < MAX_SEGMENTS",
            c"upstream/aom/av1/decoder/decodemv.c",
            310,
            c"dec_get_segment_id"
        );
    }

    #[inline]
    pub(super) fn mv_rect(
        mi_cols: i32,
        mi_row: i32,
        mi_col: i32,
        x_mis: i32,
        y_mis: i32,
    ) -> (usize, usize, usize, usize, usize) {
        (
            ((mi_cols + 1) >> 1) as usize,
            (mi_row >> 1) as usize,
            (mi_col >> 1) as usize,
            ((x_mis + 1) >> 1) as usize,
            ((y_mis + 1) >> 1) as usize,
        )
    }

    #[inline]
    pub(super) fn clear_mv_row(row: &mut [MV_REF]) {
        for entry in row {
            entry.ref_frame = NONE_FRAME as MV_REFERENCE_FRAME;
        }
    }

    pub(super) trait MvOps {
        fn frame_info(&self) -> MvFrameInfo;
        fn with_reader_ctx<R>(
            &mut self,
            f: impl FnOnce(&mut SymbolReader<'_>, &mut FRAME_CONTEXT) -> R,
        ) -> R;
        fn with_mbmi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R;
        fn xd_pos(&self) -> (i32, i32);
        fn xd_cdef_transmitted(&self) -> [bool; 4];
        fn set_xd_cdef_transmitted(&mut self, v: [bool; 4]);
        fn xd_delta_q_state(&self) -> (i32, [i8; 4], i8);
        fn set_xd_delta_q_state(&mut self, qindex: i32, dlf: [i8; 4], dlf_base: i8);
        fn xd_current_base_qindex(&self) -> i32;
        fn xd_is_chroma_ref(&self) -> bool;
        fn xd_weights(&self, ref_frame: usize) -> [u16; 8];
        fn set_xd_cfl_store_y(&mut self, store_y: i32);
        fn read_pred_bin(&mut self, which: RefPredBin) -> i32;
        fn read_y_mode_intra_frame(&mut self) -> PREDICTION_MODE;
        fn seg_map_op(&mut self, op: SegMapOp) -> i32;
        fn set_cdef_strength(&mut self, grid_row: i32, grid_col: i32, strength: i8);
        fn set_txfm_contexts(&mut self);
        fn query(&mut self, q: MvQuery) -> i32;
        fn exec(&mut self, cmd: MvCmd<'_>);
    }

    fn read_cdef(ops: &mut impl MvOps, info: &MvFrameInfo) {
        let skip_txfm = ops.with_mbmi(|m| m.skip_txfm);
        let (mi_row, mi_col) = ops.xd_pos();
        let mut cdef_transmitted = ops.xd_cdef_transmitted();
        let res = ops.with_reader_ctx(|reader, _| {
            read_cdef_step(
                reader,
                info.coded_lossless,
                info.features_allow_intrabc,
                info.cdef_bits,
                info.mib_size,
                info.sb_size,
                mi_row,
                mi_col,
                skip_txfm,
                &mut cdef_transmitted,
            )
        });
        ops.set_xd_cdef_transmitted(cdef_transmitted);
        if let Some((grid_row, grid_col, strength)) = res {
            ops.set_cdef_strength(grid_row, grid_col, strength);
        }
    }

    #[inline]
    fn seg_feat_active(
        ops: &mut impl MvOps,
        info: &MvFrameInfo,
        seg_id: u8,
        feat: SEG_LVL_FEATURES,
    ) -> bool {
        info.seg_enabled != 0 && ops.query(MvQuery::SegActive(seg_id, feat)) != 0
    }

    fn read_segment_id(ops: &mut impl MvOps, info: &MvFrameInfo, skip: bool) -> i32 {
        let mut cdf_num = 0i32;
        let mut pred = 0u8;
        ops.exec(MvCmd::SpatialSegPred(&mut cdf_num, &mut pred));
        let res = ops.with_reader_ctx(|reader, ec_ctx| {
            read_segment_id_from_pred(ec_ctx, reader, info.seg_last_active, pred, cdf_num, skip)
        });
        match res {
            Ok(id) => id,
            Err(msg) => {
                ops.exec(MvCmd::CorruptError(msg));
                0
            }
        }
    }

    fn read_intra_segment_id(
        ops: &mut impl MvOps,
        info: &MvFrameInfo,
        bsize: BLOCK_SIZE,
        skip: bool,
    ) -> i32 {
        if info.seg_enabled == 0 {
            return 0;
        }
        c_assert!(
            info.seg_update_map != 0 && info.seg_temporal_update == 0,
            c"seg->update_map && !seg->temporal_update",
            c"upstream/aom/av1/decoder/decodemv.c",
            319,
            c"read_intra_segment_id"
        );
        let (mi_row, mi_col) = ops.xd_pos();
        let x_mis = (info.mi_cols - mi_col).min(mi_size_wide[bsize as usize] as i32);
        let y_mis = (info.mi_rows - mi_row).min(mi_size_high[bsize as usize] as i32);
        let segment_id = read_segment_id(ops, info, skip);
        ops.seg_map_op(SegMapOp::Set {
            mi_row,
            mi_col,
            x_mis,
            y_mis,
            segment_id: segment_id as u8,
        });
        segment_id
    }

    pub(super) fn read_inter_segment_id(
        ops: &mut impl MvOps,
        info: &MvFrameInfo,
        preskip: bool,
    ) -> i32 {
        let (bsize, skip_txfm) = ops.with_mbmi(|m| (m.bsize, m.skip_txfm));
        let (mi_row, mi_col) = ops.xd_pos();
        let x_mis = (info.mi_cols - mi_col).min(mi_size_wide[bsize as usize] as i32);
        let y_mis = (info.mi_rows - mi_row).min(mi_size_high[bsize as usize] as i32);

        if info.seg_enabled == 0 {
            return 0;
        }
        if info.seg_update_map == 0 {
            ops.seg_map_op(SegMapOp::CopyFromLast {
                mi_row,
                mi_col,
                x_mis,
                y_mis,
            });
            return ops.seg_map_op(SegMapOp::MinFromLast {
                mi_row,
                mi_col,
                x_mis,
                y_mis,
            });
        }

        if preskip {
            if info.seg_preskip == 0 {
                return 0;
            }
        } else if skip_txfm != 0 {
            if info.seg_temporal_update != 0 {
                ops.with_mbmi(|m| m.set_seg_id_predicted(0));
            }
            let segment_id = read_segment_id(ops, info, true) as u8;
            ops.seg_map_op(SegMapOp::Set {
                mi_row,
                mi_col,
                x_mis,
                y_mis,
                segment_id,
            });
            return segment_id as i32;
        }

        let segment_id = if info.seg_temporal_update != 0 {
            let ctx = ops.query(MvQuery::PredContextSegId) as usize;
            let predicted = ops.with_reader_ctx(|reader, ec_ctx| {
                reader.read_symbol(&mut ec_ctx.seg.pred_cdf[ctx], 2)
            }) as u8;
            ops.with_mbmi(|m| m.set_seg_id_predicted(predicted));
            if predicted != 0 {
                ops.seg_map_op(SegMapOp::MinFromLast {
                    mi_row,
                    mi_col,
                    x_mis,
                    y_mis,
                }) as u8
            } else {
                read_segment_id(ops, info, false) as u8
            }
        } else {
            read_segment_id(ops, info, false) as u8
        };
        ops.seg_map_op(SegMapOp::Set {
            mi_row,
            mi_col,
            x_mis,
            y_mis,
            segment_id,
        });
        segment_id as i32
    }

    fn read_delta_q_for_block(ops: &mut impl MvOps, info: &MvFrameInfo) {
        if info.delta_q_info.delta_q_present_flag == 0 {
            return;
        }
        let (bsize, skip_txfm, mut mbmi_dlf, mut mbmi_dlf_base) =
            ops.with_mbmi(|m| (m.bsize, m.skip_txfm, m.delta_lf, m.delta_lf_from_base));
        let (mi_row, mi_col) = ops.xd_pos();
        let (mut qindex, mut dlf, mut dlf_base) = ops.xd_delta_q_state();
        ops.with_reader_ctx(|reader, ec_ctx| {
            read_delta_q_params(
                reader,
                ec_ctx,
                &info.delta_q_info,
                info.num_planes,
                bsize,
                info.sb_size,
                info.mib_size,
                skip_txfm,
                mi_row,
                mi_col,
                &mut qindex,
                &mut dlf,
                &mut dlf_base,
                &mut mbmi_dlf,
                &mut mbmi_dlf_base,
            );
        });
        ops.set_xd_delta_q_state(qindex, dlf, dlf_base);
        ops.with_mbmi(|m| {
            m.delta_lf = mbmi_dlf;
            m.delta_lf_from_base = mbmi_dlf_base;
        });
    }

    fn read_palette_mode_info(ops: &mut impl MvOps, info: &MvFrameInfo) {
        let (bsize, mode, uv_mode) = ops.with_mbmi(|m| (m.bsize, m.mode, m.uv_mode));
        c_assert!(
            av1_allow_palette(info.allow_screen_content_tools, bsize) != 0,
            c"av1_allow_palette(cm->features.allow_screen_content_tools, bsize)",
            c"upstream/aom/av1/decoder/decodemv.c",
            572,
            c"read_palette_mode_info"
        );

        if mode as i32 == DC_PRED as i32 {
            let palette_mode_ctx = ops.query(MvQuery::PaletteModeCtx);
            let y_size = ops.with_reader_ctx(|reader, ec_ctx| {
                read_palette_size_y(ec_ctx, reader, bsize, palette_mode_ctx)
            });
            if y_size != 0 {
                let mut color_cache = [0u16; 16];
                let mut n_cache = 0usize;
                ops.exec(MvCmd::PaletteCache(0, &mut color_cache, &mut n_cache));
                let mut palette_colors = ops.with_mbmi(|m| {
                    m.palette_mode_info.palette_size[0] = y_size;
                    m.palette_mode_info.palette_colors
                });
                ops.with_reader_ctx(|reader, _| {
                    read_palette_colors_y(
                        reader,
                        info.bit_depth,
                        &color_cache,
                        n_cache,
                        &mut palette_colors,
                        y_size as usize,
                    );
                });
                ops.with_mbmi(|m| m.palette_mode_info.palette_colors = palette_colors);
            }
        }

        let is_chroma_ref = ops.xd_is_chroma_ref();
        if info.num_planes > 1 && uv_mode as i32 == UV_DC_PRED as i32 && is_chroma_ref {
            let y_size = ops.with_mbmi(|m| m.palette_mode_info.palette_size[0]);
            let uv_size = ops.with_reader_ctx(|reader, ec_ctx| {
                read_palette_size_uv(ec_ctx, reader, bsize, y_size)
            });
            if uv_size != 0 {
                let mut color_cache = [0u16; 16];
                let mut n_cache = 0usize;
                ops.exec(MvCmd::PaletteCache(1, &mut color_cache, &mut n_cache));
                let mut palette_colors = ops.with_mbmi(|m| {
                    m.palette_mode_info.palette_size[1] = uv_size;
                    m.palette_mode_info.palette_colors
                });
                ops.with_reader_ctx(|reader, _| {
                    read_palette_colors_uv(
                        reader,
                        info.bit_depth,
                        &color_cache,
                        n_cache,
                        &mut palette_colors,
                        uv_size as usize,
                    );
                });
                ops.with_mbmi(|m| m.palette_mode_info.palette_colors = palette_colors);
            }
        }
    }

    fn read_intrabc_info(ops: &mut impl MvOps, info: &MvFrameInfo) {
        let use_intrabc = ops
            .with_reader_ctx(|reader, ec_ctx| reader.read_symbol(&mut ec_ctx.intrabc_cdf, 2))
            as u8;
        ops.with_mbmi(|m| m.set_use_intrabc(use_intrabc));
        if use_intrabc != 0 {
            let bsize = ops.with_mbmi(|m| {
                m.mode = DC_PRED as PREDICTION_MODE;
                m.uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
                m.interp_filters = av1_broadcast_interp_filter(BILINEAR);
                m.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE;
                m.bsize
            });
            let mut inter_mode_ctx = [0i16; 29];
            let mut ref_mvs = [[int_mv { as_int: 0 }; 2]; 1];
            ops.exec(MvCmd::FindMvRefs(
                INTRA_FRAME as MV_REFERENCE_FRAME,
                &mut ref_mvs,
                &mut inter_mode_ctx,
            ));
            let mut nearestmv = MV { row: 0, col: 0 };
            let mut nearmv = MV { row: 0, col: 0 };
            ops.exec(MvCmd::FindBestRefMvs(
                0,
                &mut ref_mvs[INTRA_FRAME as usize],
                &mut nearestmv,
                &mut nearmv,
                0,
            ));
            let mut ref_mv = if nearestmv.row == 0 && nearestmv.col == 0 {
                nearmv
            } else {
                nearestmv
            };
            if ref_mv.row == 0 && ref_mv.col == 0 {
                ops.exec(MvCmd::FindRefDv(&mut ref_mv, info.mib_size));
            }
            let mut valid_dv = ((ref_mv.col as i32) & 7 == 0) && ((ref_mv.row as i32) & 7 == 0);
            ref_mv.col = ((ref_mv.col as i32 >> 3) * 8) as i16;
            ref_mv.row = ((ref_mv.row as i32 >> 3) * 8) as i16;
            let decoded_mv = ops.with_reader_ctx(|reader, ec_ctx| {
                read_dv_quantized(reader, ref_mv, &mut ec_ctx.ndvc)
            });
            ops.with_mbmi(|m| m.mv[0].as_mv = decoded_mv);
            let mut dv_ok = false;
            if valid_dv && is_mv_valid(decoded_mv) {
                ops.exec(MvCmd::IsDvValid(
                    decoded_mv,
                    bsize,
                    info.mib_size_log2,
                    &mut dv_ok,
                ));
            }
            valid_dv = valid_dv && is_mv_valid(decoded_mv) && dv_ok;
            if !valid_dv {
                ops.exec(MvCmd::CorruptError(b"Invalid intrabc dv\0"));
            }
        }
    }

    pub(super) fn read_ref_frames(
        ops: &mut impl MvOps,
        info: &MvFrameInfo,
        segment_id: i32,
    ) -> [MV_REFERENCE_FRAME; 2] {
        let (skip_mode, bsize) = ops.with_mbmi(|m| (m.skip_mode(), m.bsize));
        if skip_mode != 0 {
            return [
                (LAST_FRAME as i32 + info.skip_mode_ref0) as MV_REFERENCE_FRAME,
                (LAST_FRAME as i32 + info.skip_mode_ref1) as MV_REFERENCE_FRAME,
            ];
        }
        if seg_feat_active(
            ops,
            info,
            segment_id as u8,
            SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
        ) {
            return [
                ops.query(MvQuery::SegData(
                    segment_id,
                    SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
                )) as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME,
            ];
        }
        if seg_feat_active(
            ops,
            info,
            segment_id as u8,
            SEG_LVL_SKIP as SEG_LVL_FEATURES,
        ) || seg_feat_active(
            ops,
            info,
            segment_id as u8,
            SEG_LVL_GLOBALMV as SEG_LVL_FEATURES,
        ) {
            return [
                LAST_FRAME as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME,
            ];
        }

        let mut ref_frame = [NONE_FRAME as MV_REFERENCE_FRAME; 2];
        let ref_mode_ctx = ops.query(MvQuery::RefModeContext);
        let mode = ops.with_reader_ctx(|reader, ec_ctx| {
            read_block_reference_mode(ec_ctx, reader, bsize, info.reference_mode, ref_mode_ctx)
        });

        if mode as i32 == COMPOUND_REFERENCE as i32 {
            let comp_ctx = ops.query(MvQuery::CompRefTypeContext) as usize;
            let comp_ref_type = ops.with_reader_ctx(|reader, ec_ctx| {
                reader.read_symbol(&mut ec_ctx.comp_ref_type_cdf[comp_ctx], 2)
                    as COMP_REFERENCE_TYPE
            });
            if comp_ref_type as i32 == UNIDIR_COMP_REFERENCE as i32 {
                if ops.read_pred_bin(RefPredBin::UniCompP) != 0 {
                    ref_frame[0] = BWDREF_FRAME as MV_REFERENCE_FRAME;
                    ref_frame[1] = ALTREF_FRAME as MV_REFERENCE_FRAME;
                } else if ops.read_pred_bin(RefPredBin::UniCompP1) != 0 {
                    if ops.read_pred_bin(RefPredBin::UniCompP2) != 0 {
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
            if ops.read_pred_bin(RefPredBin::CompRefP) == 0 {
                ref_frame[0] = if ops.read_pred_bin(RefPredBin::CompRefP1) != 0 {
                    LAST2_FRAME as MV_REFERENCE_FRAME
                } else {
                    LAST_FRAME as MV_REFERENCE_FRAME
                };
            } else {
                ref_frame[0] = if ops.read_pred_bin(RefPredBin::CompRefP2) != 0 {
                    GOLDEN_FRAME as MV_REFERENCE_FRAME
                } else {
                    LAST3_FRAME as MV_REFERENCE_FRAME
                };
            }
            if ops.read_pred_bin(RefPredBin::CompBwdRefP) == 0 {
                ref_frame[1] = if ops.read_pred_bin(RefPredBin::CompBwdRefP1) != 0 {
                    ALTREF2_FRAME as MV_REFERENCE_FRAME
                } else {
                    BWDREF_FRAME as MV_REFERENCE_FRAME
                };
            } else {
                ref_frame[1] = ALTREF_FRAME as MV_REFERENCE_FRAME;
            }
        } else if mode as i32 == SINGLE_REFERENCE as i32 {
            if ops.read_pred_bin(RefPredBin::SingleRefP1) != 0 {
                if ops.read_pred_bin(RefPredBin::SingleRefP2) == 0 {
                    ref_frame[0] = if ops.read_pred_bin(RefPredBin::SingleRefP6) != 0 {
                        ALTREF2_FRAME as MV_REFERENCE_FRAME
                    } else {
                        BWDREF_FRAME as MV_REFERENCE_FRAME
                    };
                } else {
                    ref_frame[0] = ALTREF_FRAME as MV_REFERENCE_FRAME;
                }
            } else if ops.read_pred_bin(RefPredBin::SingleRefP3) != 0 {
                ref_frame[0] = if ops.read_pred_bin(RefPredBin::SingleRefP5) != 0 {
                    GOLDEN_FRAME as MV_REFERENCE_FRAME
                } else {
                    LAST3_FRAME as MV_REFERENCE_FRAME
                };
            } else {
                ref_frame[0] = if ops.read_pred_bin(RefPredBin::SingleRefP4) != 0 {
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

    fn finish_intra_mode_info(
        ops: &mut impl MvOps,
        info: &MvFrameInfo,
        bsize: BLOCK_SIZE,
        y_mode: PREDICTION_MODE,
        reset_palette_sizes: bool,
    ) {
        let cfl_allowed = ops.query(MvQuery::IsCflAllowed) as CFL_ALLOWED_TYPE;
        let is_chroma_ref = ops.xd_is_chroma_ref();
        let (angle_y, uv_mode, cfl_alpha_idx, cfl_alpha_signs, angle_uv) =
            ops.with_reader_ctx(|reader, ec_ctx| {
                read_intra_uv_and_angles(
                    ec_ctx,
                    reader,
                    bsize,
                    y_mode,
                    info.monochrome,
                    is_chroma_ref,
                    cfl_allowed,
                )
            });
        ops.with_mbmi(|m| {
            m.angle_delta[PLANE_TYPE_Y as usize] = angle_y;
            m.uv_mode = uv_mode;
            if uv_mode as i32 == UV_CFL_PRED as i32 {
                m.cfl_alpha_idx = cfl_alpha_idx;
                m.cfl_alpha_signs = cfl_alpha_signs;
            }
            if !info.monochrome && is_chroma_ref {
                m.angle_delta[PLANE_TYPE_UV as usize] = angle_uv;
            }
            if reset_palette_sizes {
                m.palette_mode_info.palette_size[0] = 0;
                m.palette_mode_info.palette_size[1] = 0;
            }
        });
        let store_y = ops.query(MvQuery::StoreCflRequired);
        ops.set_xd_cfl_store_y(store_y);
        if av1_allow_palette(info.allow_screen_content_tools, bsize) != 0 {
            read_palette_mode_info(ops, info);
        }
        let filter_allowed = ops.query(MvQuery::FilterIntraAllowed) != 0;
        let mut filter_info = ops.with_mbmi(|m| m.filter_intra_mode_info);
        ops.with_reader_ctx(|reader, ec_ctx| {
            read_filter_intra_mode_info(ec_ctx, reader, filter_allowed, bsize, &mut filter_info);
        });
        ops.with_mbmi(|m| m.filter_intra_mode_info = filter_info);
    }

    fn read_intra_frame_mode_info(ops: &mut impl MvOps, info: &MvFrameInfo) {
        let bsize = ops.with_mbmi(|m| m.bsize);
        if info.seg_preskip != 0 {
            let seg_id = read_intra_segment_id(ops, info, bsize, false) as u8;
            ops.with_mbmi(|m| m.set_segment_id(seg_id));
        }
        let seg_id = ops.with_mbmi(|m| m.segment_id());
        let skip_txfm = if seg_feat_active(ops, info, seg_id, SEG_LVL_SKIP as SEG_LVL_FEATURES) {
            1u8
        } else {
            let ctx = ops.query(MvQuery::SkipTxfmContext) as usize;
            ops.with_reader_ctx(|reader, ec_ctx| {
                reader.read_symbol(&mut ec_ctx.skip_txfm_cdfs[ctx], 2)
            }) as u8
        };
        ops.with_mbmi(|m| m.skip_txfm = skip_txfm);
        if info.seg_preskip == 0 {
            let seg_id = read_intra_segment_id(ops, info, bsize, skip_txfm != 0) as u8;
            ops.with_mbmi(|m| m.set_segment_id(seg_id));
        }

        read_cdef(ops, info);
        read_delta_q_for_block(ops, info);
        let qindex = ops.xd_current_base_qindex();
        ops.with_mbmi(|m| {
            m.current_qindex = qindex;
            m.ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
            m.ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
            m.palette_mode_info.palette_size[0] = 0;
            m.palette_mode_info.palette_size[1] = 0;
            m.filter_intra_mode_info.use_filter_intra = 0;
        });
        ops.set_txfm_contexts();

        if info.allow_intrabc_frame {
            read_intrabc_info(ops, info);
            if ops.with_mbmi(|m| mbmi_is_intrabc(m)) {
                return;
            }
        }

        let y_mode = ops.read_y_mode_intra_frame();
        ops.with_mbmi(|m| m.mode = y_mode);
        finish_intra_mode_info(ops, info, bsize, y_mode, false);
    }

    fn read_intra_block_mode_info(ops: &mut impl MvOps, info: &MvFrameInfo) {
        let bsize = ops.with_mbmi(|m| {
            m.ref_frame[0] = INTRA_FRAME as MV_REFERENCE_FRAME;
            m.ref_frame[1] = NONE_FRAME as MV_REFERENCE_FRAME;
            m.bsize
        });
        let y_mode = ops.with_reader_ctx(|reader, ec_ctx| {
            read_intra_mode(
                reader,
                &mut ec_ctx.y_mode_cdf[size_group_lookup[bsize as usize] as usize],
            )
        });
        ops.with_mbmi(|m| m.mode = y_mode);
        finish_intra_mode_info(ops, info, bsize, y_mode, true);
    }

    fn read_inter_block_mode_info(ops: &mut impl MvOps, info: &MvFrameInfo) {
        let (bsize, seg_id, skip_mode) = ops.with_mbmi(|m| {
            m.uv_mode = UV_DC_PRED as UV_PREDICTION_MODE;
            m.palette_mode_info.palette_size[0] = 0;
            m.palette_mode_info.palette_size[1] = 0;
            (m.bsize, m.segment_id(), m.skip_mode())
        });
        let allow_hp = info.allow_high_precision_mv;
        let force_int_mv = info.cur_frame_force_integer_mv;

        let mut ref_mvs = [[int_mv { as_int: 0 }; 2]; 29];
        let mut inter_mode_ctx = [0i16; 29];
        let mut pts = [0i32; 16];
        let mut pts_inref = [0i32; 16];

        ops.exec(MvCmd::CollectNeighborsRefCounts);
        let ref_frames = read_ref_frames(ops, info, seg_id as i32);
        let is_compound = ops.with_mbmi(|m| {
            m.ref_frame = ref_frames;
            mbmi_has_second_ref(m)
        });
        let ref_frame = ops.query(MvQuery::RefFrameType) as MV_REFERENCE_FRAME;

        ops.exec(MvCmd::FindMvRefs(
            ref_frame,
            &mut ref_mvs,
            &mut inter_mode_ctx,
        ));

        let mut ref_mv_count = 0u8;
        ops.exec(MvCmd::RefMvCount(ref_frame as usize, &mut ref_mv_count));

        ops.with_mbmi(|m| m.set_ref_mv_idx(0));
        let mode = if skip_mode != 0 {
            c_assert!(
                is_compound,
                c"is_compound",
                c"upstream/aom/av1/decoder/decodemv.c",
                1304,
                c"read_inter_block_mode_info"
            );
            NEAREST_NEARESTMV as PREDICTION_MODE
        } else if seg_feat_active(ops, info, seg_id, SEG_LVL_SKIP as SEG_LVL_FEATURES)
            || seg_feat_active(ops, info, seg_id, SEG_LVL_GLOBALMV as SEG_LVL_FEATURES)
        {
            GLOBALMV as PREDICTION_MODE
        } else {
            let mut mode_ctx = 0i16;
            ops.exec(MvCmd::ModeContextAnalyzer(
                &mut inter_mode_ctx,
                &mut mode_ctx,
            ));
            let weights = ops.xd_weights(ref_frame as usize);
            let (m_val, drl_opt) = ops.with_reader_ctx(|reader, ec_ctx| {
                let m_val = if is_compound {
                    read_inter_compound_mode(ec_ctx, reader, mode_ctx)
                } else {
                    read_inter_mode(ec_ctx, reader, mode_ctx)
                };
                let drl = if m_val as i32 == NEWMV as i32
                    || m_val as i32 == NEW_NEWMV as i32
                    || have_nearmv_in_inter_mode(m_val) != 0
                {
                    Some(read_drl_idx(ec_ctx, reader, m_val, ref_mv_count, &weights))
                } else {
                    None
                };
                (m_val, drl)
            });
            if let Some(drl) = drl_opt {
                ops.with_mbmi(|m| m.set_ref_mv_idx(drl));
            }
            m_val
        };
        ops.with_mbmi(|m| m.mode = mode);

        if i32::from(is_compound) != is_inter_compound_mode(mode) {
            ops.exec(MvCmd::InvalidModeError(
                mode as i32,
                ref_frames[0] as i32,
                ref_frames[1] as i32,
            ));
        }

        let mut nearestmv = [MV { row: 0, col: 0 }; 2];
        let mut nearmv = [MV { row: 0, col: 0 }; 2];
        if !is_compound && mode as i32 != GLOBALMV as i32 {
            ops.exec(MvCmd::FindBestRefMvs(
                allow_hp,
                &mut ref_mvs[ref_frames[0] as usize],
                &mut nearestmv[0],
                &mut nearmv[0],
                i32::from(force_int_mv),
            ));
        }

        let stack_idx = if is_compound || mode as i32 == NEWMV as i32 {
            ref_frame as usize
        } else {
            ref_frames[0] as usize
        };
        let mut stack_this = [MV { row: 0, col: 0 }; 8];
        let mut stack_comp = [MV { row: 0, col: 0 }; 8];
        ops.exec(MvCmd::ReadRefMvStack(
            stack_idx,
            &mut stack_this,
            &mut stack_comp,
        ));

        let ref_mv_idx = ops.with_mbmi(|m| m.ref_mv_idx());
        let ref_mv = select_compound_ref_mvs(
            mode,
            ref_mv_idx,
            ref_mv_count,
            is_compound,
            allow_hp,
            force_int_mv,
            &stack_this,
            &stack_comp,
            &mut nearestmv,
            &mut nearmv,
        );

        if skip_mode != 0 {
            c_assert!(
                mode as i32 == NEAREST_NEARESTMV as i32,
                c"mbmi->mode == NEAREST_NEARESTMV",
                c"upstream/aom/av1/decoder/decodemv.c",
                1376,
                c"read_inter_block_mode_info"
            );
        }

        let mut gm_mv = [MV { row: 0, col: 0 }; 2];
        if mode as i32 == GLOBALMV as i32 || mode as i32 == GLOBAL_GLOBALMV as i32 {
            ops.exec(MvCmd::GmMotionVector(
                ref_frames[0],
                allow_hp,
                bsize,
                i32::from(force_int_mv),
                &mut gm_mv[0],
            ));
            if mode as i32 == GLOBAL_GLOBALMV as i32 {
                ops.exec(MvCmd::GmMotionVector(
                    ref_frames[1],
                    allow_hp,
                    bsize,
                    i32::from(force_int_mv),
                    &mut gm_mv[1],
                ));
            }
        }

        let (assigned_mvs, mv_valid) = ops.with_reader_ctx(|reader, ec_ctx| {
            assign_mv_values(
                reader,
                &mut ec_ctx.nmvc,
                mode,
                ref_mv,
                nearestmv,
                nearmv,
                gm_mv,
                is_compound,
                allow_hp,
                force_int_mv,
            )
        });
        let interintra_allowed = ops.with_mbmi(|m| {
            m.mv[0].as_mv = assigned_mvs[0];
            if is_compound {
                m.mv[1].as_mv = assigned_mvs[1];
            }
            m.set_use_wedge_interintra(0);
            is_interintra_allowed_bsize(m.bsize) != 0
                && is_interintra_allowed_mode(m.mode) != 0
                && interintra_allowed_ref(&m.ref_frame)
        });
        ops.exec(MvCmd::MergeCorrupted(!mv_valid));

        if info.enable_interintra_compound && skip_mode == 0 && interintra_allowed {
            let bsize_group = size_group_lookup[bsize as usize] as usize;
            let rf1 = ops.with_mbmi(|m| m.ref_frame[1]);
            c_assert!(
                rf1 as i32 == NONE_FRAME as i32,
                c"mbmi->ref_frame[1] == NONE_FRAME",
                c"upstream/aom/av1/decoder/decodemv.c",
                1389,
                c"read_inter_block_mode_info"
            );
            let interintra = ops.with_reader_ctx(|reader, ec_ctx| {
                read_interintra_mode_and_wedge(ec_ctx, reader, bsize, bsize_group)
            });
            if let Some((ii_mode, use_wedge, wedge_idx)) = interintra {
                ops.with_mbmi(|m| {
                    m.ref_frame[1] = INTRA_FRAME as MV_REFERENCE_FRAME;
                    m.interintra_mode = ii_mode;
                    m.angle_delta[PLANE_TYPE_Y as usize] = 0;
                    m.angle_delta[PLANE_TYPE_UV as usize] = 0;
                    m.filter_intra_mode_info.use_filter_intra = 0;
                    m.set_use_wedge_interintra(use_wedge);
                    if use_wedge != 0 {
                        m.interintra_wedge_index = wedge_idx;
                    }
                });
            }
        }

        let has_second = ops.with_mbmi(|m| mbmi_has_second_ref(m));
        ops.exec(MvCmd::SetRefScaleFactors(1 + usize::from(has_second)));

        ops.with_mbmi(|m| m.motion_mode = SIMPLE_TRANSLATION as MOTION_MODE);
        if is_motion_variation_allowed_bsize(bsize) != 0 && skip_mode == 0 && !has_second {
            let mut n_proj = 0u8;
            ops.exec(MvCmd::FindSamples(&mut pts, &mut pts_inref, &mut n_proj));
            ops.with_mbmi(|m| m.num_proj_ref = n_proj);
        }
        ops.exec(MvCmd::CountOverlappableNeighbors);
        let rf1 = ops.with_mbmi(|m| m.ref_frame[1]);
        if rf1 as i32 != INTRA_FRAME as i32 && info.switchable_motion_mode && skip_mode == 0 {
            let last_allowed =
                ops.query(MvQuery::MotionModeAllowed(info.allow_warped_motion)) as MOTION_MODE;
            let mm = ops.with_reader_ctx(|reader, ec_ctx| {
                read_motion_mode_from_allowed(ec_ctx, reader, bsize, last_allowed)
            });
            ops.with_mbmi(|m| m.motion_mode = mm);
        }

        let motion_mode = ops.with_mbmi(|m| {
            m.set_comp_group_idx(0);
            m.set_compound_idx(1);
            m.interinter_comp.type_0 = COMPOUND_AVERAGE as COMPOUND_TYPE;
            m.motion_mode
        });
        if has_second && skip_mode == 0 {
            let masked_compound_used =
                is_any_masked_compound_used(bsize) != 0 && info.enable_masked_compound;
            let ctx_comp_group_idx = if masked_compound_used {
                ops.query(MvQuery::CompGroupIdxCtx) as usize
            } else {
                0
            };
            let comp_index_ctx = if info.enable_dist_wtd_comp {
                ops.query(MvQuery::CompIndexCtx) as usize
            } else {
                0
            };
            let cp = ops.with_reader_ctx(|reader, ec_ctx| {
                read_compound_params(
                    ec_ctx,
                    reader,
                    bsize,
                    mode,
                    motion_mode,
                    info.reference_mode,
                    masked_compound_used,
                    info.enable_dist_wtd_comp,
                    ctx_comp_group_idx,
                    comp_index_ctx,
                )
            });
            ops.with_mbmi(|m| {
                m.set_comp_group_idx(cp.comp_group_idx);
                m.set_compound_idx(cp.compound_idx);
                m.interinter_comp.type_0 = cp.comp_type;
                if cp.comp_group_idx != 0 {
                    if cp.comp_type as i32 == COMPOUND_WEDGE as i32 {
                        m.interinter_comp.wedge_index = cp.wedge_index;
                        m.interinter_comp.wedge_sign = cp.wedge_sign;
                    } else {
                        m.interinter_comp.mask_type = cp.mask_type;
                    }
                }
            });
        }

        let interp_filter = info.interp_filter;
        if ops.query(MvQuery::IsInterpNeeded) == 0 {
            ops.exec(MvCmd::SetDefaultInterpFilters(interp_filter));
        } else if interp_filter as i32 != SWITCHABLE as i32 {
            let broadcast = av1_broadcast_interp_filter(interp_filter);
            ops.with_mbmi(|m| m.interp_filters = broadcast);
        } else {
            let ctx0 = ops.query(MvQuery::SwitchableInterpCtx(0)) as usize;
            let ctx1 = if info.enable_dual_filter {
                ops.query(MvQuery::SwitchableInterpCtx(1)) as usize
            } else {
                0
            };
            let (x_filter, y_filter) = ops.with_reader_ctx(|reader, ec_ctx| {
                read_switchable_interp_filters(ec_ctx, reader, info.enable_dual_filter, ctx0, ctx1)
            });
            ops.with_mbmi(|m| {
                m.interp_filters.as_filters.x_filter = x_filter;
                m.interp_filters.as_filters.y_filter = y_filter;
            });
        }

        if motion_mode as i32 == WARPED_CAUSAL as i32 {
            ops.with_mbmi(|m| {
                m.wm_params.wmtype = AFFINE as TransformationType;
                m.wm_params.invalid = 0;
            });
            ops.exec(MvCmd::SelectAndProjectWarp(&mut pts, &mut pts_inref, bsize));
        }
        let store_y = ops.query(MvQuery::StoreCflRequired);
        ops.set_xd_cfl_store_y(store_y);
    }

    fn read_inter_frame_mode_info(ops: &mut impl MvOps, info: &MvFrameInfo) {
        ops.with_mbmi(|m| {
            m.mv[0].as_int = 0;
            m.mv[1].as_int = 0;
        });
        let preskip_seg_id = read_inter_segment_id(ops, info, true) as u8;
        let bsize = ops.with_mbmi(|m| {
            m.set_segment_id(preskip_seg_id);
            m.bsize
        });

        let skip_mode = if info.skip_mode_flag == 0
            || seg_feat_active(ops, info, preskip_seg_id, SEG_LVL_SKIP as SEG_LVL_FEATURES)
            || is_comp_ref_allowed(bsize) == 0
            || seg_feat_active(
                ops,
                info,
                preskip_seg_id,
                SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
            )
            || seg_feat_active(
                ops,
                info,
                preskip_seg_id,
                SEG_LVL_GLOBALMV as SEG_LVL_FEATURES,
            ) {
            0u8
        } else {
            let ctx = ops.query(MvQuery::SkipModeContext) as usize;
            ops.with_reader_ctx(|reader, ec_ctx| {
                reader.read_symbol(&mut ec_ctx.skip_mode_cdfs[ctx], 2)
            }) as u8
        };
        ops.with_mbmi(|m| m.set_skip_mode(skip_mode));

        let skip_txfm = if skip_mode != 0
            || seg_feat_active(ops, info, preskip_seg_id, SEG_LVL_SKIP as SEG_LVL_FEATURES)
        {
            1u8
        } else {
            let ctx = ops.query(MvQuery::SkipTxfmContext) as usize;
            ops.with_reader_ctx(|reader, ec_ctx| {
                reader.read_symbol(&mut ec_ctx.skip_txfm_cdfs[ctx], 2)
            }) as u8
        };
        ops.with_mbmi(|m| m.skip_txfm = skip_txfm);

        if info.seg_preskip == 0 {
            let postskip_seg_id = read_inter_segment_id(ops, info, false) as u8;
            ops.with_mbmi(|m| m.set_segment_id(postskip_seg_id));
        }
        read_cdef(ops, info);
        read_delta_q_for_block(ops, info);

        let inter_block = if skip_mode != 0 {
            true
        } else {
            let seg_id = ops.with_mbmi(|m| m.segment_id());
            if seg_feat_active(ops, info, seg_id, SEG_LVL_REF_FRAME as SEG_LVL_FEATURES) {
                let frame = ops.query(MvQuery::SegData(
                    seg_id as i32,
                    SEG_LVL_REF_FRAME as SEG_LVL_FEATURES,
                ));
                frame >= LAST_FRAME as i32 && frame != INTRA_FRAME as i32
            } else if seg_feat_active(ops, info, seg_id, SEG_LVL_GLOBALMV as SEG_LVL_FEATURES) {
                true
            } else {
                let ctx = ops.query(MvQuery::IntraInterContext) as usize;
                ops.with_reader_ctx(|reader, ec_ctx| {
                    reader.read_symbol(&mut ec_ctx.intra_inter_cdf[ctx], 2) != 0
                })
            }
        };

        let qindex = ops.xd_current_base_qindex();
        ops.with_mbmi(|m| m.current_qindex = qindex);
        ops.set_txfm_contexts();

        if inter_block {
            read_inter_block_mode_info(ops, info);
        } else {
            read_intra_block_mode_info(ops, info);
        }
    }

    pub(super) fn read_mode_info(ops: &mut impl MvOps, x_mis: i32, y_mis: i32) {
        let info = ops.frame_info();
        ops.with_mbmi(|m| m.set_use_intrabc(0));
        if info.frame_is_intra_only {
            read_intra_frame_mode_info(ops, &info);
            if info.enable_ref_frame_mvs {
                let (mi_row, mi_col) = ops.xd_pos();
                ops.seg_map_op(SegMapOp::ClearIntraMvs {
                    mi_row,
                    mi_col,
                    x_mis,
                    y_mis,
                });
            }
        } else {
            read_inter_frame_mode_info(ops, &info);
            if info.enable_ref_frame_mvs {
                ops.exec(MvCmd::CopyFrameMvs(x_mis, y_mis));
            }
        }
    }
}

mod env {
    use super::core;
    use super::*;

    #[cold]
    #[inline(never)]
    fn mv_oob_panic(msg: &'static str) -> ! {
        panic!("MvEnv: {msg}")
    }

    #[inline]
    fn check_copy_frame_mvs_bounds(
        mi_row: i32,
        mi_col: i32,
        xm: i32,
        ym: i32,
        mi_rows: i32,
        mi_cols: i32,
        mvs_ok: bool,
    ) {
        if xm < 0 || ym < 0 {
            mv_oob_panic("CopyFrameMvs negative extent");
        }
        let (xh, yh) = ((i64::from(xm) + 1) >> 1, (i64::from(ym) + 1) >> 1);
        if xh > 0 && yh > 0 {
            let (mv_rows, mv_cols) = ((i64::from(mi_rows) + 1) >> 1, (i64::from(mi_cols) + 1) >> 1);
            let (r0, c0) = (i64::from(mi_row) >> 1, i64::from(mi_col) >> 1);
            let ok = mvs_ok
                && mi_rows >= 0
                && mi_cols >= 0
                && mi_row >= 0
                && mi_col >= 0
                && r0.checked_add(yh).is_some_and(|e| e <= mv_rows)
                && c0.checked_add(xh).is_some_and(|e| e <= mv_cols)
                && mv_rows
                    .checked_mul(mv_cols)
                    .is_some_and(|n| isize::try_from(n).is_ok());
            if !ok {
                mv_oob_panic("CopyFrameMvs out of bounds or null mvs");
            }
        }
    }

    pub(super) struct MvEnv {
        cm: *mut AV1_COMMON,
        dcb: *mut DecoderCodingBlock,
        xd: *mut MACROBLOCKD,
        r: *mut aom_reader,
    }

    enum MvFfi<'a> {
        SpatialSegPred(&'a mut i32, &'a mut u8),
        PaletteCache(i32, &'a mut [u16; 16], &'a mut usize),
        CollectNeighborsRefCounts,
        FindMvRefs(MV_REFERENCE_FRAME, &'a mut [[int_mv; 2]], &'a mut [i16; 29]),
        ModeContextAnalyzer(&'a mut [i16; 29], &'a mut i16),
        FindBestRefMvs(i32, &'a mut [int_mv; 2], &'a mut MV, &'a mut MV, i32),
        FindRefDv(&'a mut MV, i32),
        ReadRefMvStack(usize, &'a mut [MV; 8], &'a mut [MV; 8]),
        GmMotionVector(usize, i32, BLOCK_SIZE, i32, &'a mut MV),
        IsDvValid(MV, BLOCK_SIZE, i32, &'a mut bool),
        MergeCorrupted(bool),
        SetRefScaleFactor(usize, MV_REFERENCE_FRAME),
        FindSamples(&'a mut [i32; 16], &'a mut [i32; 16], &'a mut u8),
        CountOverlappableNeighbors,
        SetDefaultInterpFilters(InterpFilter),
        SelectSamples(
            &'a mut [i32; 16],
            &'a mut [i32; 16],
            BLOCK_SIZE,
            i32,
            &'a mut u8,
        ),
        FindProjection(
            &'a mut [i32; 16],
            &'a mut [i32; 16],
            BLOCK_SIZE,
            i32,
            &'a mut bool,
        ),
        CopyFrameMvs(i32, i32, i32, i32),
        RefMvCount(usize, &'a mut u8),
        CorruptError(&'a [u8]),
        InvalidModeError(i32, i32, i32),
    }

    impl MvEnv {
        // SAFETY: caller guarantees `cm` is valid for concurrent read access across
        // tile workers (with disjoint per-tile writes to `mi_grid_base`, `cur_frame.seg_map`,
        // and `cur_frame.mvs`), `dcb` (and `xd = &raw mut (*dcb).xd`), `*(*xd).mi`,
        // `(*xd).tile_ctx`, `(*xd).error_info`, and `r` are exclusively owned by this worker.
        #[inline]
        pub(super) unsafe fn new(
            cm: *mut AV1_COMMON,
            dcb: *mut DecoderCodingBlock,
            r: *mut aom_reader,
        ) -> Self {
            assert!(!cm.is_null() && !dcb.is_null() && !r.is_null());
            Self {
                cm,
                dcb,
                xd: &raw mut (*dcb).xd,
                r,
            }
        }

        #[inline]
        fn with_xd<R>(&self, f: impl FnOnce(&MACROBLOCKD) -> R) -> R {
            // SAFETY: `self.xd` is exclusively owned by this worker.
            unsafe { f(&*self.xd) }
        }

        #[inline]
        fn with_xd_mut<R>(&mut self, f: impl FnOnce(&mut MACROBLOCKD) -> R) -> R {
            // SAFETY: `self.xd` is exclusively owned by this worker.
            unsafe { f(&mut *self.xd) }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn ffi(&mut self, op: MvFfi<'_>) {
            use super::{
                aom_internal_error as f_err, av1_collect_neighbors_ref_counts as f_cnr,
                av1_copy_frame_mvs as f_cfm, av1_count_overlappable_neighbors as f_con,
                av1_findSamples as f_fs, av1_find_best_ref_mvs as f_brm, av1_find_mv_refs as f_fmr,
                av1_find_projection as f_fp, av1_find_ref_dv as f_fdv,
                av1_get_palette_cache as f_gpc, av1_get_spatial_seg_pred as f_ssp,
                av1_is_dv_valid as f_dvv, av1_mode_context_analyzer as f_mca,
                av1_selectSamples as f_ss, get_ref_scale_factors_const as f_rsf,
                set_default_interp_filters as f_sdf,
            };
            use MvFfi as F;
            let (cm, dcb, xd) = (self.cm, self.dcb, self.xd);
            let (mi_row, mi_col, err_p, ms) = self.with_xd(|x| {
                (
                    x.mi_row,
                    x.mi_col,
                    x.error_info as *mut aom_internal_error_info,
                    x.mi,
                )
            });
            let rmc = dcb
                .wrapping_byte_add(::core::mem::offset_of!(DecoderCodingBlock, ref_mv_count))
                .cast();
            let rms = xd
                .wrapping_byte_add(::core::mem::offset_of!(MACROBLOCKD, ref_mv_stack))
                .cast();
            let wt = xd
                .wrapping_byte_add(::core::mem::offset_of!(MACROBLOCKD, weight))
                .cast();
            let tile_p = xd
                .wrapping_byte_add(::core::mem::offset_of!(MACROBLOCKD, tile))
                .cast();
            let inv_fmt = c"Prediction mode %d invalid with ref frame %d %d".as_ptr();
            let (null, ec) = (::core::ptr::null_mut(), AOM_CODEC_CORRUPT_FRAME);
            let need_m = matches!(
                op,
                F::SpatialSegPred(..)
                    | F::FindMvRefs(..)
                    | F::ModeContextAnalyzer(..)
                    | F::FindSamples(..)
                    | F::CountOverlappableNeighbors
                    | F::SetDefaultInterpFilters(..)
                    | F::SelectSamples(..)
                    | F::FindProjection(..)
                    | F::CopyFrameMvs(..)
            );
            if matches!(op, F::CorruptError(..) | F::InvalidModeError(..)) {
                assert!(!err_p.is_null());
            }
            let mut op = op;
            let (p0, p1) = match &mut op {
                F::FindSamples(a, b, _)
                | F::SelectSamples(a, b, _, _, _)
                | F::FindProjection(a, b, _, _, _) => (a.as_mut_ptr(), b.as_mut_ptr()),
                _ => (null, null),
            };
            let (mvp, cxp) = match &mut op {
                F::FindMvRefs(_, mv, cx) => (mv.as_mut_ptr(), cx.as_mut_ptr()),
                F::ModeContextAnalyzer(cx, _) => (::core::ptr::null_mut(), cx.as_mut_ptr()),
                _ => (::core::ptr::null_mut(), ::core::ptr::null_mut()),
            };
            let (mut nr, mut ne) = (int_mv { as_int: 0 }, int_mv { as_int: 0 });
            // SAFETY: passes raw pointers directly to libaom helpers with exclusive worker ownership of `dcb`/`xd` and null-checked `mi`/`error_info`.
            unsafe {
                let m = if ms.is_null() {
                    ::core::ptr::null_mut()
                } else {
                    *ms
                };
                assert!(!need_m || !m.is_null());
                match op {
                    F::SpatialSegPred(c, p) => *p = f_ssp(cm, xd, c, 0) as u8,
                    F::PaletteCache(pl, c, n) => *n = f_gpc(xd, pl, c.as_mut_ptr()) as usize,
                    F::CollectNeighborsRefCounts => f_cnr(xd),
                    F::FindMvRefs(rf, _, _) => {
                        f_fmr(cm, xd, m, rf, rmc, rms, wt, mvp, null.cast(), cxp)
                    }
                    F::ModeContextAnalyzer(_, o) => *o = f_mca(cxp, (*m).ref_frame.as_mut_ptr()),
                    F::FindBestRefMvs(hp, mv, no, eo, fi) => {
                        f_brm(hp, mv.as_mut_ptr(), &raw mut nr, &raw mut ne, fi);
                        (*no, *eo) = (nr.as_mv, ne.as_mv);
                    }
                    F::FindRefDv(dv, mib) => {
                        let mut t = int_mv { as_mv: *dv };
                        f_fdv(&raw mut t, tile_p, mib, mi_row);
                        *dv = t.as_mv;
                    }
                    F::ReadRefMvStack(i, st, sc) => {
                        let s = &(*xd).ref_mv_stack[i];
                        for k in 0..8 {
                            (st[k], sc[k]) = (s[k].this_mv.as_mv, s[k].comp_mv.as_mv);
                        }
                    }
                    F::GmMotionVector(rf, hp, bs, fi, o) => {
                        let gm = &*(&raw const (*cm).global_motion[rf]);
                        *o = crate::av1::common::mv::core::gm_get_motion_vector(
                            gm, hp, bs, mi_col, mi_row, fi,
                        )
                        .as_mv;
                    }
                    F::IsDvValid(mv, bs, ml, ok) => {
                        *ok = f_dvv(mv, cm, xd, mi_row, mi_col, bs, ml) != 0
                    }
                    F::MergeCorrupted(c) => (*dcb).corrupted |= i32::from(c),
                    F::SetRefScaleFactor(i, rf) => (*xd).block_ref_scale_factors[i] = f_rsf(cm, rf),
                    F::FindSamples(_, _, n) => *n = f_fs(cm, xd, p0, p1),
                    F::CountOverlappableNeighbors => f_con(cm, xd),
                    F::SetDefaultInterpFilters(f) => f_sdf(m, f),
                    F::SelectSamples(_, _, bs, n, o) => {
                        *o = f_ss(&raw mut (*m).mv[0].as_mv, p0, p1, n, bs)
                    }
                    F::FindProjection(_, _, bs, n, b) => {
                        let v = (*m).mv[0].as_mv;
                        *b = f_fp(
                            n,
                            p0,
                            p1,
                            bs,
                            v.row as i32,
                            v.col as i32,
                            &raw mut (*m).wm_params,
                            mi_row,
                            mi_col,
                        ) != 0;
                    }
                    F::CopyFrameMvs(xm, ym, mr_lim, mc_lim) => {
                        let cf = *(&raw const (*cm).cur_frame);
                        check_copy_frame_mvs_bounds(
                            mi_row,
                            mi_col,
                            xm,
                            ym,
                            mr_lim,
                            mc_lim,
                            !cf.is_null() && !(*(&raw const (*cf).mvs)).is_null(),
                        );
                        f_cfm(cm, m, mi_row, mi_col, xm, ym);
                    }
                    F::RefMvCount(i, o) => *o = (*dcb).ref_mv_count[i],
                    F::CorruptError(msg) => f_err(err_p, ec, msg.as_ptr().cast()),
                    F::InvalidModeError(mo, r0, r1) => f_err(err_p, ec, inv_fmt, mo, r0, r1),
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_mv_frame_info(
        intra: bool,
        np: i32,
        s: &SequenceHeader,
        mi_cols: i32,
        mi_rows: i32,
        sc: &segmentation,
        dqi: DeltaQInfo,
        cb: i32,
        f: &FeatureFlags,
        aib: bool,
        sm: &SkipModeInfo,
        rm: REFERENCE_MODE,
    ) -> core::MvFrameInfo {
        core::MvFrameInfo {
            frame_is_intra_only: intra,
            num_planes: np,
            monochrome: s.monochrome != 0,
            bit_depth: s.bit_depth as i32,
            sb_size: s.sb_size,
            mib_size: s.mib_size,
            mib_size_log2: s.mib_size_log2,
            mi_cols,
            mi_rows,
            seg_enabled: sc.enabled,
            seg_update_map: sc.update_map,
            seg_temporal_update: sc.temporal_update,
            seg_preskip: sc.segid_preskip,
            seg_last_active: sc.last_active_segid,
            delta_q_info: dqi,
            cdef_bits: cb,
            coded_lossless: f.coded_lossless,
            features_allow_intrabc: f.allow_intrabc,
            allow_intrabc_frame: aib,
            allow_screen_content_tools: f.allow_screen_content_tools as i32,
            allow_high_precision_mv: f.allow_high_precision_mv as i32,
            cur_frame_force_integer_mv: f.cur_frame_force_integer_mv,
            switchable_motion_mode: f.switchable_motion_mode,
            allow_warped_motion: f.allow_warped_motion as i32,
            interp_filter: f.interp_filter,
            enable_interintra_compound: s.enable_interintra_compound != 0,
            enable_masked_compound: s.enable_masked_compound != 0,
            enable_dist_wtd_comp: s.order_hint_info.enable_dist_wtd_comp != 0,
            enable_dual_filter: s.enable_dual_filter != 0,
            enable_ref_frame_mvs: s.order_hint_info.enable_ref_frame_mvs != 0,
            skip_mode_flag: sm.skip_mode_flag,
            skip_mode_ref0: sm.ref_frame_idx_0,
            skip_mode_ref1: sm.ref_frame_idx_1,
            reference_mode: rm,
        }
    }

    impl core::MvOps for MvEnv {
        #[cfg_attr(not(debug_assertions), inline(always))]
        fn frame_info(&self) -> core::MvFrameInfo {
            let cm = self.cm;
            // SAFETY: borrows only immutable frame-header sub-structs and leaf fields via raw
            // pointers (`seq_params` is a separate immutable allocation) without forming `&AV1_COMMON`.
            let (ft, sp, mc, mr, sc, dqi, cb, f, aib, sm, rm) = unsafe {
                let sp = *(&raw const (*cm).seq_params);
                assert!(!sp.is_null());
                (
                    *(&raw const (*cm).current_frame.frame_type),
                    &*sp,
                    *(&raw const (*cm).mi_params.mi_cols),
                    *(&raw const (*cm).mi_params.mi_rows),
                    &*(&raw const (*cm).seg),
                    ::core::ptr::read(&raw const (*cm).delta_q_info),
                    *(&raw const (*cm).cdef_info.cdef_bits),
                    &*(&raw const (*cm).features),
                    av1_allow_intrabc(cm) != 0,
                    &*(&raw const (*cm).current_frame.skip_mode_info),
                    *(&raw const (*cm).current_frame.reference_mode),
                )
            };
            let intra = matches!(ft as u32, KEY_FRAME | INTRA_ONLY_FRAME);
            build_mv_frame_info(
                intra,
                num_planes_from_seq(sp),
                sp,
                mc,
                mr,
                sc,
                dqi,
                cb,
                f,
                aib,
                sm,
                rm,
            )
        }

        #[inline]
        fn with_reader_ctx<R>(
            &mut self,
            f: impl FnOnce(&mut core::SymbolReader<'_>, &mut FRAME_CONTEXT) -> R,
        ) -> R {
            // SAFETY: `self.r` and `(*self.xd).tile_ctx` are exclusively owned by this worker and disjoint.
            unsafe {
                let (upd, (ec, buf), ctx) = (
                    (*self.r).allow_update_cdf != 0,
                    reader_parts(self.r),
                    *(&raw const (*self.xd).tile_ctx),
                );
                assert!(!ctx.is_null());
                f(&mut core::SymbolReader::new(ec, buf, upd), &mut *ctx)
            }
        }

        #[inline]
        fn with_mbmi<R>(&mut self, f: impl FnOnce(&mut MB_MODE_INFO) -> R) -> R {
            // SAFETY: `*(*self.xd).mi` is exclusively owned by this worker for the current block.
            unsafe {
                let s = *(&raw const (*self.xd).mi);
                assert!(!s.is_null() && !(*s).is_null());
                f(&mut **s)
            }
        }

        #[inline]
        fn xd_pos(&self) -> (i32, i32) {
            self.with_xd(|x| (x.mi_row, x.mi_col))
        }

        #[inline]
        fn xd_cdef_transmitted(&self) -> [bool; 4] {
            self.with_xd(|x| x.cdef_transmitted)
        }

        #[inline]
        fn set_xd_cdef_transmitted(&mut self, v: [bool; 4]) {
            self.with_xd_mut(|x| x.cdef_transmitted = v)
        }

        #[inline]
        fn xd_delta_q_state(&self) -> (i32, [i8; 4], i8) {
            self.with_xd(|x| (x.current_base_qindex, x.delta_lf, x.delta_lf_from_base))
        }

        #[inline]
        fn set_xd_delta_q_state(&mut self, qindex: i32, dlf: [i8; 4], dlf_base: i8) {
            self.with_xd_mut(|x| {
                x.current_base_qindex = qindex;
                x.delta_lf = dlf;
                x.delta_lf_from_base = dlf_base;
            });
        }

        #[inline]
        fn xd_current_base_qindex(&self) -> i32 {
            self.with_xd(|x| x.current_base_qindex)
        }

        #[inline]
        fn xd_is_chroma_ref(&self) -> bool {
            self.with_xd(|x| x.is_chroma_ref)
        }

        #[inline]
        fn xd_weights(&self, ref_frame: usize) -> [u16; 8] {
            assert!(ref_frame < 29);
            self.with_xd(|x| x.weight[ref_frame])
        }

        #[inline]
        fn set_xd_cfl_store_y(&mut self, store_y: i32) {
            self.with_xd_mut(|x| x.cfl.store_y = store_y)
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn read_pred_bin(&mut self, which: core::RefPredBin) -> i32 {
            const FNS: [unsafe extern "C-unwind" fn(*const MACROBLOCKD) -> *mut aom_cdf_prob; 14] = [
                av1_get_pred_cdf_uni_comp_ref_p,
                av1_get_pred_cdf_uni_comp_ref_p1,
                av1_get_pred_cdf_uni_comp_ref_p2,
                av1_get_pred_cdf_comp_ref_p,
                av1_get_pred_cdf_comp_ref_p1,
                av1_get_pred_cdf_comp_ref_p2,
                av1_get_pred_cdf_comp_bwdref_p,
                av1_get_pred_cdf_comp_bwdref_p1,
                av1_get_pred_cdf_single_ref_p1,
                av1_get_pred_cdf_single_ref_p2,
                av1_get_pred_cdf_single_ref_p3,
                av1_get_pred_cdf_single_ref_p4,
                av1_get_pred_cdf_single_ref_p5,
                av1_get_pred_cdf_single_ref_p6,
            ];
            let f = FNS[which as usize];
            // SAFETY: each `av1_get_pred_cdf_*` returns a valid 3-entry CDF pointer in `tile_ctx`, disjoint from `self.r`.
            let (cdf, upd, ec, buf) = unsafe {
                assert!(!(*self.xd).tile_ctx.is_null());
                let (ec, buf) = reader_parts(self.r);
                (
                    &mut *f(self.xd).cast::<[aom_cdf_prob; 3]>(),
                    (*self.r).allow_update_cdf != 0,
                    ec,
                    buf,
                )
            };
            core::read_binary_cdf(&mut core::SymbolReader::new(ec, buf, upd), cdf)
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn read_y_mode_intra_frame(&mut self) -> PREDICTION_MODE {
            // SAFETY: `tile_ctx` is null-checked; `get_y_mode_cdf` returns an `(INTRA_MODES + 1)`-entry CDF pointer disjoint from `self.r`.
            let (y_cdf, upd, ec, buf) = unsafe {
                let tc = (*self.xd).tile_ctx;
                assert!(!tc.is_null());
                let p = get_y_mode_cdf(tc, (*self.xd).above_mbmi, (*self.xd).left_mbmi);
                let (ec, buf) = reader_parts(self.r);
                (
                    ::core::slice::from_raw_parts_mut(p, INTRA_MODES as usize + 1),
                    (*self.r).allow_update_cdf != 0,
                    ec,
                    buf,
                )
            };
            core::read_intra_mode(&mut core::SymbolReader::new(ec, buf, upd), y_cdf)
        }

        fn seg_map_op(&mut self, op: core::SegMapOp) -> i32 {
            // SAFETY: reads immutable frame dimensions and buffer base pointers via leaf raw pointers.
            let (mi_cols, mi_rows, cur, mvs, last) = unsafe {
                let cf = *(&raw const (*self.cm).cur_frame);
                let (s, m) = if cf.is_null() {
                    (::core::ptr::null_mut(), ::core::ptr::null_mut())
                } else {
                    (*(&raw const (*cf).seg_map), *(&raw const (*cf).mvs))
                };
                (
                    *(&raw const (*self.cm).mi_params.mi_cols),
                    *(&raw const (*self.cm).mi_params.mi_rows),
                    s,
                    m,
                    *(&raw const (*self.cm).last_frame_seg_map),
                )
            };
            let (mi_row, mi_col, x_mis, y_mis) = match op {
                core::SegMapOp::Set {
                    mi_row,
                    mi_col,
                    x_mis,
                    y_mis,
                    ..
                }
                | core::SegMapOp::CopyFromLast {
                    mi_row,
                    mi_col,
                    x_mis,
                    y_mis,
                }
                | core::SegMapOp::MinFromLast {
                    mi_row,
                    mi_col,
                    x_mis,
                    y_mis,
                }
                | core::SegMapOp::ClearIntraMvs {
                    mi_row,
                    mi_col,
                    x_mis,
                    y_mis,
                } => (mi_row, mi_col, x_mis, y_mis),
            };
            if matches!(op, core::SegMapOp::MinFromLast { .. }) && last.is_null() {
                return 0;
            }
            core::check_mi_rect(mi_row, mi_col, x_mis, y_mis, mi_rows, mi_cols);
            let base = (mi_row as i64 * mi_cols as i64 + mi_col as i64) as i32;
            let (stride, r0, c0, xc, yc) = core::mv_rect(mi_cols, mi_row, mi_col, x_mis, y_mis);
            match op {
                core::SegMapOp::Set { .. } | core::SegMapOp::CopyFromLast { .. } => {
                    assert!(!cur.is_null());
                    if matches!(op, core::SegMapOp::CopyFromLast { .. }) && !last.is_null() {
                        core::assert_distinct_seg_maps(last as *const u8 == cur as *const u8);
                    }
                }
                core::SegMapOp::ClearIntraMvs { .. } => assert!(!mvs.is_null()),
                core::SegMapOp::MinFromLast { .. } => {}
            }
            use ::core::slice::{from_raw_parts as sl, from_raw_parts_mut as slm};
            let mut best = i32::MAX;
            let (w, cols) = (x_mis as usize, mi_cols as isize);
            // SAFETY: `check_mi_rect` validated all row/col spans; pointers are non-null and distinct.
            unsafe {
                match op {
                    core::SegMapOp::Set { segment_id, .. } => {
                        set_segment_id(cur, base, x_mis, y_mis, mi_cols, segment_id)
                    }
                    core::SegMapOp::CopyFromLast { .. } => {
                        for y in 0..y_mis {
                            let o = base as isize + (y as isize) * cols;
                            let d = slm(cur.wrapping_offset(o), w);
                            if !last.is_null() {
                                d.copy_from_slice(sl(last.wrapping_offset(o), w));
                            } else {
                                d.fill(0);
                            }
                        }
                    }
                    core::SegMapOp::MinFromLast { .. } => {
                        for y in 0..y_mis {
                            let o = base as isize + (y as isize) * cols;
                            best = core::min_seg_row(sl(last.wrapping_offset(o), w), best);
                        }
                    }
                    core::SegMapOp::ClearIntraMvs { .. } => {
                        for h in 0..yc {
                            core::clear_mv_row(slm(mvs.wrapping_add((r0 + h) * stride + c0), xc));
                        }
                    }
                }
            }
            if matches!(op, core::SegMapOp::MinFromLast { .. }) {
                core::assert_valid_seg_id(best);
                best
            } else {
                0
            }
        }

        fn set_cdef_strength(&mut self, grid_row: i32, grid_col: i32, strength: i8) {
            assert!(grid_row >= 0 && grid_col >= 0);
            let mp = self
                .cm
                .wrapping_byte_add(::core::mem::offset_of!(AV1_COMMON, mi_params))
                .cast::<CommonModeInfoParams>();
            // SAFETY: reads immutable `mi_params` leaf fields and bounds-checks `grid_idx` before writing.
            unsafe {
                let (st, sz, base) = (
                    *(&raw const (*mp).mi_stride),
                    *(&raw const (*mp).mi_grid_size),
                    *(&raw const (*mp).mi_grid_base),
                );
                let i64_idx = (grid_row as i64)
                    .checked_mul(st as i64)
                    .and_then(|v| v.checked_add(grid_col as i64))
                    .expect("overflow");
                assert!(st > 0 && !base.is_null() && i64_idx >= 0 && i64_idx < sz as i64);
                let idx = get_mi_grid_idx(mp, grid_row, grid_col);
                let m = *base.offset(idx as isize);
                assert!(idx >= 0 && idx < sz && !m.is_null());
                (*m).set_cdef_strength(strength);
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn set_txfm_contexts(&mut self) {
            let (tr, mc, mr) = self.with_xd(|x| (x.tile.tile_row, x.mi_col, x.mi_row));
            let ac = self
                .cm
                .wrapping_byte_add(::core::mem::offset_of!(AV1_COMMON, above_contexts))
                .cast::<CommonContexts>();
            // SAFETY: `above_contexts.txfm[tile_row]` and `mi_col` are null- and bounds-checked; `left_txfm_context_buffer` is worker-owned.
            let above_p = unsafe {
                let (rows, n_tr, n_mc) = (
                    *(&raw const (*ac).txfm),
                    *(&raw const (*ac).num_tile_rows),
                    *(&raw const (*ac).num_mi_cols),
                );
                assert!(!rows.is_null() && tr >= 0 && tr < n_tr && mc >= 0 && mc < n_mc);
                let rp = *rows.offset(tr as isize);
                assert!(!rp.is_null());
                rp.offset(mc as isize)
            };
            self.with_xd_mut(|xd| {
                xd.above_txfm_context = above_p;
                xd.left_txfm_context =
                    (&mut xd.left_txfm_context_buffer[(mr & MAX_MIB_MASK) as usize]) as *mut _;
            });
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn query(&mut self, q: core::MvQuery) -> i32 {
            use core::MvQuery as Q;
            const XD_I32: [unsafe extern "C-unwind" fn(*const MACROBLOCKD) -> i32; 8] = [
                av1_get_skip_txfm_context,
                av1_get_skip_mode_context,
                av1_get_intra_inter_context,
                av1_get_reference_mode_context,
                av1_get_comp_reference_type_context,
                av1_get_palette_mode_ctx,
                get_comp_group_idx_context,
                av1_is_interp_needed,
            ];
            let xd_idx = match q {
                Q::SkipTxfmContext => Some(0),
                Q::SkipModeContext => Some(1),
                Q::IntraInterContext => Some(2),
                Q::RefModeContext => Some(3),
                Q::CompRefTypeContext => Some(4),
                Q::PaletteModeCtx => Some(5),
                Q::CompGroupIdxCtx => Some(6),
                Q::IsInterpNeeded => Some(7),
                _ => None,
            };
            let (cm, xd) = (self.cm, self.xd);
            use super::{
                av1_filter_intra_allowed as f_fi, av1_get_pred_context_seg_id as f_sg,
                av1_get_pred_context_switchable_interp as f_si, av1_ref_frame_type as f_rt,
                get_comp_index_context as f_ci, is_cfl_allowed as f_ca,
                motion_mode_allowed as f_mm, store_cfl_required as f_sc,
            };
            let need_m = !matches!(q, Q::PredContextSegId | Q::SegActive(..) | Q::SegData(..));
            let (ms, gm) = self.with_xd(|x| (x.mi, x.global_motion));
            if matches!(q, Q::MotionModeAllowed(_)) {
                assert!(!gm.is_null());
            }
            // SAFETY: passes raw pointers directly to libaom query helpers with null-checked `mi`/`global_motion` and no live `&mut` borrows.
            unsafe {
                let m = if ms.is_null() {
                    ::core::ptr::null_mut()
                } else {
                    *ms
                };
                assert!(!need_m || !m.is_null());
                if let Some(i) = xd_idx {
                    return XD_I32[i](xd);
                }
                match q {
                    Q::PredContextSegId => f_sg(xd) as i32,
                    Q::IsCflAllowed => f_ca(xd) as i32,
                    Q::StoreCflRequired => f_sc(cm, xd) as i32,
                    Q::FilterIntraAllowed => f_fi(cm, m),
                    Q::CompIndexCtx => f_ci(cm, xd),
                    Q::SwitchableInterpCtx(d) => f_si(xd, d),
                    Q::MotionModeAllowed(a) => f_mm(gm, xd, m, a) as i32,
                    Q::RefFrameType => f_rt((*m).ref_frame.as_mut_ptr()) as i32,
                    Q::SegActive(id, f) => {
                        i32::from(core::seg_active(&*(&raw const (*cm).seg), id, f))
                    }
                    Q::SegData(id, f) => core::seg_data(&*(&raw const (*cm).seg), id, f),
                    _ => unreachable!(),
                }
            }
        }

        #[cfg_attr(not(debug_assertions), inline(always))]
        fn exec(&mut self, cmd: core::MvCmd<'_>) {
            use core::MvCmd as C;
            use MvFfi as F;
            match cmd {
                C::SpatialSegPred(c, p) => self.ffi(F::SpatialSegPred(c, p)),
                C::PaletteCache(pl, c, n) => self.ffi(F::PaletteCache(pl, c, n)),
                C::CollectNeighborsRefCounts => self.ffi(F::CollectNeighborsRefCounts),
                C::FindMvRefs(rf, mv, cx) => {
                    if !(0..29).contains(&rf) {
                        mv_oob_panic("FindMvRefs ref_frame out of bounds");
                    }
                    self.ffi(F::FindMvRefs(rf, mv, cx))
                }
                C::ModeContextAnalyzer(cx, o) => {
                    if !(0..29).contains(&self.query(core::MvQuery::RefFrameType)) {
                        mv_oob_panic("ModeContextAnalyzer ref_frame_type out of bounds");
                    }
                    self.ffi(F::ModeContextAnalyzer(cx, o))
                }
                C::FindBestRefMvs(hp, mv, no, eo, fi) => {
                    self.ffi(F::FindBestRefMvs(hp, mv, no, eo, fi))
                }
                C::FindRefDv(dv, mib) => self.ffi(F::FindRefDv(dv, mib)),
                C::ReadRefMvStack(i, st, sc) => {
                    assert!(i < 29);
                    self.ffi(F::ReadRefMvStack(i, st, sc));
                }
                C::GmMotionVector(rf, hp, bs, fi, o) => {
                    assert!((0..8).contains(&(rf as usize)));
                    self.ffi(F::GmMotionVector(rf as usize, hp, bs, fi, o));
                }
                C::IsDvValid(mv, bs, ml, ok) => self.ffi(F::IsDvValid(mv, bs, ml, ok)),
                C::MergeCorrupted(c) => self.ffi(F::MergeCorrupted(c)),
                C::SetRefScaleFactors(n) => {
                    assert!(n <= 2);
                    let rfs = self.with_mbmi(|m| m.ref_frame);
                    for i in 0..n {
                        self.ffi(F::SetRefScaleFactor(i, rfs[i]));
                    }
                }
                C::FindSamples(p, pr, n) => self.ffi(F::FindSamples(p, pr, n)),
                C::CountOverlappableNeighbors => self.ffi(F::CountOverlappableNeighbors),
                C::SetDefaultInterpFilters(f) => self.ffi(F::SetDefaultInterpFilters(f)),
                C::SelectAndProjectWarp(p, pr, bs) => {
                    let mut num = self.with_mbmi(|m| m.num_proj_ref);
                    if num > 1 {
                        let mut n = 0;
                        self.ffi(F::SelectSamples(p, pr, bs, num as i32, &mut n));
                        self.with_mbmi(|m| m.num_proj_ref = n);
                        num = n;
                    }
                    let mut bad = false;
                    self.ffi(F::FindProjection(p, pr, bs, num as i32, &mut bad));
                    if bad {
                        self.with_mbmi(|m| m.wm_params.invalid = 1);
                    }
                }
                C::CopyFrameMvs(xm, ym) => {
                    let info = self.frame_info();
                    self.ffi(F::CopyFrameMvs(xm, ym, info.mi_rows, info.mi_cols));
                }
                C::RefMvCount(i, o) => {
                    assert!(i < 29);
                    self.ffi(F::RefMvCount(i, o));
                }
                C::CorruptError(msg) => self.ffi(F::CorruptError(msg)),
                C::InvalidModeError(mo, r0, r1) => self.ffi(F::InvalidModeError(mo, r0, r1)),
            }
        }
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
    let (m, (ec, b)) = (*(*xd).mi, reader_parts(r));
    let cell = &mut *(*xd)
        .tx_type_map
        .offset((blk_row * (*xd).tx_type_map_stride + blk_col) as isize)
        .cast::<::core::mem::MaybeUninit<u8>>();
    let red = *(&raw const (*cm).features.reduced_tx_set_used) as i32;
    let q = (*xd).qindex[(*m).segment_id() as usize];
    let inter = i32::from(mbmi_is_inter(&*m));
    core::read_tx_type_into(
        cell,
        &mut *(*xd).tile_ctx,
        ec,
        b,
        (*r).allow_update_cdf != 0,
        &*(&raw const (*cm).seg),
        &*m,
        q,
        inter,
        red,
        tx_size,
    );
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
    let mut env = env::MvEnv::new(&raw mut (*pbi).common, dcb, r);
    core::read_mode_info(&mut env, x_mis, y_mis);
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
        use super::core::MvOps;
        let mut seq: Box<SequenceHeader> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mbmi: Box<MB_MODE_INFO> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut enc_ctx: Box<FRAME_CONTEXT> = Box::new(unsafe { ::core::mem::zeroed() });
        cm.seq_params = &raw mut *seq;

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
        dcb.xd.mi = &raw mut mi_slot;
        dcb.xd.tile_ctx = &raw mut *dec_ctx;

        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut reader_raw) };
        let info = env.frame_info();

        // 1) skip_mode = 1
        env.with_mbmi(|m| m.set_skip_mode(1));
        let seg_id = env.with_mbmi(|m| m.segment_id() as i32);
        let rf = core::read_ref_frames(&mut env, &info, seg_id);
        assert_eq!(
            rf,
            [
                LAST2_FRAME as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as MV_REFERENCE_FRAME
            ]
        );

        // 2) skip_mode = 0, single reference
        env.with_mbmi(|m| m.set_skip_mode(0));
        let rf2 = core::read_ref_frames(&mut env, &info, seg_id);
        assert_eq!(
            rf2,
            [
                GOLDEN_FRAME as MV_REFERENCE_FRAME,
                NONE_FRAME as MV_REFERENCE_FRAME
            ]
        );

        // 3) skip_mode = 0, unidirectional compound reference
        let rf3 = core::read_ref_frames(&mut env, &info, seg_id);
        assert_eq!(
            rf3,
            [
                LAST_FRAME as MV_REFERENCE_FRAME,
                GOLDEN_FRAME as MV_REFERENCE_FRAME
            ]
        );
    }

    #[test]
    fn intra_copy_frame_mvs_shim_bottom_edge_with_nonzero_mi_col_miri_clean() {
        use super::core::MvOps;
        // 24x24 keyframe: mi_cols = 6, mi_rows = 6 -> 8x8 MV grid is 3x3 = 9 entries.
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut cur_frame: Box<RefCntBuffer> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut reader_raw: aom_reader = unsafe { ::core::mem::zeroed() };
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

        // Bottom-edge block with mi_col > 0 (row 2 of 3, cols 1..3).
        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut reader_raw) };
        env.seg_map_op(core::SegMapOp::ClearIntraMvs {
            mi_row: 4,
            mi_col: 2,
            x_mis: 4,
            y_mis: 2,
        });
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
        use super::core::MvOps;
        let mut seq: Box<SequenceHeader> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut cur_frame: Box<RefCntBuffer> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mbmi: Box<MB_MODE_INFO> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut enc_ctx: Box<FRAME_CONTEXT> = Box::new(unsafe { ::core::mem::zeroed() });
        cm.seq_params = &raw mut *seq;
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
        dcb.xd.mi = &raw mut mi_slot;
        dcb.xd.tile_ctx = &raw mut *dec_ctx;

        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut reader_raw) };
        let mut info = env.frame_info();

        // Preskip path: temporal_update = 1 writes `set_seg_id_predicted(1)`.
        let seg_id = core::read_inter_segment_id(&mut env, &info, true) as u8;
        env.with_mbmi(|m| m.set_segment_id(seg_id));
        assert_eq!(env.with_mbmi(|m| m.segment_id()), 3);
        assert_eq!(env.with_mbmi(|m| m.seg_id_predicted()), 1);

        // Postskip path with skip_txfm = 1: writes `set_seg_id_predicted(0)`.
        info.seg_preskip = 0;
        env.with_mbmi(|m| m.skip_txfm = 1);
        let _seg_id2 = core::read_inter_segment_id(&mut env, &info, false) as u8;
        assert_eq!(env.with_mbmi(|m| m.seg_id_predicted()), 0);
    }

    #[test]
    fn mv_env_concurrent_threads_disjoint_seg_and_mvs_miri_clean() {
        #[derive(Copy, Clone)]
        struct SendPtr<T>(*mut T);
        // SAFETY: test shares `AV1_COMMON` across worker threads touching strictly disjoint
        // tile columns of `seg_map`, `mvs`, and `mi_grid_base`, matching AV1 multi-threaded decode.
        unsafe impl<T> Send for SendPtr<T> {}
        unsafe impl<T> Sync for SendPtr<T> {}

        use super::core::MvOps;
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut seq: Box<SequenceHeader> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut cur_frame: Box<RefCntBuffer> = Box::new(unsafe { ::core::mem::zeroed() });
        seq.sb_size = BLOCK_64X64 as BLOCK_SIZE;
        seq.mib_size = 16;
        seq.mib_size_log2 = 4;
        seq.bit_depth = AOM_BITS_8;
        cm.seq_params = &raw mut *seq;

        // 8x8 MI frame (2 side-by-side 4-col tiles: cols 0..4 and cols 4..8).
        cm.mi_params.mi_rows = 8;
        cm.mi_params.mi_cols = 8;
        cm.mi_params.mi_stride = 8;
        cm.mi_params.mi_grid_size = 64;

        let mut cur_seg = [0u8; 64];
        let mut last_seg = [0u8; 64];
        for r in 0..8 {
            for c in 0..8 {
                last_seg[r * 8 + c] = if c < 4 { 2 } else { 5 };
            }
        }
        let mut mvs: Vec<MV_REF> = vec![
            MV_REF {
                ref_frame: 1,
                mv: int_mv {
                    as_int: 0x0010_0020
                },
            };
            16
        ];
        let mut mbmis: Vec<MB_MODE_INFO> = (0..64)
            .map(|_| unsafe { ::core::mem::zeroed::<MB_MODE_INFO>() })
            .collect();
        let mut grid: Vec<*mut MB_MODE_INFO> = mbmis.iter_mut().map(|m| m as *mut _).collect();

        cur_frame.seg_map = cur_seg.as_mut_ptr();
        cur_frame.mvs = mvs.as_mut_ptr();
        cm.cur_frame = &raw mut *cur_frame;
        cm.last_frame_seg_map = last_seg.as_mut_ptr();
        cm.mi_params.mi_grid_base = grid.as_mut_ptr();

        let cm_ptr = SendPtr(&raw mut *cm);
        let mut dcb0: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb1: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut r0: aom_reader = unsafe { ::core::mem::zeroed() };
        let mut r1: aom_reader = unsafe { ::core::mem::zeroed() };
        let workers = [
            (0i32, SendPtr(&raw mut *dcb0), SendPtr(&raw mut r0)),
            (4i32, SendPtr(&raw mut *dcb1), SendPtr(&raw mut r1)),
        ];

        ::std::thread::scope(|s| {
            for &(col_start, dcb_p, r_p) in &workers {
                s.spawn(move || {
                    let (SendPtr(cm_raw), SendPtr(dcb_raw), SendPtr(r_raw)) = (cm_ptr, dcb_p, r_p);
                    let mut env = unsafe { env::MvEnv::new(cm_raw, dcb_raw, r_raw) };
                    let info = env.frame_info();
                    assert_eq!(info.mi_rows, 8);
                    assert_eq!(info.mi_cols, 8);
                    let mn = env.seg_map_op(core::SegMapOp::MinFromLast {
                        mi_row: 0,
                        mi_col: col_start,
                        x_mis: 4,
                        y_mis: 4,
                    });
                    assert_eq!(mn, if col_start == 0 { 2 } else { 5 });
                    env.seg_map_op(core::SegMapOp::CopyFromLast {
                        mi_row: 0,
                        mi_col: col_start,
                        x_mis: 4,
                        y_mis: 4,
                    });
                    env.seg_map_op(core::SegMapOp::Set {
                        mi_row: 4,
                        mi_col: col_start,
                        x_mis: 4,
                        y_mis: 4,
                        segment_id: if col_start == 0 { 1 } else { 6 },
                    });
                    env.seg_map_op(core::SegMapOp::ClearIntraMvs {
                        mi_row: 0,
                        mi_col: col_start,
                        x_mis: 4,
                        y_mis: 8,
                    });
                    env.set_cdef_strength(0, col_start, if col_start == 0 { 3 } else { 7 });
                });
            }
        });

        assert_eq!(cur_seg[0], 2);
        assert_eq!(cur_seg[4], 5);
        assert_eq!(cur_seg[4 * 8], 1);
        assert_eq!(cur_seg[4 * 8 + 4], 6);
        assert_eq!(mbmis[0].cdef_strength(), 3);
        assert_eq!(mbmis[4].cdef_strength(), 7);
        for mv in &mvs {
            assert_eq!(mv.ref_frame, NONE_FRAME as i8);
        }
    }

    #[test]
    #[should_panic]
    fn mv_env_rejects_null_pointers() {
        let _ = unsafe {
            env::MvEnv::new(
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
                ::core::ptr::null_mut(),
            )
        };
    }

    #[test]
    #[should_panic]
    fn mv_env_rejects_overflow_seg_map_rect() {
        use super::core::MvOps;
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut r: aom_reader = unsafe { ::core::mem::zeroed() };
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;
        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut r) };
        env.seg_map_op(core::SegMapOp::Set {
            mi_row: i32::MAX,
            mi_col: 0,
            x_mis: 1,
            y_mis: 1,
            segment_id: 0,
        });
    }

    #[test]
    #[should_panic]
    fn mv_env_rejects_oob_cdef_grid() {
        use super::core::MvOps;
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut r: aom_reader = unsafe { ::core::mem::zeroed() };
        cm.mi_params.mi_stride = 4;
        cm.mi_params.mi_grid_size = 16;
        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut r) };
        env.set_cdef_strength(10, 0, 1);
    }

    #[test]
    #[should_panic]
    fn mv_env_rejects_null_txfm_rows() {
        use super::core::MvOps;
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut r: aom_reader = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut r) };
        env.set_txfm_contexts();
    }

    #[test]
    #[should_panic]
    fn mv_env_rejects_null_tile_ctx_on_read_y_mode() {
        use super::core::MvOps;
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut r: aom_reader = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut r) };
        let _ = env.read_y_mode_intra_frame();
    }

    #[test]
    #[should_panic]
    fn mv_env_rejects_null_mi_on_query() {
        use super::core::{MvOps, MvQuery};
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut r: aom_reader = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut r) };
        let _ = env.query(MvQuery::RefFrameType);
    }

    #[test]
    #[should_panic]
    fn mv_env_rejects_null_mi_on_exec() {
        use super::core::{MvCmd, MvOps};
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut r: aom_reader = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut r) };
        env.exec(MvCmd::CopyFrameMvs(1, 1));
    }

    #[test]
    #[should_panic]
    fn mv_env_rejects_null_cur_frame_on_copy_frame_mvs() {
        use super::core::{MvCmd, MvOps};
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        cm.mi_params.mi_rows = 8;
        cm.mi_params.mi_cols = 8;
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mbmi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        let mut mi_slot: *mut MB_MODE_INFO = &raw mut mbmi;
        dcb.xd.mi = &raw mut mi_slot;
        let mut r: aom_reader = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut r) };
        env.exec(MvCmd::CopyFrameMvs(2, 2));
    }

    #[test]
    #[should_panic]
    fn mv_env_rejects_oob_rect_on_copy_frame_mvs() {
        use super::core::{MvCmd, MvOps};
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut cf: Box<RefCntBuffer> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mvs: Vec<MV_REF> = vec![unsafe { ::core::mem::zeroed() }; 4];
        cf.mvs = mvs.as_mut_ptr();
        cm.cur_frame = &raw mut *cf;
        cm.mi_params.mi_rows = 4;
        cm.mi_params.mi_cols = 4;
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mbmi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        let mut mi_slot: *mut MB_MODE_INFO = &raw mut mbmi;
        dcb.xd.mi = &raw mut mi_slot;
        dcb.xd.mi_row = 2;
        dcb.xd.mi_col = 2;
        let mut r: aom_reader = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut r) };
        env.exec(MvCmd::CopyFrameMvs(4, 2));
    }

    #[test]
    #[should_panic]
    fn mv_env_rejects_oob_ref_frame_on_mode_context_analyzer() {
        use super::core::{MvCmd, MvOps};
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mbmi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        mbmi.ref_frame = [30, NONE_FRAME as MV_REFERENCE_FRAME];
        let mut mi_slot: *mut MB_MODE_INFO = &raw mut mbmi;
        dcb.xd.mi = &raw mut mi_slot;
        let mut r: aom_reader = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut r) };
        let mut cx = [0i16; 29];
        let mut out = 0i16;
        env.exec(MvCmd::ModeContextAnalyzer(&mut cx, &mut out));
    }

    #[test]
    #[should_panic]
    fn mv_env_rejects_negative_ref_frame_on_mode_context_analyzer() {
        use super::core::{MvCmd, MvOps};
        let mut cm: Box<AV1_COMMON> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut dcb: Box<DecoderCodingBlock> = Box::new(unsafe { ::core::mem::zeroed() });
        let mut mbmi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        mbmi.ref_frame = [-1, NONE_FRAME as MV_REFERENCE_FRAME];
        let mut mi_slot: *mut MB_MODE_INFO = &raw mut mbmi;
        dcb.xd.mi = &raw mut mi_slot;
        let mut r: aom_reader = unsafe { ::core::mem::zeroed() };
        let mut env = unsafe { env::MvEnv::new(&raw mut *cm, &raw mut *dcb, &raw mut r) };
        let mut cx = [0i16; 29];
        let mut out = 0i16;
        env.exec(MvCmd::ModeContextAnalyzer(&mut cx, &mut out));
    }
}
