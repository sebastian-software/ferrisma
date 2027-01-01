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

// Ported from upstream/aom/av1/encoder/picklpf.c.

use crate::aom::aom_codec::aom_internal_error;
use crate::aom_dsp::aom_dsp_common::clamp;
use crate::aom_dsp::psnr::aom_get_sse_plane;
use crate::aom_scale::generic::yv12config::aom_realloc_frame_buffer;
use crate::aom_scale::generic::yv12extend::{
    aom_yv12_copy_u_c, aom_yv12_copy_v_c, aom_yv12_copy_y_c,
};
use crate::av1::common::av1_common_int::{av1_num_planes, frame_is_intra_only, get_ref_frame_buf};
use crate::av1::common::quant_common::av1_ac_quant_QTX;
use crate::av1::common::thread_common::av1_loop_filter_frame_mt;
use crate::av1::encoder::aq_cyclicrefresh::av1_cyclic_refresh_disable_lf_cdef;
use crate::av1::encoder::encoder::is_inter_tx_size_search_level_one;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

static MIN_FILTER_STEP_LOOKUP: [i32; 2] = [0, 2];

#[inline]
fn max_filter_level_for(twopass_consumption: bool, section_intra_rating: u32) -> i32 {
    if twopass_consumption && section_intra_rating > 8 {
        MAX_LOOP_FILTER * 3 / 4
    } else {
        MAX_LOOP_FILTER
    }
}

#[inline]
fn apply_trial_filter_level(lf: &mut loopfilter, plane: i32, dir: i32, filt_level: i32) {
    c_assert!(
        (0..=2).contains(&plane),
        c"plane >= 0 && plane <= 2",
        c"upstream/aom/av1/encoder/picklpf.c",
        70,
        c"try_filter_frame"
    );
    let mut filter_level = [filt_level, filt_level];
    if plane == 0 && dir == 0 {
        filter_level[1] = lf.filter_level[1];
    }
    if plane == 0 && dir == 1 {
        filter_level[0] = lf.filter_level[0];
    }
    match plane {
        0 => {
            lf.filter_level[0] = filter_level[0];
            lf.filter_level[1] = filter_level[1];
        }
        1 => {
            lf.filter_level_u = filter_level[0];
        }
        2 => {
            lf.filter_level_v = filter_level[0];
        }
        _ => {}
    }
}

#[inline]
fn initial_filter_level(last_frame_filter_level: &[i32; 4], plane: i32, dir: i32) -> Option<i32> {
    match plane {
        0 => match dir {
            2 => Some((last_frame_filter_level[0] + last_frame_filter_level[1] + 1) >> 1),
            0 | 1 => Some(last_frame_filter_level[dir as usize]),
            _ => {
                c_assert!(
                    (0..=2).contains(&dir),
                    c"dir >= 0 && dir <= 2",
                    c"upstream/aom/av1/encoder/picklpf.c",
                    125,
                    c"search_filter_level"
                );
                None
            }
        },
        1 => Some(last_frame_filter_level[2]),
        2 => Some(last_frame_filter_level[3]),
        _ => {
            c_assert!(
                (0..=2).contains(&plane),
                c"plane >= 0 && plane <= 2",
                c"upstream/aom/av1/encoder/picklpf.c",
                130,
                c"search_filter_level"
            );
            None
        }
    }
}

/// Safe binary/coordinate search for the best loop-filter level for a plane/direction.
pub(crate) fn search_filter_level_core(
    init_level: i32,
    max_filter_level: i32,
    use_coarse_search: i32,
    twopass_section_intra_rating: Option<u32>,
    tx_mode: TX_MODE,
    mut try_level: impl FnMut(i32) -> i64,
) -> (i32, i64) {
    let min_filter_level = 0;
    let mut filt_mid = clamp(init_level, min_filter_level, max_filter_level);
    let mut filter_step = if filt_mid < 16 { 4 } else { filt_mid / 4 };
    c_assert!(
        use_coarse_search <= 1,
        c"use_coarse_search <= 1",
        c"upstream/aom/av1/encoder/picklpf.c",
        138,
        c"search_filter_level"
    );
    let min_filter_step_thresh = MIN_FILTER_STEP_LOOKUP[use_coarse_search as usize];
    let mut ss_err = [-1_i64; 64];

    let mut best_err = try_level(filt_mid);
    let mut filt_best = filt_mid;
    let mut filt_direction = 0;
    ss_err[filt_mid as usize] = best_err;

    while filter_step > min_filter_step_thresh {
        let filt_high = (filt_mid + filter_step).min(max_filter_level);
        let filt_low = (filt_mid - filter_step).max(min_filter_level);

        let mut bias = (best_err >> (15 - filt_mid / 8)) * filter_step as i64;
        if let Some(rating) = twopass_section_intra_rating {
            if rating < 20 {
                bias = bias * rating as i64 / 20;
            }
        }
        if u32::from(tx_mode) != ONLY_4X4 {
            bias >>= 1;
        }

        if filt_direction <= 0 && filt_low != filt_mid {
            if ss_err[filt_low as usize] < 0 {
                ss_err[filt_low as usize] = try_level(filt_low);
            }
            if ss_err[filt_low as usize] < best_err + bias {
                if ss_err[filt_low as usize] < best_err {
                    best_err = ss_err[filt_low as usize];
                }
                filt_best = filt_low;
            }
        }

        if filt_direction >= 0 && filt_high != filt_mid {
            if ss_err[filt_high as usize] < 0 {
                ss_err[filt_high as usize] = try_level(filt_high);
            }
            if ss_err[filt_high as usize] < best_err - bias {
                best_err = ss_err[filt_high as usize];
                filt_best = filt_high;
            }
        }

        if filt_best == filt_mid {
            filter_step /= 2;
            filt_direction = 0;
        } else {
            filt_direction = if filt_best < filt_mid { -1 } else { 1 };
            filt_mid = filt_best;
        }
    }

    (filt_best, ss_err[filt_best as usize])
}

