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

// Ported from upstream/aom/av1/encoder/aq_complexity.c.

use crate::av1::common::av1_common_int::{av1_num_planes, frame_is_intra_only};
use crate::av1::common::seg_common::set_segment_id;
use crate::av1::encoder::aq_variance::av1_log_block_var;
use crate::av1::encoder::encodeframe::av1_setup_src_planes;
use crate::av1::encoder::ratectrl::av1_compute_qdelta_by_rate;
use crate::av1::encoder::types::*;
use crate::types::*;

pub const AQ_C_SEGMENTS: i32 = 5;
pub const DEFAULT_AQ2_SEG: i32 = 3;
pub const DEFAULT_LV_THRESH: f64 = 10.0;

static aq_c_q_adj_factor: [[f64; 5]; 3] = [
    [1.75f64, 1.25f64, 1.05f64, 1.00f64, 0.90f64],
    [2.00f64, 1.50f64, 1.15f64, 1.00f64, 0.85f64],
    [2.50f64, 1.75f64, 1.25f64, 1.00f64, 0.80f64],
];
static aq_c_transitions: [[f64; 5]; 3] = [
    [0.15f64, 0.30f64, 0.55f64, 2.00f64, 100.0f64],
    [0.20f64, 0.40f64, 0.65f64, 2.00f64, 100.0f64],
    [0.25f64, 0.50f64, 0.75f64, 2.00f64, 100.0f64],
];
static aq_c_var_thresholds: [[f64; 5]; 3] = [
    [-4.0f64, -3.0f64, -2.0f64, 100.00f64, 100.0f64],
    [-3.5f64, -2.5f64, -1.5f64, 100.00f64, 100.0f64],
    [-3.0f64, -2.0f64, -1.0f64, 100.00f64, 100.0f64],
];

#[forbid(unsafe_code)]
mod safe {
    use super::{
        aq_c_q_adj_factor, aq_c_transitions, aq_c_var_thresholds, AQ_C_SEGMENTS, DEFAULT_LV_THRESH,
    };
    use crate::av1::common::common_data::{mi_size_high, mi_size_wide};
    use crate::av1::common::seg_common::{clearall_segfeatures, enable_segfeature, set_segdata};
    use crate::av1::encoder::types::AV1_PROB_COST_SHIFT;
    use crate::types::*;

    #[inline]
    pub(super) fn aq_c_strength_from_ac_quant(ac_quant: i32) -> i32 {
        let base_quant = ac_quant / 4;
        i32::from(base_quant > 10) + i32::from(base_quant > 25)
    }

    #[inline]
    pub(super) fn is_frame_aq_enabled(
        is_intra_only: bool,
        error_resilient_mode: bool,
        alt_ref_frame: bool,
        golden_frame: bool,
        is_src_frame_alt_ref: i32,
    ) -> bool {
        is_intra_only
            || error_resilient_mode
            || alt_ref_frame
            || (golden_frame && is_src_frame_alt_ref == 0)
    }

    #[inline]
    pub(super) fn is_sb_aq_enabled(sb64_target_rate: i32) -> bool {
        sb64_target_rate >= 256
    }

    #[inline]
    pub(super) fn q_adj_factor(aq_strength: i32, segment: i32) -> f64 {
        aq_c_q_adj_factor[aq_strength as usize][segment as usize]
    }

