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

use core::sync::atomic::{AtomicU32, Ordering};

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::frame_is_intra_only;
use crate::av1::common::av1_rtcd::av1_fwd_txfm2d_16x4;
use crate::av1::common::tile_common::av1_is_min_tile_width_satisfied;
use crate::av1::encoder::encoder::{
    av1_set_frame_size, has_no_stats_stage, is_lossless_requested, is_stat_generation_stage,
};
use crate::av1::encoder::ratectrl::av1_convert_qindex_to_q;
use crate::av1::encoder::types::*;
use crate::platform::c_assert;
use crate::types::*;

pub const SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME_SOLO: f64 = 0.012_f64;
pub const SUPERRES_ENERGY_BY_Q2_THRESH_KEYFRAME: f64 = 0.008_f64;
pub const SUPERRES_ENERGY_BY_Q2_THRESH_ARFFRAME: f64 = 0.008_f64;
pub const SUPERRES_ENERGY_BY_AC_THRESH: f64 = 0.2_f64;

static RESIZE_RANDOM_SEED: AtomicU32 = AtomicU32::new(56789);
static SUPERRES_RANDOM_SEED: AtomicU32 = AtomicU32::new(34567);

/// Advances an LCG matching `lcg_rand16` and maps it to `[8, 16]`.
#[inline]
fn next_random_scale_denom(seed: &AtomicU32) -> u8 {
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

/// Copies a 4x16 low-bitdepth block into a contiguous `i16` buffer for `H_DCT`.
#[inline]
fn copy_4x16_u8_to_i16(rows: [&[u8]; 4], dst: &mut [i16; 64]) {
    for (ii, row) in rows.iter().enumerate() {
        let out = &mut dst[ii * 16..(ii + 1) * 16];
        for (d, &s) in out.iter_mut().zip(&row[..16]) {
            *d = i16::from(s);
        }
    }
}

/// Accumulates horizontal AC frequency energy from one 16x4 `H_DCT` block.
#[inline]
pub(crate) fn accumulate_hor_freq_energy(coeff: &[i32; 64], bd: i32, freq_energy: &mut [u64; 16]) {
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

/// Normalizes per-band horizontal energies and computes reverse cumulative sums.
#[inline]
pub(crate) fn finalize_hor_freq_energy(freq_energy: &[u64; 16], n: i32, energy: &mut [f64; 16]) {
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

#[inline]
pub(crate) fn calculate_next_resize_scale_core(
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
pub(crate) fn superres_in_recode_allowed_core(
    superres_mode: aom_superres_mode,
    search_type: SUPERRES_AUTO_SEARCH_TYPE,
    frames_to_key: i32,
) -> bool {
    superres_mode == AOM_SUPERRES_AUTO
        && u32::from(search_type) != SUPERRES_AUTO_SOLO
        && frames_to_key > 1
}

#[inline]
pub(crate) fn get_energy_by_q2_thresh_core(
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
pub(crate) fn select_superres_denom_from_q_energy(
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
pub(crate) fn dimension_is_ok(orig_dim: i32, resized_dim: i32, denom: i32) -> bool {
    resized_dim * SCALE_NUMERATOR >= orig_dim * denom / 2
}

#[inline]
pub(crate) fn dimensions_are_ok(owidth: i32, rsz: &size_params_type) -> bool {
    dimension_is_ok(owidth, rsz.resize_width, i32::from(rsz.superres_denom))
}

/// Validates and adjusts random resize/superres scale combinations so total
/// horizontal downscaling stays within AV1's 2:1 limit.
pub(crate) fn validate_size_scales_core(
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

#[derive(Clone, Copy)]
struct SizeSnap {
    frm_w: i32,
    frm_h: i32,
    cm_w: i32,
    cm_h: i32,
    has_no_stats: bool,
    use_svc: bool,
    is_stat_gen: bool,
    pending_w: i32,
    pending_h: i32,
    reduced_still_hdr: bool,
    resize_mode: RESIZE_MODE,
    frame_type: FRAME_TYPE,
    resize_kf_denom: u8,
    resize_denom: u8,
    superres_cfg_mode: aom_superres_mode,
    cpi_superres_mode: aom_superres_mode,
    enable_superres: u8,
    rc_mode: aom_rc_mode,
    allow_sct: bool,
    superres_kf_denom: u8,
    superres_denom: u8,
    superres_kf_qthresh: i32,
    superres_qthresh: i32,
    sr_search_type: SUPERRES_AUTO_SEARCH_TYPE,
    update_type: FRAME_UPDATE_TYPE,
    frames_to_key: i32,
    is_intra_only: bool,
    bd: i32,
    src_w: i32,
    src_h: i32,
    src_is_hbd: bool,
}

mod env {
    use super::*;
    use crate::av1::common::resize::{
        av1_calculate_scaled_size as calc_sz, av1_calculate_scaled_superres_size as calc_sr_sz,
        av1_superres_upscale as sr_upscale,
    };
    use crate::av1::encoder::encoder::av1_resize_scaled as is_scaled;
    use crate::av1::encoder::encoder_alloc::realloc_and_scale_source as rescale_src;
    use crate::av1::encoder::ratectrl::{
        av1_rc_pick_q_and_bounds as pick_q, av1_set_target_rate as set_rate,
    };
    use crate::av1::encoder::superres_scale::{
        av1_is_min_tile_width_satisfied as min_tile_ok, av1_set_frame_size as set_fsize,
    };
    use core::ptr::null_mut as nul;
    use core::slice::from_raw_parts as rslice;

    pub(super) struct SuperresEnv {
        cpi: *mut AV1_COMP,
    }

    pub(super) struct PostEncodeSnap {
        pub(super) enable_superres: bool,
        pub(super) lossless_req: bool,
        pub(super) all_lossless: bool,
        pub(super) resize_scaled: bool,
        pub(super) unscaled_w: i32,
        pub(super) unscaled_h: i32,
        pub(super) upscaled_w: i32,
        pub(super) upscaled_h: i32,
    }

    type PostRaw = (bool, bool, bool, bool, i32, i32, i32, i32);

    fn exec_op(cpi: *mut AV1_COMP, op: EnvOp<'_>) -> EnvRes {
        if cpi.is_null() {
            return match op {
                EnvOp::ReadPostEncode => EnvRes::Post((false, false, false, false, 0, 0, 0, 0)),
                _ => EnvRes::I32(0),
            };
        }
        // SAFETY: `cpi` is non-null and satisfies `SuperresEnv::new`; uses only
        // disjoint leaf-field raw projections (never `&*cpi`/`&*cm`/`&(*ppi).gf_group`).
        unsafe {
            let cm = &raw mut (*cpi).common;
            match op {
                EnvOp::ResetInitialDenom => {
                    (*cm).superres_scale_denominator = SCALE_NUMERATOR as u8;
                    EnvRes::I32(0)
                }
                EnvOp::ClearPendingResize => {
                    (*cpi).resize_pending_params = ResizePendingParams {
                        width: 0,
                        height: 0,
                    };
                    EnvRes::I32(0)
                }
                EnvOp::SetTargetRateAndPickQ(w, h, m) => {
                    if m == AOM_VBR || m == AOM_CQ {
                        set_rate(cpi, w, h);
                    }
                    let (mut b, mut t) = (0, 0);
                    EnvRes::I32(pick_q(
                        cpi,
                        w,
                        h,
                        i32::from((*cpi).gf_frame_index),
                        &raw mut b,
                        &raw mut t,
                    ))
                }
                EnvOp::ApplyFrameSize {
                    upscaled_w: uw,
                    upscaled_h: uh,
                    denom: d,
                } => {
                    (
                        (*cm).superres_upscaled_width,
                        (*cm).superres_upscaled_height,
                        (*cm).superres_scale_denominator,
                    ) = (uw, uh, d);
                    let (mut ew, mut eh) = (uw, uh);
                    calc_sr_sz(&raw mut ew, &raw mut eh, i32::from(d));
                    set_fsize(cpi, ew, eh);
                    EnvRes::I32(min_tile_ok(cm))
                }
                EnvOp::CalcScaledSize(w, h, d) => {
                    calc_sz(w, h, d);
                    EnvRes::I32(0)
                }
                EnvOp::ReadPostEncode => {
                    let (u, s) = ((*cpi).unscaled_source, &(*cpi).oxcf);
                    let (a, b) = (
                        s.superres_cfg.enable_superres,
                        is_lossless_requested(&raw const s.rc_cfg) != 0,
                    );
                    let (c, d) = ((*cm).features.all_lossless, is_scaled(cm) != 0);
                    let (e, f) = if u.is_null() {
                        (0, 0)
                    } else {
                        (
                            (*u).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                            (*u).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                        )
                    };
                    EnvRes::Post((
                        a,
                        b,
                        c,
                        d,
                        e,
                        f,
                        (*cm).superres_upscaled_width,
                        (*cm).superres_upscaled_height,
                    ))
                }
                EnvOp::FinishPostEncode(nr) => {
                    sr_upscale(cm, nul(), (*cpi).alloc_pyramid);
                    if !nr {
                        (*cpi).source = (*cpi).unscaled_source;
                        if !(*cpi).last_source.is_null() {
                            (*cpi).last_source = (*cpi).unscaled_last_source;
                        }
                    } else {
                        (*cpi).source = rescale_src(
                            cpi,
                            (*cm).superres_upscaled_width,
                            (*cm).superres_upscaled_height,
                        );
                    }
                    EnvRes::I32(0)
                }
                EnvOp::FwdTxfm16x4(r, c, bd, hbd, s16, co) => {
                    let sr = (&raw const (*cpi).source).read();
                    if sr.is_null() {
                        return EnvRes::I32(0);
                    }
                    let (yb, st) = (
                        (&raw const (*sr).c2rust_unnamed_4.c2rust_unnamed.y_buffer).read()
                            as *const u8,
                        (&raw const (*sr).c2rust_unnamed_3.c2rust_unnamed.y_stride).read(),
                    );
                    if yb.is_null() {
                        return EnvRes::I32(0);
                    }
                    let (off, f) = (
                        r as isize * st as isize + c as isize,
                        av1_fwd_txfm2d_16x4.unwrap(),
                    );
                    if hbd {
                        f(
                            (CONVERT_TO_SHORTPTR(yb as *mut u8) as *const i16).offset(off),
                            co.as_mut_ptr(),
                            st,
                            H_DCT as TX_TYPE,
                            bd,
                        );
                    } else {
                        copy_4x16_u8_to_i16(
                            core::array::from_fn(|k| {
                                rslice(yb.offset(off + k as isize * st as isize), 16)
                            }),
                            s16,
                        );
                        f(s16.as_ptr(), co.as_mut_ptr(), 16, H_DCT as TX_TYPE, bd);
                    }
                    EnvRes::I32(1)
                }
            }
        }
    }

    fn read_snap(c: *mut AV1_COMP) -> SizeSnap {
        if c.is_null() {
            return SizeSnap {
                frm_w: 0,
                frm_h: 0,
                cm_w: 0,
                cm_h: 0,
                has_no_stats: false,
                use_svc: false,
                is_stat_gen: false,
                pending_w: 0,
                pending_h: 0,
                reduced_still_hdr: false,
                resize_mode: RESIZE_NONE as RESIZE_MODE,
                frame_type: KEY_FRAME as FRAME_TYPE,
                resize_kf_denom: SCALE_NUMERATOR as u8,
                resize_denom: SCALE_NUMERATOR as u8,
                superres_cfg_mode: AOM_SUPERRES_NONE,
                cpi_superres_mode: AOM_SUPERRES_NONE,
                enable_superres: 0,
                rc_mode: AOM_VBR,
                allow_sct: false,
                superres_kf_denom: SCALE_NUMERATOR as u8,
                superres_denom: SCALE_NUMERATOR as u8,
                superres_kf_qthresh: 0,
                superres_qthresh: 0,
                sr_search_type: SUPERRES_AUTO_ALL as SUPERRES_AUTO_SEARCH_TYPE,
                update_type: KF_UPDATE as FRAME_UPDATE_TYPE,
                frames_to_key: 0,
                is_intra_only: false,
                bd: 8,
                src_w: 0,
                src_h: 0,
                src_is_hbd: false,
            };
        }
        // SAFETY: `c` is non-null and satisfies `SuperresEnv::new` (single-threaded
        // frame setup; `ppi` and `seq_params` are read only via disjoint leaf-field
        // raw projections, never `&*seq_params`).
        let (ox, sf, rc, sq_fields, c0, c1, s) = unsafe {
            let (cm, pp, sr) = (
                &raw const (*c).common,
                (&raw const (*c).ppi).read(),
                (&raw const (*c).source).read(),
            );
            let s = if sr.is_null() {
                (0, 0, false)
            } else {
                (
                    (*sr).c2rust_unnamed_1.c2rust_unnamed.y_crop_width,
                    (*sr).c2rust_unnamed_2.c2rust_unnamed.y_crop_height,
                    ((*sr).flags & YV12_FLAG_HIGHBITDEPTH) != 0,
                )
            };
            let (ut, svc) = if pp.is_null() {
                (KF_UPDATE as FRAME_UPDATE_TYPE, false)
            } else {
                (
                    (&raw const (*pp).gf_group.update_type)
                        .cast::<FRAME_UPDATE_TYPE>()
                        .add(usize::from((*c).gf_frame_index))
                        .read(),
                    (&raw const (*pp).use_svc).read() != 0,
                )
            };
            let sq = (&raw const (*cm).seq_params).read();
            let sq_fields = if sq.is_null() {
                (0, 0)
            } else {
                (
                    (&raw const (*sq).reduced_still_picture_hdr).read(),
                    (&raw const (*sq).enable_superres).read(),
                )
            };
            let c0 = (
                (*cm).width,
                (*cm).height,
                (*cm).current_frame.frame_type,
                (*cm).features.allow_screen_content_tools,
                frame_is_intra_only(cm) != 0,
            );
            let c1 = (
                has_no_stats_stage(c) != 0,
                svc,
                is_stat_generation_stage(c) != 0,
                (*c).resize_pending_params,
                (*c).superres_mode,
                ut,
                (*c).td.mb.e_mbd.bd,
            );
            (&(*c).oxcf, &(*c).sf, &(*c).rc, sq_fields, c0, c1, s)
        };
        SizeSnap {
            frm_w: ox.frm_dim_cfg.width,
            frm_h: ox.frm_dim_cfg.height,
            cm_w: c0.0,
            cm_h: c0.1,
            has_no_stats: c1.0,
            use_svc: c1.1,
            is_stat_gen: c1.2,
            pending_w: c1.3.width,
            pending_h: c1.3.height,
            reduced_still_hdr: sq_fields.0 != 0,
            resize_mode: ox.resize_cfg.resize_mode,
            frame_type: c0.2,
            resize_kf_denom: ox.resize_cfg.resize_kf_scale_denominator,
            resize_denom: ox.resize_cfg.resize_scale_denominator,
            superres_cfg_mode: ox.superres_cfg.superres_mode,
            cpi_superres_mode: c1.4,
            enable_superres: sq_fields.1,
            rc_mode: ox.rc_cfg.mode,
            allow_sct: c0.3,
            superres_kf_denom: ox.superres_cfg.superres_kf_scale_denominator,
            superres_denom: ox.superres_cfg.superres_scale_denominator,
            superres_kf_qthresh: ox.superres_cfg.superres_kf_qthresh,
            superres_qthresh: ox.superres_cfg.superres_qthresh,
            sr_search_type: sf.hl_sf.superres_auto_search_type,
            update_type: c1.5,
            frames_to_key: rc.frames_to_key,
            is_intra_only: c0.4,
            bd: c1.6,
            src_w: s.0,
            src_h: s.1,
            src_is_hbd: s.2,
        }
    }

    impl SuperresEnv {
        // SAFETY: caller guarantees `cpi` points to a valid `AV1_COMP` with
        // initialized `common.seq_params`, `ppi`, `gf_frame_index` in bounds of
        // `gf_group.update_type`, and (when `source` is non-null) readable luma
        // samples of `y_crop_width x y_crop_height` at `y_stride`. Only leaf
        // fields are projected from `ppi` so FPMT threads never alias.
        #[inline]
        pub(super) unsafe fn new(cpi: *mut AV1_COMP) -> Self {
            Self { cpi }
        }

        fn exec_raw(&self, op: EnvOp<'_>) -> EnvRes {
            exec_op(self.cpi, op)
        }

        pub(super) fn snap(&self) -> SizeSnap {
            read_snap(self.cpi)
        }

        /// Bounds-checked 4x16 horizontal DCT on validated source luma plane.
        #[inline]
        pub(super) fn fwd_txfm_16x4_block(
            &self,
            row: i32,
            col: i32,
            src16_buf: &mut crate::platform::Aligned16<[i16; 64]>,
            coeff: &mut crate::platform::Aligned16<[i32; 64]>,
        ) -> bool {
            let snap = self.snap();
            if row < 0
                || col < 0
                || row.checked_add(4).is_none_or(|r| r > snap.src_h)
                || col.checked_add(16).is_none_or(|c| c > snap.src_w)
            {
                return false;
            }
            matches!(
                self.exec_raw(EnvOp::FwdTxfm16x4(
                    row,
                    col,
                    snap.bd,
                    snap.src_is_hbd,
                    &mut src16_buf.0,
                    &mut coeff.0,
                )),
                EnvRes::I32(1)
            )
        }

        fn exec(&mut self, op: EnvOp<'_>) -> EnvRes {
            self.exec_raw(op)
        }

        #[inline]
        fn exec_i32(&mut self, op: EnvOp<'_>) -> i32 {
            match self.exec(op) {
                EnvRes::I32(v) => v,
                _ => unreachable!(),
            }
        }

        #[inline]
        pub(super) fn reset_initial_denom(&mut self) {
            let _ = self.exec_i32(EnvOp::ResetInitialDenom);
        }

        #[inline]
        pub(super) fn clear_pending_resize(&mut self) {
            let _ = self.exec_i32(EnvOp::ClearPendingResize);
        }

        #[inline]
        pub(super) fn set_target_rate_and_pick_q(
            &mut self,
            w: i32,
            h: i32,
            mode: aom_rc_mode,
        ) -> i32 {
            self.exec_i32(EnvOp::SetTargetRateAndPickQ(w, h, mode))
        }

        #[inline]
        pub(super) fn apply_frame_size(
            &mut self,
            upscaled_w: i32,
            upscaled_h: i32,
            denom: u8,
        ) -> i32 {
            self.exec_i32(EnvOp::ApplyFrameSize {
                upscaled_w,
                upscaled_h,
                denom,
            })
        }

        #[inline]
        pub(super) fn finish_post_encode(&mut self, needs_realloc: bool) {
            let _ = self.exec_i32(EnvOp::FinishPostEncode(needs_realloc));
        }

        #[inline]
        pub(super) fn calc_scaled_size(&mut self, w: &mut i32, h: &mut i32, denom: i32) {
            let _ = self.exec(EnvOp::CalcScaledSize(w, h, denom));
        }

        #[inline]
        pub(super) fn read_post_encode(&mut self) -> PostEncodeSnap {
            match self.exec(EnvOp::ReadPostEncode) {
                EnvRes::Post(p) => PostEncodeSnap {
                    enable_superres: p.0,
                    lossless_req: p.1,
                    all_lossless: p.2,
                    resize_scaled: p.3,
                    unscaled_w: p.4,
                    unscaled_h: p.5,
                    upscaled_w: p.6,
                    upscaled_h: p.7,
                },
                _ => unreachable!(),
            }
        }
    }

    enum EnvOp<'a> {
        ResetInitialDenom,
        ClearPendingResize,
        SetTargetRateAndPickQ(i32, i32, aom_rc_mode),
        ApplyFrameSize {
            upscaled_w: i32,
            upscaled_h: i32,
            denom: u8,
        },
        CalcScaledSize(&'a mut i32, &'a mut i32, i32),
        ReadPostEncode,
        FinishPostEncode(bool),
        FwdTxfm16x4(i32, i32, i32, bool, &'a mut [i16; 64], &'a mut [i32; 64]),
    }

    enum EnvRes {
        I32(i32),
        Post(PostRaw),
    }
}

fn analyze_hor_freq(env: &env::SuperresEnv, energy: &mut [f64; 16]) {
    let snap = env.snap();
    let mut freq_energy = [0_u64; 16];
    let mut coeff = crate::platform::Aligned16([0_i32; 64]);
    let mut src16 = crate::platform::Aligned16([0_i16; 64]);
    let mut n = 0_i32;

    if !snap.src_is_hbd {
        c_assert!(
            snap.bd == 8,
            c"bd == 8",
            c"upstream/aom/av1/encoder/superres_scale.c",
            46,
            c"analyze_hor_freq"
        );
    }
    let bd = if snap.src_is_hbd { snap.bd } else { 8 };
    let mut i = 0;
    while i < snap.src_h - 4 {
        let mut j = 0;
        while j < snap.src_w - 16 {
            if env.fwd_txfm_16x4_block(i, j, &mut src16, &mut coeff) {
                accumulate_hor_freq_energy(&coeff.0, bd, &mut freq_energy);
                n += 1;
            }
            j += 16;
        }
        i += 4;
    }

    finalize_hor_freq_energy(&freq_energy, n, energy);
}

fn get_superres_denom_for_qindex(
    env: &env::SuperresEnv,
    qindex: i32,
    sr_kf: i32,
    sr_arf: i32,
) -> u8 {
    let snap = env.snap();
    if u32::from(snap.update_type) != KF_UPDATE && u32::from(snap.update_type) != ARF_UPDATE {
        return SCALE_NUMERATOR as u8;
    }
    if (u32::from(snap.update_type) == KF_UPDATE && sr_kf == 0)
        || (u32::from(snap.update_type) == ARF_UPDATE && sr_arf == 0)
    {
        return SCALE_NUMERATOR as u8;
    }

    let mut energy = [0.0_f64; 16];
    analyze_hor_freq(env, &mut energy);
    let energy_by_q2_thresh = get_energy_by_q2_thresh_core(snap.update_type, snap.frames_to_key);
    let q = av1_convert_qindex_to_q(qindex, AOM_BITS_8);
    let mut denom = select_superres_denom_from_q_energy(
        q,
        &energy,
        energy_by_q2_thresh,
        SUPERRES_ENERGY_BY_AC_THRESH,
    ) as i32;

    if superres_in_recode_allowed_core(
        snap.superres_cfg_mode,
        snap.sr_search_type,
        snap.frames_to_key,
    ) {
        c_assert!(
            snap.cpi_superres_mode != AOM_SUPERRES_NONE,
            c"cpi->superres_mode != AOM_SUPERRES_NONE",
            c"upstream/aom/av1/encoder/superres_scale.c",
            176,
            c"get_superres_denom_for_qindex"
        );
        denom = denom.max(SCALE_NUMERATOR + 1);
    }
    denom as u8
}

fn calculate_next_superres_scale(env: &mut env::SuperresEnv) -> u8 {
    let snap = env.snap();
    if snap.is_stat_gen {
        return SCALE_NUMERATOR as u8;
    }
    c_assert!(
        !(snap.superres_cfg_mode != AOM_SUPERRES_NONE) || snap.enable_superres != 0,
        c"IMPLIES(superres_cfg->superres_mode != AOM_SUPERRES_NONE, cpi->common.seq_params->enable_superres)",
        c"upstream/aom/av1/encoder/superres_scale.c",
        198,
        c"calculate_next_superres_scale"
    );
    c_assert!(
        snap.enable_superres != 0 || snap.superres_cfg_mode == AOM_SUPERRES_NONE,
        c"IMPLIES(!cpi->common.seq_params->enable_superres, superres_cfg->superres_mode == AOM_SUPERRES_NONE)",
        c"upstream/aom/av1/encoder/superres_scale.c",
        200,
        c"calculate_next_superres_scale"
    );
    c_assert!(
        !(snap.superres_cfg_mode != AOM_SUPERRES_AUTO)
            || snap.cpi_superres_mode == snap.superres_cfg_mode,
        c"IMPLIES(superres_cfg->superres_mode != AOM_SUPERRES_AUTO, cpi->superres_mode == superres_cfg->superres_mode)",
        c"upstream/aom/av1/encoder/superres_scale.c",
        204,
        c"calculate_next_superres_scale"
    );

    let mut new_denom = SCALE_NUMERATOR as u8;
    match snap.cpi_superres_mode {
        AOM_SUPERRES_NONE => {
            new_denom = SCALE_NUMERATOR as u8;
        }
        AOM_SUPERRES_FIXED => {
            new_denom = if u32::from(snap.frame_type) == KEY_FRAME {
                snap.superres_kf_denom
            } else {
                snap.superres_denom
            };
        }
        AOM_SUPERRES_RANDOM => {
            new_denom = next_random_scale_denom(&SUPERRES_RANDOM_SEED);
        }
        AOM_SUPERRES_QTHRESH => {
            if !snap.allow_sct {
                let q = env.set_target_rate_and_pick_q(snap.frm_w, snap.frm_h, snap.rc_mode);
                let qthresh = if snap.is_intra_only {
                    snap.superres_kf_qthresh
                } else {
                    snap.superres_qthresh
                };
                new_denom = if q <= qthresh {
                    SCALE_NUMERATOR as u8
                } else {
                    get_superres_denom_for_qindex(env, q, 1, 1)
                };
            }
        }
        AOM_SUPERRES_AUTO => {
            if !snap.allow_sct {
                let q = env.set_target_rate_and_pick_q(snap.frm_w, snap.frm_h, snap.rc_mode);
                let qthresh = if u32::from(snap.sr_search_type) == SUPERRES_AUTO_SOLO {
                    128
                } else {
                    0
                };
                if q <= qthresh {
                    new_denom = SCALE_NUMERATOR as u8;
                } else if u32::from(snap.sr_search_type) == SUPERRES_AUTO_ALL {
                    new_denom = if u32::from(snap.frame_type) == KEY_FRAME {
                        snap.superres_kf_denom
                    } else {
                        snap.superres_denom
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

fn calculate_next_size_params(env: &mut env::SuperresEnv) -> size_params_type {
    let snap = env.snap();
    let mut rsz = size_params_type {
        resize_width: snap.frm_w,
        resize_height: snap.frm_h,
        superres_denom: SCALE_NUMERATOR as u8,
    };

    if snap.has_no_stats && snap.use_svc && (snap.cm_w != snap.frm_w || snap.cm_h != snap.frm_h) {
        rsz.resize_width = snap.cm_w;
        rsz.resize_height = snap.cm_h;
        return rsz;
    }
    if snap.is_stat_gen {
        return rsz;
    }

    if snap.pending_w != 0 && snap.pending_h != 0 {
        rsz.resize_width = snap.pending_w;
        rsz.resize_height = snap.pending_h;
        env.clear_pending_resize();
        if snap.superres_cfg_mode == AOM_SUPERRES_NONE {
            return rsz;
        }
    } else {
        let resize_denom = calculate_next_resize_scale_core(
            snap.is_stat_gen,
            snap.reduced_still_hdr,
            snap.resize_mode,
            snap.frame_type,
            snap.resize_kf_denom,
            snap.resize_denom,
            || next_random_scale_denom(&RESIZE_RANDOM_SEED),
        ) as i32;
        rsz.resize_width = snap.frm_w;
        rsz.resize_height = snap.frm_h;
        env.calc_scaled_size(&mut rsz.resize_width, &mut rsz.resize_height, resize_denom);
    }

    rsz.superres_denom = calculate_next_superres_scale(env);
    let ok = validate_size_scales_core(
        snap.resize_mode,
        snap.cpi_superres_mode,
        snap.frm_w,
        snap.frm_h,
        &mut rsz,
        |w, h, denom| env.calc_scaled_size(w, h, denom),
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

fn setup_frame_size_safe(env: &mut env::SuperresEnv) {
    env.reset_initial_denom();
    let rsz = calculate_next_size_params(env);
    let tile_ok = env.apply_frame_size(rsz.resize_width, rsz.resize_height, rsz.superres_denom);
    c_assert!(
        tile_ok != 0,
        c"av1_is_min_tile_width_satisfied(cm)",
        c"upstream/aom/av1/encoder/superres_scale.c",
        397,
        c"av1_setup_frame_size"
    );
}

fn post_encode_checks(
    enable_superres: bool,
    lossless_req: bool,
    all_lossless: bool,
    resize_scaled: bool,
    unscaled_w: i32,
    unscaled_h: i32,
    upscaled_w: i32,
    upscaled_h: i32,
) -> bool {
    c_assert!(
        enable_superres,
        c"cpi->oxcf.superres_cfg.enable_superres",
        c"upstream/aom/av1/encoder/superres_scale.c",
        403,
        c"av1_superres_post_encode"
    );
    c_assert!(
        !lossless_req,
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
    if resize_scaled {
        c_assert!(
            unscaled_w != upscaled_w,
            c"cpi->unscaled_source->y_crop_width != cm->superres_upscaled_width",
            c"upstream/aom/av1/encoder/superres_scale.c",
            416,
            c"av1_superres_post_encode"
        );
        c_assert!(
            unscaled_h != upscaled_h,
            c"cpi->unscaled_source->y_crop_height != cm->superres_upscaled_height",
            c"upstream/aom/av1/encoder/superres_scale.c",
            417,
            c"av1_superres_post_encode"
        );
    }
    resize_scaled
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` instance.
pub unsafe extern "C-unwind" fn av1_superres_in_recode_allowed(cpi: *const AV1_COMP) -> i32 {
    i32::from(superres_in_recode_allowed_core(
        (*cpi).oxcf.superres_cfg.superres_mode,
        (*cpi).sf.hl_sf.superres_auto_search_type,
        (*cpi).rc.frames_to_key,
    ))
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` instance ready for frame-size setup.
pub unsafe extern "C-unwind" fn av1_setup_frame_size(cpi: *mut AV1_COMP) {
    let mut env = env::SuperresEnv::new(cpi);
    setup_frame_size_safe(&mut env);
}

fn post_encode_safe(env: &mut env::SuperresEnv) {
    let p = env.read_post_encode();
    let needs_realloc = post_encode_checks(
        p.enable_superres,
        p.lossless_req,
        p.all_lossless,
        p.resize_scaled,
        p.unscaled_w,
        p.unscaled_h,
        p.upscaled_w,
        p.upscaled_h,
    );
    env.finish_post_encode(needs_realloc);
}

// SAFETY: `cpi` must point to a valid `AV1_COMP` instance after encoding a
// superres-scaled frame, with `unscaled_source` (and `unscaled_last_source` if
// `last_source` is non-null) valid.
pub unsafe extern "C-unwind" fn av1_superres_post_encode(cpi: *mut AV1_COMP) {
    let mut env = env::SuperresEnv::new(cpi);
    post_encode_safe(&mut env);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hor_freq_energy_accumulates_and_computes_suffix_sums() {
        let mut coeff = [0_i32; 64];
        coeff[1] = 8;
        coeff[15] = 4;
        let mut freq_energy = [0_u64; 16];
        accumulate_hor_freq_energy(&coeff, 8, &mut freq_energy);
        // k=1: (64 + 2) >> 2 = 16; k=15: (16 + 2) >> 2 = 4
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
    fn superres_denom_selection_and_validation() {
        let mut energy = [0.0_f64; 16];
        // Reverse-cumulative energy descending with frequency k
        for k in 1..16 {
            energy[k] = (16 - k) as f64 * 10.0;
        }
        // High threshold -> max downscale denom (16)
        let d_high = select_superres_denom_from_q_energy(1000.0, &energy, 1.0, 1.0);
        assert_eq!(d_high, 16);
        // Zero threshold -> no superres downscale (denom 8)
        let d_zero = select_superres_denom_from_q_energy(0.0, &energy, 0.01, 0.2);
        assert_eq!(d_zero, 8);

        assert!(dimension_is_ok(1280, 640, 8));
        assert!(!dimension_is_ok(1280, 640, 16));

        // Adjust random superres_denom when resize is fixed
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

        // Non-random invalid scale returns false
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
    fn superres_env_bounds_checks_oob_and_null_miri() {
        // SAFETY: zeroed structs are valid initial states for `SuperresEnv::new`.
        let mut seq: SequenceHeader = unsafe { core::mem::zeroed() };
        let mut ppi: Box<AV1_PRIMARY> = Box::new(unsafe { core::mem::zeroed() });
        let mut cpi: Box<AV1_COMP> = Box::new(unsafe { core::mem::zeroed() });
        cpi.common.seq_params = &raw mut seq;
        cpi.ppi = &raw mut *ppi;
        let env = unsafe { env::SuperresEnv::new(&raw mut *cpi) };
        let mut src16 = crate::platform::Aligned16([0_i16; 64]);
        let mut coeff = crate::platform::Aligned16([0_i32; 64]);
        // Null source buffer and OOB coordinates safely return false without UB.
        assert!(!env.fwd_txfm_16x4_block(0, 0, &mut src16, &mut coeff));
        assert!(!env.fwd_txfm_16x4_block(-1, 0, &mut src16, &mut coeff));
        assert!(!env.fwd_txfm_16x4_block(0, -1, &mut src16, &mut coeff));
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
}