#[inline]
pub(crate) fn compute_sharpness_level(
    mode: MODE,
    tuning: aom_tune_metric,
    sharpness: i32,
    enable_adaptive_sharpness: bool,
    base_qindex: i32,
) -> i32 {
    let mut level =
        if u32::from(mode) == ALLINTRA || tuning == AOM_TUNE_IQ || tuning == AOM_TUNE_SSIMULACRA2 {
            sharpness
        } else {
            0
        };
    if enable_adaptive_sharpness {
        let max_lf_sharpness = if base_qindex <= 112 {
            7
        } else if base_qindex <= 160 {
            1
        } else {
            0
        };
        level = level.min(max_lf_sharpness);
    }
    level
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn guess_filter_level_from_q(
    q: i32,
    bit_depth: aom_bit_depth_t,
    frame_type: FRAME_TYPE,
    width: i32,
    height: i32,
    use_nonrd_pick_mode: bool,
    use_fast_fixed_part: bool,
    number_temporal_layers: i32,
    temporal_layer_id: i32,
    frame_source_sad: u64,
    max_filter_level: i32,
) -> Option<i32> {
    let strength_boost_q_threshold = 0;
    let mut inter_frame_multiplier =
        if q > strength_boost_q_threshold || (use_nonrd_pick_mode && width * height > 352 * 288) {
            12034
        } else {
            6017
        };
    if number_temporal_layers > 1
        && temporal_layer_id == 0
        && width * height <= 352 * 288
        && use_nonrd_pick_mode
    {
        if frame_source_sad > 100000 {
            inter_frame_multiplier <<= 1;
        } else if frame_source_sad > 50000 {
            inter_frame_multiplier = 3 * (inter_frame_multiplier >> 1);
        }
    } else if use_fast_fixed_part {
        inter_frame_multiplier <<= 1;
    }

    let mut filt_guess = match bit_depth {
        AOM_BITS_8 => {
            if u32::from(frame_type) == KEY_FRAME {
                (q * 17563 - 421574 + (1 << 18 >> 1)) >> 18
            } else {
                (q * inter_frame_multiplier + 650707 + (1 << 18 >> 1)) >> 18
            }
        }
        AOM_BITS_10 => (q * 20723 + 4060632 + (1 << 20 >> 1)) >> 20,
        AOM_BITS_12 => (q * 20723 + 16242526 + (1 << 22 >> 1)) >> 22,
        _ => {
            c_assert!(
                false,
                c"0 && \"bit_depth should be AOM_BITS_8, AOM_BITS_10 \" \"or AOM_BITS_12\"",
                c"upstream/aom/av1/encoder/picklpf.c",
                320,
                c"av1_pick_filter_level"
            );
            return None;
        }
    };
    if bit_depth != AOM_BITS_8 && u32::from(frame_type) == KEY_FRAME {
        filt_guess -= 4;
    }
    Some(clamp(filt_guess, 0, max_filter_level))
}

#[inline]
fn should_zero_lpf_selectively(
    content: aom_tune_content,
    width: i32,
    height: i32,
    newmv_or_intra_blocks: i32,
    frames_since_key: i32,
) -> bool {
    if content == AOM_CONTENT_SCREEN {
        return true;
    }
    let num4x4 = (width >> 2) * (height >> 2);
    let newmv_thresh = 7;
    let distance_since_key_thresh = 5;
    newmv_or_intra_blocks * 100 / num4x4 < newmv_thresh
        && frames_since_key > distance_since_key_thresh
}

#[inline]
fn should_reset_luma_lpf_by_pyramid_levels(
    levels: [i32; 4],
    pyramid_level: u32,
    min_ref_filter_level: [i32; 2],
) -> bool {
    if pyramid_level <= 1 {
        return false;
    }
    let filter_threshold = if pyramid_level >= 4 { 16 } else { 8 };
    levels[0] < filter_threshold
        && levels[1] < filter_threshold
        && levels[2] < filter_threshold
        && levels[3] < filter_threshold
        && min_ref_filter_level[0] == 0
        && min_ref_filter_level[1] == 0
}

#[inline]
fn should_reset_luma_lpf_by_error(
    num_planes: usize,
    zero_filter_sse: &[i64; 3],
    best_filter_sse: &[i64; 3],
) -> bool {
    let pct_improvement_thresh = 2.0_f64;
    let mut reset_filter_level_y = true;
    for plane in 0..num_planes {
        let pct_improvement_sse = (zero_filter_sse[plane] - best_filter_sse[plane]) as f64
            * 100.0_f64
            / zero_filter_sse[plane] as f64;
        reset_filter_level_y &= pct_improvement_sse < pct_improvement_thresh;
    }
    reset_filter_level_y
}

struct LpfInitSnap {
    num_planes: i32,
    oxcf_mode: MODE,
    tuning: aom_tune_metric,
    sharpness: i32,
    enable_adaptive_sharpness: bool,
    base_qindex: i32,
    content: aom_tune_content,
    aq_mode: AQ_MODE,
    skip_lf_screen: i32,
    loopfilter_control: LOOPFILTER_CONTROL,
    non_reference_frame: i32,
    twopass: bool,
    section_intra_rating: u32,
    bit_depth: aom_bit_depth_t,
    frame_type: FRAME_TYPE,
    width: i32,
    height: i32,
    use_nonrd_pick_mode: bool,
    use_fast_fixed_part: bool,
    number_temporal_layers: i32,
    temporal_layer_id: i32,
    frame_source_sad: u64,
    intra_only: bool,
    high_source_sad: i32,
    newmv_or_intra_blocks: i32,
    frames_since_key: i32,
    last_frame_filter_level: [i32; 4],
    skip_lpf_using_filt_error: i32,
    adaptive_luma_lpf_skip: i32,
    use_coarse_search: i32,
    tx_mode: TX_MODE,
    pyramid_level: u32,
    cur_lf_uv: [i32; 2],
}

enum LpfOp {
    Snap,
    DisableLfScreen,
    SetSharpness(i32),
    SetY([i32; 2]),
    SetAllLevels(i32),
    ReallocLastUf,
    GetSse(i32),
    CopyCurToLast(i32),
    TryFilter {
        filt_level: i32,
        partial: i32,
        plane: i32,
        dir: i32,
    },
    Finalize {
        levels: [i32; 4],
        backup: [i32; 4],
    },
    MinRefLevels,
}

enum LpfOut {
    None,
    Snap(LpfInitSnap),
    I32(i32),
    I64(i64),
    RefLevels([i32; 2]),
}

#[allow(clippy::too_many_arguments)]
fn build_lpf_snap(
    a: (&AV1EncoderConfig, &SPEED_FEATURES, &RATE_CONTROL, &SVC),
    b: (
        &RTC_REF,
        &TWO_PASS,
        &CommonQuantParams,
        &CurrentFrame,
        &FeatureFlags,
    ),
    dims: [i32; 4],
    bit_depth: aom_bit_depth_t,
    fl: [i32; 4],
    cur_lf_uv: [i32; 2],
    intra_only: bool,
) -> LpfInitSnap {
    let (oxcf, sf, rc, svc) = a;
    let (rtc_ref, tp, qp, cf, feat) = b;
    let [width, height, num_planes, newmv_or_intra_blocks] = dims;
    let twopass = oxcf.pass >= AOM_RC_SECOND_PASS;
    let last_frame_filter_level = if intra_only { [0; 4] } else { fl };
    LpfInitSnap {
        num_planes,
        oxcf_mode: oxcf.mode,
        tuning: oxcf.tune_cfg.tuning,
        sharpness: oxcf.algo_cfg.sharpness,
        enable_adaptive_sharpness: oxcf.algo_cfg.enable_adaptive_sharpness,
        base_qindex: qp.base_qindex,
        content: oxcf.tune_cfg.content,
        aq_mode: oxcf.q_cfg.aq_mode,
        skip_lf_screen: sf.rt_sf.skip_lf_screen,
        loopfilter_control: oxcf.algo_cfg.loopfilter_control,
        non_reference_frame: rtc_ref.non_reference_frame,
        twopass,
        section_intra_rating: tp.section_intra_rating,
        bit_depth,
        frame_type: cf.frame_type,
        width,
        height,
        use_nonrd_pick_mode: sf.rt_sf.use_nonrd_pick_mode != 0,
        use_fast_fixed_part: sf.rt_sf.use_fast_fixed_part != 0,
        number_temporal_layers: svc.number_temporal_layers,
        temporal_layer_id: svc.temporal_layer_id,
        frame_source_sad: rc.frame_source_sad,
        intra_only,
        high_source_sad: rc.high_source_sad,
        newmv_or_intra_blocks,
        frames_since_key: rc.frames_since_key,
        last_frame_filter_level,
        skip_lpf_using_filt_error: sf.lpf_sf.skip_loop_filter_using_filt_error,
        adaptive_luma_lpf_skip: sf.lpf_sf.adaptive_luma_loop_filter_skip,
        use_coarse_search: sf.lpf_sf.use_coarse_filter_level_search,
        tx_mode: feat.tx_mode,
        pyramid_level: cf.pyramid_level,
        cur_lf_uv,
    }
}

fn apply_all_levels(lf: &mut loopfilter, v: i32) {
    lf.filter_level = [v, v];
    lf.filter_level_u = v;
    lf.filter_level_v = v;
}

fn apply_final_lpf(lf: &mut loopfilter, levels: [i32; 4], backup: [i32; 4]) {
    lf.filter_level = [levels[0], levels[1]];
    lf.filter_level_u = levels[2];
    lf.filter_level_v = levels[3];
    lf.backup_filter_level = [backup[0], backup[1]];
    lf.backup_filter_level_u = backup[2];
    lf.backup_filter_level_v = backup[3];
}

fn update_min_ref_levels(m: &mut [i32; 2], fl: [i32; 2]) {
    if fl[0] != -1 {
        m[0] = m[0].min(fl[0]);
    }
    if fl[1] != -1 {
        m[1] = m[1].min(fl[1]);
    }
}

#[inline]
fn assert_yv12_plane_ready(
    src_non_null: bool,
    dst_non_null: bool,
    src_dims: (i32, i32),
    dst_dims: (i32, i32),
    src_hbd: i32,
    dst_hbd: i32,
) {
    assert!(
        src_non_null
            && dst_non_null
            && dst_dims.0 >= src_dims.0
            && dst_dims.1 >= src_dims.1
            && src_hbd == dst_hbd,
        "LpfEnv: unallocated or mismatched frame buffer plane"
    );
}

fn lpf_raw(e: &mut env::LpfEnv<'_>, op: env::RawOp<'_>) -> env::RawOut {
    use aom_get_sse_plane as sse;
    use aom_internal_error as ie;
    use aom_realloc_frame_buffer as rfb;
    use av1_cyclic_refresh_disable_lf_cdef as crd;
    use av1_loop_filter_frame_mt as lfmt;
    use core::ptr::null_mut as nm;
    use env::{RawOp as O, RawOut as R};
    use get_ref_frame_buf as grb;
    use is_inter_tx_size_search_level_one as itx;
    use select_yv12_copy_plane as cp;
    match &op {
        O::GetSse(p) => assert!((0..=2).contains(p), "plane OOB"),
        O::CopyCurToLast(p) => {
            assert!((0..=2).contains(p), "plane OOB");
            assert!(e.last_uf_ready, "LpfEnv: last_frame_uf not allocated");
        }
        O::TryFilter(_, _, plane, dir) => {
            assert!((0..=2).contains(plane), "plane OOB");
            assert!((0..=2).contains(dir), "dir OOB");
            assert!(e.last_uf_ready, "LpfEnv: last_frame_uf not allocated");
        }
        O::RefFilterLevel(r) => assert!((LAST_FRAME..=ALTREF_FRAME).contains(r), "ref frame OOB"),
        _ => {}
    }
    let (sd, c) = (e.sd, e.cpi);
    let mut out = R::None;
    let err_msg = c"Failed to allocate last frame buffer".as_ptr();
    // SAFETY: `sd` and `c` satisfy `LpfEnv::new` preconditions; plane/dir/ref
    // bounds and `last_uf_ready` are verified above; all `cpi`/`cm` accesses use
    // disjoint per-field raw pointers (never borrowing whole `AV1_COMP`/`AV1_PRIMARY`).
    unsafe {
        let (m, q) = (&raw mut (*c).common, (*c).ppi);
        let (lf, sp, uf) = (
            &raw mut (*m).lf,
            (*m).seq_params,
            &raw mut (*c).last_frame_uf,
        );
        let (hbd, cb) = (
            (*sp).use_highbitdepth as i32,
            &raw mut (**(&raw const (*m).cur_frame)).buf,
        );
        match op {
            O::Snap => {
                let fl = [
                    (*q).filter_level[0],
                    (*q).filter_level[1],
                    (*q).filter_level_u,
                    (*q).filter_level_v,
                ];
                let d = [
                    (*m).width,
                    (*m).height,
                    av1_num_planes(m),
                    (*c).td.rd_counts.newmv_or_intra_blocks,
                ];
                let a = (&(*c).oxcf, &(*c).sf, &(*c).rc, &(*c).svc);
                let b = (
                    &(*q).rtc_ref,
                    &(*q).twopass,
                    &(*m).quant_params,
                    &(*m).current_frame,
                    &(*m).features,
                );
                let uv = [(*lf).filter_level_u, (*lf).filter_level_v];
                out = R::Snap(build_lpf_snap(
                    a,
                    b,
                    d,
                    (*sp).bit_depth,
                    fl,
                    uv,
                    frame_is_intra_only(m) != 0,
                ));
            }
            O::DisableLfScreen => out = R::I32(crd(c)),
            O::SetSharpness(s) => (*lf).sharpness_level = s,
            O::SetY(y) => (*lf).filter_level = y,
            O::SetAllLevels(v) => apply_all_levels(&mut *lf, v),
            O::ReallocLastUf => {
                let (w, h, sx, sy) = (
                    (*m).width,
                    (*m).height,
                    (*sp).subsampling_x,
                    (*sp).subsampling_y,
                );
                let (bp, ba) = ((*c).oxcf.border_in_pixels, (*m).features.byte_alignment);
                if rfb(uf, w, h, sx, sy, hbd, bp, ba, nm(), None, nm(), false, 0) != 0 {
                    ie((*m).error, AOM_CODEC_MEM_ERROR, err_msg);
                }
            }
            O::GetSse(p) => out = R::I64(sse(sd, cb, p, hbd)),
            O::PlaneMeta(f) => f(&*cb, &*uf),
            O::CopyCurToLast(p) => cp(p)(cb, uf, 0),
            O::TryFilter(fl, pt, pl, dir) => {
                apply_trial_filter_level(&mut *lf, pl, dir, fl);
                let (mt, xd, o) = (
                    &raw mut (*c).mt_info,
                    &raw mut (*c).td.mb.e_mbd,
                    itx(&raw mut (*c).sf.tx_sf),
                );
                let (wk, nw, rs) = (
                    (*mt).workers,
                    (*mt).num_mod_workers[MOD_LPF as usize],
                    &raw mut (*mt).lf_row_sync,
                );
                lfmt(cb, m, xd, pl, pl + 1, pt, wk, nw, rs, o);
                out = R::I64(sse(sd, cb, pl, hbd));
                cp(pl)(uf, cb, 0);
            }
            O::Finalize(lv, bk) => {
                apply_final_lpf(&mut *lf, lv, bk);
                (**(&raw const (*m).cur_frame)).filter_level = [lv[0], lv[1]];
            }
            O::RefFilterLevel(r) => {
                let b = grb(m, r as MV_REFERENCE_FRAME);
                out = R::OptFl((!b.is_null()).then(|| (*b).filter_level));
            }
        }
    }
    out
}

mod env {
    use core::marker::PhantomData;

    use super::*;

    pub(super) struct LpfEnv<'a> {
        pub(super) sd: *const YV12_BUFFER_CONFIG,
        pub(super) cpi: *mut AV1_COMP,
        pub(super) last_uf_ready: bool,
        _marker: PhantomData<&'a mut AV1_COMP>,
    }

    pub(super) enum RawOp<'b> {
        Snap,
        DisableLfScreen,
        SetSharpness(i32),
        SetY([i32; 2]),
        SetAllLevels(i32),
        ReallocLastUf,
        GetSse(i32),
        PlaneMeta(&'b mut dyn FnMut(&YV12_BUFFER_CONFIG, &YV12_BUFFER_CONFIG)),
        CopyCurToLast(i32),
        TryFilter(i32, i32, i32, i32),
        Finalize([i32; 4], [i32; 4]),
        RefFilterLevel(i32),
    }

    pub(super) enum RawOut {
        None,
        Snap(LpfInitSnap),
        I32(i32),
        I64(i64),
        OptFl(Option<[i32; 2]>),
    }

    impl<'a> LpfEnv<'a> {
        // SAFETY: caller guarantees `sd` and `cpi` point to valid, initialized
        // source buffer and compressor state (`cpi->common.seq_params`,
        // `cpi->common.cur_frame`, `cpi->ppi`, `cpi->common.error`, and
        // `cpi->mt_info` must be valid for `'a`).
        #[inline]
        pub(super) unsafe fn new(sd: *const YV12_BUFFER_CONFIG, cpi: *mut AV1_COMP) -> Self {
            assert!(!sd.is_null() && !cpi.is_null(), "LpfEnv: null pointer");
            Self {
                sd,
                cpi,
                last_uf_ready: false,
                _marker: PhantomData,
            }
        }

        fn raw(&mut self, op: RawOp<'_>) -> RawOut {
            lpf_raw(self, op)
        }

        fn check_planes(&mut self, plane: i32, cur_to_uf: bool) {
            let (pi, uv) = (plane as usize, usize::from(plane > 0));
            let mut check = |cb: &YV12_BUFFER_CONFIG, uf: &YV12_BUFFER_CONFIG| {
                let (src, dst) = if cur_to_uf { (cb, uf) } else { (uf, cb) };
                // SAFETY-FREE: `src`/`dst` are safe `&YV12_BUFFER_CONFIG` references;
                // checking `.is_null()` on raw pointer fields is safe.
                let (sn, dn) = (
                    !src.c2rust_unnamed_4.buffers[pi].is_null(),
                    !dst.c2rust_unnamed_4.buffers[pi].is_null(),
                );
                let sd = (
                    src.c2rust_unnamed.widths[uv],
                    src.c2rust_unnamed_0.heights[uv],
                );
                let dd = (
                    dst.c2rust_unnamed.widths[uv],
                    dst.c2rust_unnamed_0.heights[uv],
                );
                assert_yv12_plane_ready(
                    sn,
                    dn,
                    sd,
                    dd,
                    src.flags & YV12_FLAG_HIGHBITDEPTH,
                    dst.flags & YV12_FLAG_HIGHBITDEPTH,
                );
            };
            let _ = self.raw(RawOp::PlaneMeta(&mut check));
        }

        pub(super) fn exec(&mut self, op: LpfOp) -> LpfOut {
            match op {
                LpfOp::Snap => match self.raw(RawOp::Snap) {
                    RawOut::Snap(s) => LpfOut::Snap(s),
                    _ => unreachable!(),
                },
                LpfOp::DisableLfScreen => match self.raw(RawOp::DisableLfScreen) {
                    RawOut::I32(v) => LpfOut::I32(v),
                    _ => unreachable!(),
                },
                LpfOp::SetSharpness(s) => {
                    let _ = self.raw(RawOp::SetSharpness(s));
                    LpfOut::None
                }
                LpfOp::SetY(y) => {
                    let _ = self.raw(RawOp::SetY(y));
                    LpfOut::None
                }
                LpfOp::SetAllLevels(v) => {
                    let _ = self.raw(RawOp::SetAllLevels(v));
                    LpfOut::None
                }
                LpfOp::ReallocLastUf => {
                    let _ = self.raw(RawOp::ReallocLastUf);
                    self.last_uf_ready = true;
                    LpfOut::None
                }
                LpfOp::GetSse(p) => match self.raw(RawOp::GetSse(p)) {
                    RawOut::I64(v) => LpfOut::I64(v),
                    _ => unreachable!(),
                },
                LpfOp::CopyCurToLast(p) => {
                    assert!((0..=2).contains(&p), "plane OOB");
                    assert!(self.last_uf_ready, "LpfEnv: last_frame_uf not allocated");
                    self.check_planes(p, true);
                    let _ = self.raw(RawOp::CopyCurToLast(p));
                    LpfOut::None
                }
                LpfOp::TryFilter {
                    filt_level,
                    partial,
                    plane,
                    dir,
                } => {
                    assert!((0..=2).contains(&plane), "plane OOB");
                    assert!((0..=2).contains(&dir), "dir OOB");
                    assert!(self.last_uf_ready, "LpfEnv: last_frame_uf not allocated");
                    self.check_planes(plane, false);
                    match self.raw(RawOp::TryFilter(filt_level, partial, plane, dir)) {
                        RawOut::I64(v) => LpfOut::I64(v),
                        _ => unreachable!(),
                    }
                }
                LpfOp::Finalize { levels, backup } => {
                    let _ = self.raw(RawOp::Finalize(levels, backup));
                    LpfOut::None
                }
                LpfOp::MinRefLevels => {
                    let mut m = [MAX_LOOP_FILTER; 2];
                    for r in LAST_FRAME..=ALTREF_FRAME {
                        if let RawOut::OptFl(Some(fl)) = self.raw(RawOp::RefFilterLevel(r)) {
                            update_min_ref_levels(&mut m, fl);
                        }
                    }
                    LpfOut::RefLevels(m)
                }
            }
        }
    }
}