    #[inline]
    pub(super) fn clamp_qindex_delta(base_qindex: i32, mut qindex_delta: i32) -> Option<i32> {
        if base_qindex != 0 && base_qindex + qindex_delta == 0 {
            qindex_delta = -base_qindex + 1;
        }
        if base_qindex + qindex_delta > 0 {
            Some(qindex_delta)
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn caq_block_params(
        bs: BLOCK_SIZE,
        mi_row: i32,
        mi_col: i32,
        mi_rows: i32,
        mi_cols: i32,
        sb64_target_rate: i32,
        mib_size: i32,
        is_twopass_consume: bool,
        mb_av_energy: f64,
    ) -> (i32, i32, i32, i32, f64) {
        let mi_offset = mi_row * mi_cols + mi_col;
        let xmis = (mi_cols - mi_col).min(mi_size_wide[bs as usize] as i32);
        let ymis = (mi_rows - mi_row).min(mi_size_high[bs as usize] as i32);
        let num = ((sb64_target_rate * xmis * ymis) as i64) << AV1_PROB_COST_SHIFT;
        let denom = mib_size * mib_size;
        let target_rate = (num / denom as i64) as i32;
        let low_var_thresh = if is_twopass_consume {
            let e = mb_av_energy.exp();
            if e > 8.0f64 {
                e
            } else {
                8.0f64
            }
        } else {
            DEFAULT_LV_THRESH
        };
        (mi_offset, xmis, ymis, target_rate, low_var_thresh)
    }

    #[inline]
    pub(super) fn select_caq_segment(
        aq_strength: i32,
        projected_rate: i32,
        target_rate: i32,
        logvar: f64,
        low_var_thresh: f64,
    ) -> u8 {
        let strength = aq_strength as usize;
        for i in 0..AQ_C_SEGMENTS {
            let idx = i as usize;
            if (projected_rate as f64) < target_rate as f64 * aq_c_transitions[strength][idx]
                && logvar < low_var_thresh + aq_c_var_thresholds[strength][idx]
            {
                return i as u8;
            }
        }
        (AQ_C_SEGMENTS - 1) as u8
    }

    pub(super) fn disable_seg(seg: &mut segmentation, map: Option<&mut [u8]>, fill_val: u8) {
        if let Some(m) = map {
            m.fill(fill_val);
        }
        clearall_segfeatures(seg);
        seg.enabled = 0;
        seg.update_map = 0;
        seg.update_data = 0;
        seg.temporal_update = 0;
    }

    pub(super) fn apply_caq_segments(
        seg: &mut segmentation,
        map: Option<&mut [u8]>,
        base_q: i32,
        raw_deltas: [i32; AQ_C_SEGMENTS as usize],
    ) {
        if let Some(m) = map {
            m.fill(super::DEFAULT_AQ2_SEG as u8);
        }
        clearall_segfeatures(seg);
        seg.enabled = 1;
        seg.update_map = 1;
        seg.update_data = 1;
        seg.temporal_update = 0;
        let feat = SEG_LVL_ALT_Q as SEG_LVL_FEATURES;
        seg.feature_mask[super::DEFAULT_AQ2_SEG as usize] &= !(1u32 << feat as i32);
        for (i, &raw) in raw_deltas.iter().enumerate() {
            if i as i32 == super::DEFAULT_AQ2_SEG {
                continue;
            }
            if let Some(qd) = clamp_qindex_delta(base_q, raw) {
                enable_segfeature(seg, i as i32, feat);
                set_segdata(seg, i as i32, feat, qd);
            }
        }
    }

    #[inline]
    pub(super) fn aq_strength(base_qindex: i32, bit_depth: aom_bit_depth_t) -> i32 {
        aq_c_strength_from_ac_quant(crate::av1::common::quant_common::av1_ac_quant_QTX(
            base_qindex,
            0,
            bit_depth,
        ) as i32)
    }

    pub(super) enum CaqPlan {
        Skip,
        Disable(u8),
        Apply(i32),
    }

    pub(super) fn plan_caq_setup(
        prev_wh: Option<(i32, i32)>,
        wh: (i32, i32),
        io: bool,
        er: bool,
        rf: &crate::av1::encoder::types::RefreshFrameInfo,
        alt: i32,
        sb64: i32,
        bq: i32,
        bd: aom_bit_depth_t,
    ) -> CaqPlan {
        if let Some(p) = prev_wh {
            if wh != p {
                return CaqPlan::Disable(0);
            }
        }
        if !is_frame_aq_enabled(io, er, rf.alt_ref_frame, rf.golden_frame, alt) {
            return CaqPlan::Skip;
        }
        if !is_sb_aq_enabled(sb64) {
            return CaqPlan::Disable(super::DEFAULT_AQ2_SEG as u8);
        }
        CaqPlan::Apply(aq_strength(bq, bd))
    }
}

// SAFETY: caller guarantees `cpi` points to a valid, exclusively accessible
// `AV1_COMP` (called during single-threaded frame setup) with initialized
// `common`, `enc_seg.map` covering `mi_rows * mi_cols` bytes, and `seq_params`.
pub unsafe extern "C-unwind" fn av1_setup_in_frame_q_adj(cpi: *mut AV1_COMP) {
    let cm = &raw mut (*cpi).common;
    let prev = *(&raw const (*cm).prev_frame);
    let pwh =
        (!prev.is_null()).then(|| (*(&raw const (*prev).width), *(&raw const (*prev).height)));
    let wh = (*(&raw const (*cm).width), *(&raw const (*cm).height));
    let io = frame_is_intra_only(cm) != 0;
    let er = *(&raw const (*cm).features.error_resilient_mode);
    let rf = &*(&raw const (*cpi).refresh_frame);
    let alt = *(&raw const (*cpi).rc.is_src_frame_alt_ref);
    let sb64 = *(&raw const (*cpi).rc.sb64_target_rate);
    let bq = *(&raw const (*cm).quant_params.base_qindex);
    let bd = *(&raw const (**(&raw const (*cm).seq_params)).bit_depth);
    let plan = safe::plan_caq_setup(pwh, wh, io, er, rf, alt, sb64, bq, bd);
    let mp = *(&raw const (*cpi).enc_seg.map);
    let mr = *(&raw const (*cm).mi_params.mi_rows);
    let mc = *(&raw const (*cm).mi_params.mi_cols);
    let n = (mr * mc) as usize;
    match plan {
        safe::CaqPlan::Skip => {}
        safe::CaqPlan::Disable(v) => {
            let map = (n > 0 && !mp.is_null()).then(|| core::slice::from_raw_parts_mut(mp, n));
            safe::disable_seg(&mut *(&raw mut (*cm).seg), map, v);
        }
        safe::CaqPlan::Apply(st) => {
            let ft = *(&raw const (*cm).current_frame.frame_type);
            let qd = |i| {
                if i == 3 {
                    0
                } else {
                    av1_compute_qdelta_by_rate(cpi, ft, bq, safe::q_adj_factor(st, i as i32))
                }
            };
            let deltas = core::array::from_fn(qd);
            let map = (n > 0 && !mp.is_null()).then(|| core::slice::from_raw_parts_mut(mp, n));
            safe::apply_caq_segments(&mut *(&raw mut (*cm).seg), map, bq, deltas);
        }
    }
}

// SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP`, `mb` points to
// an exclusively accessible `MACROBLOCK`, and `enc_seg.map` covers the target
// `(mi_row, mi_col)` block without conflicting writes from other threads.
pub unsafe extern "C-unwind" fn av1_caq_select_segment(
    cpi: *const AV1_COMP,
    mb: *mut MACROBLOCK,
    bs: BLOCK_SIZE,
    mi_row: i32,
    mi_col: i32,
    projected_rate: i32,
) {
    let cm = &raw const (*cpi).common;
    let sb64 = *(&raw const (*cpi).rc.sb64_target_rate);
    let rf = &*(&raw const (*cpi).refresh_frame);
    let io = frame_is_intra_only(cm) != 0;
    let er = *(&raw const (*cm).features.error_resilient_mode);
    let alt = *(&raw const (*cpi).rc.is_src_frame_alt_ref);
    if !safe::is_frame_aq_enabled(io, er, rf.alt_ref_frame, rf.golden_frame, alt)
        || !safe::is_sb_aq_enabled(sb64)
    {
        return;
    }
    let mr = *(&raw const (*cm).mi_params.mi_rows);
    let mc = *(&raw const (*cm).mi_params.mi_cols);
    let seq = *(&raw const (*cm).seq_params);
    let ms = *(&raw const (*seq).mib_size);
    let tp = *(&raw const (*cpi).oxcf.pass) >= AOM_RC_SECOND_PASS;
    let e = *(&raw const (*cpi).twopass_frame.mb_av_energy);
    let (off, xm, ym, tr, lv) = safe::caq_block_params(bs, mi_row, mi_col, mr, mc, sb64, ms, tp, e);
    let bq = *(&raw const (*cm).quant_params.base_qindex);
    let bd = *(&raw const (*seq).bit_depth);
    av1_setup_src_planes(
        mb,
        *(&raw const (*cpi).source),
        mi_row,
        mi_col,
        av1_num_planes(cm),
        bs,
    );
    let lv_f = av1_log_block_var(cpi, mb, bs) as f64;
    let seg = safe::select_caq_segment(safe::aq_strength(bq, bd), projected_rate, tr, lv_f, lv);
    set_segment_id(*(&raw const (*cpi).enc_seg.map), off, xm, ym, mc, seg);
}

#[cfg(test)]
mod tests {
    use super::safe;

    #[test]
    fn aq_strength_and_segment_selection() {
        assert_eq!(safe::aq_c_strength_from_ac_quant(40), 0);
        assert_eq!(safe::aq_c_strength_from_ac_quant(44), 1);
        assert_eq!(safe::aq_c_strength_from_ac_quant(104), 2);

        assert_eq!(safe::clamp_qindex_delta(10, -10), Some(-9));
        assert_eq!(safe::clamp_qindex_delta(0, 0), None);
        assert_eq!(safe::clamp_qindex_delta(20, 5), Some(5));

        assert_eq!(safe::select_caq_segment(0, 10, 1000, 1.0, 10.0), 0);
        assert_eq!(safe::select_caq_segment(1, 5000, 100, 50.0, 10.0), 4);
    }
}
