/*
 * Copyright (c) 2020, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/superres_scale.c.

use crate::av1::common::av1_common_int::is_intra_only_frame;
use crate::av1::common::av1_rtcd::av1_fwd_txfm2d_16x4;
use crate::av1::common::resize::{
    av1_calculate_scaled_size, av1_calculate_scaled_superres_size, av1_superres_upscale,
};
use crate::av1::common::tile_common::is_min_tile_width_satisfied;
use crate::av1::encoder::encoder::{
    av1_set_frame_size, has_no_stats_stage, is_lossless_requested, is_stat_generation_stage,
};
use crate::av1::encoder::encoder_alloc::realloc_and_scale_source;
use crate::av1::encoder::ratectrl::{av1_rc_pick_q_and_bounds, av1_set_target_rate};
use crate::av1::encoder::types::*;
use crate::types::*;

pub const SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME_SOLO: f64 = 0.012_f64;
pub const SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME: f64 = 0.008_f64;
pub const SUPERRES_ENERGY_BY_Q2_THRESH_ARFFRAME: f64 = 0.008_f64;
pub const SUPERRES_ENERGY_BY_AC_THRESH: f64 = 0.2_f64;

#[forbid(unsafe_code)]
mod core {
    use ::core::sync::atomic::{AtomicU32, Ordering};

    use super::env::{SourceLuma, SuperresEnv, SuperresOp, SuperresOut, SuperresState};
    use super::{
        SUPERRES_ENERGY_BY_AC_THRESH, SUPERRES_ENERGY_BY_Q2_THRESH_ARFFRAME,
        SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME, SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME_SOLO,
    };
    use crate::av1::encoder::ratectrl::av1_convert_qindex_to_q;
    use crate::av1::encoder::types::*;
    use crate::platform::{c_assert, Aligned16};
    use crate::types::*;

    static RESIZE_RANDOM_SEED: AtomicU32 = AtomicU32::new(56789);
    static SUPERRES_RANDOM_SEED: AtomicU32 = AtomicU32::new(34567);

    /// Advances an LCG matching `lcg_rand16` and maps it to `[8, 16]`.
    #[inline]
    pub(super) fn next_random_scale_denom(seed: &AtomicU32) -> u8 {
        let mut next_val = 0_u32;
        let _ = seed.try_update(Ordering::Relaxed, Ordering::Relaxed, |state| {
            let updated = (state as u64)
                .wrapping_mul(1103515245_u64)
                .wrapping_add(12345_u64) as u32;
            next_val = updated;
            Some(updated)
        });
        let rand16 = (next_val / 65536) % 32768;
        ((rand16 % 9) + 8) as u8
    }

    #[inline]
    fn copy_4x16_u8_to_i16(plane: &[u8], base: usize, stride: usize, dst: &mut [i16; 64]) {
        for r in 0..4 {
            let src = &plane[base + r * stride..base + r * stride + 16];
            let out = &mut dst[r * 16..(r + 1) * 16];
            for (d, &s) in out.iter_mut().zip(src) {
                *d = i16::from(s);
            }
        }
    }

    #[inline]
    fn copy_4x16_i16_to_i16(plane: &[i16], base: usize, stride: usize, dst: &mut [i16; 64]) {
        for r in 0..4 {
            let src = &plane[base + r * stride..base + r * stride + 16];
            dst[r * 16..(r + 1) * 16].copy_from_slice(src);
        }
    }

    /// Computes the exact element span needed to cover all 4x16 blocks visited
    /// by `analyze_hor_freq` (`i < height - 4`, `j < width - 16`), returning
    /// `None` if no blocks will be visited or if arithmetic overflows.
    pub(super) fn hor_freq_plane_span(width: i32, height: i32, stride: i32) -> Option<usize> {
        if height <= 4 || width <= 16 || stride < 0 {
            return None;
        }
        let max_row = (i64::from(height) - 5) / 4 * 4 + 3;
        let max_col_end = (i64::from(width) - 17) / 16 * 16 + 16;
        let span = max_row
            .checked_mul(i64::from(stride))?
            .checked_add(max_col_end)?;
        usize::try_from(span).ok()
    }

    pub(super) enum LumaSlicePlan {
        Empty {
            is_hbd: bool,
        },
        Lbd {
            span: usize,
            stride: usize,
        },
        Hbd {
            span: usize,
            stride: usize,
            addr: usize,
        },
    }

    impl LumaSlicePlan {
        #[inline]
        pub(super) fn stride(&self) -> usize {
            match *self {
                Self::Empty { .. } => 0,
                Self::Lbd { stride, .. } | Self::Hbd { stride, .. } => stride,
            }
        }
    }

    pub(super) fn build_superres_state(
        c: &AV1_COMP,
        ppi: Option<&AV1_PRIMARY>,
        seq: Option<&SequenceHeader>,
    ) -> SuperresState {
        SuperresState {
            gf_update_type: ppi.map(|p| {
                usize::try_from(c.gf_frame_index)
                    .ok()
                    .filter(|&i| i < p.gf_group.update_type.len())
                    .map_or(0 as FRAME_UPDATE_TYPE, |i| p.gf_group.update_type[i])
            }),
            use_svc: ppi.map(|p| p.use_svc != 0),
            seq_enable_superres: seq.map(|s| s.enable_superres),
            seq_reduced_still: seq.map(|s| s.reduced_still_picture_hdr != 0),
            frames_to_key: c.rc.frames_to_key,
            superres_cfg_mode: c.oxcf.superres_cfg.superres_mode,
            sr_search_type: c.sf.hl_sf.superres_auto_search_type,
            cpi_superres_mode: c.superres_mode,
            frm_w: c.oxcf.frm_dim_cfg.width,
            frm_h: c.oxcf.frm_dim_cfg.height,
            common_w: c.common.width,
            common_h: c.common.height,
            pending_w: c.resize_pending_params.width,
            pending_h: c.resize_pending_params.height,
            rc_mode: c.oxcf.rc_cfg.mode,
            frame_type: c.common.current_frame.frame_type,
            kf_denom: c.oxcf.superres_cfg.superres_kf_scale_denominator,
            denom: c.oxcf.superres_cfg.superres_scale_denominator,
            allow_sc: c.common.features.allow_screen_content_tools,
            kf_qthresh: c.oxcf.superres_cfg.superres_kf_qthresh,
            qthresh_cfg: c.oxcf.superres_cfg.superres_qthresh,
            resize_mode: c.oxcf.resize_cfg.resize_mode,
            resize_kf_denom: c.oxcf.resize_cfg.resize_kf_scale_denominator,
            resize_denom_cfg: c.oxcf.resize_cfg.resize_scale_denominator,
            enable_superres: c.oxcf.superres_cfg.enable_superres,
            all_lossless: c.common.features.all_lossless,
            upscaled_w: c.common.superres_upscaled_width,
            upscaled_h: c.common.superres_upscaled_height,
            is_intra_only: super::is_intra_only_frame(&c.common),
            min_tile_w_ok: super::is_min_tile_width_satisfied(
                &c.common.tiles,
                c.common.superres_scale_denominator != SCALE_NUMERATOR as u8,
            ),
            resize_scaled: c.common.superres_upscaled_width != c.oxcf.frm_dim_cfg.width
                || c.common.superres_upscaled_height != c.oxcf.frm_dim_cfg.height,
        }
    }

    pub(super) fn apply_superres_mut(c: &mut AV1_COMP, op: SuperresMut) {
        match op {
            SuperresMut::ClearResizePending => {
                c.resize_pending_params.width = 0;
                c.resize_pending_params.height = 0;
            }
            SuperresMut::SetDenom(d) => c.common.superres_scale_denominator = d,
            SuperresMut::ApplyDims { w, h, d } => {
                c.common.superres_upscaled_width = w;
                c.common.superres_upscaled_height = h;
                c.common.superres_scale_denominator = d;
            }
            SuperresMut::Restore => {
                c.source = c.unscaled_source;
                if !c.last_source.is_null() {
                    c.last_source = c.unscaled_last_source;
                }
            }
        }
    }

    #[derive(Clone, Copy)]
    pub(super) enum SuperresMut {
        ClearResizePending,
        SetDenom(u8),
        ApplyDims { w: i32, h: i32, d: u8 },
        Restore,
    }

    pub(super) fn resolve_luma_plan(
        w: i32,
        h: i32,
        stride: i32,
        y_buf: *mut u8,
        is_hbd: bool,
    ) -> LumaSlicePlan {
        match hor_freq_plane_span(w, h, stride) {
            Some(span) => {
                assert!(!y_buf.is_null());
                let elem_size = if is_hbd { 2usize } else { 1usize };
                assert!(
                    span.checked_mul(elem_size)
                        .is_some_and(|bytes| bytes <= isize::MAX as usize),
                    "luma plane byte span exceeds isize::MAX"
                );
                if is_hbd {
                    let addr = y_buf.addr().checked_mul(2).expect("hbd addr overflow");
                    LumaSlicePlan::Hbd {
                        span,
                        stride: stride as usize,
                        addr,
                    }
                } else {
                    LumaSlicePlan::Lbd {
                        span,
                        stride: stride as usize,
                    }
                }
            }
            None => LumaSlicePlan::Empty { is_hbd },
        }
    }

    #[inline]
    pub(super) fn accumulate_hor_freq_energy(
        coeff: &[i32; 64],
        bd: i32,
        freq_energy: &mut [u64; 16],
    ) {
        let shift = 2 + 2 * (bd - 8);
        let round = (1_u64 << shift) >> 1;
        for k in 1..16 {
            let c0 = i64::from(coeff[k]);
            let c1 = i64::from(coeff[k + 16]);
            let c2 = i64::from(coeff[k + 32]);
            let c3 = i64::from(coeff[k + 48]);
            let this_energy = (c0 * c0 + c1 * c1 + c2 * c2 + c3 * c3) as u64;
            freq_energy[k] = freq_energy[k].wrapping_add(this_energy.wrapping_add(round) >> shift);
        }
    }

    #[inline]
    pub(super) fn finalize_hor_freq_energy(
        freq_energy: &[u64; 16],
        n: i32,
        energy: &mut [f64; 16],
    ) {
        if n != 0 {
            for k in 1..16 {
                energy[k] = freq_energy[k] as f64 / n as f64;
            }
            for k in (1..=14).rev() {
                energy[k] += energy[k + 1];
            }
        } else {
            for e in &mut energy[1..16] {
                *e = 1e+20_f64;
            }
        }
    }

    fn analyze_hor_freq(env: &mut SuperresEnv<'_>, energy: &mut [f64; 16]) {
        let mut freq_energy = [0_u64; 16];
        let mut n = 0_i32;
        env.with_source_luma(|luma, width, height, stride, bd, fwd_txfm| {
            let mut coeff = Aligned16([0_i32; 64]);
            let mut block = Aligned16([0_i16; 64]);
            match luma {
                SourceLuma::Hbd(plane) => {
                    let mut i = 0;
                    while i < height - 4 {
                        let mut j = 0;
                        while j < width - 16 {
                            let base = (i as usize) * stride + (j as usize);
                            copy_4x16_i16_to_i16(plane, base, stride, &mut block.0);
                            fwd_txfm(&block, &mut coeff, bd);
                            accumulate_hor_freq_energy(&coeff.0, bd, &mut freq_energy);
                            n += 1;
                            j += 16;
                        }
                        i += 4;
                    }
                }
                SourceLuma::Lbd(plane) => {
                    c_assert!(
                        bd == 8,
                        c"bd == 8",
                        c"upstream/aom/av1/encoder/superres_scale.c",
                        46,
                        c"analyze_hor_freq"
                    );
                    let mut i = 0;
                    while i < height - 4 {
                        let mut j = 0;
                        while j < width - 16 {
                            let base = (i as usize) * stride + (j as usize);
                            copy_4x16_u8_to_i16(plane, base, stride, &mut block.0);
                            fwd_txfm(&block, &mut coeff, bd);
                            accumulate_hor_freq_energy(&coeff.0, 8, &mut freq_energy);
                            n += 1;
                            j += 16;
                        }
                        i += 4;
                    }
                }
                SourceLuma::Empty { is_hbd } => {
                    if !is_hbd {
                        c_assert!(
                            bd == 8,
                            c"bd == 8",
                            c"upstream/aom/av1/encoder/superres_scale.c",
                            46,
                            c"analyze_hor_freq"
                        );
                    }
                }
            }
        });
        finalize_hor_freq_energy(&freq_energy, n, energy);
    }

    #[inline]
    pub(super) fn calculate_next_resize_scale_core(
        is_stat_gen: bool,
        reduced_still_picture_hdr: bool,
        resize_mode: RESIZE_MODE,
        frame_type: FRAME_TYPE,
        resize_kf_scale_denominator: u8,
        resize_scale_denominator: u8,
        next_rand_denom: impl FnOnce() -> u8,
    ) -> u8 {
        if is_stat_gen || reduced_still_picture_hdr {
            return SCALE_NUMERATOR as u8;
        }
        match u32::from(resize_mode) {
            RESIZE_NONE => SCALE_NUMERATOR as u8,
            RESIZE_FIXED => {
                if u32::from(frame_type) == KEY_FRAME {
                    resize_kf_scale_denominator
                } else {
                    resize_scale_denominator
                }
            }
            RESIZE_RANDOM => next_rand_denom(),
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/superres_scale.c",
                    93,
                    c"calculate_next_resize_scale"
                );
                SCALE_NUMERATOR as u8
            }
        }
    }

    #[inline]
    pub(super) fn superres_in_recode_allowed_ref(cpi: &AV1_COMP) -> i32 {
        i32::from(superres_in_recode_allowed_core(
            cpi.oxcf.superres_cfg.superres_mode,
            cpi.sf.hl_sf.superres_auto_search_type,
            cpi.rc.frames_to_key,
        ))
    }

    #[inline]
    pub(super) fn superres_in_recode_allowed_core(
        superres_mode: aom_superres_mode,
        search_type: SUPERRES_AUTO_SEARCH_TYPE,
        frames_to_key: i32,
    ) -> bool {
        superres_mode == AOM_SUPERRES_AUTO
            && u32::from(search_type) != SUPERRES_AUTO_SOLO
            && frames_to_key > 1
    }

    #[inline]
    pub(super) fn get_energy_by_q2_thresh_core(
        update_type: FRAME_UPDATE_TYPE,
        frames_to_key: i32,
    ) -> f64 {
        if u32::from(update_type) == ARF_UPDATE {
            SUPERRES_ENERGY_BY_Q2_THRESH_ARFFRAME
        } else if u32::from(update_type) == KF_UPDATE {
            if frames_to_key <= 1 {
                SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME_SOLO
            } else {
                SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME
            }
        } else {
            c_assert!(
                false,
                c"0",
                c"upstream/aom/av1/encoder/superres_scale.c",
                124,
                c"get_energy_by_q2_thresh"
            );
            0.0
        }
    }

    #[inline]
    pub(super) fn select_superres_denom_from_q_energy(
        q: f64,
        energy: &[f64; 16],
        threshq: f64,
        threshp: f64,
    ) -> u8 {
        let tq = threshq * q * q;
        let tp = threshp * energy[1];
        let thresh = if tq < tp { tq } else { tp };
        let mut k = SCALE_NUMERATOR * 2;
        while k > SCALE_NUMERATOR {
            if energy[(k - 1) as usize] > thresh {
                break;
            }
            k -= 1;
        }
        (3 * SCALE_NUMERATOR - k) as u8
    }

    #[inline]
    pub(super) fn dimension_is_ok(orig_dim: i32, resized_dim: i32, denom: i32) -> bool {
        resized_dim * SCALE_NUMERATOR >= orig_dim * denom / 2
    }

    #[inline]
    pub(super) fn dimensions_are_ok(owidth: i32, rsz: &size_params_type) -> bool {
        dimension_is_ok(owidth, rsz.resize_width, i32::from(rsz.superres_denom))
    }

    pub(super) fn validate_size_scales_core(
        resize_mode: RESIZE_MODE,
        superres_mode: aom_superres_mode,
        owidth: i32,
        oheight: i32,
        rsz: &mut size_params_type,
        mut calc_scaled_size: impl FnMut(&mut i32, &mut i32, i32),
    ) -> bool {
        if dimensions_are_ok(owidth, rsz) {
            return true;
        }
        let w_denom = (owidth * 8 + (rsz.resize_width >> 1)) / rsz.resize_width;
        let h_denom = (oheight * 8 + (rsz.resize_height >> 1)) / rsz.resize_height;
        let mut resize_denom = w_denom.max(h_denom);

        if u32::from(resize_mode) != RESIZE_RANDOM && superres_mode == AOM_SUPERRES_RANDOM {
            rsz.superres_denom = (2 * SCALE_NUMERATOR * SCALE_NUMERATOR / resize_denom) as u8;
            if !dimensions_are_ok(owidth, rsz) && i32::from(rsz.superres_denom) > SCALE_NUMERATOR {
                rsz.superres_denom = rsz.superres_denom.wrapping_sub(1);
            }
        } else if u32::from(resize_mode) == RESIZE_RANDOM && superres_mode != AOM_SUPERRES_RANDOM {
            resize_denom = 2 * SCALE_NUMERATOR * SCALE_NUMERATOR / i32::from(rsz.superres_denom);
            rsz.resize_width = owidth;
            rsz.resize_height = oheight;
            calc_scaled_size(&mut rsz.resize_width, &mut rsz.resize_height, resize_denom);
            if !dimensions_are_ok(owidth, rsz) && resize_denom > SCALE_NUMERATOR {
                resize_denom -= 1;
                rsz.resize_width = owidth;
                rsz.resize_height = oheight;
                calc_scaled_size(&mut rsz.resize_width, &mut rsz.resize_height, resize_denom);
            }
        } else if u32::from(resize_mode) == RESIZE_RANDOM && superres_mode == AOM_SUPERRES_RANDOM {
            loop {
                if resize_denom > i32::from(rsz.superres_denom) {
                    resize_denom -= 1;
                } else {
                    rsz.superres_denom = rsz.superres_denom.wrapping_sub(1);
                }
                rsz.resize_width = owidth;
                rsz.resize_height = oheight;
                calc_scaled_size(&mut rsz.resize_width, &mut rsz.resize_height, resize_denom);
                if !(!dimensions_are_ok(owidth, rsz)
                    && (resize_denom > SCALE_NUMERATOR
                        || i32::from(rsz.superres_denom) > SCALE_NUMERATOR))
                {
                    break;
                }
            }
        } else {
            return false;
        }

        dimensions_are_ok(owidth, rsz)
    }

    fn get_superres_denom_for_qindex(
        env: &mut SuperresEnv<'_>,
        qindex: i32,
        sr_kf: i32,
        sr_arf: i32,
    ) -> u8 {
        let st = env.read_state();
        let update_type = st.gf_update_type.expect("non-null ppi");
        if u32::from(update_type) != KF_UPDATE && u32::from(update_type) != ARF_UPDATE {
            return SCALE_NUMERATOR as u8;
        }
        if (u32::from(update_type) == KF_UPDATE && sr_kf == 0)
            || (u32::from(update_type) == ARF_UPDATE && sr_arf == 0)
        {
            return SCALE_NUMERATOR as u8;
        }

        let mut energy = [0.0_f64; 16];
        analyze_hor_freq(env, &mut energy);
        let energy_by_q2_thresh = get_energy_by_q2_thresh_core(update_type, st.frames_to_key);
        let q = av1_convert_qindex_to_q(qindex, AOM_BITS_8);
        let mut denom = select_superres_denom_from_q_energy(
            q,
            &energy,
            energy_by_q2_thresh,
            SUPERRES_ENERGY_BY_AC_THRESH,
        ) as i32;

        if superres_in_recode_allowed_core(
            st.superres_cfg_mode,
            st.sr_search_type,
            st.frames_to_key,
        ) {
            c_assert!(
                st.cpi_superres_mode != AOM_SUPERRES_NONE,
                c"cpi->superres_mode != AOM_SUPERRES_NONE",
                c"upstream/aom/av1/encoder/superres_scale.c",
                176,
                c"get_superres_denom_for_qindex"
            );
            denom = denom.max(SCALE_NUMERATOR + 1);
        }
        denom as u8
    }

    fn calculate_next_superres_scale(env: &mut SuperresEnv<'_>, is_stat_gen: bool) -> u8 {
        if is_stat_gen {
            return SCALE_NUMERATOR as u8;
        }
        let st = env.read_state();
        let enable_superres = st.seq_enable_superres.expect("non-null seq_params");
        let (
            superres_cfg_mode,
            cpi_superres_mode,
            frm_w,
            frm_h,
            rc_mode,
            frame_type,
            kf_denom,
            denom,
            allow_sc,
            kf_qthresh,
            qthresh_cfg,
            sr_search_type,
        ) = (
            st.superres_cfg_mode,
            st.cpi_superres_mode,
            st.frm_w,
            st.frm_h,
            st.rc_mode,
            st.frame_type,
            st.kf_denom,
            st.denom,
            st.allow_sc,
            st.kf_qthresh,
            st.qthresh_cfg,
            st.sr_search_type,
        );
        c_assert!(
            !(superres_cfg_mode != AOM_SUPERRES_NONE) || enable_superres != 0,
            c"IMPLIES(superres_cfg->superres_mode != AOM_SUPERRES_NONE, cpi->common.seq_params->enable_superres)",
            c"upstream/aom/av1/encoder/superres_scale.c",
            198,
            c"calculate_next_superres_scale"
        );
        c_assert!(
            enable_superres != 0 || superres_cfg_mode == AOM_SUPERRES_NONE,
            c"IMPLIES(!cpi->common.seq_params->enable_superres, superres_cfg->superres_mode == AOM_SUPERRES_NONE)",
            c"upstream/aom/av1/encoder/superres_scale.c",
            200,
            c"calculate_next_superres_scale"
        );
        c_assert!(
            !(superres_cfg_mode != AOM_SUPERRES_AUTO) || cpi_superres_mode == superres_cfg_mode,
            c"IMPLIES(superres_cfg->superres_mode != AOM_SUPERRES_AUTO, cpi->superres_mode == superres_cfg->superres_mode)",
            c"upstream/aom/av1/encoder/superres_scale.c",
            204,
            c"calculate_next_superres_scale"
        );

        let mut new_denom = SCALE_NUMERATOR as u8;
        match cpi_superres_mode {
            AOM_SUPERRES_NONE => new_denom = SCALE_NUMERATOR as u8,
            AOM_SUPERRES_FIXED => {
                new_denom = if u32::from(frame_type) == KEY_FRAME {
                    kf_denom
                } else {
                    denom
                };
            }
            AOM_SUPERRES_RANDOM => {
                new_denom = next_random_scale_denom(&SUPERRES_RANDOM_SEED);
            }
            AOM_SUPERRES_QTHRESH => {
                if !allow_sc {
                    if rc_mode == AOM_VBR || rc_mode == AOM_CQ {
                        env.op(SuperresOp::SetTargetRate(frm_w, frm_h));
                    }
                    let SuperresOut::I32(q) = env.op(SuperresOp::PickQAndBounds(frm_w, frm_h))
                    else {
                        unreachable!();
                    };
                    let SuperresOut::Bool(intra_only) = env.op(SuperresOp::IsIntraOnly) else {
                        unreachable!();
                    };
                    let qthresh = if intra_only { kf_qthresh } else { qthresh_cfg };
                    new_denom = if q <= qthresh {
                        SCALE_NUMERATOR as u8
                    } else {
                        get_superres_denom_for_qindex(env, q, 1, 1)
                    };
                }
            }
            AOM_SUPERRES_AUTO => {
                if !allow_sc {
                    if rc_mode == AOM_VBR || rc_mode == AOM_CQ {
                        env.op(SuperresOp::SetTargetRate(frm_w, frm_h));
                    }
                    let SuperresOut::I32(q) = env.op(SuperresOp::PickQAndBounds(frm_w, frm_h))
                    else {
                        unreachable!();
                    };
                    let qthresh = if u32::from(sr_search_type) == SUPERRES_AUTO_SOLO {
                        128
                    } else {
                        0
                    };
                    if q <= qthresh {
                        new_denom = SCALE_NUMERATOR as u8;
                    } else if u32::from(sr_search_type) == SUPERRES_AUTO_ALL {
                        new_denom = if u32::from(frame_type) == KEY_FRAME {
                            kf_denom
                        } else {
                            denom
                        };
                    } else {
                        new_denom = get_superres_denom_for_qindex(env, q, 1, 1);
                    }
                }
            }
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/superres_scale.c",
                    267,
                    c"calculate_next_superres_scale"
                );
            }
        }
        new_denom
    }

    fn calculate_next_size_params(env: &mut SuperresEnv<'_>) -> size_params_type {
        let st = env.read_state();
        let use_svc = st.use_svc.expect("non-null ppi");
        let reduced_still = st.seq_reduced_still.expect("non-null seq_params");
        let (
            frm_w,
            frm_h,
            common_w,
            common_h,
            pending_w,
            pending_h,
            superres_cfg_mode,
            cpi_superres_mode,
            resize_mode,
            frame_type,
            resize_kf_denom,
            resize_denom_cfg,
        ) = (
            st.frm_w,
            st.frm_h,
            st.common_w,
            st.common_h,
            st.pending_w,
            st.pending_h,
            st.superres_cfg_mode,
            st.cpi_superres_mode,
            st.resize_mode,
            st.frame_type,
            st.resize_kf_denom,
            st.resize_denom_cfg,
        );
        let SuperresOut::StageFlags(has_no_stats, is_stat_gen) = env.op(SuperresOp::StageFlags)
        else {
            unreachable!();
        };
        let mut rsz = size_params_type {
            resize_width: frm_w,
            resize_height: frm_h,
            superres_denom: SCALE_NUMERATOR as u8,
        };

        if has_no_stats && use_svc && (common_w != frm_w || common_h != frm_h) {
            rsz.resize_width = common_w;
            rsz.resize_height = common_h;
            return rsz;
        }
        if is_stat_gen {
            return rsz;
        }

        if pending_w != 0 && pending_h != 0 {
            rsz.resize_width = pending_w;
            rsz.resize_height = pending_h;
            env.op(SuperresOp::ClearResizePending);
            if superres_cfg_mode == AOM_SUPERRES_NONE {
                return rsz;
            }
        } else {
            let resize_denom = calculate_next_resize_scale_core(
                is_stat_gen,
                reduced_still,
                resize_mode,
                frame_type,
                resize_kf_denom,
                resize_denom_cfg,
                || next_random_scale_denom(&RESIZE_RANDOM_SEED),
            ) as i32;
            let SuperresOut::Scaled(w, h) =
                env.op(SuperresOp::ScaleSize(frm_w, frm_h, resize_denom))
            else {
                unreachable!();
            };
            rsz.resize_width = w;
            rsz.resize_height = h;
        }

        rsz.superres_denom = calculate_next_superres_scale(env, is_stat_gen);
        let ok = validate_size_scales_core(
            resize_mode,
            cpi_superres_mode,
            frm_w,
            frm_h,
            &mut rsz,
            |w, h, denom| {
                let SuperresOut::Scaled(nw, nh) = env.op(SuperresOp::ScaleSize(*w, *h, denom))
                else {
                    unreachable!();
                };
                *w = nw;
                *h = nh;
            },
        );
        if !ok {
            c_assert!(
                false,
                c"0 && \"Invalid scale parameters\"",
                c"upstream/aom/av1/encoder/superres_scale.c",
                372,
                c"calculate_next_size_params"
            );
        }
        rsz
    }

    pub(super) fn setup_frame_size(env: &mut SuperresEnv<'_>) {
        env.op(SuperresOp::SetSuperresDenom(SCALE_NUMERATOR as u8));
        let rsz = calculate_next_size_params(env);
        let SuperresOut::Scaled(encode_w, encode_h) = env.op(SuperresOp::ScaleSuperresSize(
            rsz.resize_width,
            rsz.resize_height,
            i32::from(rsz.superres_denom),
        )) else {
            unreachable!();
        };
        env.op(SuperresOp::ApplySuperresDims {
            upscaled_w: rsz.resize_width,
            upscaled_h: rsz.resize_height,
            denom: rsz.superres_denom,
        });
        let SuperresOut::Bool(tile_ok) = env.op(SuperresOp::SetFrameSize(encode_w, encode_h))
        else {
            unreachable!();
        };
        c_assert!(
            tile_ok,
            c"av1_is_min_tile_width_satisfied(cm)",
            c"upstream/aom/av1/encoder/superres_scale.c",
            397,
            c"av1_setup_frame_size"
        );
    }

    pub(super) fn superres_post_encode(env: &mut SuperresEnv<'_>) {
        let st = env.read_state();
        let (enable_superres, all_lossless, upscaled_w, upscaled_h) = (
            st.enable_superres,
            st.all_lossless,
            st.upscaled_w,
            st.upscaled_h,
        );
        let SuperresOut::PostEncodeChecks(lossless_requested, uw, uh) =
            env.op(SuperresOp::PostEncodeChecks)
        else {
            unreachable!();
        };
        c_assert!(
            enable_superres,
            c"cpi->oxcf.superres_cfg.enable_superres",
            c"upstream/aom/av1/encoder/superres_scale.c",
            403,
            c"av1_superres_post_encode"
        );
        c_assert!(
            !lossless_requested,
            c"!is_lossless_requested(&cpi->oxcf.rc_cfg)",
            c"upstream/aom/av1/encoder/superres_scale.c",
            404,
            c"av1_superres_post_encode"
        );
        c_assert!(
            !all_lossless,
            c"!cm->features.all_lossless",
            c"upstream/aom/av1/encoder/superres_scale.c",
            405,
            c"av1_superres_post_encode"
        );

        let SuperresOut::Bool(resize_scaled) = env.op(SuperresOp::PostEncodeUpscale) else {
            unreachable!();
        };
        if !resize_scaled {
            env.op(SuperresOp::RestoreUnscaledSources);
        } else {
            c_assert!(
                uw != upscaled_w,
                c"cpi->unscaled_source->y_crop_width != cm->superres_upscaled_width",
                c"upstream/aom/av1/encoder/superres_scale.c",
                416,
                c"av1_superres_post_encode"
            );
            c_assert!(
                uh != upscaled_h,
                c"cpi->unscaled_source->y_crop_height != cm->superres_upscaled_height",
                c"upstream/aom/av1/encoder/superres_scale.c",
                417,
                c"av1_superres_post_encode"
            );
            env.op(SuperresOp::PostEncodeReallocScaled(upscaled_w, upscaled_h));
        }
    }
}

mod env {
    use ::core::marker::PhantomData;
    use ::core::ptr;

    use super::*;
    use crate::platform::Aligned16;

    pub(super) enum SourceLuma<'a> {
        Hbd(&'a [i16]),
        Lbd(&'a [u8]),
        Empty { is_hbd: bool },
    }

    #[derive(Clone, Copy)]
    pub(super) struct SuperresState {
        pub gf_update_type: Option<FRAME_UPDATE_TYPE>,
        pub use_svc: Option<bool>,
        pub seq_enable_superres: Option<u8>,
        pub seq_reduced_still: Option<bool>,
        pub frames_to_key: i32,
        pub superres_cfg_mode: aom_superres_mode,
        pub sr_search_type: SUPERRES_AUTO_SEARCH_TYPE,
        pub cpi_superres_mode: aom_superres_mode,
        pub frm_w: i32,
        pub frm_h: i32,
        pub common_w: i32,
        pub common_h: i32,
        pub pending_w: i32,
        pub pending_h: i32,
        pub rc_mode: aom_rc_mode,
        pub frame_type: FRAME_TYPE,
        pub kf_denom: u8,
        pub denom: u8,
        pub allow_sc: bool,
        pub kf_qthresh: i32,
        pub qthresh_cfg: i32,
        pub resize_mode: RESIZE_MODE,
        pub resize_kf_denom: u8,
        pub resize_denom_cfg: u8,
        pub enable_superres: bool,
        pub all_lossless: bool,
        pub upscaled_w: i32,
        pub upscaled_h: i32,
        pub is_intra_only: bool,
        pub min_tile_w_ok: bool,
        pub resize_scaled: bool,
    }

    pub(super) enum SuperresOp {
        StageFlags,
        IsIntraOnly,
        ClearResizePending,
        SetSuperresDenom(u8),
        ApplySuperresDims {
            upscaled_w: i32,
            upscaled_h: i32,
            denom: u8,
        },
        RestoreUnscaledSources,
        SetTargetRate(i32, i32),
        PickQAndBounds(i32, i32),
        ScaleSize(i32, i32, i32),
        ScaleSuperresSize(i32, i32, i32),
        SetFrameSize(i32, i32),
        PostEncodeChecks,
        PostEncodeUpscale,
        PostEncodeReallocScaled(i32, i32),
    }

    pub(super) enum SuperresOut {
        Unit,
        Bool(bool),
        I32(i32),
        Scaled(i32, i32),
        StageFlags(bool, bool),
        PostEncodeChecks(bool, i32, i32),
    }

    pub(super) struct SuperresEnv<'a> {
        cpi: *mut AV1_COMP,
        _m: PhantomData<&'a mut AV1_COMP>,
    }

    impl<'a> SuperresEnv<'a> {
        // SAFETY: `cpi` must be non-null and point to a valid, exclusively
        // accessible `AV1_COMP` for `'a` whose `ppi` and `common.seq_params`,
        // when non-null, point to distinct live `AV1_PRIMARY`/`SequenceHeader`
        // allocations disjoint from `cpi`.
        #[inline]
        pub(super) unsafe fn new(cpi: *mut AV1_COMP) -> Self {
            assert!(!cpi.is_null());
            Self { cpi, _m: PhantomData }
        }

        #[inline]
        pub(super) fn read_state(&self) -> SuperresState {
            // SAFETY: `self.cpi` is live for `'a`; `ppi` and `seq_params` are
            // checked for null before reading scalar fields, and no raw pointer
            // leaves this method.
            let (c, ppi, seq) = unsafe {
                let c = &*self.cpi;
                (c, c.ppi.as_ref(), c.common.seq_params.as_ref())
            };
            super::core::build_superres_state(c, ppi, seq)
        }

        pub(super) fn with_source_luma(
            &self,
            f: impl FnOnce(
                SourceLuma<'_>,
                i32,
                i32,
                usize,
                i32,
                &mut dyn FnMut(&Aligned16<[i16; 64]>, &mut Aligned16<[i32; 64]>, i32),
            ),
        ) {
            use super::core::LumaSlicePlan as P;
            use ::core::slice::from_raw_parts as sl;
            let fwd = av1_fwd_txfm2d_16x4.expect("non-null");
            // SAFETY: `self.cpi` is valid; source pointer, bit depth, and
            // checked plane span are validated before forming any slice or
            // calling `av1_fwd_txfm2d_16x4`.
            unsafe {
                let b = (*self.cpi).source.as_ref().expect("non-null source");
                let (w, h, st, y) = (
                    b.c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                    b.c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                    b.c2rust_unnamed_3.c2rust_unnamed.y_stride,
                    b.c2rust_unnamed_4.c2rust_unnamed.y_buffer,
                );
                let plan = super::core::resolve_luma_plan(w, h, st, y, b.flags & YV12_FLAG_HIGHBITDEPTH != 0);
                let luma = match plan {
                    P::Hbd { span, addr, .. } => SourceLuma::Hbd(sl(ptr::with_exposed_provenance(addr), span)),
                    P::Lbd { span, .. } => SourceLuma::Lbd(sl(y, span)),
                    P::Empty { is_hbd } => SourceLuma::Empty { is_hbd },
                };
                let mut txfm = |s: &Aligned16<[i16; 64]>, d: &mut Aligned16<[i32; 64]>, t: i32| {
                    assert!(matches!(t, 8 | 10 | 12));
                    fwd(s.0.as_ptr(), d.0.as_mut_ptr(), 16, H_DCT as TX_TYPE, t);
                };
                f(luma, w, h, plan.stride(), (*self.cpi).td.mb.e_mbd.bd, &mut txfm);
            }
        }

        #[inline]
        pub(super) fn op(&mut self, op: SuperresOp) -> SuperresOut {
            use super::core::SuperresMut as M;
            use SuperresOp as O;
            use SuperresOut as R;
            if matches!(op, O::IsIntraOnly) {
                return R::Bool(self.read_state().is_intra_only);
            }
            enum Raw {
                Stage,
                Mut(M),
                Cpi2(u8, i32, i32),
                PickQ(i32, i32),
                Scale(u8, i32, i32, i32),
                PostChecks,
                Upscale,
                Realloc(i32, i32),
            }
            const CPI_2: [unsafe extern "C-unwind" fn(*mut AV1_COMP, i32, i32); 2] =
                [av1_set_target_rate, av1_set_frame_size];
            const SCALE: [unsafe extern "C-unwind" fn(*mut i32, *mut i32, i32); 2] =
                [av1_calculate_scaled_size, av1_calculate_scaled_superres_size];
            let (raw, need_ppi) = match op {
                O::IsIntraOnly => unreachable!(),
                O::StageFlags => (Raw::Stage, true),
                O::ClearResizePending => (Raw::Mut(M::ClearResizePending), false),
                O::SetSuperresDenom(d) => (Raw::Mut(M::SetDenom(d)), false),
                O::ApplySuperresDims { upscaled_w: w, upscaled_h: h, denom: d } => {
                    (Raw::Mut(M::ApplyDims { w, h, d }), false)
                }
                O::RestoreUnscaledSources => (Raw::Mut(M::Restore), false),
                O::SetTargetRate(w, h) => {
                    assert!(w > 0 && h > 0);
                    (Raw::Cpi2(0, w, h), true)
                }
                O::PickQAndBounds(w, h) => {
                    assert!(w > 0 && h > 0);
                    (Raw::PickQ(w, h), true)
                }
                O::ScaleSize(w, h, d) => {
                    assert!(w >= 0 && h >= 0 && d > 0);
                    (Raw::Scale(0, w, h, d), false)
                }
                O::ScaleSuperresSize(w, h, d) => {
                    assert!(w >= 0 && h >= 0 && d > 0);
                    (Raw::Scale(1, w, h, d), false)
                }
                O::SetFrameSize(w, h) => {
                    assert!(w > 0 && h > 0);
                    (Raw::Cpi2(1, w, h), true)
                }
                O::PostEncodeChecks => (Raw::PostChecks, false),
                O::PostEncodeUpscale => (Raw::Upscale, false),
                O::PostEncodeReallocScaled(w, h) => {
                    assert!(w > 0 && h > 0);
                    (Raw::Realloc(w, h), true)
                }
            };
            if need_ppi {
                assert!(self.read_state().use_svc.is_some(), "cpi.ppi must be non-null");
            }
            let (c, mut bot, mut top, mut r) = (self.cpi, 0, 0, [0i32; 3]);
            let cm: *mut AV1_COMMON = c
                .wrapping_byte_add(::core::mem::offset_of!(AV1_COMP, common))
                .cast();
            let rc_cfg: *mut RateControlCfg = c
                .wrapping_byte_add(::core::mem::offset_of!(AV1_COMP, oxcf.rc_cfg))
                .cast();
            // SAFETY: `self.cpi` is live; dimensions/denominators, `ppi`, and
            // `unscaled_source` are checked before dereference, and no `&mut *cpi`
            // borrow is active across FFI calls.
            unsafe {
                match raw {
                    Raw::Stage => (r[0], r[1]) = (has_no_stats_stage(c), is_stat_generation_stage(c)),
                    Raw::Mut(m) => super::core::apply_superres_mut(&mut *c, m),
                    Raw::Cpi2(k, w, h) => CPI_2[k as usize](c, w, h),
                    Raw::PickQ(w, h) => {
                        r[0] = av1_rc_pick_q_and_bounds(c, w, h, i32::from((*c).gf_frame_index), &raw mut bot, &raw mut top);
                    }
                    Raw::Scale(k, mut w, mut h, d) => {
                        SCALE[k as usize](&raw mut w, &raw mut h, d);
                        (r[0], r[1]) = (w, h);
                    }
                    Raw::PostChecks => {
                        let (uw, uh) = (*c).unscaled_source.as_ref().map_or((0, 0), |u| {
                            (u.c2rust_unnamed_1.c2rust_unnamed.y_crop_width, u.c2rust_unnamed_2.c2rust_unnamed.y_crop_height)
                        });
                        r = [is_lossless_requested(rc_cfg), uw, uh];
                    }
                    Raw::Upscale => av1_superres_upscale(cm, ptr::null_mut(), (*c).alloc_pyramid),
                    Raw::Realloc(w, h) => {
                        assert!(!(*c).unscaled_source.is_null());
                        (*c).source = realloc_and_scale_source(c, w, h);
                    }
                }
            }
            match op {
                O::StageFlags => R::StageFlags(r[0] != 0, r[1] != 0),
                O::SetFrameSize(..) => R::Bool(self.read_state().min_tile_w_ok),
                O::PostEncodeUpscale => R::Bool(self.read_state().resize_scaled),
                O::PickQAndBounds(..) => R::I32(r[0]),
                O::ScaleSize(..) | O::ScaleSuperresSize(..) => R::Scaled(r[0], r[1]),
                O::PostEncodeChecks => R::PostEncodeChecks(r[0] != 0, r[1], r[2]),
                _ => R::Unit,
            }
        }
    }
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` instance.
pub unsafe extern "C-unwind" fn av1_superres_in_recode_allowed(cpi: *const AV1_COMP) -> i32 {
    core::superres_in_recode_allowed_ref(&*cpi)
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` instance ready for frame-size setup.
pub unsafe extern "C-unwind" fn av1_setup_frame_size(cpi: *mut AV1_COMP) {
    core::setup_frame_size(&mut env::SuperresEnv::new(cpi));
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` instance after encoding a
// superres-scaled frame, with `unscaled_source` (and `unscaled_last_source` if
// `last_source` is non-null) valid.
pub unsafe extern "C-unwind" fn av1_superres_post_encode(cpi: *mut AV1_COMP) {
    core::superres_post_encode(&mut env::SuperresEnv::new(cpi));
}

#[cfg(test)]
mod tests {
    use ::core::sync::atomic::{AtomicU32, Ordering};

    use super::core::*;
    use super::*;

    #[test]
    fn hor_freq_energy_accumulates_and_computes_suffix_sums() {
        let mut coeff = [0_i32; 64];
        coeff[1] = 8;
        coeff[15] = 4;
        let mut freq_energy = [0_u64; 16];
        accumulate_hor_freq_energy(&coeff, 8, &mut freq_energy);
        assert_eq!(freq_energy[1], 16);
        assert_eq!(freq_energy[15], 4);

        let mut energy = [0.0_f64; 16];
        finalize_hor_freq_energy(&freq_energy, 2, &mut energy);
        assert_eq!(energy[15], 2.0);
        assert_eq!(energy[14], 2.0);
        assert_eq!(energy[1], 10.0);

        let mut empty_energy = [0.0_f64; 16];
        finalize_hor_freq_energy(&freq_energy, 0, &mut empty_energy);
        assert!(empty_energy[1..16].iter().all(|&e| e == 1e+20_f64));
    }

    #[test]
    fn hor_freq_plane_span_rejects_empty_and_overflow() {
        assert_eq!(hor_freq_plane_span(16, 8, 32), None);
        assert_eq!(hor_freq_plane_span(32, 4, 32), None);
        assert_eq!(hor_freq_plane_span(32, 8, -1), None);
        assert_eq!(hor_freq_plane_span(32, 8, 32), Some(3 * 32 + 16));
        let max_expected = usize::try_from(
            ((i64::from(i32::MAX) - 5) / 4 * 4 + 3) * i64::from(i32::MAX)
                + ((i64::from(i32::MAX) - 17) / 16 * 16 + 16),
        )
        .ok();
        assert_eq!(
            hor_freq_plane_span(i32::MAX, i32::MAX, i32::MAX),
            max_expected
        );
    }

    #[test]
    fn superres_denom_selection_and_validation() {
        let mut energy = [0.0_f64; 16];
        for k in 1..16 {
            energy[k] = (16 - k) as f64 * 10.0;
        }
        assert_eq!(
            select_superres_denom_from_q_energy(1000.0, &energy, 1.0, 1.0),
            16
        );
        assert_eq!(
            select_superres_denom_from_q_energy(0.0, &energy, 0.01, 0.2),
            8
        );
        assert!(dimension_is_ok(1280, 640, 8));
        assert!(!dimension_is_ok(1280, 640, 16));

        let mut rsz = size_params_type {
            resize_width: 640,
            resize_height: 360,
            superres_denom: 16,
        };
        let ok = validate_size_scales_core(
            RESIZE_FIXED as RESIZE_MODE,
            AOM_SUPERRES_RANDOM,
            1280,
            720,
            &mut rsz,
            |w, h, denom| {
                *w = (*w * SCALE_NUMERATOR) / denom;
                *h = (*h * SCALE_NUMERATOR) / denom;
            },
        );
        assert!(ok);
        assert!(dimensions_are_ok(1280, &rsz));

        let mut bad = size_params_type {
            resize_width: 640,
            resize_height: 360,
            superres_denom: 16,
        };
        assert!(!validate_size_scales_core(
            RESIZE_FIXED as RESIZE_MODE,
            AOM_SUPERRES_FIXED,
            1280,
            720,
            &mut bad,
            |_, _, _| {},
        ));
    }

    #[test]
    fn resize_scale_and_recode_helpers() {
        assert_eq!(
            calculate_next_resize_scale_core(
                false,
                false,
                RESIZE_FIXED as RESIZE_MODE,
                KEY_FRAME as FRAME_TYPE,
                12,
                10,
                || 9
            ),
            12
        );
        assert_eq!(
            calculate_next_resize_scale_core(
                false,
                true,
                RESIZE_FIXED as RESIZE_MODE,
                KEY_FRAME as FRAME_TYPE,
                12,
                10,
                || 9
            ),
            SCALE_NUMERATOR as u8
        );
        assert!(superres_in_recode_allowed_core(
            AOM_SUPERRES_AUTO,
            SUPERRES_AUTO_DUAL as SUPERRES_AUTO_SEARCH_TYPE,
            5
        ));
        assert!(!superres_in_recode_allowed_core(
            AOM_SUPERRES_AUTO,
            SUPERRES_AUTO_SOLO as SUPERRES_AUTO_SEARCH_TYPE,
            5
        ));
        assert_eq!(
            get_energy_by_q2_thresh_core(KF_UPDATE as FRAME_UPDATE_TYPE, 1),
            SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME_SOLO
        );
        assert_eq!(
            get_energy_by_q2_thresh_core(ARF_UPDATE as FRAME_UPDATE_TYPE, 5),
            SUPERRES_ENERGY_BY_Q2_THRESH_ARFFRAME
        );
    }

    #[test]
    fn random_scale_denom_matches_lcg_rand16() {
        for &initial_seed in &[56789_u32, 34567_u32, 0_u32, 1_u32, u32::MAX] {
            let atomic_seed = AtomicU32::new(initial_seed);
            let mut ref_seed = initial_seed;
            for _ in 0..32 {
                let got = next_random_scale_denom(&atomic_seed);
                let expected = (unsafe { crate::av1::encoder::random::lcg_rand16(&mut ref_seed) }
                    .wrapping_rem(9)
                    .wrapping_add(8)) as u8;
                assert_eq!(got, expected);
                assert_eq!(atomic_seed.load(Ordering::Relaxed), ref_seed);
            }
        }
    }

    #[test]
    #[should_panic]
    fn superres_env_rejects_null_cpi() {
        // SAFETY: intentionally passing null to verify the central non-null guard.
        unsafe {
            let _ = env::SuperresEnv::new(::core::ptr::null_mut());
        }
    }

    fn boxed_zeroed<T>() -> Box<T> {
        let layout = ::std::alloc::Layout::new::<T>();
        // SAFETY: `T` is a plain C struct valid when all-zero; `layout` is non-zero sized.
        unsafe {
            let ptr = ::std::alloc::alloc_zeroed(layout).cast::<T>();
            assert!(!ptr.is_null());
            Box::from_raw(ptr)
        }
    }

    #[test]
    #[should_panic]
    fn superres_env_rejects_nonpositive_scale_denom() {
        let mut cpi: Box<AV1_COMP> = boxed_zeroed();
        // SAFETY: `cpi` is a valid exclusively owned `AV1_COMP`.
        let mut env = unsafe { env::SuperresEnv::new(&raw mut *cpi) };
        let _ = env.op(env::SuperresOp::ScaleSize(64, 64, 0));
    }

    #[test]
    fn superres_env_lbd_and_hbd_luma_under_miri() {
        let mut cpi: Box<AV1_COMP> = boxed_zeroed();
        // SAFETY: `YV12_BUFFER_CONFIG` is a plain C struct valid zeroed.
        let mut yv12: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        let mut lbd_buf = vec![128_u8; 32 * 8];
        yv12.c2rust_unnamed_1.c2rust_unnamed.y_crop_width = 32;
        yv12.c2rust_unnamed_2.c2rust_unnamed.y_crop_height = 8;
        yv12.c2rust_unnamed_3.c2rust_unnamed.y_stride = 32;
        yv12.c2rust_unnamed_4.c2rust_unnamed.y_buffer = lbd_buf.as_mut_ptr();
        cpi.source = &raw mut yv12;
        cpi.td.mb.e_mbd.bd = 8;

        // SAFETY: `cpi` and `yv12` are valid and live for the duration of `env`.
        let env = unsafe { env::SuperresEnv::new(&raw mut *cpi) };
        let mut visited_lbd = false;
        env.with_source_luma(|luma, w, h, stride, bd, _txfm| {
            assert_eq!((w, h, stride, bd), (32, 8, 32, 8));
            assert!(matches!(luma, env::SourceLuma::Lbd(s) if s.len() == 3 * 32 + 16));
            visited_lbd = true;
        });
        assert!(visited_lbd);

        let mut hbd_buf = vec![512_u16; 32 * 8];
        let exposed = hbd_buf.as_mut_ptr().expose_provenance();
        yv12.flags = YV12_FLAG_HIGHBITDEPTH;
        yv12.c2rust_unnamed_4.c2rust_unnamed.y_buffer =
            ::core::ptr::without_provenance_mut(exposed >> 1);
        cpi.source = &raw mut yv12;
        cpi.td.mb.e_mbd.bd = 10;
        // SAFETY: `cpi` and `yv12` remain live and exclusively owned.
        let env = unsafe { env::SuperresEnv::new(&raw mut *cpi) };
        let mut visited_hbd = false;
        env.with_source_luma(|luma, w, h, stride, bd, _txfm| {
            assert_eq!((w, h, stride, bd), (32, 8, 32, 10));
            assert!(matches!(luma, env::SourceLuma::Hbd(s) if s.len() == 3 * 32 + 16));
            visited_hbd = true;
        });
        assert!(visited_hbd);
    }

    #[test]
    #[should_panic]
    fn superres_env_rejects_nonpositive_target_rate_dims() {
        let mut cpi: Box<AV1_COMP> = boxed_zeroed();
        // SAFETY: `cpi` is a valid exclusively owned `AV1_COMP`.
        let mut env = unsafe { env::SuperresEnv::new(&raw mut *cpi) };
        let _ = env.op(env::SuperresOp::SetTargetRate(0, 64));
    }

    #[test]
    #[should_panic]
    fn superres_env_rejects_negative_scale_denom() {
        let mut cpi: Box<AV1_COMP> = boxed_zeroed();
        // SAFETY: `cpi` is a valid exclusively owned `AV1_COMP`.
        let mut env = unsafe { env::SuperresEnv::new(&raw mut *cpi) };
        let _ = env.op(env::SuperresOp::ScaleSuperresSize(64, 64, -1));
    }

    #[test]
    #[should_panic]
    fn superres_env_rejects_negative_scale_dims() {
        let mut cpi: Box<AV1_COMP> = boxed_zeroed();
        // SAFETY: `cpi` is a valid exclusively owned `AV1_COMP`.
        let mut env = unsafe { env::SuperresEnv::new(&raw mut *cpi) };
        let _ = env.op(env::SuperresOp::ScaleSize(-1, 64, 8));
    }

    #[test]
    #[should_panic]
    fn superres_resolve_luma_plan_rejects_null_buffer_for_nonempty_span() {
        let _ = core::resolve_luma_plan(32, 8, 32, ::core::ptr::null_mut(), false);
    }

    #[test]
    #[should_panic(expected = "cpi.ppi must be non-null")]
    fn superres_env_stage_flags_rejects_null_ppi() {
        let mut cpi: Box<AV1_COMP> = boxed_zeroed();
        // SAFETY: `cpi` is a valid exclusively owned `AV1_COMP` with null `ppi`.
        let mut env = unsafe { env::SuperresEnv::new(&raw mut *cpi) };
        let _ = env.op(env::SuperresOp::StageFlags);
    }
}