type Yv12CopyPlaneFn =
    unsafe extern "C-unwind" fn(*const YV12_BUFFER_CONFIG, *mut YV12_BUFFER_CONFIG, i32);

#[inline]
fn select_yv12_copy_plane(plane: i32) -> Yv12CopyPlaneFn {
    match plane {
        0 => aom_yv12_copy_y_c,
        1 => aom_yv12_copy_u_c,
        2 => aom_yv12_copy_v_c,
        _ => {
            c_assert!(
                (0..=2).contains(&plane),
                c"plane >= 0 && plane <= 2",
                c"upstream/aom/av1/encoder/picklpf.c",
                49,
                c"yv12_copy_plane"
            );
            unreachable!("invalid plane {plane}")
        }
    }
}

fn search_filter_level_safe(
    env: &mut env::LpfEnv<'_>,
    snap: &LpfInitSnap,
    partial_frame: i32,
    plane: i32,
    dir: i32,
    best_filter_sse: &mut i64,
) -> i32 {
    let Some(init_level) = initial_filter_level(&snap.last_frame_filter_level, plane, dir) else {
        return 0;
    };
    let max_filter_level = max_filter_level_for(snap.twopass, snap.section_intra_rating);
    env.exec(LpfOp::CopyCurToLast(plane));
    let (filt_best, best_sse) = search_filter_level_core(
        init_level,
        max_filter_level,
        snap.use_coarse_search,
        snap.twopass.then_some(snap.section_intra_rating),
        snap.tx_mode,
        |filt_level| match env.exec(LpfOp::TryFilter {
            filt_level,
            partial: partial_frame,
            plane,
            dir,
        }) {
            LpfOut::I64(err) => err,
            _ => unreachable!(),
        },
    );
    *best_filter_sse = best_sse;
    filt_best
}

fn pick_filter_level_safe(env: &mut env::LpfEnv<'_>, method: LPF_PICK_METHOD) {
    let snap = match env.exec(LpfOp::Snap) {
        LpfOut::Snap(s) => s,
        _ => unreachable!(),
    };
    let sharpness = compute_sharpness_level(
        snap.oxcf_mode,
        snap.tuning,
        snap.sharpness,
        snap.enable_adaptive_sharpness,
        snap.base_qindex,
    );
    env.exec(LpfOp::SetSharpness(sharpness));

    let disable_rt_screen = if snap.content == AOM_CONTENT_SCREEN
        && u32::from(snap.aq_mode) == CYCLIC_REFRESH_AQ
        && snap.skip_lf_screen != 0
    {
        match env.exec(LpfOp::DisableLfScreen) {
            LpfOut::I32(v) => v,
            _ => unreachable!(),
        }
    } else {
        0
    };

    if disable_rt_screen != 0
        || snap.loopfilter_control == LOOPFILTER_NONE
        || (snap.loopfilter_control == LOOPFILTER_REFERENCE && snap.non_reference_frame != 0)
    {
        env.exec(LpfOp::SetY([0, 0]));
        return;
    }

    if u32::from(method) == LPF_PICK_MINIMAL_LPF {
        env.exec(LpfOp::SetY([0, 0]));
    } else if u32::from(method) >= LPF_PICK_FROM_Q {
        let max_filter_level = max_filter_level_for(snap.twopass, snap.section_intra_rating);
        let q = av1_ac_quant_QTX(snap.base_qindex, 0, snap.bit_depth) as i32;
        let Some(clamped_guess) = guess_filter_level_from_q(
            q,
            snap.bit_depth,
            snap.frame_type,
            snap.width,
            snap.height,
            snap.use_nonrd_pick_mode,
            snap.use_fast_fixed_part,
            snap.number_temporal_layers,
            snap.temporal_layer_id,
            snap.frame_source_sad,
            max_filter_level,
        ) else {
            return;
        };
        env.exec(LpfOp::SetAllLevels(clamped_guess));
        if snap.loopfilter_control == LOOPFILTER_SELECTIVELY
            && !snap.intra_only
            && snap.high_source_sad == 0
            && should_zero_lpf_selectively(
                snap.content,
                snap.width,
                snap.height,
                snap.newmv_or_intra_blocks,
                snap.frames_since_key,
            )
        {
            env.exec(LpfOp::SetY([0, 0]));
        }
    } else {
        env.exec(LpfOp::ReallocLastUf);
        let mut zero_filter_sse = [0_i64; 3];
        let mut best_filter_sse = [0_i64; 3];
        if snap.skip_lpf_using_filt_error >= 1 {
            for (plane, slot) in zero_filter_sse
                .iter_mut()
                .enumerate()
                .take(snap.num_planes as usize)
            {
                *slot = match env.exec(LpfOp::GetSse(plane as i32)) {
                    LpfOut::I64(v) => v,
                    _ => unreachable!(),
                };
            }
        }
        let partial = i32::from(u32::from(method) == LPF_PICK_FROM_SUBIMAGE);
        let mut levels = [0, 0, snap.cur_lf_uv[0], snap.cur_lf_uv[1]];
        levels[1] = search_filter_level_safe(env, &snap, partial, 0, 2, &mut best_filter_sse[0]);
        levels[0] = levels[1];
        env.exec(LpfOp::SetY([levels[0], levels[1]]));
        if u32::from(method) != LPF_PICK_FROM_FULL_IMAGE_NON_DUAL {
            levels[0] =
                search_filter_level_safe(env, &snap, partial, 0, 0, &mut best_filter_sse[0]);
            env.exec(LpfOp::SetY([levels[0], levels[1]]));
            levels[1] =
                search_filter_level_safe(env, &snap, partial, 0, 1, &mut best_filter_sse[0]);
            env.exec(LpfOp::SetY([levels[0], levels[1]]));
        }
        if snap.num_planes > 1 {
            levels[2] =
                search_filter_level_safe(env, &snap, partial, 1, 0, &mut best_filter_sse[1]);
            levels[3] =
                search_filter_level_safe(env, &snap, partial, 2, 0, &mut best_filter_sse[2]);
        }
        let backup = levels;
        if snap.adaptive_luma_lpf_skip >= 1 {
            let min_ref = match env.exec(LpfOp::MinRefLevels) {
                LpfOut::RefLevels(m) => m,
                _ => unreachable!(),
            };
            if should_reset_luma_lpf_by_pyramid_levels(levels, snap.pyramid_level, min_ref) {
                levels[0] = 0;
                levels[1] = 0;
            }
        }
        if levels[0] != 0
            && levels[1] != 0
            && snap.skip_lpf_using_filt_error >= 1
            && should_reset_luma_lpf_by_error(
                snap.num_planes as usize,
                &zero_filter_sse,
                &best_filter_sse,
            )
        {
            levels[0] = 0;
            levels[1] = 0;
        }
        env.exec(LpfOp::Finalize { levels, backup });
    }
}

// SAFETY: `sd` and `cpi` must point to valid, initialized source buffer and
// compressor state (`cpi->common.seq_params`, `cpi->common.cur_frame`,
// `cpi->ppi`, and `cpi->common.error` must be non-null and valid).
pub unsafe extern "C-unwind" fn av1_pick_filter_level(
    sd: *const YV12_BUFFER_CONFIG,
    cpi: *mut AV1_COMP,
    method: LPF_PICK_METHOD,
) {
    let mut env = env::LpfEnv::new(sd, cpi);
    pick_filter_level_safe(&mut env, method);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_sharpness_level_respects_mode_and_adaptive_caps() {
        assert_eq!(
            compute_sharpness_level(ALLINTRA as MODE, AOM_TUNE_PSNR, 5, false, 200),
            5
        );
        assert_eq!(
            compute_sharpness_level(GOOD as MODE, AOM_TUNE_PSNR, 5, false, 50),
            0
        );
        assert_eq!(
            compute_sharpness_level(GOOD as MODE, AOM_TUNE_SSIMULACRA2, 6, true, 112),
            6
        );
        assert_eq!(
            compute_sharpness_level(ALLINTRA as MODE, AOM_TUNE_PSNR, 6, true, 140),
            1
        );
        assert_eq!(
            compute_sharpness_level(ALLINTRA as MODE, AOM_TUNE_PSNR, 6, true, 180),
            0
        );
    }

    #[test]
    fn guess_filter_level_from_q_matches_bit_depths() {
        let l8_kf = guess_filter_level_from_q(
            128,
            AOM_BITS_8,
            KEY_FRAME as FRAME_TYPE,
            640,
            480,
            false,
            false,
            1,
            0,
            0,
            MAX_LOOP_FILTER,
        )
        .unwrap();
        assert_eq!(
            l8_kf,
            ((128 * 17563 - 421574 + (1 << 17)) >> 18).clamp(0, 63)
        );

        let l10_kf = guess_filter_level_from_q(
            400,
            AOM_BITS_10,
            KEY_FRAME as FRAME_TYPE,
            640,
            480,
            false,
            false,
            1,
            0,
            0,
            MAX_LOOP_FILTER,
        )
        .unwrap();
        assert_eq!(
            l10_kf,
            (((400 * 20723 + 4060632 + (1 << 19)) >> 20) - 4).clamp(0, 63)
        );

        let l12_inter = guess_filter_level_from_q(
            1600,
            AOM_BITS_12,
            INTER_FRAME as FRAME_TYPE,
            640,
            480,
            false,
            false,
            1,
            0,
            0,
            MAX_LOOP_FILTER,
        )
        .unwrap();
        assert_eq!(
            l12_inter,
            ((1600 * 20723 + 16242526 + (1 << 21)) >> 22).clamp(0, 63)
        );
    }

    #[test]
    fn search_filter_level_core_finds_minimum_without_redundant_evals() {
        let target = 23_i32;
        let mut eval_counts = [0_u32; 64];
        let (best_lvl, best_sse) = search_filter_level_core(
            10,
            MAX_LOOP_FILTER,
            0,
            None,
            TX_MODE_SELECT as TX_MODE,
            |lvl| {
                eval_counts[lvl as usize] += 1;
                let d = i64::from(lvl - target);
                1000 + d * d * 100
            },
        );
        assert_eq!(best_lvl, target);
        assert_eq!(best_sse, 1000);
        // Cached `ss_err` ensures no filter level is evaluated more than once.
        assert!(eval_counts.iter().all(|&c| c <= 1));

        // Coarse search stops at step > 2 (step == 4).
        let (coarse_lvl, _) = search_filter_level_core(
            0,
            MAX_LOOP_FILTER,
            1,
            Some(10),
            ONLY_4X4 as TX_MODE,
            |lvl| {
                let d = i64::from(lvl - 12);
                500 + d * d * 50
            },
        );
        assert_eq!(coarse_lvl, 12);
    }

    #[test]
    fn error_and_pyramid_skip_helpers_match_thresholds() {
        assert!(should_reset_luma_lpf_by_error(
            3,
            &[1000, 1000, 1000],
            &[990, 995, 985]
        ));
        assert!(!should_reset_luma_lpf_by_error(
            3,
            &[1000, 1000, 1000],
            &[970, 995, 985]
        ));

        assert!(should_reset_luma_lpf_by_pyramid_levels(
            [6, 7, 4, 5],
            2,
            [0, 0]
        ));
        assert!(!should_reset_luma_lpf_by_pyramid_levels(
            [6, 7, 4, 5],
            1,
            [0, 0]
        ));
        assert!(!should_reset_luma_lpf_by_pyramid_levels(
            [6, 7, 4, 5],
            2,
            [1, 0]
        ));
    }

    #[test]
    #[should_panic(expected = "LpfEnv: null pointer")]
    fn lpf_env_rejects_null_sd() {
        let mut cpi = Box::<AV1_COMP>::new_uninit();
        let _ = unsafe { env::LpfEnv::new(core::ptr::null(), cpi.as_mut_ptr()) };
    }

    #[test]
    #[should_panic(expected = "LpfEnv: null pointer")]
    fn lpf_env_rejects_null_cpi() {
        let sd = core::mem::MaybeUninit::<YV12_BUFFER_CONFIG>::zeroed();
        let _ = unsafe { env::LpfEnv::new(sd.as_ptr(), core::ptr::null_mut()) };
    }

    #[test]
    #[should_panic(expected = "plane OOB")]
    fn lpf_env_rejects_oob_plane() {
        let sd = core::mem::MaybeUninit::<YV12_BUFFER_CONFIG>::zeroed();
        let mut cpi = Box::<AV1_COMP>::new_uninit();
        let mut e = unsafe { env::LpfEnv::new(sd.as_ptr(), cpi.as_mut_ptr()) };
        let _ = e.exec(LpfOp::GetSse(3));
    }

    #[test]
    #[should_panic(expected = "dir OOB")]
    fn lpf_env_rejects_oob_dir() {
        let sd = core::mem::MaybeUninit::<YV12_BUFFER_CONFIG>::zeroed();
        let mut cpi = Box::<AV1_COMP>::new_uninit();
        let mut e = unsafe { env::LpfEnv::new(sd.as_ptr(), cpi.as_mut_ptr()) };
        let _ = e.exec(LpfOp::TryFilter {
            filt_level: 0,
            partial: 0,
            plane: 0,
            dir: 3,
        });
    }

    #[test]
    #[should_panic(expected = "LpfEnv: last_frame_uf not allocated")]
    fn lpf_env_rejects_copy_before_realloc_last_uf() {
        let sd = core::mem::MaybeUninit::<YV12_BUFFER_CONFIG>::zeroed();
        let mut cpi = Box::<AV1_COMP>::new_uninit();
        let mut e = unsafe { env::LpfEnv::new(sd.as_ptr(), cpi.as_mut_ptr()) };
        let _ = e.exec(LpfOp::CopyCurToLast(0));
    }

    #[test]
    #[should_panic(expected = "LpfEnv: last_frame_uf not allocated")]
    fn lpf_env_rejects_try_filter_before_realloc_last_uf() {
        let sd = core::mem::MaybeUninit::<YV12_BUFFER_CONFIG>::zeroed();
        let mut cpi = Box::<AV1_COMP>::new_uninit();
        let mut e = unsafe { env::LpfEnv::new(sd.as_ptr(), cpi.as_mut_ptr()) };
        let _ = e.exec(LpfOp::TryFilter {
            filt_level: 0,
            partial: 0,
            plane: 0,
            dir: 0,
        });
    }
}
